use alloc::vec::Vec;

use collections::{SliceInterner, Table, index};
use syntax::{IntType, Mutability, NodeId, NumberType};

use crate::hir::Borrow;
use crate::mir::{
    BlockId, Callee, Case, Mir, Operand, Place, Projection, Rvalue, Statement, Terminator,
};
use crate::program::Program;
use crate::program::entry::StartError;
use crate::program::instance::{Instance, InstanceId};
use crate::program::lang::{LangItem, PieceKind};
use crate::program::lang_operator::LangOperator;
use crate::program::ty::{TyId, TyKind};
use crate::value::bin_op::BinOp;
use crate::value::conversion::{Conversion, ConvertTy};
use crate::value::un_op::UnOp;
use crate::value::{Value, ValueId};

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
            if operator == LangOperator::Parse {
                let def = operators.program.lang.get(LangItem::ParseNumber);
                operators.mir.blocks[block].terminator = Terminator::Call {
                    callee: Callee::Item {
                        def: def.expect("a library with `Parse` has what a number is read by"),
                        args: generics,
                    },
                    args,
                    dest,
                    next,
                };
                continue;
            }
            let written = Written { dest, next, node };
            let first = match operators.mir.operands[args] {
                [value, out] if operator == LangOperator::Show => {
                    operators.show(value, out, written)
                }
                [value] if operator == LangOperator::IntoIter => {
                    operators.assign(dest, Rvalue::Use(value), written)
                }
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
            LangOperator::Neg
            | LangOperator::Show
            | LangOperator::Parse
            | LangOperator::IntoIter => {
                unreachable!("it is no binary operator")
            }
        }
    }

    /// The first block of `Show.show` of the value the reference `value` refers to: it is made
    /// a `Piece`, which the library's `show_piece` writes to `out`.
    fn show(&mut self, value: Operand, out: Operand, written: Written) -> BlockId {
        let item = |program: &Program, item| {
            let def = program.lang.get(item);
            def.expect("a library with `Show` has what a value is shown by")
        };
        let show_piece = item(self.program, LangItem::ShowPiece);
        let ty = self.program.types.intern(TyKind::Adt {
            def: item(self.program, LangItem::Piece),
            args: Program::NO_ARGS,
        });
        let place = self.lent(value);
        let shown = self.mir.place_ty(self.program, place);
        let kind = PieceKind::of(self.program.types[shown]).expect("the type is one shown so");

        let mut statements = Vec::new();
        let value = match kind.number() {
            Some(to) => {
                let widened = self.program.types.intern(match to {
                    NumberType::Int(ty) => TyKind::Int(ty),
                    NumberType::Float(ty) => TyKind::Float(ty),
                });
                if widened == shown {
                    Operand::Copy(place)
                } else {
                    let widened = self.mir.push_local(widened);
                    let value = Rvalue::Convert {
                        conversion: Conversion::Exact,
                        operand: Operand::Copy(place),
                        to: ConvertTy::Number(to),
                    };
                    statements.push(Statement::Assign(widened, value));
                    Operand::Copy(widened)
                }
            }
            None => Operand::Copy(place),
        };
        let width = Value::Int {
            ty: IntType::Usize,
            bits: 0,
        };
        let width = Operand::Const(self.program.types.values.intern(width));
        let fields = self.mir.operands.intern(&[value, width]);
        let piece = self.mir.push_local(ty);
        let made = Rvalue::Variant {
            ty,
            variant: kind.position(),
            fields,
        };
        statements.push(Statement::Assign(piece, made));
        let lent = self.program.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee: ty,
        });
        let lent = self.mir.push_local(lent);
        let reference = Rvalue::Ref {
            borrow: Borrow::Shared,
            place: piece,
        };
        statements.push(Statement::Assign(lent, reference));
        let call = Terminator::Call {
            callee: Callee::Item {
                def: show_piece,
                args: Program::NO_ARGS,
            },
            args: self.mir.operands.intern(&[Operand::Copy(lent), out]),
            dest: written.dest,
            next: written.next,
        };
        self.mir.push_block(&statements, call, written.node)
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

    /// The body of what a run starts at that calls `called`, a `main` or a test, and gives the
    /// status it returns, or 0. Where it returns a `Result`, an error of `error` is given to the
    /// library's `main_failed`, and the status is 1.
    pub(crate) fn of_start(
        program: &mut Program,
        called: InstanceId,
        error: Option<StartError>,
        node: NodeId,
    ) -> Self {
        let mut mir = Self::empty(0);
        let u8_ty = program.types.intern(TyKind::Int(IntType::U8));
        let status = mir.push_local(u8_ty);
        // What it is given has no bytes: the heap, and a reference to the implementation of
        // each effect.
        let called_mir = program.mir(called);
        let result = mir.push_local(called_mir.locals[Self::RESULT].ty);
        let mut given = Vec::new();
        let mut args = Vec::new();
        for local in (0..called_mir.param_count).map(Self::param) {
            let ty = called_mir.locals[local].ty;
            let arg = mir.push_local(ty);
            if let TyKind::Ref { pointee, .. } = program.types[ty] {
                let implementation = mir.push_local(pointee);
                given.push(Statement::Assign(
                    arg,
                    Rvalue::Ref {
                        borrow: Borrow::Shared,
                        place: implementation,
                    },
                ));
            }
            args.push(Operand::Move(arg));
        }
        let args = mir.operands.intern(&args);
        let [zero, one] = [0, 1].map(|bits| Self::status(program, bits));
        let returned = BlockId::new(1);
        let call = Terminator::Call {
            callee: Callee::Instance(called),
            args,
            dest: result,
            next: returned,
        };
        mir.push_block(&given, call, node);
        let result_ty = mir.locals[result.local].ty;
        let Some(StartError { error, shown }) = error else {
            let value = if result_ty == u8_ty {
                Operand::Move(result)
            } else {
                zero
            };
            let end = Statement::Assign(status, Rvalue::Use(value));
            mir.push_block(&[end], Terminator::Return, node);
            return mir;
        };

        let tag = mir.push_local(
            program
                .types
                .intern(TyKind::Int(program.position(result_ty))),
        );
        let error = mir.push_local(error);
        let shown = mir.push_local(shown);
        let unit = mir.push_local(program.types.intern(TyKind::Unit));
        let [ended, failed, told, dropped] = [2, 3, 4, 5].map(BlockId::new);
        let (ok, err) = program.result_variants();
        let cases = mir.cases.intern(&[Case {
            value: u64::from(ok),
            target: ended,
        }]);
        let read = Statement::Assign(tag, Rvalue::Discriminant(result));
        let switch = Terminator::Switch {
            value: Operand::Copy(tag),
            cases,
            otherwise: failed,
        };
        mir.push_block(&[read], switch, node);

        let held = |mir: &mut Self, variant| {
            mir.project(result, Projection::VariantField { variant, field: 0 })
        };
        let value = if program.variant_field_ty(result_ty, ok, 0) == u8_ty {
            Operand::Move(held(&mut mir, ok))
        } else {
            zero
        };
        let end = Statement::Assign(status, Rvalue::Use(value));
        mir.push_block(&[end], Terminator::Return, node);

        let place = held(&mut mir, err);
        let lent = Rvalue::Ref {
            borrow: Borrow::Shared,
            place,
        };
        let erased = Rvalue::Erase {
            operand: Operand::Copy(error),
            ty: program.pointee(mir.locals[shown.local].ty),
        };
        let lend = [
            Statement::Assign(error, lent),
            Statement::Assign(shown, erased),
        ];
        let tell = mir.lang_call(
            program,
            LangItem::MainFailed,
            &[Operand::Copy(shown)],
            unit,
            told,
        );
        mir.push_block(&lend, tell, node);
        let next = dropped;
        mir.push_block(&[], Terminator::Drop { place, next }, node);
        let end = Statement::Assign(status, Rvalue::Use(one));
        mir.push_block(&[end], Terminator::Return, node);
        mir
    }

    /// The body of what an executable of `tests` starts at, each by its name and what runs it:
    /// it asks the library's `is_test` for one after another, and gives the status of the first
    /// it is true for. Where it is for none, the library's `no_test` says so, and the status is
    /// 1.
    pub(crate) fn of_tests(
        program: &mut Program,
        tests: &[(ValueId, InstanceId)],
        node: NodeId,
    ) -> Self {
        let mut mir = Self::empty(0);
        let status = mir.push_local(program.types.intern(TyKind::Int(IntType::U8)));
        let is_run = mir.push_local(program.types.intern(TyKind::Bool));
        let unit = mir.push_local(program.types.intern(TyKind::Unit));
        let count = index::from_usize(tests.len());
        // Three blocks a test, then two for none, and the end.
        let asked = |nth: u32| BlockId::new(3 * nth);
        let ended = BlockId::new(3 * count + 2);
        for (nth, &(name, start)) in (0..).zip(tests) {
            let [told, run] = [1, 2].map(|of| BlockId::new(3 * nth + of));
            let args = [Operand::Const(name)];
            let ask = mir.lang_call(program, LangItem::IsTest, &args, is_run, told);
            mir.push_block(&[], ask, node);
            let cases = mir.cases.intern(&[Case {
                value: 1,
                target: run,
            }]);
            let switch = Terminator::Switch {
                value: Operand::Copy(is_run),
                cases,
                otherwise: asked(nth + 1),
            };
            mir.push_block(&[], switch, node);
            let args = mir.operands.intern(&[]);
            let call = Terminator::Call {
                callee: Callee::Instance(start),
                args,
                dest: status,
                next: ended,
            };
            mir.push_block(&[], call, node);
        }
        let told = BlockId::new(3 * count + 1);
        let tell = mir.lang_call(program, LangItem::NoTest, &[], unit, told);
        mir.push_block(&[], tell, node);
        let end = Statement::Assign(status, Rvalue::Use(Self::status(program, 1)));
        mir.push_block(&[end], Terminator::Goto(ended), node);
        mir.push_block(&[], Terminator::Return, node);
        mir
    }

    /// A status a run ends with.
    fn status(program: &mut Program, bits: u64) -> Operand {
        let ty = IntType::U8;
        Operand::Const(program.types.values.intern(Value::Int { ty, bits }))
    }

    /// A call of the library's function `item`, which the program has.
    fn lang_call(
        &mut self,
        program: &Program,
        item: LangItem,
        args: &[Operand],
        dest: Place,
        next: BlockId,
    ) -> Terminator {
        let def = program.lang.get(item);
        Terminator::Call {
            callee: Callee::Item {
                def: def.expect("a run that calls it is made where the library has it"),
                args: Program::NO_ARGS,
            },
            args: self.operands.intern(args),
            dest,
            next,
        }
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
