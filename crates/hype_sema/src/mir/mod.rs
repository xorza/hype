use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::ops::Range;

use hype_collections::{Id, SliceInterner, Table, index};
use hype_syntax::NodeId;

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::package::Symbol;
use crate::program::ty::{TyId, TyKind};
use crate::value::ValueId;
use crate::value::bin_op::BinOp;
use crate::value::un_op::UnOp;

pub(crate) mod lower;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Projection {
    /// The field at a position in its struct.
    Field(u32),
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

    /// Where a place is in its local, and the type of what it holds.
    pub fn locate(&self, program: &Program, place: Place) -> Slot {
        let mut slot = Slot {
            offset: 0,
            ty: self.locals[place.local].ty,
        };
        for &Projection::Field(field) in &self.projections[place.projection] {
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
            let statements =
                index::to_usize(block.statements.start)..index::to_usize(block.statements.end);
            for &Statement::Assign(place, rvalue) in &self.statements[statements] {
                out.push_str("    ");
                self.dump_place(program, place, out);
                out.push_str(" = ");
                self.dump_rvalue(program, rvalue, out);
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
                Terminator::Return => out.write_str("return"),
            }
            .expect(written);
            out.push('\n');
        }
    }

    fn dump_place(&self, program: &Program, place: Place, out: &mut String) {
        let written = "a `String` takes every write";
        write!(out, "_{}", place.local.index()).expect(written);
        let mut ty = self.locals[place.local].ty;
        for &Projection::Field(field) in &self.projections[place.projection] {
            write!(out, ".{}", program.field_name(ty, field)).expect(written);
            ty = program.field(ty, field).ty;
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
