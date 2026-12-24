//! The numbers' own functions, which `DESIGN.md`'s Numbers section names and no library
//! declares: `T.from(x)`, `T.wrapping_from(x)` and `T.checked_from(x)`, two of which `char` has
//! as well, and what a value has: `x.wrapping_add(y)`, `x.count_ones()`, `x.sqrt()` and the others
//! of [`ValueFunction`].

use syntax::{IntType, Mutability, Node, NodeId, NodeList, NumberType, TokenId};

use crate::check::Checker;
use crate::check::Expect;
use crate::check::fallible::{ABSENT, PRESENT};
use crate::hir::{Expr, ExprId, Pat};
use crate::program::error::SemaError;
use crate::program::error::check_error::{CheckError, NumberFunction};
use crate::program::error::lang_error::LangUse;
use crate::program::lang::LangItem;
use crate::program::ty::{Arg, TyId, TyKind, VarKind};
use crate::value::bin_op::BinOp;
use crate::value::conversion::{Conversion, ConvertTy};
use crate::value::un_op::UnOp;

/// A function that a value of a number type has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ValueFunction {
    /// `x.wrapping_add(y)` and the like of integers.
    Wrapping(BinOp),
    /// `x.count_ones()` and the like of an integer.
    Count(UnOp),
    /// `x.sqrt()` and the like of a float.
    Float(UnOp),
    /// `x.mul_add(y, z)` of floats.
    MulAdd,
}

impl ValueFunction {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "wrapping_add" => Self::Wrapping(BinOp::AddWrapping),
            "wrapping_sub" => Self::Wrapping(BinOp::SubWrapping),
            "wrapping_mul" => Self::Wrapping(BinOp::MulWrapping),
            "count_ones" => Self::Count(UnOp::CountOnes),
            "leading_zeros" => Self::Count(UnOp::LeadingZeros),
            "trailing_zeros" => Self::Count(UnOp::TrailingZeros),
            "sqrt" => Self::Float(UnOp::Sqrt),
            "floor" => Self::Float(UnOp::Floor),
            "ceil" => Self::Float(UnOp::Ceil),
            "trunc" => Self::Float(UnOp::Trunc),
            "mul_add" => Self::MulAdd,
            _ => return None,
        })
    }
}

impl Checker<'_> {
    /// The type a conversion is to, whose function was named.
    fn convert_ty(&self, ty: TyId) -> ConvertTy {
        match self.kind(ty) {
            TyKind::Int(ty) => ConvertTy::Number(NumberType::Int(ty)),
            TyKind::Float(ty) => ConvertTy::Number(NumberType::Float(ty)),
            TyKind::Char => ConvertTy::Char,
            _ => unreachable!("a number type or `char` is named before the dot"),
        }
    }

    /// Whether a value of `ty` is an integer: of an integer type, or a literal with no
    /// point whose type is not known yet.
    pub(super) fn is_integer(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            TyKind::Int(_) => true,
            TyKind::Infer(var) => var.kind == VarKind::Int,
            _ => false,
        }
    }

    /// Whether a value of `ty` is a float, or a literal with a point whose type is not known yet.
    fn is_float(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            TyKind::Float(_) => true,
            TyKind::Infer(var) => var.kind == VarKind::Float,
            _ => false,
        }
    }

    /// The function `name` that a value of `ty` has as a number.
    pub(super) fn value_function(&self, ty: TyId, name: &str) -> Option<ValueFunction> {
        ValueFunction::named(name).filter(|function| match function {
            ValueFunction::Wrapping(_) | ValueFunction::Count(_) => self.is_integer(ty),
            ValueFunction::Float(_) | ValueFunction::MulAdd => self.is_float(ty),
        })
    }

    /// `T.function(value)` of the type `to`, written at `owner`, the function named
    /// at `name`, with `args` written: the conversion, and for `checked_from` the `Option` of
    /// it, `None` where it does not fit.
    pub(super) fn conversion(
        &mut self,
        function: NumberFunction,
        to: TyId,
        owner: NodeId,
        name: TokenId,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        let target = self.convert_ty(to);
        let Some(value) = self.one_arg(args, Expect::None, node) else {
            return self.error_expr(node);
        };
        let from = self.ty(value);
        let from = self.resolved(from);
        let is_integer = self.is_integer(from);
        let to_number = target == ConvertTy::Number(ConvertTy::Char.number());
        let is_taken = match (target, self.kind(from)) {
            (ConvertTy::Char, _) => is_integer,
            (_, TyKind::Char) => to_number && function == NumberFunction::From,
            _ => is_integer || self.is_float(from),
        };
        if !is_taken {
            let ty = from;
            let at = self.names.at(self.node(value));
            let error = match (target, self.kind(from)) {
                (_, TyKind::Error) => return self.error_expr(node),
                // Taken where any type is expected.
                (_, TyKind::Never) => return value,
                (ConvertTy::Char, _) => SemaError::Check(CheckError::CharNotOfInteger { ty, at }),
                (_, TyKind::Char) => SemaError::Check(CheckError::ConvertedChar { at }),
                _ => SemaError::Check(CheckError::ConvertedNotNumber { function, ty, at }),
            };
            self.names.error(error);
            return self.error_expr(node);
        }
        let conversion = match function {
            NumberFunction::From => Conversion::Exact,
            NumberFunction::WrappingFrom => {
                let float = [(to, owner), (from, self.node(value))]
                    .into_iter()
                    .find(|&(ty, _)| self.is_float(ty));
                if let Some((ty, at)) = float {
                    let at = self.names.at(at);
                    self.names
                        .error(SemaError::Check(CheckError::WrappingFloat { ty, at }));
                    return self.error_expr(node);
                }
                Conversion::Wrapping
            }
            NumberFunction::CheckedFrom => return self.checked(value, from, to, name, node),
        };
        let expr = Expr::Convert {
            conversion,
            value,
            to: target,
        };
        self.push(expr, to, node)
    }

    /// `T.checked_from(value)`: `let x = value; if fits(x) { Some(T.from(x)) } else { None }`,
    /// `x` bound at `name`, the function's.
    fn checked(
        &mut self,
        value: ExprId,
        from: TyId,
        to: TyId,
        name: TokenId,
        node: NodeId,
    ) -> ExprId {
        let target = self.convert_ty(to);
        let at = self.names.at(node);
        let option = self.names.lang_def(LangItem::Option, LangUse::Checked, at);
        let option = option.ok().and_then(|def| {
            let args = self.names.program.types.args.intern(&[Arg::Ty(to)]);
            let ty = self.names.intern(TyKind::Adt { def, args });
            self.fallible(ty)
        });
        let Some(option) = option else {
            return self.error_expr(node);
        };
        let scope = self.names.locals_mark();
        let binding = self.declare(name, from, Mutability::Shared);
        let pat = self.push_pat(Pat::Binding(binding), from, node);
        let bound = self.push(Expr::Let { pat, value }, self.unit, node);
        let [fits, exact] =
            [(Conversion::Fits, self.bool), (Conversion::Exact, to)].map(|(conversion, ty)| {
                let value = self.push(Expr::Binding(binding), from, node);
                let expr = Expr::Convert {
                    conversion,
                    value,
                    to: target,
                };
                self.push(expr, ty, node)
            });
        self.names.leave(scope);
        let some = self.variant_of(option, PRESENT, Some(exact), node);
        let none = self.variant_of(option, ABSENT, None, node);
        let expr = Expr::If {
            cond: fits,
            then: some,
            otherwise: Some(none),
        };
        let tail = self.push(expr, option.ty, node);
        let mark = self.walk.stack.len();
        self.walk.stack.push(bound);
        let stmts = self.take_list(mark);
        let block = Expr::Block {
            stmts,
            tail: Some(tail),
        };
        self.push(block, option.ty, node)
    }

    /// `receiver.function(args)` of a number `receiver` of the type `ty`, which has the function.
    pub(super) fn value_call(
        &mut self,
        function: ValueFunction,
        receiver: ExprId,
        ty: TyId,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        let value = self.taken(receiver);
        let count = match function {
            ValueFunction::Wrapping(_) => 1,
            ValueFunction::Count(_) | ValueFunction::Float(_) => 0,
            ValueFunction::MulAdd => 2,
        };
        if !self.has_args(args, count, node) {
            return self.error_expr(node);
        }
        let expr = match function {
            ValueFunction::Wrapping(op) => Expr::Binary {
                op,
                lhs: value,
                rhs: self.arg(args, 0, Expect::Type(ty)),
            },
            ValueFunction::Count(op) => return self.bit_count(op, value, ty, node),
            ValueFunction::Float(op) => Expr::Unary { op, operand: value },
            ValueFunction::MulAdd => {
                let by = self.arg(args, 0, Expect::Type(ty));
                Expr::MulAdd([value, by, self.arg(args, 1, Expect::Type(ty))])
            }
        };
        self.push(expr, ty, node)
    }

    /// A count of the bits of an integer of the type `ty`, as a `u32`: of its bits as a number with
    /// no sign, in whose type each count is, as a type of `n` bits holds `n`.
    fn bit_count(&mut self, op: UnOp, value: ExprId, ty: TyId, node: NodeId) -> ExprId {
        let int = match self.kind(ty) {
            TyKind::Int(int) => int,
            // A number whose type nothing states yet is reported here, and is the error from here on.
            TyKind::Infer(var) => {
                let at = self.names.at(self.node(value));
                self.names
                    .error(SemaError::Check(CheckError::LiteralWithoutType { at }));
                self.body.infer.bind(var, self.error);
                return self.error_expr(node);
            }
            _ => unreachable!("an integer has the function"),
        };
        let unsigned = int.unsigned();
        let bits = self.low_bits(value, int, unsigned, node);
        let ty = self.names.intern(TyKind::Int(unsigned));
        let count = self.push(Expr::Unary { op, operand: bits }, ty, node);
        self.low_bits(count, unsigned, IntType::U32, node)
    }

    /// The low bits of `value`, of the type `from`, as one of the type `to`.
    fn low_bits(&mut self, value: ExprId, from: IntType, to: IntType, node: NodeId) -> ExprId {
        if from == to {
            return value;
        }
        let ty = self.names.intern(TyKind::Int(to));
        let expr = Expr::Convert {
            conversion: Conversion::Wrapping,
            value,
            to: ConvertTy::Number(NumberType::Int(to)),
        };
        self.push(expr, ty, node)
    }

    /// The one argument of `args`, checked as `expect` says; `None` where it is not one, which is
    /// reported.
    fn one_arg(&mut self, args: NodeList, expect: Expect, node: NodeId) -> Option<ExprId> {
        self.has_args(args, 1, node)
            .then(|| self.arg(args, 0, expect))
    }

    /// Whether `args` are as many as `expected`. Other ones are reported, and checked alone.
    fn has_args(&mut self, args: NodeList, expected: u32, node: NodeId) -> bool {
        let is_right = args.len() == expected;
        if !is_right {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Check(CheckError::ArgumentCount {
                    expected,
                    found: args.len(),
                    at,
                }));
            self.arguments_alone(args);
        }
        is_right
    }

    /// An argument, written with no name, checked as `expect` says.
    fn arg(&mut self, args: NodeList, nth: u32, expect: Expect) -> ExprId {
        let arg = self.names.nth(args, nth);
        let arg = match self.names.node(arg) {
            Node::Labeled { value, .. } => {
                let at = self.names.at(arg);
                self.names
                    .error(SemaError::Check(CheckError::LabeledArgument { at }));
                value
            }
            _ => arg,
        };
        self.expr(arg, expect)
    }
}
