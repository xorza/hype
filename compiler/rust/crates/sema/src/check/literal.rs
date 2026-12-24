//! Literals, and the types a statement settles for them.

use core::mem;

use collections::index;
use syntax::{Node, NodeId, NodeList, NumberLiteral, NumberType, Signedness};

use crate::check::body_tables::Inferred;
use crate::check::walk::Literal;
use crate::check::{Checker, Expect, Marks};
use crate::hir::{Expr, ExprId};
use crate::program::error::SemaError;
use crate::program::error::check_error::CheckError;
use crate::program::reported::Reported;
use crate::program::ty::{Arg, TyId, TyKind, VarKind};
use crate::value::Value;

impl Checker<'_> {
    pub(super) fn constant(&mut self, value: Value, ty: TyId, node: NodeId) -> ExprId {
        let value = self.names.program.types.values.intern(value);
        self.push(Expr::Literal(value), ty, node)
    }

    /// A string literal, a `&Str` to its text. One with a substitution is a `Fmt`, and so is
    /// any where its place states one.
    pub(super) fn string(&mut self, pieces: NodeList, node: NodeId, expect: Expect) -> ExprId {
        self.text.clear();
        if self.is_fmt_expected(expect) {
            return self.fmt(pieces, node);
        }
        for nth in 0..pieces.len() {
            let piece = self.names.nth(pieces, nth);
            if let Node::Subst { .. } = self.names.node(piece) {
                return self.fmt(pieces, node);
            }
            let token = self.names.first_token(piece);
            self.names.push_text(token, &mut self.text);
        }
        let text = self.names.program.symbols.intern(&self.text);
        self.constant(Value::Str(text), self.text_ref, node)
    }

    pub(super) fn char(&mut self, node: NodeId) -> ExprId {
        self.text.clear();
        let token = self.names.first_token(node);
        self.names.push_text(token, &mut self.text);
        let value = self.text.chars().next();
        let value = Value::Char(value.expect("a tree with no error holds whole literals"));
        let ty = self.names.intern(TyKind::Char);
        self.constant(value, ty, node)
    }

    /// A number literal, written at `literal`, with `-` before it where `is_negative`: its
    /// type now, and its value when the statement ends.
    pub(super) fn literal(
        &mut self,
        node: NodeId,
        literal: NodeId,
        is_negative: bool,
        expect: Expect,
    ) -> ExprId {
        let number = self.number(literal);
        let ty = match number.suffix() {
            Some(NumberType::Int(ty)) => self.names.intern(TyKind::Int(ty)),
            Some(NumberType::Float(ty)) => self.names.intern(TyKind::Float(ty)),
            None => {
                let kind = if number.has_point_or_exponent() {
                    VarKind::Float
                } else {
                    VarKind::Int
                };
                let stated = expect.ty().map(|ty| self.resolved(ty));
                match (kind, stated.map(|ty| (ty, self.kind(ty)))) {
                    (VarKind::Int, Some((ty, TyKind::Int(_))))
                    | (VarKind::Float, Some((ty, TyKind::Float(_)))) => ty,
                    _ => self.body.infer.fresh(kind, &mut self.names.program.types),
                }
            }
        };
        // The value until the statement ends; an assignment to it is one to a value.
        let expr = self.constant(Value::Unit, ty, node);
        self.walk.literals.push(Literal {
            expr,
            node: literal,
            is_negative,
        });
        expr
    }

    fn number(&self, literal: NodeId) -> NumberLiteral<'_> {
        let text = self.names.token_text(self.names.first_token(literal));
        NumberLiteral::read(text).expect("a tree with no error holds well-formed numbers")
    }

    pub(super) const fn marks(&self) -> Marks {
        Marks {
            literals: self.walk.literals.len(),
            negations: self.walk.negations.len(),
        }
    }

    /// Ends a statement that began at `marks`: each of its literals has its type by now, or
    /// is reported, and has its value read.
    pub(super) fn settle(&mut self, marks: Marks) {
        for nth in marks.literals..self.walk.literals.len() {
            let Literal {
                expr,
                node,
                is_negative,
            } = self.walk.literals[nth];
            let ty = self.ty(expr);
            let value = match self.kind(ty) {
                TyKind::Int(ty) => self
                    .number(node)
                    .int_value()
                    .and_then(|magnitude| Value::int(ty, magnitude, is_negative))
                    .ok_or(NumberType::Int(ty)),
                TyKind::Float(ty) => {
                    let mut decimal = mem::take(&mut self.text);
                    decimal.clear();
                    self.number(node).push_decimal(&mut decimal);
                    let value = Value::float(ty, &decimal, is_negative);
                    self.text = decimal;
                    value.ok_or(NumberType::Float(ty))
                }
                TyKind::Infer(var) => {
                    let at = self.names.at(self.node(expr));
                    self.names
                        .error(SemaError::Check(CheckError::LiteralWithoutType { at }));
                    self.body.infer.bind(var, self.error);
                    self.body.exprs[expr] = Expr::Error;
                    continue;
                }
                TyKind::Error => {
                    self.body.exprs[expr] = Expr::Error;
                    continue;
                }
                other => unreachable!("a literal is no {other:?}"),
            };
            self.body.exprs[expr] = match value {
                Ok(value) => Expr::Literal(self.names.program.types.values.intern(value)),
                Err(ty) => {
                    let at = self.names.at(self.node(expr));
                    self.names
                        .error(SemaError::Check(CheckError::LiteralOutOfRange { ty, at }));
                    Expr::Error
                }
            };
        }
        self.walk.literals.truncate(marks.literals);

        for nth in marks.negations..self.walk.negations.len() {
            let operand = self.walk.negations[nth];
            let ty = self.ty(operand);
            if let TyKind::Int(int) = self.kind(ty)
                && int.signedness() == Signedness::Unsigned
            {
                let at = self.names.at(self.node(operand));
                self.names
                    .error(SemaError::Check(CheckError::Operand { ty, at }));
            }
        }
        self.walk.negations.truncate(marks.negations);
    }

    /// Ends the body: each generic argument it left out is stated by now, or is reported,
    /// and is held to its parameter's marks.
    pub(super) fn settle_inferred(&mut self) {
        for nth in 0..self.body.inferred.len() {
            let Inferred { def, args, node } = self.body.inferred[nth];
            let start = self.names.program.generics[def].start;
            for position in 0..self.names.program.types.args[args].len() {
                let is_free = match self.names.program.types.args[args][position] {
                    Arg::Ty(ty) => {
                        let ty = self.body.infer.resolve(&self.names.program.types, ty);
                        match self.kind(ty) {
                            TyKind::Infer(var) if var.kind == VarKind::Any => {
                                self.body.infer.bind(var, self.error);
                                true
                            }
                            _ => false,
                        }
                    }
                    Arg::Value(value) => {
                        let values = &self.names.program.types.values;
                        match self
                            .body
                            .infer
                            .resolve_value(values, value)
                            .map(|value| values[value])
                        {
                            Ok(Value::Infer { index, .. }) => {
                                self.body.infer.bind_value(index, Err(Reported(())));
                                true
                            }
                            _ => false,
                        }
                    }
                };
                if is_free {
                    let slot = index::to_usize(start) + position;
                    let name = self.names.program.generic_params[slot].name;
                    let at = self.names.at(node);
                    self.names
                        .error(SemaError::Check(CheckError::CannotInfer { name, at }));
                }
            }
        }
        self.body.inferred.clear();
        // One left free is the error by now.
        for nth in 0..self.body.held.len() {
            let mut held = self.body.held[nth];
            held.ty = self.resolved(held.ty);
            self.names.marked_arg(held);
        }
        self.body.held.clear();
    }
}
