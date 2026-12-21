//! The numbers' own functions, which `DESIGN.md`'s Numbers section names and no library
//! declares: `T.from(x)`, `T.wrapping_from(x)` and `T.checked_from(x)`, and
//! `x.wrapping_add(y)`, `x.wrapping_sub(y)` and `x.wrapping_mul(y)`.

use hype_syntax::{Mutability, Node, NodeId, NodeList, NumberType, TokenId};

use crate::check::Checker;
use crate::check::Expect;
use crate::check::fallible::{ABSENT, PRESENT};
use crate::hir::{Expr, ExprId, Pat};
use crate::program::error::{LangUse, NumberFunction, SemaError};
use crate::program::lang::LangItem;
use crate::program::ty::{Arg, TyId, TyKind, VarKind};
use crate::value::bin_op::BinOp;
use crate::value::conversion::Conversion;

/// The operator of `x.name(y)` that wraps, where `name` names one.
pub(super) fn wrapping_op(name: &str) -> Option<BinOp> {
    Some(match name {
        "wrapping_add" => BinOp::AddWrapping,
        "wrapping_sub" => BinOp::SubWrapping,
        "wrapping_mul" => BinOp::MulWrapping,
        _ => return None,
    })
}

impl Checker<'_> {
    /// The number type `ty` is, where it is one.
    fn number_type(&self, ty: TyId) -> Option<NumberType> {
        match self.kind(ty) {
            TyKind::Int(ty) => Some(NumberType::Int(ty)),
            TyKind::Float(ty) => Some(NumberType::Float(ty)),
            _ => None,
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

    /// `T.function(value)` of the number type `to`, written at `owner`, the function named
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
        let target = self
            .number_type(to)
            .expect("a number type is named before the dot");
        let Some(value) = self.one_arg(args, Expect::None, node) else {
            return self.error_expr(node);
        };
        let from = self.ty(value);
        let from = self.resolved(from);
        let is_float = |checker: &Self, ty: TyId| match checker.kind(ty) {
            TyKind::Float(_) => true,
            TyKind::Infer(var) => var.kind == VarKind::Float,
            _ => false,
        };
        if !self.is_integer(from) && !is_float(self, from) {
            if !matches!(self.kind(from), TyKind::Error | TyKind::Never) {
                let at = self.names.at(self.node(value));
                let ty = from;
                self.names
                    .error(SemaError::ConvertedNotNumber { function, ty, at });
            }
            return self.error_expr(node);
        }
        let conversion = match function {
            NumberFunction::From => Conversion::Exact,
            NumberFunction::WrappingFrom => {
                let float = [(to, owner), (from, self.node(value))]
                    .into_iter()
                    .find(|&(ty, _)| is_float(self, ty));
                if let Some((ty, at)) = float {
                    let at = self.names.at(at);
                    self.names.error(SemaError::WrappingFloat { ty, at });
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
        let target = self.number_type(to).expect("checked by the caller");
        let at = self.names.at(node);
        let option = self.names.lang_def(LangItem::Option, LangUse::Checked, at);
        let option = option.ok().and_then(|def| {
            let args = self.names.program.args.intern(&[Arg::Ty(to)]);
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
        let mark = self.stack.len();
        self.stack.push(bound);
        let stmts = self.take_list(mark);
        let block = Expr::Block {
            stmts,
            tail: Some(tail),
        };
        self.push(block, option.ty, node)
    }

    /// `receiver.name(args)` that wraps, `op`, of an integer `receiver` of the type `ty`.
    pub(super) fn wrapping(
        &mut self,
        op: BinOp,
        receiver: ExprId,
        ty: TyId,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        let lhs = self.taken(receiver);
        let Some(rhs) = self.one_arg(args, Expect::Type(ty), node) else {
            return self.error_expr(node);
        };
        self.push(Expr::Binary { op, lhs, rhs }, ty, node)
    }

    /// The one argument of `args`, written with no name, checked as `expect` says; `None`
    /// where it is not one, which is reported.
    fn one_arg(&mut self, args: NodeList, expect: Expect, node: NodeId) -> Option<ExprId> {
        if args.len() != 1 {
            let at = self.names.at(node);
            self.names.error(SemaError::ArgumentCount {
                expected: 1,
                found: args.len(),
                at,
            });
            self.arguments_alone(args);
            return None;
        }
        let arg = self.names.nth(args, 0);
        let arg = match self.names.node(arg) {
            Node::Labeled { value, .. } => {
                let at = self.names.at(arg);
                self.names.error(SemaError::LabeledArgument { at });
                value
            }
            _ => arg,
        };
        Some(self.expr(arg, expect))
    }
}

/// The function of a number type that `name` names, where it names one.
pub(super) fn number_function(name: &str) -> Option<NumberFunction> {
    Some(match name {
        "from" => NumberFunction::From,
        "wrapping_from" => NumberFunction::WrappingFrom,
        "checked_from" => NumberFunction::CheckedFrom,
        _ => return None,
    })
}
