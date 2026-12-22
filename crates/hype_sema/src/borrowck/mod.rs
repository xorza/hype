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

use hype_collections::{BitSet, Id, IndexMap, Table, index};
use hype_source::{FileId, Location};
use hype_syntax::{Mutability, NodeId};

use crate::borrowck::regions::{PlaceRegions, Points, Region, RegionId, Regions};
use crate::hir::Borrow;
use crate::mir::lower::Lowered;
use crate::mir::{
    Block, BlockId, Callee, LocalId, Mir, Operand, OperandsId, Place, Point, Projection, Rvalue,
    Statement, Terminator,
};
use crate::program::Program;
use crate::program::adt_region::Variance;
use crate::program::error::{Access, Ended, Lent, Outlived, ResultRule, SemaError};
use crate::program::signature::{ResultSource, Signature};
use crate::program::ty::{Arg, ArgsId, FnTy, TyId, TyKind};

mod regions;

type LoanId = Id<Loan>;

/// A place a reference is made to, which it forbids others to use as it does while it may
/// be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Loan {
    place: Place,
    borrow: Borrow,
    /// The statement that makes the reference.
    at: Point,
    /// Where the reference may be used.
    region: RegionId,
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
}

/// The loans that may be in use at a point, on some way to it.
#[derive(Debug, Clone)]
struct LoanState {
    in_scope: BitSet<Loan>,
    /// The loans in two phases whose call is on some way to the point.
    activated: BitSet<Loan>,
}

/// The check of one body's borrows.
pub(crate) struct Borrowck<'a> {
    program: &'a Program,
    lowered: &'a Lowered,
    mir: &'a Mir,
    signature: Signature,
    /// The file the body is written in.
    file: FileId,
    points: Points,
    regions: Regions,
    loans: Table<Loan>,
    /// The loan of each statement that makes one, by the statement's point.
    loan_at: IndexMap<u32, LoanId>,
    /// The loan in two phases of each local a `&mut` is lent to for a call.
    two_phase: IndexMap<LocalId, LoanId>,
    /// What holds where each block starts, by the block's index.
    entry: Vec<LoanState>,
    /// The references a place is reached through, for the place being read.
    derefs: Vec<(RegionId, Mutability)>,
    /// The first region of a call's argument of each generic parameter of its callee, by
    /// the parameter's position, for the call being read.
    groups: Vec<Option<RegionId>>,
    /// The generic parameters a type of a signature holds, for the type being read.
    params: Vec<u32>,
    /// What the result of the call being read depends on, kept between calls.
    sources: Vec<ResultSource>,
}

impl LoanState {
    fn new(loan_count: u32) -> Self {
        Self {
            in_scope: BitSet::new(loan_count),
            activated: BitSet::new(loan_count),
        }
    }

    fn set(&mut self, other: &Self) {
        self.in_scope.clone_from(&other.in_scope);
        self.activated.clone_from(&other.activated);
    }

    /// Adds what holds on another way here, and says whether that changed anything.
    fn join(&mut self, other: &Self) -> bool {
        let is_more_in_scope = self.in_scope.union(&other.in_scope);
        let is_more_activated = self.activated.union(&other.activated);
        is_more_in_scope || is_more_activated
    }
}

impl<'a> Borrowck<'a> {
    /// Checks the body of a function of the signature, written in `file`, and adds what is
    /// wrong to `errors`.
    pub(crate) fn run(
        program: &'a Program,
        lowered: &'a Lowered,
        destroying: &BitSet<Block>,
        signature: Signature,
        file: FileId,
        errors: &mut Vec<SemaError>,
    ) {
        let mir = &lowered.mir;
        let mut check = Self {
            program,
            lowered,
            mir,
            signature,
            file,
            points: Points::new(mir),
            regions: Regions::new(program, mir),
            loans: Table::new(),
            loan_at: IndexMap::new(),
            two_phase: IndexMap::new(),
            entry: Vec::new(),
            derefs: Vec::new(),
            groups: Vec::new(),
            params: Vec::new(),
            sources: Vec::new(),
        };
        check.constrain();
        check.regions.solve(mir, destroying, &check.points);
        check.check_signature(errors);
        check.flow();
        check.check_loans(errors);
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
                let (_, dest) = self.place(place);
                match value {
                    // A slice of an array has the regions the array has, and a pointer moved
                    // those it had.
                    Rvalue::Use(operand)
                    | Rvalue::Unsize(operand)
                    | Rvalue::Offset {
                        pointer: operand, ..
                    } => {
                        if let Some((ty, value)) = self.operand(operand) {
                            self.regions
                                .relate(program, ty, value, dest, Variance::Covariant, at);
                        }
                    }
                    // A `dyn` hides the regions of what it refers to, which live as long as the
                    // reference to it: `&'a dyn Shape` is `&'a (dyn Shape + 'a)`, as Rust
                    // reads it
                    // ([reference: lifetime elision](https://doc.rust-lang.org/reference/lifetime-elision.html#default-trait-object-lifetimes)).
                    // A `fn` has a region of its own for its closure's, which those outlive
                    // with the reference.
                    Rvalue::Erase { operand, .. } => {
                        if let Some((_, value)) = self.operand(operand) {
                            for (long, short) in value
                                .iter()
                                .flat_map(|long| dest.iter().map(move |short| (long, short)))
                            {
                                self.regions.outlives(long, short, at);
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
                        self.lend(Borrow::Mutable, lent, place, dest, at);
                    }
                    // Each reference a field holds is the struct's, the tuple's or the enum's
                    // one.
                    Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
                        for &operand in mir.operands(fields) {
                            let Some((ty, value)) = self.operand(operand) else {
                                continue;
                            };
                            if value.len() == 0 {
                                continue;
                            }
                            let region = dest.nth(0);
                            let len = value.len();
                            let field = PlaceRegions::Repeat { region, len };
                            self.regions
                                .relate(program, ty, value, field, Variance::Covariant, at);
                        }
                    }
                    // What a pointer points to has the regions it had through the reference
                    // or the pointer it is made of, as Rust's `*const T` is covariant in `T`
                    // and `*mut T` invariant.
                    Rvalue::Pointer(operand) => {
                        if let Some((ty, value)) = self.operand(operand) {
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
                    | Rvalue::Convert { .. }
                    | Rvalue::Discriminant(_)
                    | Rvalue::Len(_)
                    | Rvalue::Measure { .. }
                    | Rvalue::Distance { .. }
                    | Rvalue::Address(_) => {}
                    // The values of the slice have the regions they had through the pointer,
                    // which bounds no loan of its own.
                    Rvalue::Parts { pointer, .. } => {
                        if let Some((ty, value)) = self.operand(pointer) {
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
                        if let TyKind::Ref { .. } = program.types[mir.place_ty(program, place)]
                            && let Some((_, value)) = self.operand(operand)
                        {
                            self.regions.outlives(value.nth(0), dest.nth(0), at);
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

    fn place(&mut self, place: Place) -> (TyId, PlaceRegions) {
        self.derefs.clear();
        self.regions
            .place(self.program, self.mir, place, &mut self.derefs)
    }

    fn operand(&mut self, operand: Operand) -> Option<(TyId, PlaceRegions)> {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => Some(self.place(place)),
            // A constant's references are to the program's constant data, which outlives
            // every region, and the bytes a comptime value holds are no reference.
            Operand::Const(_) | Operand::Global(_) => None,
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
            return self.place(lent);
        }
        let region = self.regions.add();
        let loan = self.loans.push(Loan {
            place: lent,
            borrow,
            at,
            region,
        });
        self.loan_at.insert(self.points.index(at), loan);
        if borrow == Borrow::TwoPhase {
            assert!(
                self.mir.projection(holder).is_empty(),
                "a `&mut` lent to a call is held by a local of its own"
            );
            self.two_phase.insert(holder.local, loan);
        }
        self.regions.outlives(region, dest.nth(0), at);
        let (ty, inner) = self.place(lent);
        // What the place refers to outlives the loan, as a type's references outlive a
        // reference to it.
        for through in inner.iter() {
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

    /// A call's result lives no longer than what the signature says it depends on.
    fn call(&mut self, callee: Callee, args: OperandsId, dest: Place, at: Point) {
        let program = self.program;
        let (_, results) = self.place(dest);
        let mut sources = mem::take(&mut self.sources);
        sources.clear();
        match callee {
            Callee::Item {
                def: callee,
                args: generics,
            } => {
                let signature = program.signature(callee);
                if !program.args[generics].is_empty() {
                    self.relate_params(signature, generics, args, dest, at);
                }
                sources.extend_from_slice(&program.result_sources[signature.result_from]);
            }
            // What a closure's function is given after its captures.
            Callee::Fn(FnTy { params, ret }) => {
                sources.extend(program.result_borrows(params, ret, 1));
            }
            Callee::Instance(_) | Callee::Virtual { .. } => {
                unreachable!("a body is checked as it is lowered")
            }
        }
        for &source in &sources {
            let (ResultSource::Borrow(nth) | ResultSource::Inner(nth)) = source;
            let arg = self.mir.operands(args)[index::to_usize(nth)];
            let Some((ty, arg)) = self.operand(arg) else {
                continue;
            };
            let from = Self::source_regions(program, source, ty, arg);
            for long in from.iter() {
                for short in results.iter() {
                    self.regions.outlives(long, short, at);
                }
            }
        }
        self.sources = sources;
    }

    /// Makes every region of a call's arguments that stands for one generic parameter of its
    /// callee one region, wherever the callee's signature has the parameter: a generic body
    /// sees no region of a `T`, so it may keep one value of `T` in another, as `v.push(x)`
    /// keeps `x` in `v`, and the call holds them to that.
    fn relate_params(
        &mut self,
        signature: Signature,
        generics: ArgsId,
        args: OperandsId,
        dest: Place,
        at: Point,
    ) {
        let program = self.program;
        self.groups.clear();
        self.groups.resize(program.args[generics].len(), None);
        for (nth, &declared) in program.ty_lists[signature.params].iter().enumerate() {
            let Some((ty, regions)) = self.operand(self.mir.operands(args)[nth]) else {
                continue;
            };
            self.group(declared, ty, regions, &mut 0, at);
        }
        let (ty, regions) = self.place(dest);
        self.group(signature.ret, ty, regions, &mut 0, at);
    }

    /// Joins the regions of a type, `ty`, from the one at `next` of `regions`, to the groups
    /// of the generic parameters its type as the signature declares it, `declared`, has
    /// there: the type a parameter stands for has its every region in the parameter's, and
    /// a struct's, an enum's or a tuple's one is in each parameter of its arguments'.
    fn group(
        &mut self,
        declared: TyId,
        ty: TyId,
        regions: PlaceRegions,
        next: &mut u32,
        at: Point,
    ) {
        let program = self.program;
        let count = program.region_count(ty);
        match (program.types[declared], program.types[ty]) {
            (TyKind::Param(param), _) => {
                for nth in *next..*next + count {
                    self.join(param.index, regions.nth(nth), at);
                }
                *next += count;
            }
            (
                TyKind::Ref {
                    pointee: declared, ..
                },
                TyKind::Ref { pointee, .. },
            ) => {
                *next += 1;
                self.group(declared, pointee, regions, next, at);
            }
            (TyKind::Adt { .. } | TyKind::Tuple(_), _) if count > 0 => {
                let region = regions.nth(*next);
                *next += count;
                let mut params = mem::take(&mut self.params);
                params.clear();
                Self::params_in(program, declared, &mut params);
                for &param in &params {
                    self.join(param, region, at);
                }
                self.params = params;
            }
            _ => *next += count,
        }
    }

    /// The position of each generic parameter a type holds, anywhere in it.
    fn params_in(program: &Program, ty: TyId, params: &mut Vec<u32>) {
        match program.types[ty] {
            TyKind::Param(param) => params.push(param.index),
            TyKind::Ref { pointee, .. } => Self::params_in(program, pointee, params),
            TyKind::Adt { args, .. } => {
                for &arg in &program.args[args] {
                    if let Arg::Ty(arg) = arg {
                        Self::params_in(program, arg, params);
                    }
                }
            }
            TyKind::Tuple(fields) => {
                for field in &program.tuples[fields] {
                    Self::params_in(program, field.ty, params);
                }
            }
            _ => {}
        }
    }

    /// Puts a region in the group of the generic parameter at `param`: it and the group's
    /// first outlive each other.
    fn join(&mut self, param: u32, region: RegionId, at: Point) {
        let slot = &mut self.groups[index::to_usize(param)];
        match *slot {
            None => *slot = Some(region),
            Some(first) => {
                self.regions.outlives(first, region, at);
                self.regions.outlives(region, first, at);
            }
        }
    }

    /// The regions of a parameter of the type `ty`, whose regions are `regions`, that a
    /// result depends on as `source` says.
    fn source_regions(
        program: &Program,
        source: ResultSource,
        ty: TyId,
        regions: PlaceRegions,
    ) -> PlaceRegions {
        match source {
            ResultSource::Borrow(_) => regions.first(),
            ResultSource::Inner(_) if matches!(program.types[ty], TyKind::Ref { .. }) => {
                regions.inner()
            }
            ResultSource::Inner(_) => regions,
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
        let signature_locals = (0..=mir.param_count).map(LocalId::new);
        for local in signature_locals.clone() {
            let regions = self.regions.of_local(local);
            for outer in 0..regions.len() {
                for inner in outer + 1..regions.len() {
                    let slot = index::to_usize(regions.nth(inner).index());
                    known[slot].insert(regions.nth(outer));
                }
            }
        }
        let results = self.regions.of_local(Mir::RESULT);
        for &source in &program.result_sources[self.signature.result_from] {
            let (ResultSource::Borrow(nth) | ResultSource::Inner(nth)) = source;
            let param = Mir::param(nth);
            let regions = self.regions.of_local(param);
            let from = Self::source_regions(program, source, mir.locals[param].ty, regions);
            for long in from.iter() {
                for short in results.iter() {
                    known[index::to_usize(long.index())].insert(short);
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

        let mut reported: Vec<(LocalId, LocalId)> = Vec::new();
        for local in signature_locals.skip(1) {
            for long in self.regions.of_local(local).iter() {
                let value = &self.regions.values[index::to_usize(long.index())];
                for short in (0..universal_count).map(RegionId::new) {
                    let is_stated = known[index::to_usize(long.index())].contains(short);
                    if is_stated || !value.contains(self.points.end(short)) {
                        continue;
                    }
                    let owner = self.regions.local_of(short);
                    if reported.contains(&(local, owner)) {
                        continue;
                    }
                    reported.push((local, owner));
                    let at = self.location(self.node(self.blame(long, short)));
                    let name = |local: LocalId| {
                        mir.locals[local]
                            .name
                            .expect("a parameter is a binding the source declares")
                    };
                    errors.push(if owner == Mir::RESULT {
                        SemaError::ResultSource {
                            at,
                            from: name(local),
                            rule: self.result_rule(),
                        }
                    } else {
                        SemaError::OutlivesOwner {
                            at,
                            stored: name(local),
                            owner: name(owner),
                        }
                    });
                }
            }
        }
    }

    /// The rule of `DESIGN.md` that gives the function's result its sources.
    fn result_rule(&self) -> ResultRule {
        let sources = &self.program.result_sources[self.signature.result_from];
        match sources {
            [] => ResultRule::Constant,
            [ResultSource::Borrow(0)] if self.signature.has_receiver => ResultRule::SelfBorrow,
            [ResultSource::Inner(0)] if self.signature.has_receiver => ResultRule::SelfInner,
            _ => ResultRule::Params,
        }
    }

    /// The point whose value goes to a place of `short` last on a way of values from a place
    /// of `long`: what makes `long` outlive `short`.
    fn blame(&self, long: RegionId, short: RegionId) -> Point {
        let constraints = &self.regions.constraints;
        let mut is_seen = vec![false; self.regions.values.len()];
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

    /// Runs every block until nothing more may hold where one starts. A block runs once it
    /// is reached, and again only when a loan joined one of the two sets at its start.
    fn flow(&mut self) {
        let loan_count = self.loans.len();
        let block_count = index::to_usize(self.mir.blocks.len());
        self.entry = vec![LoanState::new(loan_count); block_count];
        let mut is_reached = vec![false; block_count];
        let mut is_queued = vec![false; block_count];
        let mut queue = vec![Mir::ENTRY];
        (is_reached[0], is_queued[0]) = (true, true);
        let mut state = LoanState::new(loan_count);
        while let Some(block) = queue.pop() {
            is_queued[index::to_usize(block.index())] = false;
            self.walk(block, &mut state, |_, _, _| {});
            let (mir, entry) = (self.mir, &mut self.entry);
            mir.successors(block, |next| {
                let slot = index::to_usize(next.index());
                let is_new = !mem::replace(&mut is_reached[slot], true);
                let is_grown = entry[slot].join(&state);
                if (is_new || is_grown) && !mem::replace(&mut is_queued[slot], true) {
                    queue.push(next);
                }
            });
        }
    }

    /// Runs a block from what holds where it starts, in `state`: `each` sees every use of a
    /// place in its order, with its point and the loans that may be in use there.
    fn walk(
        &self,
        block: BlockId,
        state: &mut LoanState,
        mut each: impl FnMut(Point, Use, &LoanState),
    ) {
        let mir = self.mir;
        state.set(&self.entry[index::to_usize(block.index())]);
        for at in mir.points_of(block) {
            // A loan is used no more where its region does not reach.
            let element = self.points.element(at);
            for loan in self.loans.ids() {
                let region = self.loans[loan].region;
                if state.in_scope.contains(loan)
                    && !self.regions.values[index::to_usize(region.index())].contains(element)
                {
                    state.in_scope.remove(loan);
                }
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
                Operand::Const(_) | Operand::Global(_) => None,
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
                            | Rvalue::Erase { operand, .. } => {
                                if let Some((read, kind)) = read(operand) {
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
                            Rvalue::Measure { .. } => {}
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
                            state.in_scope.insert(loan);
                            state.activated.remove(loan);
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
                        state.activated.insert(loan);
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
                Terminator::Goto(_) | Terminator::Drop { .. } => {}
            }
        }
    }

    /// The loans of what an assignment or an end leaves no longer reached through `place`:
    /// a reference that refers to it refers to what it held before.
    fn kill(&self, place: Place, state: &mut LoanState) {
        for loan in self.loans.ids() {
            if self.conflicts(self.loans[loan].place, place, Depth::Deep) {
                state.in_scope.remove(loan);
            }
        }
    }

    /// Whether a use of `used` reaches what `lent` is: one is inside the other, and a
    /// shallow use does not reach past a reference.
    fn conflicts(&self, lent: Place, used: Place, depth: Depth) -> bool {
        if lent.local != used.local {
            return false;
        }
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
            return overlaps && (lent.len() <= used.len() || depth == Depth::Deep);
        }
        lent.len() <= used.len()
            || depth == Depth::Deep
            || !lent[used.len()..].contains(&Projection::Deref)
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
            Borrow::TwoPhase => state.activated.contains(loan),
        };
        match used.kind {
            UseKind::Read | UseKind::Lend(Mutability::Shared) | UseKind::Reserve => is_mutable,
            UseKind::Lend(Mutability::Mutable)
            | UseKind::Activate(_)
            | UseKind::Assign
            | UseKind::Move
            | UseKind::End => true,
        }
    }

    /// Reports each use of a place that a loan that may be in use forbids: the first loan
    /// for each use, and the end of a place once for each loan.
    fn check_loans(&self, errors: &mut Vec<SemaError>) {
        let mut state = LoanState::new(self.loans.len());
        let mut is_end_reported = BitSet::new(self.loans.len());
        // A receiver lent in two phases is checked where it is lent and at its call, which
        // are one place in the source: what both find is reported once.
        let mut reported: Vec<(NodeId, LoanId)> = Vec::new();
        for block in self.mir.blocks.ids() {
            self.walk(block, &mut state, |at, used, state| {
                let Some(loan) = state
                    .in_scope
                    .iter()
                    .find(|&loan| self.forbids(loan, used, state))
                else {
                    return;
                };
                let lent = self.lent(loan);
                let access = match used.kind {
                    UseKind::End => {
                        if is_end_reported.contains(loan) {
                            return;
                        }
                        is_end_reported.insert(loan);
                        let region =
                            &self.regions.values[index::to_usize(self.loans[loan].region.index())];
                        let results = self.regions.of_local(Mir::RESULT);
                        let outlived = if results
                            .iter()
                            .any(|result| region.contains(self.points.end(result)))
                        {
                            Outlived::Result
                        } else {
                            Outlived::Use
                        };
                        let place = used.place;
                        let ended = if place.local.index() > self.mir.param_count
                            && self.mir.locals[place.local].name.is_none()
                        {
                            Ended::Statement {
                                at: self.location(self.node(at)),
                            }
                        } else {
                            Ended::Scope {
                                at: self.end_location(self.node(at)),
                            }
                        };
                        errors.push(SemaError::EndedWhileLent {
                            lent,
                            ended,
                            outlived,
                        });
                        return;
                    }
                    UseKind::Read => Access::Read,
                    UseKind::Lend(Mutability::Shared) => Access::Lend,
                    UseKind::Lend(Mutability::Mutable)
                    | UseKind::Reserve
                    | UseKind::Activate(_) => Access::LendMut,
                    UseKind::Assign => Access::Assign,
                    UseKind::Move => Access::Move,
                };
                let node = match used.kind {
                    UseKind::Activate(own) => {
                        let own = self.loans[own];
                        self.lowered
                            .find_read(own.at, own.place)
                            .unwrap_or_else(|| self.node(own.at))
                    }
                    UseKind::Assign => self.node(at),
                    _ => self
                        .lowered
                        .find_read(at, used.place)
                        .unwrap_or_else(|| self.node(at)),
                };
                if reported.contains(&(node, loan)) {
                    return;
                }
                reported.push((node, loan));
                errors.push(SemaError::LentConflict {
                    at: self.location(node),
                    access,
                    lent,
                });
            });
        }
    }

    /// A loan as an error names it.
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
