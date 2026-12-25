//! Whether a body's references are used only while what they refer to lives, and while
//! nothing else changes it: the last check of a body, as RFC 2094 checks a Rust body
//! ([RFC 2094](https://rust-lang.github.io/rfcs/2094-nll.html)). Each reference has a region,
//! the points where it may still be used; each `&` and `&mut` is a loan of its place for its
//! region; and a point that ends, changes or reads a place a loan in its region forbids is an
//! error. The signature's regions hold every point, and what outlives one past its end is
//! held to what the signature states.

use alloc::vec;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use collections::{BitSet, Id, IndexMap, SparseMap, Table, index};
use source::{FileId, Location};
use syntax::{Mutability, Node, NodeId};

use crate::borrowck::regions::{Element, PlaceRegions, Points, Region, RegionId, Regions};
use crate::borrowck::same_regions::Erased;
pub(crate) use crate::borrowck::same_regions::{Same, SameRegions};
pub(crate) use crate::borrowck::withs::ClosureAsks;
use crate::hir::Borrow;
use crate::mir::entry_states::EntryStates;
use crate::mir::lower::{GivenAs, Lowered, Root};
use crate::mir::{
    Block, BlockId, Callee, LocalId, Mir, Operand, OperandsId, Place, Point, Projection, Rvalue,
    Statement, Terminator,
};
use crate::program::Program;
use crate::program::adt_region::{DeclaredRegion, Variance};
use crate::program::assoc_regions::{ArgRegions, OfRegion};
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::borrow_error::{
    Access, BorrowError, Ended, Lent, Outlived, ResultRule, StoredBy,
};
use crate::program::generic_param::ParamOrigin;
use crate::program::package::Symbol;
use crate::program::result_source::{ResultOf, ResultSource};
use crate::program::signature::Signature;
use crate::program::ty::{Arg, ArgsId, FnTy, TupleField, TyId, TyKind};

mod effects;
mod instance;
mod liveness;
mod region_values;
mod regions;
mod same_regions;
mod withs;

type LoanId = Id<Loan>;

/// A place a reference is made to, which it forbids others to use as it does while it may
/// be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Loan {
    place: Place,
    /// The local the reference is written to, or into.
    holder: LocalId,
    borrow: Borrow,
    /// The statement that makes the reference.
    at: Point,
    /// Where the reference may be used.
    region: RegionId,
}

/// What a region of the signature is of, as the source names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Holder {
    local: LocalId,
    /// The position of the capture, of a closure's.
    capture: Option<u32>,
}

/// What a point does with a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Use {
    place: Place,
    depth: Depth,
    kind: UseKind,
}

/// How far into a place a use reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Depth {
    /// The place and what it holds, but not what its references refer to: an assignment and
    /// an end leave that where it is.
    Shallow,
    /// What its references refer to too.
    Deep,
    /// What a destructor in the place may change through a `&mut` it holds, and no more: the
    /// end or the write that follows the drop reaches the rest.
    Drop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UseKind {
    Read,
    Lend(Mutability),
    /// A `&mut` lent in two phases, which reads the place until its call.
    Reserve,
    /// The call a `&mut` is lent in two phases to, where its loan is a `&mut`.
    Activate(LoanId),
    Assign,
    Move,
    /// Its storage ends, or the function returns with it.
    End,
    /// Its value ends, which runs a destructor.
    Destroy,
}

/// Which side of a call a type of its signature stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Argument,
    Result,
}

/// The loans that may be in use at a point, on some way to it.
type LoanState = SparseMap<Loan, Phase>;

/// What a loan in use forbids already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    /// What it is made for, or no more than a `&` where it is made in two phases.
    Made,
    /// What a `&mut` does: the call one in two phases is made for is on some way to the point.
    Activated,
}

/// The check of one body's borrows.
pub(crate) struct Borrowck<'a> {
    program: &'a Program,
    body: Body,
    lowered: &'a Lowered,
    mir: &'a Mir,
    same: &'a SameRegions,
    /// The blocks that end in a drop that may run a destructor.
    destroying: &'a BitSet<Block>,
    /// The file the body is written in.
    file: FileId,
    points: Points,
    regions: Regions,
    /// The loans, those of one local a run, in the order of the locals.
    loans: Table<Loan>,
    /// The first loan of each local, by the local's index, then how many there are.
    loan_starts: Vec<u32>,
    /// Where a loan is used no more, though it was at the point before: in the order of the
    /// points, those of one block being a run.
    loan_ends: Vec<(Id<Element>, LoanId)>,
    /// The loan of each statement that makes one, by the statement's point.
    loan_at: IndexMap<u32, LoanId>,
    /// The loan in two phases of each local a `&mut` is lent to for a call.
    two_phase: IndexMap<LocalId, LoanId>,
    /// What holds where each block starts, by the block's index.
    entry: Option<EntryStates<Loan, Phase>>,
    /// The references a place is reached through, for the place being read.
    derefs: Vec<(RegionId, Mutability)>,
    /// What each generic parameter of the callee stands for, by its position, with regions of
    /// the call's own, for the call being read.
    groups: Vec<ArgRegions<RegionId>>,
    /// How each region of the type being read relates.
    variances: Vec<Variance>,
    /// What the regions of the type being read are of.
    found: Vec<OfRegion<RegionId>>,
    /// The region of each type parameter the body is lent a value of alone, by the
    /// parameter's position: of what such a value refers to, which the body does not see. It
    /// holds the end of each region of the signature a value is hidden in.
    lent: Vec<(u32, RegionId)>,
    /// The region of each type parameter in scope, by its position: of what a reference that a
    /// call takes out of a value of it refers to. No signature shows that but by a value of the
    /// parameter, or by a `dyn` or a `fn` that may hide one.
    taken: Vec<(u32, RegionId)>,
    /// The type parameters the callee being read is handed a value of.
    handed: Vec<u32>,
    /// What the result of the call being read depends on, kept between calls.
    sources: Vec<ResultSource>,
    /// The regions of that result its declaration writes.
    written: Vec<RegionId>,
}

/// A body to check.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Body {
    /// The function the body is of, or the one the closure is written in, as `root` says.
    pub(crate) def: DefId,
    pub(crate) root: Root,
    pub(crate) signature: Signature,
}

impl<'a> Borrowck<'a> {
    /// Checks a body, `lowered`, and adds what is wrong to `errors`. `closures` holds what each closure
    /// written in it asks of it, and takes what it asks where it is one.
    pub(crate) fn run(
        program: &'a mut Program,
        same: &'a mut SameRegions,
        body: Body,
        lowered: &'a Lowered,
        destroying: &'a BitSet<Block>,
        closures: &mut ClosureAsks,
        errors: &mut Vec<SemaError>,
    ) {
        let mir = &lowered.mir;
        same.read(program, mir, body.declared(program));
        let program = &*program;
        let mut check = Self {
            program,
            body,
            lowered,
            mir,
            same,
            destroying,
            file: program.def_file(body.def),
            points: Points::new(mir),
            regions: Regions::new(program, mir),
            loans: Table::new(),
            loan_starts: Vec::new(),
            loan_ends: Vec::new(),
            loan_at: IndexMap::new(),
            two_phase: IndexMap::new(),
            entry: None,
            derefs: Vec::new(),
            groups: Vec::new(),
            variances: Vec::new(),
            found: Vec::new(),
            lent: Vec::new(),
            taken: Vec::new(),
            handed: Vec::new(),
            sources: Vec::new(),
            written: Vec::new(),
        };
        check.lend_params();
        check.constrain();
        check.order_loans();
        check.regions.solve(mir, destroying, &check.points);
        check.check_same(errors);
        check.check_signature(errors);
        let error_count = errors.len();
        check.check_effects(errors);
        // An implementation that holds what another effect asks through has told it.
        if errors.len() == error_count {
            check.check_withs(closures, errors);
        }
        check.flow();
        check.check_loans(errors);
    }

    /// Gives each type parameter in scope its region of what is taken out of a value of it, and
    /// one where the function is lent a value of it alone. A closure is part of the function it is
    /// written in.
    fn lend_params(&mut self) {
        let program = self.program;
        let generics = program.generics[self.body.def].clone();
        if generics.is_empty() {
            return;
        }
        let mut handed = mem::take(&mut self.handed);
        handed.clear();
        program.handed_params(program.signature(self.body.def).params, &mut handed);
        for (param, slot) in (0..).zip(generics) {
            // An effect's implementation is reached through the reference passed for it alone.
            let origin = program.generic_params[index::to_usize(slot)].origin;
            if origin != ParamOrigin::Written {
                continue;
            }
            self.taken.push((param, self.regions.add()));
            if !handed.contains(&param) {
                self.lent.push((param, self.regions.add()));
            }
        }
        self.handed = handed;
    }

    /// The regions of the type parameters a value of the type `ty` holds, which it hides.
    fn lent_in(&self, ty: TyId) -> Vec<RegionId> {
        self.param_regions(&self.lent, ty)
    }

    /// Those that `of` gives the type parameters a value of the type `ty` holds.
    fn param_regions(&self, of: &[(u32, RegionId)], ty: TyId) -> Vec<RegionId> {
        let mut regions = Vec::new();
        self.params_held(ty, |param| {
            let each = of.iter().filter(|&&(position, _)| position == param);
            regions.extend(each.map(|&(_, region)| region));
        });
        regions
    }

    /// The type parameters a value of the type `ty` holds, a closure among what it captures.
    fn params_held(&self, ty: TyId, mut each: impl FnMut(u32)) {
        let program = self.program;
        let held = match program.types[ty] {
            TyKind::Closure(_) => program.captures(ty),
            _ => ty,
        };
        program.params_in(held, &mut each);
    }

    /// The regions that outlive others, where a value goes to a place, and the loans.
    fn constrain(&mut self) {
        let (program, mir) = (self.program, self.mir);
        for block in mir.blocks.ids() {
            for (statement, &each) in (0..).zip(mir.statements(block)) {
                let at = Point { block, statement };
                let Statement::Assign(place, value) = each else {
                    continue;
                };
                let (_, dest) = self.place(place, at);
                match value {
                    Rvalue::Use(operand) => {
                        if let Some((ty, value)) = self.operand(operand, at) {
                            let to = mir.place_ty(program, place);
                            let taken = |ty| program.asked_regions(ty).len();
                            if taken(ty) == taken(to) {
                                self.regions.relate(
                                    program,
                                    ty,
                                    value,
                                    dest,
                                    Variance::Covariant,
                                    at,
                                );
                            } else {
                                self.relate_narrowed((ty, value), (to, dest), at);
                            }
                        }
                    }
                    // A slice of an array has the regions the array has, and a pointer moved
                    // those it had.
                    Rvalue::Unsize(operand)
                    | Rvalue::Offset {
                        pointer: operand, ..
                    } => {
                        if let Some((ty, value)) = self.operand(operand, at) {
                            self.regions
                                .relate(program, ty, value, dest, Variance::Covariant, at);
                        }
                    }
                    // A `dyn` hides the regions of what it refers to, which live as long as the
                    // reference to it: `&'a dyn Shape` is `&'a (dyn Shape + 'a)`, as Rust
                    // reads it
                    // ([reference: lifetime elision](https://doc.rust-lang.org/reference/lifetime-elision.html#default-trait-object-lifetimes)).
                    // A `fn` has a region of its own for its closure's, which those outlive
                    // with the reference. The regions of the arguments of a `dyn`'s trait are the
                    // type's it is made of where an impl says so.
                    Rvalue::Erase { operand, ty: to } => {
                        if let Some((ty, value)) = self.operand(operand, at) {
                            let taken = program.asked_regions(mir.place_ty(program, place));
                            self.hide(ty, dest, &taken, at);
                            let from = program.pointee(ty);
                            if let Some(same) = self.same.of_erased(Erased { from, to }) {
                                // A reference has a region of its own before.
                                let own = value.len() - program.region_count(from);
                                let held =
                                    (own..value.len()).map(|nth| self.regions.nth(value, nth));
                                let asked = taken.clone().map(|nth| self.regions.nth(dest, nth));
                                let regions: Vec<RegionId> = held.chain(asked).collect();
                                self.join(same, &regions, at);
                            }
                            let is_lent = matches!(program.types[ty], TyKind::Ref { .. });
                            // What the closure gives at each call it holds by reference: that
                            // outlives a reference to the closure, and not the other way.
                            let given = if is_lent { 2 } else { dest.len() };
                            for nth in 0..value.len() {
                                let long = self.regions.nth(value, nth);
                                let shorts = if nth == 0 { given } else { dest.len() };
                                for short in (0..shorts).filter(|nth| !taken.contains(nth)) {
                                    let short = self.regions.nth(dest, short);
                                    self.regions.outlives(long, short, at);
                                }
                            }
                            for nth in given..dest.len() {
                                let long = self.regions.nth(dest, nth);
                                let reference = self.regions.nth(dest, 0);
                                self.regions.outlives(long, reference, at);
                            }
                        }
                    }
                    Rvalue::Ref {
                        borrow,
                        place: lent,
                    } => {
                        let (ty, inner) = self.lend(borrow, lent, place, dest, at);
                        let variance = match borrow {
                            Borrow::Shared => Variance::Covariant,
                            Borrow::Mutable | Borrow::TwoPhase => Variance::Invariant,
                        };
                        self.regions
                            .relate(program, ty, inner, dest.inner(), variance, at);
                    }
                    // A `fn` held by value keeps the closure where it was written, which it
                    // changes as a `&mut` would, and hides its captures as a `&mut fn` does.
                    Rvalue::Own { place: lent, .. } => {
                        let (ty, captured) = self.lend(Borrow::Mutable, lent, place, dest, at);
                        let taken = program.asked_regions(mir.place_ty(program, place));
                        self.hide(ty, dest, &taken, at);
                        // What it gives, past its own region, it captured by reference.
                        for long in 0..captured.len() {
                            for short in (1..dest.len()).filter(|nth| !taken.contains(nth)) {
                                let long = self.regions.nth(captured, long);
                                let short = self.regions.nth(dest, short);
                                self.regions.outlives(long, short, at);
                            }
                        }
                    }
                    Rvalue::Aggregate { ty: whole, fields }
                    | Rvalue::Variant {
                        ty: whole, fields, ..
                    } => {
                        let step = |field| match value {
                            Rvalue::Variant { variant, .. } => {
                                Projection::VariantField { variant, field }
                            }
                            _ => Projection::Field(field),
                        };
                        for (nth, &operand) in (0..).zip(mir.operands(fields)) {
                            let Some((ty, given)) = self.operand(operand, at) else {
                                continue;
                            };
                            let (_, field) = self.regions.part(program, whole, dest, step(nth), at);
                            self.regions
                                .relate(program, ty, given, field, Variance::Covariant, at);
                        }
                    }
                    Rvalue::Repeat { ty: whole, value } => {
                        if let Some((ty, given)) = self.operand(value, at) {
                            let step = Projection::Field(0);
                            let (_, elem) = self.regions.part(program, whole, dest, step, at);
                            self.regions
                                .relate(program, ty, given, elem, Variance::Covariant, at);
                        }
                    }
                    // What a pointer points to has the regions it had through the reference
                    // or the pointer it is made of, as Rust's `*const T` is covariant in `T`
                    // and `*mut T` invariant.
                    Rvalue::Pointer(operand) => {
                        if let Some((ty, value)) = self.operand(operand, at) {
                            let (pointee, value) = match program.types[ty] {
                                TyKind::Ref { pointee, .. } => (pointee, value.inner()),
                                TyKind::Ptr { pointee, .. } => (pointee, value),
                                _ => unreachable!("a pointer is made of a reference or a pointer"),
                            };
                            let variance = match program.types[mir.place_ty(program, place)] {
                                TyKind::Ptr {
                                    mutability: Mutability::Shared,
                                    ..
                                } => Variance::Covariant,
                                _ => Variance::Invariant,
                            };
                            self.regions
                                .relate(program, pointee, value, dest, variance, at);
                        }
                    }
                    Rvalue::Binary { .. }
                    | Rvalue::Unary { .. }
                    | Rvalue::MulAdd(_)
                    | Rvalue::Convert { .. }
                    | Rvalue::Discriminant(_)
                    | Rvalue::Len(_)
                    | Rvalue::Measure { .. }
                    | Rvalue::Lend(_)
                    | Rvalue::LendConstant { .. }
                    | Rvalue::MeasureOf { .. }
                    | Rvalue::Distance { .. }
                    | Rvalue::Address(_) => {}
                    // The values of the slice have the regions they had through the pointer,
                    // which bounds no loan of its own.
                    Rvalue::Parts { pointer, .. } => {
                        if let Some((ty, value)) = self.operand(pointer, at) {
                            let TyKind::Ptr {
                                mutability,
                                pointee,
                            } = program.types[ty]
                            else {
                                unreachable!("a slice is made of a pointer");
                            };
                            let variance = match mutability {
                                Mutability::Shared => Variance::Covariant,
                                Mutability::Mutable => Variance::Invariant,
                            };
                            self.regions.relate(
                                program,
                                pointee,
                                value,
                                dest.inner(),
                                variance,
                                at,
                            );
                        }
                    }
                    // A cast pointer points to a value of another type, which holds what it
                    // holds as the code that casts it says, as Rust's `as` relates nothing,
                    // and so does one a system gave. The bytes of a text and a text of bytes
                    // are lent as what they are made of is.
                    Rvalue::Cast(operand) => {
                        let to = mir.place_ty(program, place);
                        if let TyKind::Ref { pointee, .. } = program.types[to]
                            && let Some((from, value)) = self.operand(operand, at)
                        {
                            if program.pointee(from) == pointee {
                                // What implements an effect, for an operation that changes it.
                                self.regions.relate(
                                    program,
                                    to,
                                    value,
                                    dest,
                                    Variance::Covariant,
                                    at,
                                );
                            } else {
                                let long = self.regions.nth(value, 0);
                                let short = self.regions.nth(dest, 0);
                                self.regions.outlives(long, short, at);
                            }
                        }
                    }
                    Rvalue::FromAddress(_) => {}
                }
            }
            let run = &mir.blocks[block].statements;
            let at = Point {
                block,
                statement: run.end - run.start,
            };
            if let Terminator::Call {
                callee, args, dest, ..
            } = mir.blocks[block].terminator
            {
                self.call(callee, args, dest, at);
            }
        }
    }

    fn place(&mut self, place: Place, at: Point) -> (TyId, PlaceRegions) {
        self.derefs.clear();
        self.regions
            .place(self.program, self.mir, place, &mut self.derefs, at)
    }

    fn operand(&mut self, operand: Operand, at: Point) -> Option<(TyId, PlaceRegions)> {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => Some(self.place(place, at)),
            // A constant's references are to the program's constant data, which outlives
            // every region.
            Operand::Const(_) => None,
        }
    }

    /// `holder = &lent`, whose regions are `dest`: a loan whose region outlives the
    /// reference's, of a place whose regions are those of what the reference refers to.
    fn lend(
        &mut self,
        borrow: Borrow,
        lent: Place,
        holder: Place,
        dest: PlaceRegions,
        at: Point,
    ) -> (TyId, PlaceRegions) {
        if self.mir.is_behind_pointer(self.program, lent) {
            return self.place(lent, at);
        }
        let region = self.regions.add();
        if borrow == Borrow::TwoPhase {
            assert!(
                self.mir.projection(holder).is_empty(),
                "a `&mut` lent to a call is held by a local of its own"
            );
        }
        self.loans.push(Loan {
            place: lent,
            holder: holder.local,
            borrow,
            at,
            region,
        });
        let reference = self.regions.nth(dest, 0);
        self.regions.outlives(region, reference, at);
        let (ty, inner) = self.place(lent, at);
        // What the place refers to outlives the loan, as a type's references outlive a
        // reference to it.
        for nth in 0..inner.len() {
            let through = self.regions.nth(inner, nth);
            self.regions.outlives(through, region, at);
        }
        // A place reached through a reference is lent no longer than that reference lives;
        // through a `&`, which is copied, no longer than that one, whatever it is reached
        // through.
        for &(through, mutability) in self.derefs.iter().rev() {
            self.regions.outlives(through, region, at);
            if mutability == Mutability::Shared {
                break;
            }
        }
        (ty, inner)
    }

    /// A value of the type `ty` goes where a `dyn` or a `fn` hides it, with the regions `dest`, of
    /// which those of `taken` are of what it is given and none of what it holds.
    fn hide(&mut self, ty: TyId, dest: PlaceRegions, taken: &Range<u32>, at: Point) {
        for long in self.lent_in(ty) {
            for nth in (0..dest.len()).filter(|nth| !taken.contains(nth)) {
                let short = self.regions.nth(dest, nth);
                self.regions.outlives(long, short, at);
            }
        }
    }

    /// A value of the type `ty`, a `fn` that takes any reference, or what holds one, goes to a
    /// place of the type `to`, whose `fn` takes in some of their places those of a type
    /// parameter's argument alone: `dest` has a region for each, which the value has none for.
    fn relate_narrowed(
        &mut self,
        (ty, value): (TyId, PlaceRegions),
        (to, dest): (TyId, PlaceRegions),
        at: Point,
    ) {
        let program = self.program;
        let wide = program.fn_regions(ty).expect("a `fn` alone takes more");
        let narrow = program.fn_regions(to).expect("it is taken as a `fn`");
        let before = &program.positions[wide.fn_ty.given_params];
        let after = &program.positions[narrow.fn_ty.given_params];
        let taken = program.asked_regions(to);
        let mut shorts = Vec::new();
        for short in 0..dest.len() {
            let is_new = taken.contains(&short)
                && !before.contains(&after[index::to_usize(short - taken.start)]);
            if !is_new {
                shorts.push(self.regions.nth(dest, short));
            } else if wide.start > 0 {
                // What a reference refers to outlives it.
                let long = self.regions.nth(dest, short);
                let reference = self.regions.nth(dest, 0);
                self.regions.outlives(long, reference, at);
            }
        }
        assert_eq!(shorts.len(), index::to_usize(value.len()));
        let mut variances = Vec::new();
        program.region_variances(ty, Variance::Covariant, &mut |each| variances.push(each));
        for ((nth, short), variance) in (0..).zip(shorts).zip(variances) {
            let long = self.regions.nth(value, nth);
            self.regions.relate_one(long, short, variance, at);
        }
    }

    /// A call's result lives no longer than what the signature says it depends on.
    fn call(&mut self, callee: Callee, args: OperandsId, dest: Place, at: Point) {
        let program = self.program;
        let mut sources = mem::take(&mut self.sources);
        sources.clear();
        let mut written = mem::take(&mut self.written);
        written.clear();
        match callee {
            Callee::Item {
                def: callee,
                args: generics,
            } if !program.types.args[generics].is_empty() => {
                let signature = program.signature(callee);
                self.relate_params(callee, generics, args, dest, &mut written, at);
                sources.extend_from_slice(&program.result_sources[signature.result_from]);
            }
            Callee::Item { def: callee, .. } => {
                let (_, results) = self.place(dest, at);
                written.extend(self.regions.iter(results));
                let signature = program.signature(callee);
                sources.extend_from_slice(&program.result_sources[signature.result_from]);
            }
            // What a closure's function is given after its captures.
            Callee::Fn(fn_ty) => {
                let (_, results) = self.place(dest, at);
                let given = &program.positions[fn_ty.given];
                let of_call = (0..).zip(self.regions.iter(results));
                written.extend(
                    of_call
                        .filter(|(position, _)| !given.contains(position))
                        .map(|(_, region)| region),
                );
                sources.extend(program.closure_sources(fn_ty.head.result_from));
                self.relate_given(fn_ty, args, results, at);
            }
            Callee::Instance(_) | Callee::Virtual { .. } => {
                unreachable!("a body is checked as it is lowered")
            }
        }
        for &source in &sources {
            let arg = self.mir.operands(args)[index::to_usize(source.param())];
            let Some((ty, arg)) = self.operand(arg, at) else {
                continue;
            };
            let from = Self::source_regions(program, source, ty, arg);
            for nth in 0..from.len() {
                let long = self.regions.nth(from, nth);
                for &short in &written {
                    self.regions.outlives(long, short, at);
                }
            }
            // A borrow of the value lasts no longer than what the value refers to.
            let is_borrow = matches!(source, ResultSource::Param(_))
                && matches!(program.types[ty], TyKind::Ref { .. });
            if !is_borrow {
                for long in self.param_regions(&self.taken, ty) {
                    for &short in &written {
                        self.regions.outlives(long, short, at);
                    }
                }
            }
        }
        self.sources = sources;
        self.written = written;
    }

    /// Relates each region of a `fn`'s result that is the same at each call, `results` those of
    /// the call's, to the `fn`'s, and each such one of what the call gives: the type of what is
    /// called has them after its own.
    fn relate_given(&mut self, fn_ty: FnTy, args: OperandsId, results: PlaceRegions, at: Point) {
        let program = self.program;
        let Some((ty, called)) = self.operand(self.mir.operands(args)[0], at) else {
            return;
        };
        let first = match program.types[ty] {
            TyKind::Ref { .. } => 2,
            _ => 1,
        };
        let variances = program.given_variances(fn_ty);
        let given = &program.positions[fn_ty.given];
        for ((nth, &position), variance) in (first..).zip(given).zip(variances) {
            let long = self.regions.nth(called, nth);
            let short = self.regions.nth(results, position);
            self.regions.relate_one(long, short, variance, at);
        }
        let first = first + index::from_usize(given.len());
        let given = &program.positions[fn_ty.given_params];
        if given.is_empty() {
            return;
        }
        // What is called stands before what it is given.
        let params = program.types.lists[fn_ty.params].iter();
        let mut next = 0;
        for (&param, &arg) in params.zip(&self.mir.operands(args)[1..]) {
            let own = next..next + program.region_count(param);
            next = own.end;
            let Some((_, arg)) = self.operand(arg, at) else {
                continue;
            };
            let mut variances = Vec::new();
            program.region_variances(param, Variance::Covariant, &mut |each| variances.push(each));
            for (nth, position) in (first..).zip(given) {
                if !own.contains(position) {
                    continue;
                }
                let position = position - own.start;
                let long = self.regions.nth(arg, position);
                let short = self.regions.nth(called, nth);
                let variance = variances[index::to_usize(position)];
                self.regions.relate_one(long, short, variance, at);
            }
        }
    }

    /// Relates each region of a call that a generic argument of it has: every type a parameter
    /// of the callee stands for has the same regions, which each argument outlives where the
    /// signature has the parameter, and which outlive the result's. A `T` that may be changed,
    /// as in a `&mut Vec[T]`, has them exactly. So what a generic body, which sees no region
    /// of a `T`, keeps in another `T` is held to it, as `v.push(x)` holds `x` to `v`. The
    /// result's other regions, which its declaration writes, go to `written`.
    fn relate_params(
        &mut self,
        callee: DefId,
        generics: ArgsId,
        args: OperandsId,
        dest: Place,
        written: &mut Vec<RegionId>,
        at: Point,
    ) {
        let program = self.program;
        let signature = program.signature(callee);
        self.groups.clear();
        for &arg in &program.types.args[generics] {
            let (count, lent) = match arg {
                Arg::Ty(ty) => (program.region_count(ty), self.lent_in(ty)),
                Arg::Value(_) => (0, Vec::new()),
            };
            let regions = (0..count).map(|_| self.regions.add()).collect();
            self.groups.push(ArgRegions { arg, regions, lent });
        }
        let regions = self.groups.iter().flat_map(|group| &group.regions);
        let regions: Vec<RegionId> = regions.copied().collect();
        self.join(self.same.of_call(callee, generics), &regions, at);
        let mut handed = mem::take(&mut self.handed);
        handed.clear();
        program.handed_params(signature.params, &mut handed);
        self.handed = handed;
        for (nth, &declared) in program.types.lists[signature.params].iter().enumerate() {
            if let Some((ty, regions)) = self.operand(self.mir.operands(args)[nth], at) {
                self.relate_declared(declared, ty, regions, Side::Argument, at, |_| {});
            }
        }
        let (ty, regions) = self.place(dest, at);
        let each = |region| written.push(region);
        self.relate_declared(signature.ret, ty, regions, Side::Result, at, each);
    }

    /// Has each of `regions` that `same` says is one with another live as long as it.
    fn join(&mut self, same: &Same, regions: &[RegionId], at: Point) {
        for joined in &same.joined {
            let region = regions[index::to_usize(joined.region.index())];
            let first = regions[index::to_usize(joined.first.index())];
            self.regions.outlives(region, first, at);
            self.regions.outlives(first, region, at);
        }
    }

    /// Relates the regions of a type of a call, `ty`, to those of the generic parameters its
    /// type as the signature declares it, `declared`, has there. A parameter's are the ones of
    /// the type it stands for; an associated type's are each related to every one of each
    /// parameter it is of. One the declaration writes goes to `written`, and where a value of
    /// any type may stand behind it, one of any parameter's may, where the call could put it
    /// there: it lives no longer than all of theirs. In an argument, that is one the callee is
    /// handed a value of: a body lent one alone is refused where it hides it.
    fn relate_declared(
        &mut self,
        declared: TyId,
        ty: TyId,
        regions: PlaceRegions,
        side: Side,
        at: Point,
        mut written: impl FnMut(RegionId),
    ) {
        let program = self.program;
        let mut variances = mem::take(&mut self.variances);
        variances.clear();
        program.region_variances(ty, Variance::Covariant, &mut |variance| {
            variances.push(variance);
        });
        let mut found = mem::take(&mut self.found);
        found.clear();
        let mut next = 0;
        program.declared_regions(declared, ty, &mut |region, count| {
            match region {
                DeclaredRegion::Param(param) => {
                    let own = &self.groups[index::to_usize(param)].regions;
                    let each = (next..next + count).zip(own);
                    found.extend(each.map(|(position, &region)| OfRegion {
                        position,
                        region: Some(region),
                    }));
                }
                DeclaredRegion::Assoc { declared, ty } => {
                    declared.regions(program, ty, &self.groups, next, &mut found);
                }
                DeclaredRegion::Inferred => unreachable!("a signature is declared"),
                DeclaredRegion::Written { hides } => {
                    for position in next..next + count {
                        let own = self.regions.nth(regions, position);
                        written(own);
                        let variance = variances[index::to_usize(position)];
                        if !hides || side == Side::Argument && variance != Variance::Invariant {
                            continue;
                        }
                        for (param, group) in (0..).zip(&self.groups) {
                            if side == Side::Argument && !self.handed.contains(&param) {
                                continue;
                            }
                            for &region in group.regions.iter().chain(&group.lent) {
                                self.regions.outlives(region, own, at);
                            }
                        }
                    }
                }
            }
            next += count;
        });
        debug_assert_eq!(next, regions.len());
        for &OfRegion { position, region } in &found {
            let own = self.regions.nth(regions, position);
            let region = region.unwrap_or(Regions::CONSTANT);
            let (long, short) = match side {
                Side::Argument => (own, region),
                Side::Result => (region, own),
            };
            self.regions.outlives(long, short, at);
            if variances[index::to_usize(position)] == Variance::Invariant {
                self.regions.outlives(short, long, at);
            }
        }
        self.found = found;
        self.variances = variances;
    }

    /// The regions of a parameter of the type `ty`, whose regions are `regions`, that a
    /// result depends on as `source` says.
    fn source_regions(
        program: &Program,
        source: ResultSource,
        ty: TyId,
        regions: PlaceRegions,
    ) -> PlaceRegions {
        match (source, program.types[ty]) {
            (ResultSource::Param(_), TyKind::Ref { .. }) => regions.first(),
            (ResultSource::Inner(_), TyKind::Ref { .. }) => regions.inner(),
            _ => regions,
        }
    }

    /// Holds each bound of a call that writes a reference to be met for any.
    fn check_same(&self, errors: &mut Vec<SemaError>) {
        let mir = self.mir;
        let mut check = |same: &Same, node| errors.extend(same.error(self.location(node), None));
        for block in mir.blocks.ids() {
            for (nth, &statement) in (0..).zip(mir.statements(block)) {
                if let Some(erased) = Erased::by(self.program, mir, statement)
                    && let Some(same) = self.same.of_erased(erased)
                {
                    let statement = nth;
                    check(same, self.node(Point { block, statement }));
                }
            }
            if let Terminator::Call {
                callee: Callee::Item { def, args },
                ..
            } = mir.blocks[block].terminator
                && !self.program.types.args[args].is_empty()
            {
                check(self.same.of_call(def, args), mir.blocks[block].node);
            }
        }
    }

    /// Holds each region of a parameter to what the signature states: one that outlives the
    /// end of another's has to be stated to, by the result's sources or as a reference's
    /// inner regions outlive its own.
    fn check_signature(&self, errors: &mut Vec<SemaError>) {
        let (program, mir) = (self.program, self.mir);
        let universal_count = self.regions.universal_count();
        let mut known: Vec<BitSet<Region>> =
            vec![BitSet::new(universal_count); index::to_usize(universal_count)];
        for (nth, outlived) in (0..).zip(&mut known) {
            outlived.insert(RegionId::new(nth));
        }
        for outlived in (0..universal_count).map(RegionId::new) {
            known[index::to_usize(Regions::CONSTANT.index())].insert(outlived);
        }
        let signature_locals = (0..=mir.param_count).map(LocalId::new);
        for local in signature_locals.clone() {
            let regions = self.regions.of_local(local);
            program.nested_regions(mir.locals[local].ty, 0, &mut |outer, inner| {
                let slot = index::to_usize(self.regions.nth(regions, inner).index());
                known[slot].insert(self.regions.nth(regions, outer));
            });
        }
        self.known_by_params(&mut known);
        for (nth, region) in (0..).zip(self.regions.iter(self.regions.of_local(Mir::RESULT))) {
            if self.param_region(nth).is_some() {
                continue;
            }
            for &source in self.sources_at(nth) {
                let param = Mir::param(source.param());
                let regions = self.regions.of_local(param);
                let longs = Self::source_regions(program, source, mir.locals[param].ty, regions);
                for long in self.regions.iter(longs) {
                    known[index::to_usize(long.index())].insert(region);
                }
            }
        }
        // What a region is stated to outlive, it outlives with what that outlives. Each
        // round but the last adds a region to some set.
        let mut through = BitSet::new(universal_count);
        let mut is_done = false;
        for _ in 0..=universal_count * universal_count {
            let mut is_changed = false;
            for slot in 0..known.len() {
                for short in (0..universal_count).map(RegionId::new) {
                    if known[slot].contains(short) {
                        through.clone_from(&known[index::to_usize(short.index())]);
                        is_changed |= known[slot].union(&through);
                    }
                }
            }
            if !is_changed {
                is_done = true;
                break;
            }
        }
        assert!(is_done, "each round but the last adds a region to a set");

        let mut reported: Vec<(Holder, Holder)> = Vec::new();
        for local in signature_locals.skip(1) {
            for long in self.regions.iter(self.regions.of_local(local)) {
                for short in (0..universal_count).map(RegionId::new) {
                    let is_stated = known[index::to_usize(long.index())].contains(short);
                    if is_stated || !self.reaches_end(long, short) {
                        continue;
                    }
                    if short == Regions::CONSTANT {
                        let from = self.holder_name(self.holder(long, short));
                        self.not_constant(long, from, errors);
                        continue;
                    }
                    let (holder, owner) = (self.holder(long, short), self.holder(short, short));
                    if reported.contains(&(holder, owner)) {
                        continue;
                    }
                    reported.push((holder, owner));
                    let at = self.location(self.node(self.blame(long, short)));
                    errors.push(if owner.local == Mir::RESULT {
                        let rule = self.result_rule(short);
                        // An effect is passed after the parameters written, and named by `from`
                        // where nothing changes its implementation.
                        let passed = program.passed_effect(self.body.signature, local.index() - 1);
                        let is_named = passed.is_none_or(|effect| program.is_shared_effect(effect));
                        SemaError::Borrow(BorrowError::ResultSource {
                            at,
                            from: self.holder_name(holder),
                            rule,
                            can_name: is_named && rule.gives_way(),
                        })
                    } else {
                        self.outlives_owner(at, self.holder_name(holder), short)
                    });
                }
            }
        }

        // What a parameter's value refers to, which the body was lent, is stated to outlive
        // nothing but the result, which a caller holds to it. A reference to the value kept in
        // the same place is reported for both.
        for &(param, long) in &self.lent {
            let ends = (0..universal_count).map(RegionId::new);
            let mut kept = ends.filter(|&short| self.reaches_end(long, short));
            let short = kept.find(|&short| {
                short == Regions::CONSTANT || self.regions.local_of(short) != Mir::RESULT
            });
            let Some(short) = short else {
                continue;
            };
            if short == Regions::CONSTANT {
                self.not_constant(long, self.param_name(param), errors);
                continue;
            }
            let at = self.location(self.node(self.blame(long, short)));
            let is_reported = |error: &SemaError| matches!(*error, SemaError::Borrow(BorrowError::OutlivesOwner { at: other, .. }) if other == at);
            if !errors.iter().any(is_reported) {
                errors.push(self.outlives_owner(at, self.param_name(param), short));
            }
        }
        self.check_taken(errors);
    }

    /// Holds what is taken out of a value of a type parameter to what a caller knows of it: a
    /// place of the signature may hold it where the result's sources hold a value of the
    /// parameter, or behind a `dyn` or a `fn`, to which a caller holds what it hands over.
    fn check_taken(&self, errors: &mut Vec<SemaError>) {
        let ends = (0..self.regions.universal_count()).map(RegionId::new);
        for &(param, long) in &self.taken {
            let mut kept = ends.clone().filter(|&short| {
                self.reaches_end(long, short)
                    && (short == Regions::CONSTANT || !self.may_hold_taken(short, param))
            });
            let Some(short) = kept.next() else {
                continue;
            };
            if short == Regions::CONSTANT {
                self.not_constant(long, self.param_name(param), errors);
                continue;
            }
            let at = self.location(self.node(self.blame(long, short)));
            let from = self.param_name(param);
            errors.push(if self.regions.local_of(short) == Mir::RESULT {
                let rule = match self.result_rule(short) {
                    ResultRule::Assoc | ResultRule::Param => ResultRule::Unseen,
                    rule => rule,
                };
                let can_name = rule.gives_way();
                SemaError::Borrow(BorrowError::ResultSource {
                    at,
                    from,
                    rule,
                    can_name,
                })
            } else {
                self.outlives_owner(at, from, short)
            });
        }
    }

    /// Reports that `region`, of what `from` names, goes where the program's constant data alone
    /// may: once a place, as a reference and what it refers to may both go there.
    fn not_constant(&self, region: RegionId, from: Symbol, errors: &mut Vec<SemaError>) {
        let at = self.location(self.node(self.blame(region, Regions::CONSTANT)));
        let is_reported = |error: &SemaError| matches!(*error, SemaError::Borrow(BorrowError::NotConstant { at: other, .. }) if other == at);
        if !errors.iter().any(is_reported) {
            errors.push(SemaError::Borrow(BorrowError::NotConstant { at, from }));
        }
    }

    fn outlives_owner(&self, at: Location, stored: Symbol, short: RegionId) -> SemaError {
        SemaError::Borrow(BorrowError::OutlivesOwner {
            at,
            stored,
            owner: self.holder_name(self.holder(short, short)),
            by: match self.body.root {
                Root::Function { .. } => StoredBy::Function,
                Root::Closure(_) => StoredBy::Closure,
            },
        })
    }

    /// What the source names that `region`, one of the signature's, is of, where it reaches the
    /// end of `short`.
    fn holder(&self, region: RegionId, short: RegionId) -> Holder {
        let (program, mir) = (self.program, self.mir);
        let local = self.regions.local_of(region);
        let is_env = matches!(self.body.root, Root::Closure(_)) && local == Mir::param(0);
        if !is_env {
            return Holder {
                local,
                capture: None,
            };
        }
        let regions = self.regions.of_local(local);
        let ty = mir.locals[local].ty;
        let own = u32::from(matches!(program.types[ty], TyKind::Ref { .. }));
        let mut next = own;
        for (nth, field) in (0..).zip(self.captured()) {
            let end = next + program.region_count(field.ty);
            if (next..end).any(|nth| self.regions.nth(regions, nth) == region) {
                return Holder {
                    local,
                    capture: Some(nth),
                };
            }
            next = end;
        }
        // The reference to the closure itself is lent on by a loan of what it holds.
        let of_capture = self.loans.iter().find_map(|loan| {
            if loan.place.local != local || !self.reaches_end(loan.region, short) {
                return None;
            }
            self.capture_of(loan.place)
        });
        Holder {
            local,
            capture: Some(of_capture.expect("a closure names nothing of itself but a capture")),
        }
    }

    fn holder_name(&self, holder: Holder) -> Symbol {
        let Some(nth) = holder.capture else {
            let name = self.mir.locals[holder.local].name;
            let name = name.expect("a parameter is a binding the source declares");
            return name.text();
        };
        // The field of an effect is named by its path, and a function's parameter is not.
        let effect = self
            .lowered
            .given
            .iter()
            .find_map(|given| match given.given {
                GivenAs::Effect(effect)
                    if given.place.local == holder.local
                        && self.capture_of(given.place) == Some(nth) =>
                {
                    Some(effect)
                }
                _ => None,
            });
        match effect {
            Some(effect) => self.program.defs[effect].name,
            None => self.captured()[index::to_usize(nth)].name,
        }
    }

    /// The position of the capture that a place reached through a closure's is in.
    fn capture_of(&self, place: Place) -> Option<u32> {
        let steps = &self.mir.projections[place.projection];
        steps.iter().find_map(|step| match *step {
            Projection::Field(field) => Some(field),
            _ => None,
        })
    }

    /// What the closure that the body is of captures.
    fn captured(&self) -> &[TupleField] {
        let program = self.program;
        let ty = self.mir.locals[Mir::param(0)].ty;
        let env = match program.types[ty] {
            TyKind::Ref { pointee, .. } => pointee,
            _ => ty,
        };
        let TyKind::Tuple(fields) = program.types[program.captures(env)] else {
            unreachable!("captures are a tuple");
        };
        &program.types.tuples[fields]
    }

    /// Whether a caller holds the region `short` of the signature to what a value of the type
    /// parameter `param` refers to.
    fn may_hold_taken(&self, short: RegionId, param: u32) -> bool {
        let (program, mir) = (self.program, self.mir);
        let local = self.regions.local_of(short);
        let regions = self.regions.of_local(local);
        let position = (0..regions.len()).find(|&nth| self.regions.nth(regions, nth) == short);
        let position = position.expect("a region of its local");
        let (mut next, mut may_hide) = (0, false);
        let ty = mir.locals[local].ty;
        program.declared_regions(ty, ty, &mut |region, count| {
            if (next..next + count).contains(&position) {
                may_hide = region == DeclaredRegion::Written { hides: true };
            }
            next += count;
        });
        if local != Mir::RESULT {
            return may_hide && self.lent.iter().all(|&(lent, _)| lent != param);
        }
        if may_hide || self.param_region(position).is_some() {
            return may_hide;
        }
        let mut is_held = false;
        for source in self.sources_at(position) {
            let ty = mir.locals[Mir::param(source.param())].ty;
            self.params_held(ty, |held| is_held |= held == param);
        }
        is_held
    }

    /// What the region at a position of the result's, which the signature writes, depends on.
    fn sources_at(&self, position: u32) -> &'a [ResultSource] {
        if self.is_given(position) {
            return &[ResultSource::Inner(0)];
        }
        &self.program.result_sources[self.body.signature.result_from]
    }

    /// The name of the type parameter at a position among those in scope.
    fn param_name(&self, param: u32) -> Symbol {
        let program = self.program;
        let slot = program.generics[self.body.def].start + param;
        program.generic_params[index::to_usize(slot)].name
    }

    /// Whether the region at a position of the result's is of what a closure gives at each call
    /// alike: of what it captures by reference, which its first parameter holds.
    fn is_given(&self, position: u32) -> bool {
        self.program.positions[self.body.signature.given].contains(&position)
    }

    /// The function as it is declared, of an instance the one it is of.
    fn declared_def(&self) -> DefId {
        let instance = self.program.specialized(self.body.def);
        instance.map_or(self.body.def, |instance| instance.def)
    }

    /// The rule of `DESIGN.md` that gives the function's result the sources of its region
    /// `short`.
    fn result_rule(&self, short: RegionId) -> ResultRule {
        let results = self.regions.of_local(Mir::RESULT);
        let position = (0..results.len()).find(|&nth| self.regions.nth(results, nth) == short);
        let position = position.expect("a region of the result");
        match self.param_region(position) {
            Some(DeclaredRegion::Assoc { .. }) => return ResultRule::Assoc,
            Some(_) => return ResultRule::Param,
            None => {}
        }
        if self.is_given(position) {
            return ResultRule::Given;
        }
        let program = self.program;
        if let Root::Closure(_) = self.body.root {
            return ResultRule::Closure;
        }
        // The rule goes by the types as they are declared, which an instance has others for.
        let signature = program.signature(self.declared_def());
        let written = index::to_usize(program.written_count(signature));
        let params = &program.types.lists[signature.params][..written];
        let of = program.result_of(self.declared_def(), signature.has_receiver);
        let sources = &program.result_sources[signature.result_from];
        if !program.is_by_rule(sources, params, signature.ret, of) {
            return if sources.is_empty() {
                ResultRule::Static
            } else {
                ResultRule::From
            };
        }
        match of {
            ResultOf::Operation => ResultRule::Operation,
            _ if sources.is_empty() => ResultRule::Constant,
            ResultOf::Function => ResultRule::Params,
            ResultOf::Method => match program.types[params[0]] {
                TyKind::Ref { .. } => ResultRule::SelfBorrow,
                _ => ResultRule::SelfInner,
            },
        }
    }

    /// The point whose value goes to a place of `short` last on a way of values from a place
    /// of `long`: what makes `long` outlive `short`.
    fn blame(&self, long: RegionId, short: RegionId) -> Point {
        let constraints = &self.regions.constraints;
        let mut is_seen = vec![false; index::to_usize(self.regions.count())];
        is_seen[index::to_usize(long.index())] = true;
        let mut queue = vec![long];
        let mut next = 0;
        while let Some(&region) = queue.get(next) {
            next += 1;
            for constraint in constraints
                .iter()
                .filter(|constraint| constraint.long == region)
            {
                if constraint.short == short {
                    return constraint.at;
                }
                let slot = index::to_usize(constraint.short.index());
                if !is_seen[slot] {
                    is_seen[slot] = true;
                    queue.push(constraint.short);
                }
            }
        }
        unreachable!("a region holds another's end through the regions between");
    }

    /// Numbers the loans by the local each lends, so that a use of one asks those alone.
    fn order_loans(&mut self) {
        let mut loans: Vec<Loan> = mem::take(&mut self.loans).into_iter().copied().collect();
        // Those of one local stay in the order of what makes them.
        loans.sort_unstable_by_key(|loan| (loan.place.local.index(), self.points.index(loan.at)));
        for local in self.mir.locals.ids() {
            let start = loans.partition_point(|loan| loan.place.local.index() < local.index());
            self.loan_starts.push(index::from_usize(start));
        }
        self.loan_starts.push(index::from_usize(loans.len()));
        for loan in loans {
            let id = self.loans.push(loan);
            self.loan_at.insert(self.points.index(loan.at), id);
            if loan.borrow == Borrow::TwoPhase {
                self.two_phase.insert(loan.holder, id);
            }
        }
    }

    /// Finds where the region of each loan ends.
    fn end_loans(&mut self) {
        let mut ends = Vec::new();
        for loan in self.loans.ids() {
            let runs = self.regions.values().runs(self.loans[loan].region);
            ends.extend(runs.iter().map(|run| (Id::new(run.end), loan)));
        }
        ends.sort_unstable_by_key(|&(element, loan)| (element.index(), loan.index()));
        self.loan_ends = ends;
    }

    /// Whether a loan may be used at a point, or past the end of a region of the signature.
    fn is_used_at(&self, loan: LoanId, element: Id<Element>) -> bool {
        let region = self.loans[loan].region;
        self.regions.values().contains(region, element)
    }

    /// Whether what a region of the signature holds is used past the end of another.
    fn reaches_end(&self, long: RegionId, short: RegionId) -> bool {
        self.regions.values().contains(long, self.points.end(short))
    }

    /// The loans of a local, by their positions.
    fn loans_of(&self, local: LocalId) -> Range<u32> {
        let slot = index::to_usize(local.index());
        self.loan_starts[slot]..self.loan_starts[slot + 1]
    }

    /// Finds the loans that may be in use where each block starts.
    fn flow(&mut self) {
        self.end_loans();
        let loan_count = self.loans.len();
        // A loan joins as what it forbids on the way where it is in use and forbids the most.
        let entry = EntryStates::run(
            self.mir,
            loan_count,
            &mut LoanState::new(loan_count),
            |a, b| a.max(b).expect("the loan is in use on one of the ways"),
            |block, state| self.pass(block, state, |_, _, _| {}),
        );
        self.entry = Some(entry);
    }

    /// Runs a block from the loans that may be in use where it starts, in `state`: `each` sees every
    /// use of a place in its order, with its point and the loans that may be in use there.
    fn pass(
        &self,
        block: BlockId,
        state: &mut LoanState,
        mut each: impl FnMut(Point, Use, &LoanState),
    ) {
        let mir = self.mir;
        // A loan is used no more where its region does not reach.
        let first = self.points.element(Point {
            block,
            statement: 0,
        });
        state.retain(|loan| self.is_used_at(loan, first));
        let after = self
            .loan_ends
            .partition_point(|&(element, _)| element.index() <= first.index());
        let mut ended = self.loan_ends[after..].iter().peekable();
        for at in mir.points_of(block) {
            let element = self.points.element(at);
            while let Some(&(_, loan)) = ended.next_if(|&&(end, _)| end == element) {
                state.remove(loan);
            }
            // A place reads the positions of its indexes first.
            let mut used = |place: Place, depth: Depth, kind: UseKind, state: &LoanState| {
                for local in mir.index_locals(place) {
                    let place = Place::whole(local);
                    let (depth, kind) = (Depth::Deep, UseKind::Read);
                    each(at, Use { place, depth, kind }, state);
                }
                each(at, Use { place, depth, kind }, state);
            };
            let read = |operand: Operand| match operand {
                Operand::Copy(place) => Some((place, UseKind::Read)),
                Operand::Move(place) => Some((place, UseKind::Move)),
                Operand::Const(_) => None,
            };
            if let Some(&statement) = mir.statements(block).get(index::to_usize(at.statement)) {
                match statement {
                    Statement::Assign(place, value) => {
                        match value {
                            Rvalue::Use(operand)
                            | Rvalue::Unary { operand, .. }
                            | Rvalue::Convert { operand, .. }
                            | Rvalue::Unsize(operand)
                            | Rvalue::Pointer(operand)
                            | Rvalue::Cast(operand)
                            | Rvalue::Address(operand)
                            | Rvalue::FromAddress(operand)
                            | Rvalue::MeasureOf {
                                pointer: operand, ..
                            }
                            | Rvalue::Repeat { value: operand, .. }
                            | Rvalue::Erase { operand, .. } => {
                                if let Some((read, kind)) = read(operand) {
                                    used(read, Depth::Deep, kind, state);
                                }
                            }
                            Rvalue::MulAdd(floats) => {
                                for (read, kind) in floats.into_iter().filter_map(read) {
                                    used(read, Depth::Deep, kind, state);
                                }
                            }
                            Rvalue::Binary { lhs, rhs, .. }
                            | Rvalue::Offset {
                                pointer: lhs,
                                count: rhs,
                                ..
                            }
                            | Rvalue::Parts {
                                pointer: lhs,
                                len: rhs,
                            }
                            | Rvalue::Distance {
                                pointer: lhs,
                                origin: rhs,
                            } => {
                                for (read, kind) in [lhs, rhs].into_iter().filter_map(read) {
                                    used(read, Depth::Deep, kind, state);
                                }
                            }
                            Rvalue::Measure { .. }
                            | Rvalue::Lend(_)
                            | Rvalue::LendConstant { .. } => {}
                            Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
                                let fields = mir.operands(fields).iter().copied();
                                for (read, kind) in fields.filter_map(read) {
                                    used(read, Depth::Deep, kind, state);
                                }
                            }
                            Rvalue::Discriminant(place) | Rvalue::Len(place) => {
                                used(place, Depth::Deep, UseKind::Read, state);
                            }
                            // The closure is moved where it is, and stays there lent.
                            Rvalue::Own { place: lent, .. } => {
                                used(lent, Depth::Deep, UseKind::Lend(Mutability::Mutable), state);
                                used(lent, Depth::Deep, UseKind::Move, state);
                            }
                            Rvalue::Ref {
                                borrow,
                                place: lent,
                            } => {
                                let kind = match borrow {
                                    Borrow::Shared => UseKind::Lend(Mutability::Shared),
                                    Borrow::Mutable => UseKind::Lend(Mutability::Mutable),
                                    Borrow::TwoPhase => UseKind::Reserve,
                                };
                                used(lent, Depth::Deep, kind, state);
                            }
                        }
                        used(place, Depth::Shallow, UseKind::Assign, state);
                        self.kill(place, state);
                        // A place behind a pointer is lent with no loan.
                        if let Rvalue::Ref { .. } | Rvalue::Own { .. } = value
                            && let Some(&loan) = self.loan_at.get(&self.points.index(at))
                        {
                            // One whose reference nothing reads ends as it is made.
                            let next = Point {
                                block,
                                statement: at.statement + 1,
                            };
                            if self.is_used_at(loan, self.points.element(next)) {
                                state.insert(loan, Phase::Made);
                            } else {
                                state.remove(loan);
                            }
                        }
                    }
                    Statement::StorageDead(local) => {
                        let place = Place::whole(local);
                        used(place, Depth::Shallow, UseKind::End, state);
                        self.kill(place, state);
                    }
                    // What is taken apart is moved out of, its parts each by itself.
                    Statement::Deinit(place) => {
                        used(place, Depth::Deep, UseKind::Move, state);
                        self.kill(place, state);
                    }
                    Statement::StorageLive(_) => {}
                }
                continue;
            }
            match mir.blocks[block].terminator {
                Terminator::Switch { value, .. } | Terminator::Assert { cond: value, .. } => {
                    if let Some((read, kind)) = read(value) {
                        used(read, Depth::Deep, kind, state);
                    }
                }
                Terminator::Call { args, dest, .. } => {
                    let args = mir.operands(args);
                    for (read, kind) in args.iter().copied().filter_map(read) {
                        used(read, Depth::Deep, kind, state);
                    }
                    // A receiver lent in two phases is a `&mut` from its call on.
                    for (holder, _) in args.iter().copied().filter_map(read) {
                        let Some(&loan) = self.two_phase.get(&holder.local) else {
                            continue;
                        };
                        debug_assert!(mir.projection(holder).is_empty());
                        let lent = self.loans[loan].place;
                        used(lent, Depth::Deep, UseKind::Activate(loan), state);
                        if state.contains(loan) {
                            state.insert(loan, Phase::Activated);
                        }
                    }
                    used(dest, Depth::Shallow, UseKind::Assign, state);
                    self.kill(dest, state);
                }
                // The parameters end with the call; every other local ended before.
                Terminator::Return => {
                    for nth in 0..mir.param_count {
                        let place = Place::whole(Mir::param(nth));
                        used(place, Depth::Shallow, UseKind::End, state);
                    }
                }
                Terminator::Drop { place, .. } => {
                    if self.destroying.contains(block) {
                        used(place, Depth::Drop, UseKind::Destroy, state);
                    }
                }
                Terminator::Goto(_) => {}
            }
        }
    }

    /// The loans of what an assignment or an end leaves no longer reached through `place`:
    /// a reference that refers to it refers to what it held before.
    fn kill(&self, place: Place, state: &mut LoanState) {
        let is_ended = |loan| self.overwrites(place, self.loans[loan].place);
        let lent = self.loans_of(place.local);
        // The fewer of the two are asked: most locals are never lent.
        if index::to_usize(lent.end - lent.start) <= state.len() {
            for loan in lent.map(LoanId::new).filter(|&loan| is_ended(loan)) {
                state.remove(loan);
            }
        } else {
            state.retain(|loan| !is_ended(loan));
        }
    }

    /// Whether writing `place` surely replaces what `lent` goes through, or is. Which value of
    /// an array a position is of is not known, so what goes through one is not.
    fn overwrites(&self, place: Place, lent: Place) -> bool {
        let written = self.mir.projection(place);
        place.local == lent.local
            && self.mir.projection(lent).starts_with(written)
            && !written
                .iter()
                .any(|step| matches!(step, Projection::Index(_) | Projection::Range { .. }))
    }

    /// Whether a use of `used` may reach what `lent` is: one is inside the other, or both are
    /// in values of an array that may be one, and the use reaches as far as `depth` says.
    fn conflicts(&self, lent: Place, used: Place, depth: Depth) -> bool {
        if lent.local != used.local {
            return false;
        }
        let place = lent;
        let (lent, used) = (self.mir.projection(lent), self.mir.projection(used));
        let shared = lent.iter().zip(used).take_while(|(a, b)| a == b).count();
        // Two fields of one struct are apart, and two of one variant; the fields of two
        // variants lie over each other, and two positions of an array may be one, as two
        // ranges of it may meet.
        if shared < lent.len().min(used.len()) {
            let overlaps = matches!(
                (lent[shared], used[shared]),
                (
                    Projection::VariantField { variant: a, .. },
                    Projection::VariantField { variant: b, .. },
                ) if a != b
            ) || matches!(
                (lent[shared], used[shared]),
                (
                    Projection::Index(_) | Projection::Range { .. },
                    Projection::Index(_) | Projection::Range { .. }
                )
            );
            if !overlaps {
                return false;
            }
        }
        match depth {
            Depth::Shallow => {
                lent.len() <= used.len() || !lent[used.len()..].contains(&Projection::Deref)
            }
            Depth::Deep => true,
            Depth::Drop => self.is_destroyed_through(place, used.len()),
        }
    }

    /// Whether `lent` is behind a `&mut`, and no `&`, of a value with a destructor that lies past
    /// its first `reached` steps.
    fn is_destroyed_through(&self, lent: Place, reached: usize) -> bool {
        let mut ty = self.mir.locals[lent.local].ty;
        let (mut is_owned, mut is_through) = (false, false);
        for (nth, step) in self.mir.projection(lent).iter().enumerate() {
            if nth >= reached {
                match self.program.types[ty] {
                    TyKind::Adt { def, .. } => {
                        is_owned |= !is_through && self.program.has_destructor(def);
                    }
                    TyKind::Ref {
                        mutability: Mutability::Shared,
                        ..
                    } if *step == Projection::Deref => return false,
                    _ => {}
                }
                is_through |= *step == Projection::Deref;
            }
            ty = Projection::ty_of(self.program, ty, core::slice::from_ref(step));
        }
        is_owned && is_through
    }

    /// The first loan that may be in use and forbids a use of a place.
    fn forbidding(&self, used: Use, state: &LoanState) -> Option<LoanId> {
        let lent = self.loans_of(used.place.local);
        let forbids = |&loan: &LoanId| self.forbids(loan, used, state);
        // The fewer of the two are asked: most locals are never lent.
        if index::to_usize(lent.end - lent.start) <= state.len() {
            let in_use = lent.map(LoanId::new).filter(|&loan| state.contains(loan));
            in_use.into_iter().find(forbids)
        } else {
            let in_use = state.entries().iter().map(|&(loan, _)| loan);
            in_use
                .filter(|loan| lent.contains(&loan.index()))
                .filter(forbids)
                .min()
        }
    }

    /// Whether a loan that may be in use forbids a use of a place.
    fn forbids(&self, loan: LoanId, used: Use, state: &LoanState) -> bool {
        if used.kind == UseKind::Activate(loan) {
            return false;
        }
        let Loan { place, borrow, .. } = self.loans[loan];
        if !self.conflicts(place, used.place, used.depth) {
            return false;
        }
        let is_mutable = match borrow {
            Borrow::Shared => false,
            Borrow::Mutable => true,
            Borrow::TwoPhase => state.get(loan) == Some(Phase::Activated),
        };
        match used.kind {
            UseKind::Read | UseKind::Lend(Mutability::Shared) | UseKind::Reserve => is_mutable,
            UseKind::Lend(Mutability::Mutable)
            | UseKind::Activate(_)
            | UseKind::Assign
            | UseKind::Move
            | UseKind::End
            | UseKind::Destroy => true,
        }
    }

    /// Reports each use of a place that a loan that may be in use forbids: the first loan
    /// for each use, and the end of a place once for each loan.
    fn check_loans(&self, errors: &mut Vec<SemaError>) {
        let entry = self.entry.as_ref().expect("the loans have flowed");
        let mut state = LoanState::new(self.loans.len());
        let mut is_end_reported = BitSet::new(self.loans.len());
        // A receiver lent in two phases is checked where it is lent and at its call, which
        // are one place in the source: what both find is reported once.
        let mut reported: Vec<(NodeId, LoanId)> = Vec::new();
        entry.visit(self.mir.blocks.len(), &mut state, |block, state| {
            self.pass(block, state, |at, used, state| {
                let Some(loan) = self.forbidding(used, state) else {
                    return;
                };
                let lent = self.lent(loan);
                let access = match used.kind {
                    UseKind::End => {
                        if is_end_reported.contains(loan) {
                            return;
                        }
                        is_end_reported.insert(loan);
                        let region = self.loans[loan].region;
                        let results = self.regions.of_local(Mir::RESULT);
                        let outlived = if self
                            .regions
                            .iter(results)
                            .any(|result| self.reaches_end(region, result))
                        {
                            Outlived::Result
                        } else if self.reaches_end(region, Regions::CONSTANT) {
                            Outlived::Constant
                        } else {
                            Outlived::Use
                        };
                        let place = used.place;
                        let ended = if place.local.index() > self.mir.param_count
                            && self.mir.locals[place.local].name.is_none()
                        {
                            Ended::Statement {
                                at: self.location(self.node(at)),
                                is_text: self.is_text(loan),
                            }
                        } else {
                            Ended::Scope {
                                at: self.end_location(self.node(at)),
                            }
                        };
                        errors.push(SemaError::Borrow(BorrowError::EndedWhileLent {
                            lent,
                            ended,
                            outlived,
                            uncopied: self
                                .lowered
                                .uncopied
                                .contains(&place.local)
                                .then(|| self.mir.locals[place.local].ty),
                        }));
                        return;
                    }
                    UseKind::Read => Access::Read,
                    UseKind::Lend(Mutability::Shared) => Access::Lend,
                    UseKind::Lend(Mutability::Mutable)
                    | UseKind::Reserve
                    | UseKind::Activate(_) => Access::LendMut,
                    UseKind::Assign => Access::Assign,
                    UseKind::Move => Access::Move,
                    UseKind::Destroy => Access::Destroy,
                };
                let node = match used.kind {
                    UseKind::Activate(own) => {
                        let own = self.loans[own];
                        self.lowered.read(own.at, own.place)
                    }
                    UseKind::Assign | UseKind::Destroy => self.node(at),
                    _ => self.lowered.read(at, used.place),
                };
                if reported.contains(&(node, loan)) {
                    return;
                }
                reported.push((node, loan));
                errors.push(SemaError::Borrow(BorrowError::LentConflict {
                    at: if used.kind == UseKind::Destroy {
                        self.end_location(node)
                    } else {
                        self.location(node)
                    },
                    access,
                    lent,
                }));
            });
        });
    }

    /// A loan as an error names it.
    fn is_text(&self, loan: LoanId) -> bool {
        let Loan { place, at, .. } = self.loans[loan];
        self.lowered
            .find_read(at, place)
            .is_some_and(|node| matches!(self.program.asts[self.file].node(node), Node::Str { .. }))
    }

    fn lent(&self, loan: LoanId) -> Lent {
        let Loan {
            place, borrow, at, ..
        } = self.loans[loan];
        Lent {
            place: self
                .lowered
                .find_read(at, place)
                .map(|node| self.location(node)),
            at: self.location(self.node(at)),
            mutability: match borrow {
                Borrow::Shared => Mutability::Shared,
                Borrow::Mutable | Borrow::TwoPhase => Mutability::Mutable,
            },
        }
    }

    /// Where the statement or the block's end at a point is written.
    fn node(&self, at: Point) -> NodeId {
        let block = &self.mir.blocks[at.block];
        let run = &block.statements;
        if at.statement < run.end - run.start {
            self.mir.nodes[index::to_usize(run.start + at.statement)]
        } else {
            block.node
        }
    }

    /// Where what ends at a node ends: its last token, the `}` of a block or the end of a
    /// statement.
    fn end_location(&self, node: NodeId) -> Location {
        let (_, last) = self.program.asts[self.file].token_range(node);
        self.program.token_location(self.file, last)
    }

    fn location(&self, node: NodeId) -> Location {
        self.program.node_location(self.file, node)
    }
}
