use alloc::vec::Vec;

use hype_collections::{SliceInterner, Table, index};
use hype_syntax::NodeId;

use crate::mir::{
    BlockId, Callee, Case, Mir, Operand, Place, Projection, Rvalue, Statement, Terminator,
};
use crate::program::Program;
use crate::program::instance::Instance;
use crate::program::lang::LangItem;
use crate::program::lang_operator::LangOperator;
use crate::program::ty::{TyId, TyKind};
use crate::value::bin_op::BinOp;
use crate::value::un_op::UnOp;

/// Writes each call of an operator's function on a number or a `bool`, in a body whose types
/// are known, as the operator: `a + b` of a generic body, where `T` is `i32`, runs what
/// `i32`'s own does, and one that panics names the line that wrote it.
pub(crate) struct Operators<'a> {
    program: &'a mut Program,
    mir: &'a mut Mir,
}

/// A call of an operator's function: where its result goes, and the block after it.
#[derive(Debug, Clone, Copy)]
struct Written {
    dest: Place,
    next: BlockId,
    node: NodeId,
}

impl<'a> Operators<'a> {
    pub(crate) fn run(program: &'a mut Program, mir: &'a mut Mir) {
        let mut operators = Self { program, mir };
        let block_count = operators.mir.blocks.len();
        for block in (0..block_count).map(BlockId::new) {
            let written = &operators.mir.blocks[block];
            let Terminator::Call {
                callee:
                    Callee::Item {
                        def,
                        args: generics,
                    },
                args,
                dest,
                next,
            } = written.terminator
            else {
                continue;
            };
            let node = written.node;
            let called = Instance {
                def,
                args: generics,
            };
            let Some(operator) = operators.program.builtin_operator(called) else {
                continue;
            };
            let written = Written { dest, next, node };
            let first = match operators.mir.operands[args] {
                [operand] => {
                    debug_assert_eq!(operator, LangOperator::Neg);
                    let op = UnOp::Neg;
                    operators.assign(dest, Rvalue::Unary { op, operand }, written)
                }
                [lhs, rhs] => operators.binary(operator, lhs, rhs, written),
                _ => unreachable!("an operator takes one operand or two"),
            };
            operators.mir.blocks[block].terminator = Terminator::Goto(first);
        }
    }

    fn binary(
        &mut self,
        operator: LangOperator,
        lhs: Operand,
        rhs: Operand,
        written: Written,
    ) -> BlockId {
        match operator {
            LangOperator::Binary(op) => {
                let [lhs, rhs] = if op.is_comparison() {
                    [lhs, rhs].map(|lent| Operand::Copy(self.lent(lent)))
                } else {
                    [lhs, rhs]
                };
                self.assign(written.dest, Rvalue::Binary { op, lhs, rhs }, written)
            }
            LangOperator::Assign(op) => {
                let place = self.lent(lhs);
                let lhs = Operand::Copy(place);
                self.assign(place, Rvalue::Binary { op, lhs, rhs }, written)
            }
            LangOperator::Cmp => {
                let [lhs, rhs] = [lhs, rhs].map(|lent| Operand::Copy(self.lent(lent)));
                self.cmp(lhs, rhs, written)
            }
            LangOperator::Neg => unreachable!("`-a` takes one operand"),
        }
    }

    /// The first block of `Ord.cmp`: `Less` where `lhs < rhs`, `Equal` where they are equal,
    /// and else `Greater`.
    fn cmp(&mut self, lhs: Operand, rhs: Operand, written: Written) -> BlockId {
        let def = self.program.lang.get(LangItem::Ordering);
        let def = def.expect("a checked `Ord` gives an `Ordering`");
        let ty = self.program.types.intern(TyKind::Adt {
            def,
            args: Program::NO_ARGS,
        });
        let fields = self.mir.operands.intern(&[]);
        let [less, equal, greater] = [0, 1, 2].map(|variant| {
            let value = Rvalue::Variant {
                ty,
                variant,
                fields,
            };
            self.assign(written.dest, value, written)
        });
        let bool_ty = self.program.types.intern(TyKind::Bool);
        let is_equal = Rvalue::Binary {
            op: BinOp::Eq,
            lhs,
            rhs,
        };
        let otherwise = self.choose(is_equal, bool_ty, equal, greater, written);
        let is_less = Rvalue::Binary {
            op: BinOp::Lt,
            lhs,
            rhs,
        };
        self.choose(is_less, bool_ty, less, otherwise, written)
    }

    /// A block that goes on to `then` where `cond` holds, and else to `otherwise`.
    fn choose(
        &mut self,
        cond: Rvalue,
        bool_ty: TyId,
        then: BlockId,
        otherwise: BlockId,
        written: Written,
    ) -> BlockId {
        let holds = self.mir.push_local(bool_ty);
        let cases = self.mir.cases.intern(&[Case {
            value: 1,
            target: then,
        }]);
        let switch = Terminator::Switch {
            value: Operand::Copy(holds),
            cases,
            otherwise,
        };
        let test = Statement::Assign(holds, cond);
        self.mir.push_block(&[test], switch, written.node)
    }

    /// A block that writes `value` to `place` and goes on after the call.
    fn assign(&mut self, place: Place, value: Rvalue, written: Written) -> BlockId {
        let statement = Statement::Assign(place, value);
        self.mir
            .push_block(&[statement], Terminator::Goto(written.next), written.node)
    }

    /// The place a reference to a number, `operand`, refers to.
    fn lent(&mut self, operand: Operand) -> Place {
        let (Operand::Copy(reference) | Operand::Move(reference)) = operand else {
            unreachable!("a reference to a number is no constant");
        };
        self.mir.project(reference, Projection::Deref)
    }
}

impl Mir {
    /// The body of an operator's function on a number, `called`, of the parameters `params`
    /// and the result `ret`: a call of itself, which [`Operators`] writes as the operator.
    /// What a `dyn`'s table holds of it.
    pub(crate) fn of_operator(called: Instance, params: &[TyId], ret: TyId, node: NodeId) -> Self {
        let mut mir = Self::empty(index::from_usize(params.len()));
        let dest = mir.push_local(ret);
        let mut args = Vec::new();
        for &param in params {
            args.push(Operand::Move(mir.push_local(param)));
        }
        let args = mir.operands.intern(&args);
        let next = BlockId::new(1);
        let call = Terminator::Call {
            callee: Callee::Item {
                def: called.def,
                args: called.args,
            },
            args,
            dest,
            next,
        };
        mir.push_block(&[], call, node);
        mir.push_block(&[], Terminator::Return, node);
        mir
    }

    /// The body of `drop_in_place` of a pointer of the type `pointer`, which a table calls:
    /// what it points to ends.
    pub(crate) fn of_drop(pointer: TyId, unit: TyId, node: NodeId) -> Self {
        let mut mir = Self::empty(1);
        mir.push_local(unit);
        let pointer = mir.push_local(pointer);
        let place = mir.project(pointer, Projection::Deref);
        let next = BlockId::new(1);
        mir.push_block(&[], Terminator::Drop { place, next }, node);
        mir.push_block(&[], Terminator::Return, node);
        mir
    }

    /// A body of no block yet, which takes `param_count` parameters.
    fn empty(param_count: u32) -> Self {
        let mut projections = SliceInterner::default();
        let whole = projections.intern(&[]);
        debug_assert_eq!(whole, Place::WHOLE);
        Self {
            blocks: Table::default(),
            statements: Vec::new(),
            nodes: Vec::new(),
            locals: Table::default(),
            projections,
            operands: SliceInterner::default(),
            cases: SliceInterner::default(),
            param_count,
        }
    }
}
