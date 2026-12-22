//! The numbers' own functions, which `DESIGN.md`'s Numbers section names and no library
//! declares: `T.from(x)`, `T.wrapping_from(x)` and `T.checked_from(x)`, two of which `char` has
//! as well, and `x.wrapping_add(y)`, `x.wrapping_sub(y)` and `x.wrapping_mul(y)`.

use hype_syntax::{Mutability, Node, NodeId, NodeList, NumberType, TokenId};

use crate::check::Checker;
use crate::check::Expect;
use crate::check::fallible::{ABSENT, PRESENT};
use crate::hir::{Expr, ExprId, Pat};
use crate::program::error::{LangUse, NumberFunction, SemaError};
use crate::program::lang::LangItem;
use crate::program::ty::{Arg, TyId, TyKind, VarKind};
use crate::value::bin_op::BinOp;
use crate::value::conversion::{Conversion, ConvertTy};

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
        let is_float = |checker: &Self, ty: TyId| match checker.kind(ty) {
            TyKind::Float(_) => true,
            TyKind::Infer(var) => var.kind == VarKind::Float,
            _ => false,
        };
        let is_integer = self.is_integer(from);
        let to_number = target == ConvertTy::Number(ConvertTy::Char.number());
        let is_taken = match (target, self.kind(from)) {
            (ConvertTy::Char, _) => is_integer,
            (_, TyKind::Char) => to_number && function == NumberFunction::From,
            _ => is_integer || is_float(self, from),
        };
        if !is_taken {
            let ty = from;
            let at = self.names.at(self.node(value));
            let error = match (target, self.kind(from)) {
                (_, TyKind::Error | TyKind::Never) => return self.error_expr(node),
                (ConvertTy::Char, _) => SemaError::CharNotOfInteger { ty, at },
                (_, TyKind::Char) => SemaError::ConvertedChar { at },
                _ => SemaError::ConvertedNotNumber { function, ty, at },
            };
            self.names.error(error);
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
        let target = self.convert_ty(to);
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
