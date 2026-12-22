//! What a body does with what is read of a type as it is compiled: loops over its fields, and
//! values and fields read by them.

use hype_syntax::{Mutability, Node, NodeId, NodeList, TokenId, Visibility};

use crate::check::{Checker, Expect, FieldName, LoopFrame};
use crate::hir::{Borrow, Expr, ExprId};
use crate::program::error::{Expected, SemaError};
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::ty::{TyId, TyKind};
use crate::resolve::Local;
use crate::value::Value;

impl Checker<'_> {
    /// What is read of a type, written at `node` where a value is.
    pub(super) fn reflected_value(&mut self, reflected: Reflected, node: NodeId) -> ExprId {
        match reflected {
            Reflected::Text(text) => self.constant(Value::Str(text), self.text_ref, node),
            Reflected::Bool(holds) => self.constant(Value::Bool(holds), self.bool, node),
            Reflected::Type(_)
            | Reflected::Fields(_)
            | Reflected::Field { .. }
            | Reflected::Variants(_)
            | Reflected::Variant { .. } => {
                self.expected(Expected::Value, node);
                self.error_expr(node)
            }
        }
    }

    /// `comptime for name in iterable { … }`, at `node`: its body once for each field or
    /// variant, one after another, each checked by itself with what the name stands for.
    pub(super) fn comptime_for(
        &mut self,
        pattern: NodeId,
        iterable: NodeId,
        body: NodeId,
        node: NodeId,
    ) -> ExprId {
        let turns = match self.names.reflected(iterable) {
            Some(Ok(Reflected::Fields(of))) => {
                let count = self.names.reflected_field_count(of);
                count.map(|count| (count, Reflected::Field { of, nth: 0 }))
            }
            Some(Ok(Reflected::Variants(of))) => {
                let count = self.names.reflected_variant_count(of);
                count.map(|count| (count, Reflected::Variant { of, nth: 0 }))
            }
            Some(Err(reported)) => Err(reported),
            Some(Ok(_)) | None => {
                let at = self.names.at(iterable);
                Err(self.names.error(SemaError::ComptimeFor { at }))
            }
        };
        let Ok((count, first)) = turns else {
            return self.error_expr(node);
        };
        if self.names.node(pattern) != Node::Name {
            return self.unsupported(pattern);
        }
        let name = self.names.first_token(pattern);
        if self.names.declarable(name).is_err() {
            return self.error_expr(node);
        }
        let max = self.names.program.limits.turn_count_max;
        self.turn_count = self.turn_count.saturating_add(count);
        if self.turn_count > max {
            let at = self.names.at(iterable);
            self.names.error(SemaError::TooManyTurns { max, at });
            return self.error_expr(node);
        }
        let symbol = self.names.symbol(name);
        let mark = self.stack.len();
        for turn in 0..count {
            let reflected = match first {
                Reflected::Field { of, .. } => Reflected::Field { of, nth: turn },
                Reflected::Variant { of, .. } => Reflected::Variant { of, nth: turn },
                _ => unreachable!("made above as one of the two"),
            };
            let scope = self.names.locals_mark();
            self.names
                .declare_local(symbol, Local::Reflected(reflected));
            self.loops.push(LoopFrame::Unrolled);
            let turn = self.expr(body, Expect::Discard);
            self.loops.pop();
            self.names.leave(scope);
            self.stack.push(turn);
        }
        let stmts = self.take_list(mark);
        self.push(Expr::Block { stmts, tail: None }, self.unit, node)
    }

    /// `base.get(f)`, where `f` is a field of a type: the field of `base`, through every
    /// reference and `Box` on the way to a value of the type. One its struct's module keeps to
    /// itself is read alone, as if behind a `&`.
    pub(super) fn get(
        &mut self,
        base: NodeId,
        name: TokenId,
        args: NodeList,
        node: NodeId,
    ) -> Option<ExprId> {
        if self.names.token_text(name) != "get" || args.len() != 1 {
            return None;
        }
        let (of, nth) = match self.names.reflected(self.names.nth(args, 0))? {
            Ok(Reflected::Field { of, nth }) => (of, nth),
            Ok(_) => return None,
            Err(Reported(())) => {
                self.place(base, Expect::None);
                return Some(self.error_expr(node));
            }
        };
        let mut base = self.place(base, Expect::None);
        loop {
            base = self.through_references(base);
            if self.ty(base) == of {
                break;
            }
            let Some(value) = self.box_get(base) else {
                break;
            };
            base = value;
        }
        let found = self.known(self.tys[base], self.node(base));
        if found == self.error {
            return Some(self.error_expr(node));
        }
        if found != of {
            let at = self.names.at(node);
            self.names.error(SemaError::GetOfOther { of, found, at });
            return Some(self.error_expr(node));
        }
        let ty = self.names.field_type(of, nth);
        if ty == self.error {
            return Some(self.error_expr(node));
        }
        let field = self.push(Expr::Field { base, field: nth }, ty, node);
        if self.sees_field(of, nth) {
            return Some(field);
        }
        let reference = self.names.reference(Mutability::Shared, ty);
        let borrow = Borrow::Shared;
        let place = field;
        let lent = self.push(Expr::Ref { borrow, place }, reference, node);
        Some(self.push(Expr::Deref(lent), ty, node))
    }

    /// Whether the module being checked may name the field at the position `nth` of `of`, a
    /// struct or a tuple.
    fn sees_field(&self, of: TyId, nth: u32) -> bool {
        let program = &*self.names.program;
        match self.kind(of) {
            TyKind::Adt { def, .. } => {
                program.field(of, nth).visibility == Visibility::Public
                    || program.defs[def].module == self.names.module()
            }
            _ => true,
        }
    }

    /// `base.field(name)`: the field of the name `name` is, which is known as the program is
    /// compiled.
    pub(super) fn field_by_name(&mut self, base: ExprId, name: NodeId, node: NodeId) -> ExprId {
        let value = self.expr(name, Expect::Type(self.text_ref));
        if self.tys[value] == self.error {
            return self.error_expr(node);
        }
        let at = self.names.at(name);
        if let Expr::Literal(value) = self.exprs[value]
            && let Value::Str(symbol) = self.names.program.values[value]
        {
            return self.field_of(base, FieldName { symbol, at }, node);
        }
        self.names.error(SemaError::FieldNameUnknown { at });
        self.error_expr(node)
    }
}
