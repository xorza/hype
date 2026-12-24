//! What a body does with what is read of a type as it is compiled: loops over its fields, and
//! values and fields read by them.

use syntax::{IntType, Node, NodeId, NodeList, TokenId};

use crate::check::flow::LoopFrame;
use crate::check::{Checker, Expect, FieldName, FieldsOf};
use crate::hir::{BindingId, Expr, ExprId};
use crate::program::error::SemaError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::resolve_error::Expected;
use crate::program::module::ModuleId;
use crate::program::reflected::{FieldsIn, Reflected};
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
            Reflected::Index(index) => self.counted(index, node),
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

    /// `count` as a `usize`, a constant written at `node`.
    fn counted(&mut self, count: u32, node: NodeId) -> ExprId {
        let ty = self.names.intern(TyKind::Int(IntType::Usize));
        let value = Value::int(IntType::Usize, u64::from(count), false).expect("a `u32` fits");
        self.constant(value, ty, node)
    }

    /// `base.len()`, where `base` is the fields or the variants of a type: how many there are.
    pub(super) fn reflected_len(
        &mut self,
        base: NodeId,
        name: TokenId,
        args: NodeList,
        node: NodeId,
    ) -> Option<ExprId> {
        if self.names.token_text(name) != "len" || !args.is_empty() {
            return None;
        }
        let count = match self.names.reflected(base)? {
            Ok(of) => self.names.reflected_len(of)?,
            Err(reported) => Err(reported),
        };
        Some(match count {
            Ok(count) => self.counted(count, node),
            Err(Reported(())) => self.error_expr(node),
        })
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
        let mark = self.walk.stack.len();
        let unrolled = self.each_turn(pattern, iterable, |checker| {
            let turn = checker.expr(body, Expect::Discard);
            checker.walk.stack.push(turn);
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
        let turns = self
            .names
            .turns(pattern, iterable, &mut self.body.turn_count);
        let Turns { name, first, count } = turns?;
        for nth in 0..count {
            let scope = self.names.locals_mark();
            let field = Local::Reflected(first.at_turn(nth));
            self.names.declare_local(name, field);
            self.flow.loops.push(LoopFrame::Unrolled);
            turn(self);
            self.flow.loops.pop();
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
    /// reference and `Box` on the way to a value of the type. The description of a field shows
    /// what it is, and opens nothing: one private to another module is the error here that it is
    /// by its name.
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
        let (fields, nth) = match self.names.reflected(self.names.nth(args, 0))? {
            Ok(Reflected::Field { of, nth }) => (of, nth),
            Ok(_) => return None,
            Err(Reported(())) => {
                self.place(base, Expect::None);
                return Some(self.error_expr(node));
            }
        };
        if let Some((of, first)) = self.payload(base) {
            if of == fields {
                return Some(self.payload_part(of, first, nth, node));
            }
            let at = self.names.at(node);
            self.names
                .error(SemaError::Comptime(ComptimeError::GetOfOther {
                    of: fields,
                    found: of,
                    at,
                }));
            return Some(self.error_expr(node));
        }
        let mut base = self.place(base, Expect::None);
        loop {
            base = self.through_references(base);
            if FieldsIn::Type(self.ty(base)) == fields {
                break;
            }
            let Some(value) = self.box_get(base) else {
                break;
            };
            base = value;
        }
        let found = self.known(self.body.tys[base], self.node(base));
        if found == self.error {
            return Some(self.error_expr(node));
        }
        if FieldsIn::Type(found) != fields {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Comptime(ComptimeError::GetOfOther {
                    of: fields,
                    found: FieldsIn::Type(found),
                    at,
                }));
            return Some(self.error_expr(node));
        }
        let ty = if let TyKind::Adt { def, args } = self.kind(found) {
            self.struct_fields(def, args, node).and_then(|of| {
                let name = FieldName {
                    symbol: self.names.program.field(found, nth).name,
                    at: self.names.at(node),
                    is_written: false,
                };
                self.field_visible_ty(of, nth, name)
            })
        } else {
            Ok(self.names.field_type(fields, nth))
        };
        Some(match ty {
            Ok(ty) => self.push(Expr::Field { base, field: nth }, ty, node),
            Err(Reported(())) => self.error_expr(node),
        })
    }

    /// The variant that the name at `node` stands for, a loop's or a `comptime` binding's: its
    /// enum and its position.
    pub(super) fn variant_of_name(&mut self, node: NodeId) -> Option<(TyId, u32)> {
        match self.local_at(node)? {
            Local::Reflected(Reflected::Variant { of, nth }) => Some((of, nth)),
            _ => None,
        }
    }

    /// The variant all of whose fields the name at `node` stands for, and the first of their
    /// bindings.
    fn payload(&mut self, node: NodeId) -> Option<(FieldsIn, BindingId)> {
        match self.local_at(node)? {
            Local::Payload { of, first } => Some((of, first)),
            _ => None,
        }
    }

    fn local_at(&mut self, node: NodeId) -> Option<Local> {
        let Node::Name = self.names.node(node) else {
            return None;
        };
        let name = self.names.symbol(self.names.first_token(node));
        self.names.local(name)
    }

    /// The field at the position `nth` of the variant `of`, whose fields the bindings from
    /// `first` on hold: through the reference where the pattern bound one to it.
    fn payload_part(&mut self, of: FieldsIn, first: BindingId, nth: u32, node: NodeId) -> ExprId {
        let ty = self.names.field_type(of, nth);
        let binding = BindingId::new(first.index() + nth);
        self.capture(binding, node);
        let bound = self.body.bindings[binding].ty;
        let value = self.push(Expr::Binding(binding), bound, node);
        if bound == ty || bound == self.error {
            value
        } else {
            self.push(Expr::Deref(value), ty, node)
        }
    }

    /// `a.field(name)`, where `a` stands for all that a variant holds.
    pub(super) fn payload_field(
        &mut self,
        base: NodeId,
        name: TokenId,
        args: NodeList,
        node: NodeId,
    ) -> Option<ExprId> {
        if self.names.token_text(name) != "field" || args.len() != 1 {
            return None;
        }
        let (of, first) = self.payload(base)?;
        let FieldsIn::Variant { of: ty, nth } = of else {
            unreachable!("a pattern binds all that a variant holds");
        };
        let fields = FieldsOf::Variant { ty, variant: nth };
        let found = self
            .known_field_name(self.names.nth(args, 0))
            .and_then(|name| self.field_position(fields, name));
        Some(match found {
            Ok(nth) => self.payload_part(of, first, nth, node),
            Err(Reported(())) => self.error_expr(node),
        })
    }

    /// The module whose sight the body being checked has of the fields of a type, which `is_of`
    /// tells.
    pub(super) fn seeing_module(&self, is_of: impl FnOnce(TyId) -> bool) -> ModuleId {
        let body = self.body.function.expect("a body is being checked");
        match self.names.program.sees_as_impl(body) {
            Some((ty, module)) if is_of(ty) => module,
            _ => self.names.module(),
        }
    }

    /// `base.field(name)`: the field of the name `name` is, which is known as the program is
    /// compiled.
    pub(super) fn field_by_name(&mut self, base: ExprId, name: NodeId, node: NodeId) -> ExprId {
        match self.known_field_name(name) {
            Ok(name) => self.field_of(base, name, node),
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// The name of a field that the value written at `name` is, as the program is compiled.
    fn known_field_name(&mut self, name: NodeId) -> Result<FieldName, Reported> {
        let value = self.expr(name, Expect::Type(self.text_ref));
        if self.body.tys[value] == self.error {
            return Err(Reported(()));
        }
        let at = self.names.at(name);
        if let Expr::Literal(value) = self.body.exprs[value]
            && let Value::Str(symbol) = self.names.program.types.values[value]
        {
            return Ok(FieldName {
                symbol,
                at,
                is_written: false,
            });
        }
        Err(self
            .names
            .error(SemaError::Comptime(ComptimeError::FieldNameUnknown { at })))
    }
}
