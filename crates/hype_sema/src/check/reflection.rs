//! What a body does with what is read of a type as it is compiled: loops over its fields, and
//! values and fields read by them.

use hype_syntax::{Mutability, Node, NodeId, NodeList, TokenId, Visibility};

use crate::check::{Checker, Expect, FieldName, LoopFrame};
use crate::hir::{Borrow, Expr, ExprId};
use crate::program::def::DefId;
use crate::program::error::{Expected, SemaError};
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::ty::{TyId, TyKind};
use crate::resolve::Local;
use crate::resolve::reflection::Turns;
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
        let mark = self.stack.len();
        let unrolled = self.each_turn(pattern, iterable, |checker| {
            let turn = checker.expr(body, Expect::Discard);
            checker.stack.push(turn);
        });
        if unrolled.is_err() {
            return self.error_expr(node);
        }
        let stmts = self.take_list(mark);
        self.push(Expr::Block { stmts, tail: None }, self.unit, node)
    }

    /// Runs `turn` once for each field or variant of `iterable`, in their order, where the name
    /// at `pattern` stands for it.
    pub(super) fn each_turn(
        &mut self,
        pattern: NodeId,
        iterable: NodeId,
        mut turn: impl FnMut(&mut Self),
    ) -> Result<(), Reported> {
        let turns = self.names.turns(pattern, iterable, &mut self.turn_count);
        let Turns { name, first, count } = turns?;
        for nth in 0..count {
            let scope = self.names.locals_mark();
            let field = Local::Reflected(first.at_turn(nth));
            self.names.declare_local(name, field);
            self.loops.push(LoopFrame::Unrolled);
            turn(self);
            self.loops.pop();
            self.names.leave(scope);
        }
        Ok(())
    }

    /// Whether `inner`, after a `comptime`, holds the fields of a value: no expression.
    pub(super) fn holds_fields(&self, inner: NodeId) -> bool {
        match self.names.node(inner) {
            Node::If { then: body, .. } | Node::For { body, .. } => {
                matches!(self.names.node(body), Node::Fields { .. })
            }
            _ => false,
        }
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
                    || self.sees_private(def, |ty| ty == of)
            }
            _ => true,
        }
    }

    /// Whether the body being checked may name what the struct `def` keeps to its module, of a
    /// value of the type that `is_of` tells.
    pub(super) fn sees_private(&self, def: DefId, is_of: impl FnOnce(TyId) -> bool) -> bool {
        let program = &*self.names.program;
        let declared = program.defs[def].module;
        let body = self.function.expect("a body is being checked");
        match program.sees_as_impl(body) {
            Some((ty, module)) if is_of(ty) => module == declared,
            _ => self.names.module() == declared,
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
