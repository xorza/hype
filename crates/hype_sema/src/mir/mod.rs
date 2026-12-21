use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::ops::Range;

use hype_collections::{Id, SliceInterner, Table, index};
use hype_syntax::{Mutability, NodeId};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::package::Symbol;
use crate::program::ty::{TyId, TyKind};
use crate::value::ValueId;
use crate::value::bin_op::BinOp;
use crate::value::un_op::UnOp;

pub(crate) mod dataflow;
pub(crate) mod elaborate;
pub(crate) mod lower;
pub(crate) mod move_paths;

pub type BlockId = Id<Block>;
pub type LocalId = Id<Local>;
pub type OperandsId = Id<[Operand]>;
pub type CasesId = Id<[Case]>;

/// One function's body as a graph of blocks: what the interpreter runs and a backend
/// compiles. A panic ends the program, so no edge leaves an operation that can panic.
#[derive(Debug)]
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
    pub(crate) name: Option<Symbol>,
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
        callee: DefId,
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
    /// The first local holds the result.
    Return,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Projection {
    /// The field at a position in its struct.
    Field(u32),
    /// What a reference refers to.
    Deref,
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
    /// The value leaves the place: of a type that is not copied.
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
    /// A reference to the place.
    Ref {
        mutability: Mutability,
        place: Place,
    },
    /// A struct of the type `ty`, from a value a field in the order declared. No operand reads
    /// the place it is assigned to: a field is written while the next is still to be read.
    Aggregate {
        ty: TyId,
        fields: OperandsId,
    },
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

    pub fn operands(&self, operands: OperandsId) -> &[Operand] {
        &self.operands[operands]
    }

    pub fn cases(&self, cases: CasesId) -> &[Case] {
        &self.cases[cases]
    }

    /// From a place's local inwards, to the place.
    pub(crate) fn projection(&self, place: Place) -> &[Projection] {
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

    /// A block's statements in their order, then its end.
    pub(crate) fn points_of(&self, block: BlockId) -> impl Iterator<Item = Point> + use<> {
        let run = &self.blocks[block].statements;
        (0..=run.end - run.start).map(move |statement| Point { block, statement })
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
            Terminator::Call { next, .. } | Terminator::Drop { next, .. } => each(next),
            Terminator::Return => {}
        }
    }

    /// The type of what a place holds.
    pub(crate) fn place_ty(&self, program: &Program, place: Place) -> TyId {
        let mut ty = self.locals[place.local].ty;
        for &projection in &self.projections[place.projection] {
            ty = match projection {
                Projection::Field(field) => program.field(ty, field).ty,
                Projection::Deref => {
                    let TyKind::Ref { pointee, .. } = program.types[ty] else {
                        unreachable!("only a reference is read through");
                    };
                    pointee
                }
            };
        }
        ty
    }

    /// Where a place is in its local, and the type of what it holds. For a place of a body
    /// that runs: one through a reference is in no local.
    pub fn locate(&self, program: &Program, place: Place) -> Slot {
        let mut slot = Slot {
            offset: 0,
            ty: self.locals[place.local].ty,
        };
        for &projection in &self.projections[place.projection] {
            let Projection::Field(field) = projection else {
                unreachable!("a body with a reference does not run yet");
            };
            let field = program.field_slot(slot.ty, field);
            // Inside a value, whose size is bounded.
            slot.offset += field.offset;
            slot.ty = field.ty;
        }
        slot
    }

    /// Appends the body as text: its locals, then each block.
    pub(crate) fn dump(&self, program: &Program, out: &mut String) {
        let written = "a `String` takes every write";
        for (nth, local) in self.locals.iter().enumerate() {
            write!(out, "    _{nth}: {}", program.ty_name(local.ty)).expect(written);
            if let Some(name) = local.name {
                write!(out, " {}", &program.symbols[name]).expect(written);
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
                    for case in &self.cases[cases] {
                        write!(out, "{}: bb{}, ", case.value, case.target.index()).expect(written);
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
                    write!(out, " = call {}(", program.def_path(callee)).expect(written);
                    self.dump_operands(program, args, |_, _| {}, out);
                    write!(out, ") -> bb{}", next.index())
                }
                Terminator::Drop { place, next } => {
                    out.push_str("drop ");
                    self.dump_place(program, place, out);
                    write!(out, " -> bb{}", next.index())
                }
                Terminator::Return => out.write_str("return"),
            }
            .expect(written);
            out.push('\n');
        }
    }

    /// A place as rustc's `Mir` writes one: `_1.hp`, `*_1`, and `(*_1).hp` for a field of what
    /// a reference refers to.
    fn dump_place(&self, program: &Program, place: Place, out: &mut String) {
        let written = "a `String` takes every write";
        let projection = &self.projections[place.projection];
        let (last, before) = match projection.split_last() {
            Some((last, before)) => (Some(last), before),
            None => (None, projection),
        };
        if last == Some(&Projection::Deref) {
            out.push('*');
        }
        let deref_count = before.iter().filter(|&&part| part == Projection::Deref);
        for _ in deref_count {
            out.push_str("(*");
        }
        write!(out, "_{}", place.local.index()).expect(written);
        let mut ty = self.locals[place.local].ty;
        for (nth, &part) in projection.iter().enumerate() {
            match part {
                Projection::Field(field) => {
                    write!(out, ".{}", program.field_name(ty, field)).expect(written);
                    ty = program.field(ty, field).ty;
                }
                Projection::Deref => {
                    let TyKind::Ref { pointee, .. } = program.types[ty] else {
                        unreachable!("only a reference is read through");
                    };
                    ty = pointee;
                    if nth < before.len() {
                        out.push(')');
                    }
                }
            }
        }
    }

    fn dump_operand(&self, program: &Program, operand: Operand, out: &mut String) {
        match operand {
            Operand::Copy(place) => self.dump_place(program, place, out),
            Operand::Move(place) => {
                out.push_str("move ");
                self.dump_place(program, place, out);
            }
            Operand::Const(value) => {
                write!(out, "{:#}", program.values[value]).expect("a `String` takes every write");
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
            Rvalue::Ref { mutability, place } => {
                out.push_str(match mutability {
                    Mutability::Shared => "&",
                    Mutability::Mutable => "&mut ",
                });
                self.dump_place(program, place, out);
            }
            Rvalue::Aggregate { ty, fields } => {
                debug_assert!(matches!(program.types[ty], TyKind::Adt { .. }));
                write!(out, "{}(", program.ty_name(ty)).expect(written);
                let label = |nth, out: &mut String| {
                    write!(out, "{}: ", program.field_name(ty, nth)).expect(written);
                };
                self.dump_operands(program, fields, label, out);
                out.push(')');
            }
        }
    }
}
