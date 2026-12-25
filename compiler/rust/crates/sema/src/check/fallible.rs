//! The forms of `DESIGN.md`'s Errors section: a value wrapped where a function returns an
//! `Option` or a `Result`, `fail`, `?`, `else` and `catch`. Each that takes a value
//! apart is a `match` of the library's enum in `Hir`, as rustc lowers `?` to one in its HIR
//! ([`MatchSource::TryDesugar`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_hir/hir/enum.MatchSource.html)),
//! so no later stage knows them.

use collections::IdList;
use source::Location;
use syntax::{Mutability, Node, NodeId, TokenId, TokenKind};

use crate::check::body_tables::Question;
use crate::check::{Checker, Expect, FieldsOf, Use};
use crate::hir::{BindingId, Borrow, Expr, ExprId, Pat, PatId};
use crate::program::error::SemaError;
use crate::program::error::check_error::{CheckError, FallibleForm};
use crate::program::error::lang_error::LangUse;
use crate::program::lang::LangItem;
use crate::program::ty::{Arg, DynTy, TyId, TyKind, VarKind};
use crate::value::{Value, ValueId};

/// The variant of the library's `Option` and `Result` that holds the value: `Some`, `Ok`.
pub(super) const PRESENT: u32 = 0;

/// The one that holds none: `None`, or `Err` with the error.
pub(super) const ABSENT: u32 = 1;

/// A type that is the library's `Option` or `Result`, as the forms that take one apart read
/// it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Fallible {
    pub(super) item: LangItem,
    pub(super) ty: TyId,
    /// `T`, what `Some` and `Ok` hold.
    pub(super) value: TyId,
    /// `E`, what `Err` holds; `None` for an `Option`.
    error: Option<TyId>,
}

/// What the variant that holds no value is matched with, and what its arm does.
#[derive(Debug, Clone, Copy)]
enum Absent {
    /// The arm leaves the function with this, of its result's type: `?`.
    Returned(Fallible),
    /// The arm is the value of the expression at this node, checked to the value's type:
    /// `else`'s.
    Otherwise(NodeId),
    /// `catch e { … }`: the error bound by the name at the token, or dropped where there is
    /// none, and the handler.
    Caught {
        name: Option<TokenId>,
        handler: NodeId,
    },
}

impl Checker<'_> {
    /// The library's `Option` or `Result` that `ty` is, where it is one: of the shape the
    /// compiler knows, as one of another shape is reported.
    pub(super) fn fallible(&mut self, ty: TyId) -> Option<Fallible> {
        let ty = self.resolved(ty);
        let TyKind::Adt { def, .. } = self.kind(ty) else {
            return None;
        };
        let item = self.names.program.lang.item_of(def)?;
        if !matches!(item, LangItem::Option | LangItem::Result) {
            return None;
        }
        let variants = self.names.enum_variants(def).ok()?;
        if variants.end - variants.start != 2 {
            return None;
        }
        let value = self.positional_field(FieldsOf::Variant {
            ty,
            variant: PRESENT,
        })?;
        let error = match item {
            LangItem::Result => Some(self.positional_field(FieldsOf::Variant {
                ty,
                variant: ABSENT,
            })?),
            _ if self.has_fields(def, ABSENT) => return None,
            _ => None,
        };
        Some(Fallible {
            item,
            ty,
            value,
            error,
        })
    }

    /// What the function or the closure being checked returns, as far as it is known.
    pub(super) fn returned(&mut self) -> Option<TyId> {
        let ret = self.flow.ret?;
        Some(self.resolved(ret))
    }

    /// `expr`, of the type `found`, given where the function returns `expected`, wrapped in
    /// `Some` or `Ok` where `expected` is its result's `Option` or `Result` and `found` is no
    /// such type but the value's: a value that fits the result is returned as it is, and
    /// any other wrapped once. `None` where it is not wrapped.
    pub(super) fn wrapped(&mut self, expr: ExprId, found: TyId, expected: TyId) -> Option<ExprId> {
        if Some(expected) != self.returned() {
            return None;
        }
        let fallible = self.fallible(expected)?;
        if self.is_open_assoc(found) {
            let node = self.node(expr);
            let into = self.push(self.body.exprs[expr], expected, node);
            let what = Question::Returned { value: expr, into };
            self.ask(found, self.names.at(node), what);
            return Some(into);
        }
        self.wrapped_in(expr, found, fallible)
    }

    /// As [`wrapped`](Self::wrapped), where the function returns `fallible`.
    pub(super) fn wrapped_in(
        &mut self,
        expr: ExprId,
        found: TyId,
        fallible: Fallible,
    ) -> Option<ExprId> {
        if self.could_be(found, fallible.ty) || !self.could_be(found, fallible.value) {
            return None;
        }
        let node = self.node(expr);
        if !self.fits(found, fallible.value, self.names.at(node)) {
            return None;
        }
        Some(self.variant_of(fallible, PRESENT, Some(expr), node))
    }

    /// Whether `expr`, given where the function returns `expected`, is an `Err(…)` of its
    /// result, which `fail` returns. That of a variant that a name stands for, `v(…)`, is none:
    /// which one it is depends on the enum.
    pub(super) fn is_err_returned(&mut self, expr: ExprId, expected: TyId) -> bool {
        matches!(
            self.body.exprs[expr],
            Expr::Variant {
                variant: ABSENT,
                ..
            }
        ) && Some(expected) == self.returned()
            && self
                .fallible(expected)
                .is_some_and(|ret| ret.item == LangItem::Result)
            && !self.is_of_named_variant(expr)
    }

    /// Whether `expr` is written as a call of a name that stands for a variant.
    fn is_of_named_variant(&mut self, expr: ExprId) -> bool {
        match self.names.node(self.node(expr)) {
            Node::Call { callee, .. } => self.variant_of_name(callee).is_some(),
            _ => false,
        }
    }

    /// What an operand takes from the place of an operator whose result has the operand's
    /// type: where the function returns it, what its `Option` or `Result` holds, as the
    /// result is wrapped.
    pub(super) fn operand_hint(&mut self, expect: Expect) -> Expect {
        let Some(ty) = expect.ty() else {
            return Expect::None;
        };
        if let Expect::Returned(_) = expect
            && Some(self.resolved(ty)) == self.returned()
            && let Some(fallible) = self.fallible(ty)
        {
            return Expect::Type(fallible.value);
        }
        Expect::Type(ty)
    }

    /// Whether a value of `found` could be one of `expected` once every type not known yet
    /// is: what binds no variable to answer, as [`wrapped`](Self::wrapped) asks it before
    /// [`fits`](Self::fits) binds them.
    pub(super) fn could_be(&mut self, found: TyId, expected: TyId) -> bool {
        let found = self.resolved(found);
        let expected = self.resolved(expected);
        if found == expected {
            return true;
        }
        let takes = |var: VarKind, ty: TyKind| match (var, ty) {
            (VarKind::Any, _)
            | (VarKind::Int, TyKind::Int(_))
            | (VarKind::Float, TyKind::Float(_)) => true,
            (_, TyKind::Infer(other)) => other.kind == var || other.kind == VarKind::Any,
            _ => false,
        };
        match (self.kind(found), self.kind(expected)) {
            (TyKind::Never | TyKind::Error, _) | (_, TyKind::Error) => true,
            (TyKind::Infer(var), other) | (other, TyKind::Infer(var)) => takes(var.kind, other),
            (
                TyKind::Adt { def, args },
                TyKind::Adt {
                    def: other,
                    args: other_args,
                },
            )
            | (
                TyKind::Dyn(DynTy { def, args, .. }),
                TyKind::Dyn(DynTy {
                    def: other,
                    args: other_args,
                    ..
                }),
            ) => {
                def == other
                    && (0..self.names.program.types.args[args].len()).all(|nth| {
                        let program = &*self.names.program;
                        match (
                            program.types.args[args][nth],
                            program.types.args[other_args][nth],
                        ) {
                            (Arg::Ty(a), Arg::Ty(b)) => self.could_be(a, b),
                            (Arg::Value(a), Arg::Value(b)) => {
                                a == b || self.is_inferred(a) || self.is_inferred(b)
                            }
                            _ => false,
                        }
                    })
            }
            (
                TyKind::Ref {
                    mutability,
                    pointee,
                },
                TyKind::Ref {
                    mutability: other,
                    pointee: other_pointee,
                },
            ) => mutability == other && self.could_be(pointee, other_pointee),
            _ if self.is_open_assoc(found) || self.is_open_assoc(expected) => true,
            (TyKind::Slice(elem), TyKind::Slice(other)) => self.could_be(elem, other),
            (
                TyKind::Array { elem, len },
                TyKind::Array {
                    elem: other,
                    len: other_len,
                },
            ) => {
                (len == other_len || self.is_inferred(len) || self.is_inferred(other_len))
                    && self.could_be(elem, other)
            }
            (TyKind::Tuple(fields), TyKind::Tuple(other)) => {
                let len = self.names.program.types.tuples[fields].len();
                len == self.names.program.types.tuples[other].len()
                    && (0..len).all(|nth| {
                        let program = &*self.names.program;
                        let (a, b) = (
                            program.types.tuples[fields][nth],
                            program.types.tuples[other][nth],
                        );
                        a.name == b.name && self.could_be(a.ty, b.ty)
                    })
            }
            _ => false,
        }
    }

    /// Whether a value a type holds is not known yet.
    fn is_inferred(&self, value: ValueId) -> bool {
        matches!(self.names.program.types.values[value], Value::Infer { .. })
    }

    /// A value of the variant at `variant` of `fallible`, holding `value` where the variant
    /// holds one.
    pub(super) fn variant_of(
        &mut self,
        fallible: Fallible,
        variant: u32,
        value: Option<ExprId>,
        node: NodeId,
    ) -> ExprId {
        let inits = match value {
            Some(value) => {
                let ty = self.ty(value);
                let init = self.push(Expr::Init { field: 0, value }, ty, node);
                let mark = self.walk.stack.len();
                self.walk.stack.push(init);
                self.take_list(mark)
            }
            None => IdList::default(),
        };
        self.push(Expr::Variant { variant, inits }, fallible.ty, node)
    }

    /// `fail value`: the function returns the `Err` of its `Result` that holds `value`.
    pub(super) fn fail(&mut self, value: NodeId, node: NodeId) -> ExprId {
        self.jump_from_defer(usize::MAX, self.names.first_token(node));
        let token = self.names.first_token(node);
        let Some(ret) = self.exit_result(LangItem::Result, token, |at| {
            SemaError::Check(CheckError::FailOutsideResult { at })
        }) else {
            self.expr(value, Expect::Type(self.error));
            return self.error_expr(node);
        };
        let error = ret.error.expect("a `Result` holds an error");
        let value = self.expr(value, Expect::Returned(error));
        let err = self.variant_of(ret, ABSENT, Some(value), node);
        self.push(Expr::Return(Some(err)), self.never, node)
    }

    /// `value?`: what `Some` or `Ok` holds, where the function returns the `None` or the
    /// error, an error of another type converted through `From`, as `DESIGN.md` says.
    pub(super) fn try_(&mut self, value: NodeId, node: NodeId) -> ExprId {
        let token = self.names.last_token(node);
        let Some((scrutinee, fallible)) = self.taken_apart(value, FallibleForm::Try) else {
            return self.error_expr(node);
        };
        let item = fallible.item;
        let Some(ret) = self.exit_result(item, token, |at| {
            SemaError::Check(CheckError::TryReturn { item, at })
        }) else {
            return self.error_expr(node);
        };
        self.jump_from_defer(usize::MAX, token);
        self.split(scrutinee, fallible, token, Absent::Returned(ret), node)
    }

    /// What the function or the closure being checked returns, where it is one of the library's
    /// `item`, which an exit at `token` leaves it with. Else that is reported: `other` makes the
    /// error where it is another type.
    fn exit_result(
        &mut self,
        item: LangItem,
        token: TokenId,
        other: impl FnOnce(Location) -> SemaError,
    ) -> Option<Fallible> {
        let ty = self.returned();
        let ret = ty
            .and_then(|ty| self.fallible(ty))
            .filter(|ret| ret.item == item);
        if ret.is_none() {
            let at = self.names.at_token(token);
            self.names.error(match ty.map(|ty| self.kind(ty)) {
                Some(TyKind::Infer(_)) if self.is_in_own_closure() => {
                    SemaError::Check(CheckError::OwnClosureResult { at })
                }
                Some(TyKind::Infer(_)) => SemaError::Check(CheckError::ClosureResult { at }),
                _ => other(at),
            });
        }
        ret
    }

    /// `value else otherwise`: what `Some` holds, or `otherwise`.
    pub(super) fn else_(&mut self, value: NodeId, otherwise: NodeId, node: NodeId) -> ExprId {
        let last = self.names.last_token(value);
        let token = self.names.token_after(last, TokenKind::KwElse);
        let Some((scrutinee, fallible)) = self.taken_apart(value, FallibleForm::Else) else {
            self.expr(otherwise, Expect::Type(self.error));
            return self.error_expr(node);
        };
        self.split(
            scrutinee,
            fallible,
            token,
            Absent::Otherwise(otherwise),
            node,
        )
    }

    /// `value catch name { handler }`: what `Ok` holds, or the handler's value, the error
    /// bound to `name` in it, or dropped where there is none.
    pub(super) fn catch(
        &mut self,
        value: NodeId,
        name: Option<TokenId>,
        handler: NodeId,
        node: NodeId,
    ) -> ExprId {
        let last = self.names.last_token(value);
        let token = self.names.token_after(last, TokenKind::KwCatch);
        let Some((scrutinee, fallible)) = self.taken_apart(value, FallibleForm::Catch) else {
            self.expr(handler, Expect::Type(self.error));
            return self.error_expr(node);
        };
        if name.is_none() {
            let ty = fallible.error.expect("`catch` takes a `Result`");
            let at = self.names.at(node);
            let _is_allowed = self.allowed(ty, at, Use::ErrorDropped);
        }
        self.split(
            scrutinee,
            fallible,
            token,
            Absent::Caught { name, handler },
            node,
        )
    }

    /// The value at `value`, which `form` takes apart: of the library's `Option`, `Result` or
    /// either, as `form` takes. `None` where it is no such value, which is reported.
    fn taken_apart(&mut self, value: NodeId, form: FallibleForm) -> Option<(ExprId, Fallible)> {
        let scrutinee = self.place(value, Expect::None);
        let ty = self.known(self.body.tys[scrutinee], value);
        // `Never` is no `Option` or `Result` either, as Rust's `!` implements no `Try`.
        let fallible = self.fallible(ty);
        let takes = form.takes();
        if let Some(fallible) = fallible
            && takes.is_none_or(|item| item == fallible.item)
        {
            return Some((scrutinee, fallible));
        }
        if self.kind(ty) != TyKind::Error {
            let is_other = fallible.is_some();
            let at = self.names.at(value);
            self.names.error(SemaError::Check(CheckError::NotFallible {
                form,
                is_other,
                ty,
                at,
            }));
        }
        None
    }

    /// The `match` of `scrutinee`, a `fallible`, whose first arm gives what `Some` or `Ok`
    /// holds, bound at `token`, and whose second does what `absent` says.
    fn split(
        &mut self,
        scrutinee: ExprId,
        fallible: Fallible,
        token: TokenId,
        absent: Absent,
        node: NodeId,
    ) -> ExprId {
        let scope = self.names.locals_mark();
        let (present, held) = self.bound_variant(fallible, PRESENT, token, fallible.value, node);
        let value = self.push(Expr::Binding(held), fallible.value, node);
        let value = self.given(value, Expect::Returned(fallible.value), Borrow::Mutable);
        self.names.leave(scope);
        let present_arm = self.arm_of(present, value, node);

        let scope = self.names.locals_mark();
        let (absent, value) = match absent {
            Absent::Returned(ret) => {
                let (pat, error) = match fallible.error {
                    Some(error) => {
                        let (pat, held) = self.bound_variant(fallible, ABSENT, token, error, node);
                        (pat, Some(self.converted(held, error, ret, node)))
                    }
                    None => (self.variant_pat(fallible, ABSENT, None, node), None),
                };
                let value = self.variant_of(ret, ABSENT, error, node);
                (pat, self.push(Expr::Return(Some(value)), self.never, node))
            }
            Absent::Otherwise(otherwise) => {
                let pat = self.variant_pat(fallible, ABSENT, None, node);
                (pat, self.expr(otherwise, Expect::Type(fallible.value)))
            }
            Absent::Caught { name, handler } => {
                let error = fallible.error.expect("`catch` takes a `Result`");
                let pat = if let Some(name) = name {
                    self.bound_variant(fallible, ABSENT, name, error, node).0
                } else {
                    let wild = self.push_pat(Pat::Wild, error, node);
                    self.variant_pat(fallible, ABSENT, Some(wild), node)
                };
                (pat, self.expr(handler, Expect::Type(fallible.value)))
            }
        };
        self.names.leave(scope);
        let absent_arm = self.arm_of(absent, value, node);

        let scrutinee = self.scrutinee(scrutinee, &[present, absent]);
        let arms = [present_arm, absent_arm];
        self.match_of(scrutinee, &arms, fallible.value, node)
    }

    /// The pattern of the variant at `variant` of `fallible` that binds what it holds, of the
    /// type `ty`, to the name at `token`, and that binding.
    fn bound_variant(
        &mut self,
        fallible: Fallible,
        variant: u32,
        token: TokenId,
        ty: TyId,
        node: NodeId,
    ) -> (PatId, BindingId) {
        let binding = self.declare(token, ty, Mutability::Shared);
        let held = self.push_pat(Pat::Binding(binding), ty, node);
        (
            self.variant_pat(fallible, variant, Some(held), node),
            binding,
        )
    }

    /// The pattern of the variant at `variant` of `fallible`, with `held` for what it holds
    /// where it holds anything.
    pub(super) fn variant_pat(
        &mut self,
        fallible: Fallible,
        variant: u32,
        held: Option<PatId>,
        node: NodeId,
    ) -> PatId {
        let fields = match held {
            Some(held) => self.body.pat_lists.push(&[held]),
            None => IdList::default(),
        };
        self.push_pat(Pat::Variant { variant, fields }, fallible.ty, node)
    }

    /// The error bound as `held`, of the type `error`, as the function's result `ret` holds
    /// it: as it is where the types are one, and through `From.from` where they differ.
    fn converted(&mut self, held: BindingId, error: TyId, ret: Fallible, node: NodeId) -> ExprId {
        let ret_error = ret.error.expect("`?` on a `Result` returns one");
        let value = self.push(Expr::Binding(held), error, node);
        let value = self.given(value, Expect::Returned(error), Borrow::Mutable);
        let mut is_open = false;
        if self.unify(error, ret_error, &mut is_open) {
            if !is_open {
                return value;
            }
            let into = self.push(self.body.exprs[value], ret_error, node);
            let what = Question::Converted { error: value, into };
            self.ask(error, self.names.at(node), what);
            return into;
        }
        self.converted_by_from(value, ret_error, node)
    }

    /// The error `value` as `From.from` makes it one of the type `ret_error`.
    pub(super) fn converted_by_from(
        &mut self,
        value: ExprId,
        ret_error: TyId,
        node: NodeId,
    ) -> ExprId {
        let Ok(from) = self.lang_method(LangItem::From, "from", LangUse::Operator, node) else {
            return self.error_expr(node);
        };
        let args = [Arg::Ty(ret_error), Arg::Ty(self.ty(value))];
        self.lang_call(from, &args, &[value], node)
    }
}
