use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;
use core::ops::Range;

use collections::{BitSet, Id, SliceInterner, Table, index};
use syntax::NodeId;

use crate::hir::Borrow;
use crate::program::Program;
use crate::program::comptime_value::GlobalId;
use crate::program::def::DefId;
use crate::program::instance::{Instance, InstanceId};
use crate::program::package::Symbol;
use crate::program::ty::{ArgsId, FnTy, TyId, TyKind, TysId};
use crate::value::ValueId;
use crate::value::bin_op::BinOp;
use crate::value::conversion::{Conversion, ConvertTy};
use crate::value::int;
use crate::value::panic_kind::PanicKind;
use crate::value::un_op::UnOp;

mod constant_writer;
pub(crate) mod dataflow;
pub(crate) mod destroy;
pub(crate) mod elaborate;
pub(crate) mod entry_states;
pub(crate) mod lower;
pub(crate) mod move_paths;
pub(crate) mod operators;

pub type BlockId = Id<Block>;
pub type LocalId = Id<Local>;
pub type OperandsId = Id<[Operand]>;
pub type CasesId = Id<[Case]>;

/// One function's body as a graph of blocks: what the interpreter runs and a backend
/// compiles. A panic ends the program, so no edge leaves an operation that can panic.
#[derive(Debug, Clone)]
pub struct Mir {
    /// The first is where the function starts.
    pub blocks: Table<Block>,
    pub statements: Vec<Statement>,
    /// Where each statement was written, by its index.
    pub nodes: Vec<NodeId>,
    /// The result, then the parameters in their order, then every binding and temporary.
    pub locals: Table<Local>,
    pub(crate) projections: SliceInterner<Projection>,
    pub(crate) operands: SliceInterner<Operand>,
    pub(crate) cases: SliceInterner<Case>,
    pub param_count: u32,
}

/// Statements that run one after another, then one way on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// A run of the body's statements.
    pub statements: Range<u32>,
    pub terminator: Terminator,
    /// Where the terminator was written.
    pub node: NodeId,
}

/// A slot a body holds a value in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub ty: TyId,
    /// The binding it is, where the source declares it.
    pub(crate) name: Option<LocalName>,
}

/// What the source calls a local.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalName {
    Name(Symbol),
    /// The text of the pattern that takes it apart, over as many lines as the source has it.
    Pattern(Symbol),
}

impl LocalName {
    pub(crate) const fn text(self) -> Symbol {
        match self {
            Self::Name(text) | Self::Pattern(text) => text,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Statement {
    /// The value is computed whole, then written.
    Assign(Place, Rvalue),
    /// The local has its storage from here, and holds no value yet. The result, the
    /// parameters and the flags of the drops have theirs for the whole call, and no
    /// statement for it.
    StorageLive(LocalId),
    /// The local's storage ends: a reference to it refers to nothing from here.
    StorageDead(LocalId),
    /// The place holds no value from here, and nothing ends: what it held is taken apart,
    /// each part moved out or ended by itself.
    Deinit(Place),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminator {
    Goto(BlockId),
    /// To the case whose value the operand has, a `bool` being 0 or 1.
    Switch {
        value: Operand,
        cases: CasesId,
        otherwise: BlockId,
    },
    /// The result is written to `dest` when the function returns, and `next` runs.
    Call {
        callee: Callee,
        args: OperandsId,
        dest: Place,
        next: BlockId,
    },
    /// The value the place holds ends, and `next` runs: where the place's scope ends, or
    /// before an assignment gives it another. In a checked body the place holds a value
    /// wherever one runs.
    Drop {
        place: Place,
        next: BlockId,
    },
    /// To `next` where `cond`, a `bool`, holds; a panic of `kind` where it does not.
    Assert {
        cond: Operand,
        kind: PanicKind,
        next: BlockId,
    },
    /// The first local holds the result.
    Return,
}

/// The function a call runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callee {
    /// A function with the arguments of its generic parameters, as lowered: those of a
    /// generic body name its parameters.
    Item { def: DefId, args: ArgsId },
    /// The instance it is in a body that runs, as `Program::check` finds them.
    Instance(InstanceId),
    /// As lowered, the function of the `fn` the first argument is or refers to, which takes
    /// the others: its closure's, which its table names.
    Fn(FnTy),
    /// In a body that runs, a function of a `dyn`'s trait or of a `fn`: the one in the slot
    /// `slot` of the table the second word of the first argument names, which is given the
    /// argument's first word, where the closure's captures or the value of the `dyn` are.
    /// What the call gives and gets is `params`, the first a reference of one word, and
    /// `ret`.
    Virtual { params: TysId, ret: TyId, slot: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Case {
    pub value: u64,
    pub target: BlockId,
}

/// Where a value is: a local, or a part of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Place {
    pub local: LocalId,
    /// From the local inwards.
    pub(crate) projection: Id<[Projection]>,
}

impl Place {
    /// The projection of a local whole: the first of a body's, as lowering interns it first.
    pub(crate) const WHOLE: Id<[Projection]> = Id::new(0);

    /// A local as a place.
    pub(crate) const fn whole(local: LocalId) -> Self {
        Self {
            local,
            projection: Self::WHOLE,
        }
    }
}

/// A step from a place to a part of it, or to what it refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Projection {
    /// The field at a position in its struct or tuple.
    Field(u32),
    /// The field at a position of a variant of an enum, where the enum holds that variant:
    /// rustc's downcast and field as one step, as no place is the variant whole.
    VariantField { variant: u32, field: u32 },
    /// What a reference refers to.
    Deref,
    /// The value of an array or a slice, or the byte of a `Str`, at the position the local holds, a `usize` below
    /// their number, as an `Assert` before it holds.
    Index(LocalId),
    /// The values of an array or a slice from the position `start` holds up to the one
    /// `end` holds, as a slice, or that part of a `Str`, which a reference alone reaches.
    /// `start <= end <= len`, as an `Assert` before it holds.
    Range { start: LocalId, end: LocalId },
}

impl Projection {
    /// The type of what the steps `projection` reach from a value of the type `ty`.
    pub(crate) fn ty_of(program: &Program, mut ty: TyId, projection: &[Self]) -> TyId {
        for &step in projection {
            ty = match step {
                Self::Field(field) => program.field_ty(ty, field),
                Self::VariantField { variant, field } => {
                    program.variant_field_ty(ty, variant, field)
                }
                Self::Deref => program.pointee(ty),
                Self::Index(_) => program.elem(ty),
                Self::Range { .. } => program.range_ty(ty),
            };
        }
        ty
    }
}

/// A statement of a block, or the block's end where `statement` is how many it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Point {
    pub(crate) block: BlockId,
    pub(crate) statement: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operand {
    /// The place still holds the value afterwards.
    Copy(Place),
    /// The value leaves the place: of a type that is not copied, or given away by `.move()`
    /// or `.drop()`, which end a place whatever its type.
    Move(Place),
    Const(ValueId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rvalue {
    Use(Operand),
    /// Both operands have one type.
    Binary {
        op: BinOp,
        lhs: Operand,
        rhs: Operand,
    },
    Unary {
        op: UnOp,
        operand: Operand,
    },
    /// `a * b + c` of three floats, rounded once.
    MulAdd([Operand; 3]),
    /// The number `operand` as one of the type `to`, which may panic, or whether it fits it,
    /// a `bool`.
    Convert {
        conversion: Conversion,
        operand: Operand,
        to: ConvertTy,
    },
    /// A `&` to data of the program, which lasts as long as it runs.
    Lend(GlobalId),
    /// As lowered, a `&` to the constant `def` of an `impl` block, whose arguments name the body's
    /// parameters: `Lend` of what it computes in a body that runs.
    LendConstant {
        def: DefId,
        args: ArgsId,
    },
    /// A reference to the place.
    Ref {
        borrow: Borrow,
        place: Place,
    },
    /// A struct or a tuple of the type `ty`, from a value a field in the order declared. No
    /// operand reads the place it is assigned to: a field is written while the next is still
    /// to be read.
    Aggregate {
        ty: TyId,
        fields: OperandsId,
    },
    /// An array of the type `ty`, each of its values a copy of `value`, which may be one of those
    /// the place holds.
    Repeat {
        ty: TyId,
        value: Operand,
    },
    /// A value of the variant at the position `variant` of the enum `ty`, as `Aggregate`
    /// makes one of a struct.
    Variant {
        ty: TyId,
        variant: u32,
        fields: OperandsId,
    },
    /// The position of the variant an enum holds, of the type that numbers its variants. Only the
    /// switch that ends the block reads it, so a backend may test a hidden tag as it is.
    Discriminant(Place),
    /// The number of values of an array or a slice, or of the bytes of a `Str`, a `usize`.
    Len(Place),
    /// A reference to a slice of every value of the array a reference refers to, of the
    /// mutability of the place it is assigned to.
    Unsize(Operand),
    /// A reference to `ty`, a `dyn` or a `fn`, of what the reference `operand` refers to: its
    /// first word, and the table of the type of what it refers to for the second.
    Erase {
        operand: Operand,
        ty: TyId,
    },
    /// `ty`, a `fn` held by value, of the closure `place` holds, which gives it up: the
    /// place's address, and the closure's table. The place's storage outlives the `fn`, as
    /// it would a `&mut` of it.
    Own {
        place: Place,
        ty: TyId,
    },
    /// A pointer of the type of the place it is assigned to, to what the reference or the
    /// pointer `operand` points to.
    Pointer(Operand),
    /// The pointer `operand` as one to a value of another type, the place's, of no region
    /// it had: Rust's `ptr as *const U`. Or of the reference `operand`, whose second word is
    /// left out where the place's type has none; one made a reference lives as long as it.
    Cast(Operand),
    /// A reference to the slice of `len` values from `pointer` on, of the type of the place
    /// it is assigned to.
    Parts {
        pointer: Operand,
        len: Operand,
    },
    /// The pointer `pointer` moved by `count`, a `usize`, values of what it points to.
    Offset {
        step: Step,
        pointer: Operand,
        count: Operand,
    },
    /// The size or the alignment of `ty`, a `usize`.
    Measure {
        measure: Measure,
        ty: TyId,
    },
    /// The size or the alignment, a `usize`, of the value `pointer` points to, of the type
    /// `ty`, which states none: its length or its table does, the pointer's second word.
    MeasureOf {
        measure: Measure,
        pointer: Operand,
        ty: TyId,
    },
    /// How many values of what both point to the pointer `pointer` is past `origin`, an
    /// `isize`.
    Distance {
        pointer: Operand,
        origin: Operand,
    },
    /// The number a system takes for the pointer `operand`, a `usize`.
    Address(Operand),
    /// A pointer of the place's type, of the number `operand` a system gave.
    FromAddress(Operand),
}

/// Which way `Rvalue::Offset` moves a pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Forward,
    Back,
}

/// What `Rvalue::Measure` gives of a type and `Rvalue::MeasureOf` of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    Size,
    Align,
}

/// Where a part of a value starts in it, in bytes, and the type the part has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub offset: u64,
    pub ty: TyId,
}

impl Mir {
    /// The function's result.
    pub const RESULT: LocalId = LocalId::new(0);
    /// Where the function starts.
    pub const ENTRY: BlockId = BlockId::new(0);

    /// The local of the parameter at a position.
    pub const fn param(nth: u32) -> LocalId {
        LocalId::new(nth + 1)
    }

    /// `place` one step further in.
    fn project(&mut self, place: Place, step: Projection) -> Place {
        let mut projection = self.projections[place.projection].to_vec();
        projection.push(step);
        Place {
            local: place.local,
            projection: self.projections.intern(&projection),
        }
    }

    /// A local of the type `ty` a pass adds, whose storage is the call's, as a flag's is.
    fn push_local(&mut self, ty: TyId) -> Place {
        Place::whole(self.locals.push(Local { ty, name: None }))
    }

    /// A block of `statements` and `terminator`, all written at `node`, after the body's
    /// others.
    fn push_block(
        &mut self,
        statements: &[Statement],
        terminator: Terminator,
        node: NodeId,
    ) -> BlockId {
        let start = index::from_usize(self.statements.len());
        self.statements.extend_from_slice(statements);
        self.nodes
            .extend(core::iter::repeat_n(node, statements.len()));
        let end = index::from_usize(self.statements.len());
        self.blocks.push(Block {
            statements: start..end,
            terminator,
            node,
        })
    }

    pub fn operands(&self, operands: OperandsId) -> &[Operand] {
        &self.operands[operands]
    }

    pub fn cases(&self, cases: CasesId) -> &[Case] {
        &self.cases[cases]
    }

    /// From a place's local inwards, to the place.
    pub fn projection(&self, place: Place) -> &[Projection] {
        &self.projections[place.projection]
    }

    /// A block's statements.
    pub(crate) fn statements(&self, block: BlockId) -> &[Statement] {
        let run = &self.blocks[block].statements;
        &self.statements[index::to_usize(run.start)..index::to_usize(run.end)]
    }

    /// Every statement and every block's end, in the order of the blocks.
    pub(crate) fn points(&self) -> impl Iterator<Item = Point> {
        self.blocks.ids().flat_map(|block| self.points_of(block))
    }

    /// Where what runs at a point is written: its statement, or the block's end.
    pub(crate) fn node_of(&self, at: Point) -> NodeId {
        let run = &self.blocks[at.block].statements;
        if at.statement < run.end - run.start {
            self.nodes[index::to_usize(run.start + at.statement)]
        } else {
            self.blocks[at.block].node
        }
    }

    /// A block's statements in their order, then its end.
    pub(crate) fn points_of(&self, block: BlockId) -> impl Iterator<Item = Point> + use<> {
        let run = &self.blocks[block].statements;
        (0..=run.end - run.start).map(move |statement| Point { block, statement })
    }

    /// The point of a block's end, after its statements.
    pub(crate) fn end_of(&self, block: BlockId) -> Point {
        let run = &self.blocks[block].statements;
        Point {
            block,
            statement: run.end - run.start,
        }
    }

    /// Each block a block's end may go on to.
    pub(crate) fn successors(&self, block: BlockId, mut each: impl FnMut(BlockId)) {
        match self.blocks[block].terminator {
            Terminator::Goto(target) => each(target),
            Terminator::Switch {
                cases, otherwise, ..
            } => {
                self.cases[cases].iter().for_each(|case| each(case.target));
                each(otherwise);
            }
            Terminator::Call { next, .. }
            | Terminator::Drop { next, .. }
            | Terminator::Assert { next, .. } => each(next),
            Terminator::Return => {}
        }
    }

    /// The blocks that only the end of the one before them leads to, by one way.
    pub(crate) fn continued(&self) -> BitSet<Block> {
        // How many ways lead to each block, and one more where one comes from elsewhere.
        let mut counts = vec![0_u32; index::to_usize(self.blocks.len())];
        for block in self.blocks.ids() {
            self.successors(block, |next| {
                let is_after = next.index() == block.index() + 1;
                counts[index::to_usize(next.index())] += if is_after { 1 } else { 2 };
            });
        }
        let mut continued = BitSet::new(self.blocks.len());
        for block in self.blocks.ids() {
            if counts[index::to_usize(block.index())] == 1 {
                continued.insert(block);
            }
        }
        continued
    }

    /// The locals a place reads to find where it is: the positions of its indexes and its
    /// ranges.
    pub(crate) fn index_locals(&self, place: Place) -> impl Iterator<Item = LocalId> + '_ {
        self.projections[place.projection]
            .iter()
            .flat_map(|&step| match step {
                Projection::Index(local) => [Some(local), None],
                Projection::Range { start, end } => [Some(start), Some(end)],
                Projection::Field(_) | Projection::VariantField { .. } | Projection::Deref => {
                    [None, None]
                }
            })
            .flatten()
    }

    /// Whether a place is reached through a pointer, which nothing lends: as rustc's borrow
    /// check ignores a borrow of a place behind a raw pointer.
    pub(crate) fn is_behind_pointer(&self, program: &Program, place: Place) -> bool {
        let mut ty = self.locals[place.local].ty;
        for (nth, &step) in self.projection(place).iter().enumerate() {
            if step == Projection::Deref && matches!(program.types[ty], TyKind::Ptr { .. }) {
                return true;
            }
            ty = Projection::ty_of(program, ty, &self.projection(place)[nth..=nth]);
        }
        false
    }

    /// The type of what a place holds.
    pub fn place_ty(&self, program: &Program, place: Place) -> TyId {
        let projection = &self.projections[place.projection];
        Projection::ty_of(program, self.locals[place.local].ty, projection)
    }

    /// Whether a place is what a reference or a pointer refers to, whole.
    fn is_behind(&self, place: Place) -> bool {
        self.projections[place.projection].last() == Some(&Projection::Deref)
    }

    /// The reference or the pointer that `place` is what it refers to.
    fn holder(&mut self, place: Place) -> Place {
        let (step, before) = self.projections[place.projection]
            .split_last()
            .expect("a place behind a pointer has a step");
        debug_assert_eq!(*step, Projection::Deref);
        let before = before.to_vec();
        Place {
            local: place.local,
            projection: self.projections.intern(&before),
        }
    }

    /// Each type whose size or alignment a statement reads.
    pub(crate) fn measured(&self) -> impl Iterator<Item = TyId> {
        self.statements
            .iter()
            .filter_map(|&statement| match statement {
                Statement::Assign(_, Rvalue::Measure { ty, .. }) => Some(ty),
                _ => None,
            })
    }

    /// Each place a statement or a block's end names, read or written: as itself, and as
    /// what an operand reads, and each local an index of one reads, as a place.
    pub(crate) fn places(&self, mut each: impl FnMut(Place)) {
        let mut each = |place: Place| {
            each(place);
            for local in self.index_locals(place) {
                each(Place::whole(local));
            }
        };
        let operand = |operand: Operand, each: &mut dyn FnMut(Place)| {
            if let Operand::Copy(place) | Operand::Move(place) = operand {
                each(place);
            }
        };
        for &statement in &self.statements {
            match statement {
                Statement::Assign(place, rvalue) => {
                    each(place);
                    match rvalue {
                        Rvalue::Use(value)
                        | Rvalue::Unary { operand: value, .. }
                        | Rvalue::Convert { operand: value, .. }
                        | Rvalue::Unsize(value)
                        | Rvalue::Pointer(value)
                        | Rvalue::Cast(value)
                        | Rvalue::Address(value)
                        | Rvalue::FromAddress(value)
                        | Rvalue::MeasureOf { pointer: value, .. }
                        | Rvalue::Repeat { value, .. }
                        | Rvalue::Erase { operand: value, .. } => {
                            operand(value, &mut each);
                        }
                        Rvalue::MulAdd(floats) => {
                            for float in floats {
                                operand(float, &mut each);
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
                            operand(lhs, &mut each);
                            operand(rhs, &mut each);
                        }
                        Rvalue::Measure { .. } | Rvalue::Lend(_) | Rvalue::LendConstant { .. } => {}
                        Rvalue::Ref { place, .. }
                        | Rvalue::Own { place, .. }
                        | Rvalue::Discriminant(place)
                        | Rvalue::Len(place) => each(place),
                        Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
                            for &value in &self.operands[fields] {
                                operand(value, &mut each);
                            }
                        }
                    }
                }
                Statement::Deinit(place) => each(place),
                Statement::StorageLive(_) | Statement::StorageDead(_) => {}
            }
        }
        for block in &self.blocks {
            match block.terminator {
                Terminator::Switch { value, .. } | Terminator::Assert { cond: value, .. } => {
                    operand(value, &mut each);
                }
                Terminator::Call { args, dest, .. } => {
                    for &value in &self.operands[args] {
                        operand(value, &mut each);
                    }
                    each(dest);
                }
                Terminator::Drop { place, .. } => each(place),
                Terminator::Goto(_) | Terminator::Return => {}
            }
        }
    }

    /// Reads a reference as it is where it was to be made one to the `dyn` it already refers
    /// to: a pair passed for an effect by its type, in the body of an instance, whose types
    /// are laid out.
    pub(crate) fn keep_erased(&mut self, program: &Program) {
        for nth in 0..self.statements.len() {
            let Statement::Assign(to, Rvalue::Erase { operand, ty }) = self.statements[nth] else {
                continue;
            };
            let (Operand::Copy(from) | Operand::Move(from)) = operand else {
                unreachable!("a reference erased is no constant");
            };
            if program.pointee(self.place_ty(program, from)) == ty {
                self.statements[nth] = Statement::Assign(to, Rvalue::Use(operand));
            }
        }
    }

    /// Puts the arguments `args` of the generic function this is the body of in for its
    /// parameters: in the types of its locals and its values, the constants that are value
    /// parameters, and the arguments of each call.
    pub(crate) fn substitute(&mut self, program: &mut Program, args: ArgsId) {
        for local in self.locals.ids() {
            self.locals[local].ty = program.subst(self.locals[local].ty, args);
        }
        let constant = |operand: Operand, program: &Program| match operand {
            Operand::Const(value) => Operand::Const(program.subst_value(value, args)),
            Operand::Copy(_) | Operand::Move(_) => operand,
        };
        // Each list is interned anew, as two may now be one.
        let old = core::mem::take(&mut self.operands);
        let lists: Vec<OperandsId> = (0..old.len())
            .map(|nth| {
                let list: Vec<Operand> = old[OperandsId::new(nth)]
                    .iter()
                    .map(|&operand| constant(operand, program))
                    .collect();
                self.operands.intern(&list)
            })
            .collect();
        let list = |id: OperandsId| lists[index::to_usize(id.index())];
        for nth in 0..self.statements.len() {
            let Statement::Assign(to, rvalue) = self.statements[nth] else {
                continue;
            };
            let rvalue = match rvalue {
                Rvalue::Use(value) => Rvalue::Use(constant(value, program)),
                Rvalue::Binary { op, lhs, rhs } => Rvalue::Binary {
                    op,
                    lhs: constant(lhs, program),
                    rhs: constant(rhs, program),
                },
                Rvalue::Unary { op, operand } => Rvalue::Unary {
                    op,
                    operand: constant(operand, program),
                },
                Rvalue::MulAdd(floats) => {
                    Rvalue::MulAdd(floats.map(|float| constant(float, program)))
                }
                Rvalue::Convert {
                    conversion,
                    operand,
                    to,
                } => Rvalue::Convert {
                    conversion,
                    operand: constant(operand, program),
                    to,
                },
                Rvalue::LendConstant { def, args: of } => Rvalue::LendConstant {
                    def,
                    args: program.subst_args(of, args),
                },
                Rvalue::Aggregate { ty, fields } => Rvalue::Aggregate {
                    ty: program.subst(ty, args),
                    fields: list(fields),
                },
                Rvalue::Repeat { ty, value } => Rvalue::Repeat {
                    ty: program.subst(ty, args),
                    value: constant(value, program),
                },
                Rvalue::Variant {
                    ty,
                    variant,
                    fields,
                } => Rvalue::Variant {
                    ty: program.subst(ty, args),
                    variant,
                    fields: list(fields),
                },
                Rvalue::Unsize(operand) => Rvalue::Unsize(constant(operand, program)),
                Rvalue::Erase { operand, ty } => Rvalue::Erase {
                    operand,
                    ty: program.subst(ty, args),
                },
                Rvalue::Own { place, ty } => Rvalue::Own {
                    place,
                    ty: program.subst(ty, args),
                },
                Rvalue::Pointer(operand) => Rvalue::Pointer(constant(operand, program)),
                Rvalue::Cast(operand) => Rvalue::Cast(constant(operand, program)),
                Rvalue::Offset {
                    step,
                    pointer,
                    count,
                } => Rvalue::Offset {
                    step,
                    pointer: constant(pointer, program),
                    count: constant(count, program),
                },
                Rvalue::Measure { measure, ty } => Rvalue::Measure {
                    measure,
                    ty: program.subst(ty, args),
                },
                Rvalue::MeasureOf {
                    measure,
                    pointer,
                    ty,
                } => {
                    let ty = program.subst(ty, args);
                    if program.is_unsized(ty) {
                        Rvalue::MeasureOf {
                            measure,
                            pointer,
                            ty,
                        }
                    } else {
                        Rvalue::Measure { measure, ty }
                    }
                }
                Rvalue::Parts { pointer, len } => Rvalue::Parts {
                    pointer: constant(pointer, program),
                    len: constant(len, program),
                },
                Rvalue::Distance { pointer, origin } => Rvalue::Distance {
                    pointer: constant(pointer, program),
                    origin: constant(origin, program),
                },
                Rvalue::Address(operand) => Rvalue::Address(constant(operand, program)),
                Rvalue::FromAddress(operand) => Rvalue::FromAddress(constant(operand, program)),
                rvalue @ (Rvalue::Ref { .. }
                | Rvalue::Discriminant(_)
                | Rvalue::Len(_)
                | Rvalue::Lend(_)) => rvalue,
            };
            self.statements[nth] = Statement::Assign(to, rvalue);
        }
        for block in self.blocks.ids() {
            match &mut self.blocks[block].terminator {
                Terminator::Switch { value, .. } | Terminator::Assert { cond: value, .. } => {
                    *value = constant(*value, program);
                }
                Terminator::Call {
                    callee,
                    args: operands,
                    ..
                } => {
                    *operands = list(*operands);
                    *callee = match *callee {
                        Callee::Item { def, args: inner } => Callee::Item {
                            def,
                            args: program.subst_args(inner, args),
                        },
                        Callee::Fn(fn_ty) => Callee::Fn(program.subst_fn(fn_ty, args, None)),
                        Callee::Instance(_) | Callee::Virtual { .. } => {
                            unreachable!("a generic body's calls are as lowered")
                        }
                    };
                }
                Terminator::Goto(_) | Terminator::Drop { .. } | Terminator::Return => {}
            }
        }
    }

    /// Appends the body as text: its locals, then each block.
    pub(crate) fn dump(&self, program: &Program, out: &mut String) {
        let written = "a `String` takes every write";
        for (nth, local) in self.locals.iter().enumerate() {
            write!(out, "    _{nth}: {}", program.ty_name(local.ty)).expect(written);
            match local.name {
                Some(LocalName::Name(name)) => {
                    write!(out, " {}", &program.symbols[name]).expect(written);
                }
                Some(LocalName::Pattern(_)) => out.push_str(" _"),
                None => {}
            }
            out.push('\n');
        }
        for (nth, block) in self.blocks.iter().enumerate() {
            writeln!(out, "bb{nth}:").expect(written);
            for &statement in self.statements(BlockId::new(index::from_usize(nth))) {
                out.push_str("    ");
                match statement {
                    Statement::Assign(place, rvalue) => {
                        self.dump_place(program, place, out);
                        out.push_str(" = ");
                        self.dump_rvalue(program, rvalue, out);
                    }
                    Statement::StorageLive(local) => {
                        write!(out, "StorageLive(_{})", local.index()).expect(written);
                    }
                    Statement::StorageDead(local) => {
                        write!(out, "StorageDead(_{})", local.index()).expect(written);
                    }
                    Statement::Deinit(place) => {
                        out.push_str("Deinit(");
                        self.dump_place(program, place, out);
                        out.push(')');
                    }
                }
                out.push('\n');
            }
            out.push_str("    ");
            match block.terminator {
                Terminator::Goto(target) => write!(out, "goto bb{}", target.index()),
                Terminator::Switch {
                    value,
                    cases,
                    otherwise,
                } => {
                    out.push_str("switch ");
                    self.dump_operand(program, value, out);
                    out.push_str(" [");
                    // A case of a signed integer is its number, which its bits hold extended.
                    let int = match value {
                        Operand::Copy(place) | Operand::Move(place) => {
                            match program.types[self.place_ty(program, place)] {
                                TyKind::Int(ty) => Some(ty),
                                _ => None,
                            }
                        }
                        Operand::Const(_) => None,
                    };
                    for case in &self.cases[cases] {
                        let number = int.map_or_else(
                            || i128::from(case.value),
                            |ty| int::value(ty, case.value),
                        );
                        write!(out, "{number}: bb{}, ", case.target.index()).expect(written);
                    }
                    write!(out, "else: bb{}]", otherwise.index())
                }
                Terminator::Call {
                    callee,
                    args,
                    dest,
                    next,
                } => {
                    self.dump_place(program, dest, out);
                    let instance = match callee {
                        Callee::Item { def, args } => Some(Instance { def, args }),
                        Callee::Instance(instance) => Some(program.instance(instance)),
                        Callee::Fn(_) | Callee::Virtual { .. } => None,
                    };
                    let mut args = &self.operands[args];
                    // A call through a `fn` or a `dyn` names no function: its first argument
                    // holds the table it is found in, and where the closure or the value is.
                    match (instance, callee) {
                        (Some(instance), _) => {
                            let path = program.instance_path(instance);
                            write!(out, " = call {path}(").expect(written);
                        }
                        (None, Callee::Virtual { slot, .. }) => {
                            write!(out, " = call slot {slot} of ").expect(written);
                            self.dump_operand(program, args[0], out);
                            out.push('(');
                            args = &args[1..];
                        }
                        (None, _) => {
                            out.push_str(" = call ");
                            self.dump_operand(program, args[0], out);
                            out.push('(');
                            args = &args[1..];
                        }
                    }
                    for (nth, &arg) in args.iter().enumerate() {
                        if nth > 0 {
                            out.push_str(", ");
                        }
                        self.dump_operand(program, arg, out);
                    }
                    write!(out, ") -> bb{}", next.index())
                }
                Terminator::Drop { place, next } => {
                    out.push_str("drop ");
                    self.dump_place(program, place, out);
                    write!(out, " -> bb{}", next.index())
                }
                Terminator::Assert { cond, kind, next } => {
                    out.push_str("assert(");
                    self.dump_operand(program, cond, out);
                    write!(out, ", \"{kind}\") -> bb{}", next.index())
                }
                Terminator::Return => out.write_str("return"),
            }
            .expect(written);
            out.push('\n');
        }
    }

    /// A place as rustc's `Mir` writes one: `_1.hp`, `*_1`, `(*_1).hp` for a field of what
    /// a reference refers to, and `(_1 as Circle).r` for a field of a variant.
    fn dump_place(&self, program: &Program, place: Place, out: &mut String) {
        let written = "a `String` takes every write";
        let projection = &self.projections[place.projection];
        let mut text = alloc::format!("_{}", place.local.index());
        let mut ty = self.locals[place.local].ty;
        for (nth, &part) in projection.iter().enumerate() {
            match part {
                Projection::Field(field) => {
                    write!(text, ".{}", program.field_name(ty, field)).expect(written);
                }
                Projection::VariantField { variant, field } => {
                    let of_variant = &program.variant_fields(ty, variant)[index::to_usize(field)];
                    let name = &program.symbols[of_variant.name];
                    text =
                        alloc::format!("({text} as {}).{name}", program.variant_name(ty, variant));
                }
                Projection::Deref => {
                    text = if nth + 1 == projection.len() {
                        alloc::format!("*{text}")
                    } else {
                        alloc::format!("(*{text})")
                    };
                }
                Projection::Index(local) => {
                    write!(text, "[_{}]", local.index()).expect(written);
                }
                Projection::Range { start, end } => {
                    write!(text, "[_{}.._{}]", start.index(), end.index()).expect(written);
                }
            }
            ty = Projection::ty_of(program, ty, &[part]);
        }
        out.push_str(&text);
    }

    fn dump_operand(&self, program: &Program, operand: Operand, out: &mut String) {
        match operand {
            Operand::Copy(place) => self.dump_place(program, place, out),
            Operand::Move(place) => {
                out.push_str("move ");
                self.dump_place(program, place, out);
            }
            Operand::Const(value) => {
                write!(out, "{:#}", program.value_text(value))
                    .expect("a `String` takes every write");
            }
        }
    }

    /// The operands with commas between them, each after what `label` writes for its position.
    fn dump_operands(
        &self,
        program: &Program,
        operands: OperandsId,
        label: impl Fn(u32, &mut String),
        out: &mut String,
    ) {
        for (nth, &operand) in (0..).zip(&self.operands[operands]) {
            if nth > 0 {
                out.push_str(", ");
            }
            label(nth, out);
            self.dump_operand(program, operand, out);
        }
    }

    fn dump_rvalue(&self, program: &Program, rvalue: Rvalue, out: &mut String) {
        let written = "a `String` takes every write";
        match rvalue {
            Rvalue::Use(operand) => self.dump_operand(program, operand, out),
            Rvalue::Binary { op, lhs, rhs } => {
                write!(out, "{op:?}(").expect(written);
                self.dump_operand(program, lhs, out);
                out.push_str(", ");
                self.dump_operand(program, rhs, out);
                out.push(')');
            }
            Rvalue::Unary { op, operand } => {
                write!(out, "{op:?}(").expect(written);
                self.dump_operand(program, operand, out);
                out.push(')');
            }
            Rvalue::MulAdd([a, b, c]) => {
                out.push_str("MulAdd(");
                self.dump_operand(program, a, out);
                out.push_str(", ");
                self.dump_operand(program, b, out);
                out.push_str(", ");
                self.dump_operand(program, c, out);
                out.push(')');
            }
            Rvalue::Convert {
                conversion,
                operand,
                to,
            } => {
                write!(out, "{conversion:?}(").expect(written);
                self.dump_operand(program, operand, out);
                write!(out, " to {to})").expect(written);
            }
            Rvalue::Ref { borrow, place } => {
                out.push_str(match borrow {
                    Borrow::Shared => "&",
                    Borrow::Mutable | Borrow::TwoPhase => "&mut ",
                });
                self.dump_place(program, place, out);
            }
            // An array is written as its value is.
            Rvalue::Aggregate { ty, fields }
                if matches!(program.types[ty], TyKind::Array { .. }) =>
            {
                out.push('[');
                self.dump_operands(program, fields, |_, _| {}, out);
                out.push(']');
            }
            Rvalue::Aggregate { ty, fields } => {
                // A tuple is written as its value is, with no name.
                if let TyKind::Adt { .. } = program.types[ty] {
                    write!(out, "{}", program.ty_name(ty)).expect(written);
                }
                out.push('(');
                let label = |nth, out: &mut String| {
                    write!(out, "{}: ", program.field_name(ty, nth)).expect(written);
                };
                self.dump_operands(program, fields, label, out);
                out.push(')');
            }
            Rvalue::Variant {
                ty,
                variant,
                fields,
            } => {
                let name = program.variant_name(ty, variant);
                write!(out, "{}.{name}", program.ty_name(ty)).expect(written);
                let of_variant = program.variant_fields(ty, variant);
                if !of_variant.is_empty() {
                    out.push('(');
                    let label = |nth: u32, out: &mut String| {
                        let field = &of_variant[index::to_usize(nth)];
                        write!(out, "{}: ", &program.symbols[field.name]).expect(written);
                    };
                    self.dump_operands(program, fields, label, out);
                    out.push(')');
                }
            }
            Rvalue::Discriminant(place) => {
                out.push_str("discriminant(");
                self.dump_place(program, place, out);
                out.push(')');
            }
            Rvalue::Len(place) => {
                out.push_str("Len(");
                self.dump_place(program, place, out);
                out.push(')');
            }
            Rvalue::Unsize(operand) => {
                out.push_str("Unsize(");
                self.dump_operand(program, operand, out);
                out.push(')');
            }
            Rvalue::Erase { operand, ty } => {
                out.push_str("Erase(");
                self.dump_operand(program, operand, out);
                write!(out, " as {})", program.ty_name(ty)).expect("a `String` takes every write");
            }
            Rvalue::Repeat { ty, value } => {
                out.push_str("Repeat(");
                self.dump_operand(program, value, out);
                write!(out, " as {})", program.ty_name(ty)).expect("a `String` takes every write");
            }
            Rvalue::Own { place, ty } => {
                out.push_str("Own(");
                self.dump_place(program, place, out);
                write!(out, " as {})", program.ty_name(ty)).expect("a `String` takes every write");
            }
            Rvalue::Pointer(operand) => {
                out.push_str("Pointer(");
                self.dump_operand(program, operand, out);
                out.push(')');
            }
            Rvalue::Cast(operand) => {
                out.push_str("Cast(");
                self.dump_operand(program, operand, out);
                out.push(')');
            }
            Rvalue::Offset {
                step,
                pointer,
                count,
            } => {
                out.push_str("Offset(");
                self.dump_operand(program, pointer, out);
                out.push_str(match step {
                    Step::Forward => " + ",
                    Step::Back => " - ",
                });
                self.dump_operand(program, count, out);
                out.push(')');
            }
            Rvalue::MeasureOf {
                measure, pointer, ..
            } => {
                out.push_str(match measure {
                    Measure::Size => "SizeOfValue(",
                    Measure::Align => "AlignOfValue(",
                });
                self.dump_operand(program, pointer, out);
                out.push(')');
            }
            Rvalue::Lend(global) => {
                out.push('&');
                program.dump_global(global, out);
            }
            Rvalue::LendConstant { def, args } => {
                let (path, args) = (program.def_path(def), program.args_text(args));
                write!(out, "&const {path}{args}").expect("a `String` takes every write");
            }
            Rvalue::Measure { measure, ty } => {
                let name = match measure {
                    Measure::Size => "SizeOf",
                    Measure::Align => "AlignOf",
                };
                write!(out, "{name}({})", program.ty_name(ty))
                    .expect("a `String` takes every write");
            }
            Rvalue::Parts { pointer, len } => {
                out.push_str("Parts(");
                self.dump_operand(program, pointer, out);
                out.push_str(", ");
                self.dump_operand(program, len, out);
                out.push(')');
            }
            Rvalue::Distance { pointer, origin } => {
                out.push_str("Distance(");
                self.dump_operand(program, pointer, out);
                out.push_str(" - ");
                self.dump_operand(program, origin, out);
                out.push(')');
            }
            Rvalue::Address(operand) => {
                out.push_str("Address(");
                self.dump_operand(program, operand, out);
                out.push(')');
            }
            Rvalue::FromAddress(operand) => {
                out.push_str("FromAddress(");
                self.dump_operand(program, operand, out);
                out.push(')');
            }
        }
    }
}
