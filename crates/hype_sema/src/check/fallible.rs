//! The forms of `DESIGN.md`'s Errors section: a value wrapped where a function returns an
//! `Option` or a `Result`, `fail`, `?`, `else`, `catch` and `if let`. Each that takes a value
//! apart is a `match` of the library's enum in `Hir`, as rustc lowers `?` to one in its HIR
//! ([`MatchSource::TryDesugar`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_hir/hir/enum.MatchSource.html)),
//! so no later stage knows them.

use hype_collections::IdList;
use hype_syntax::{Mutability, NodeId, TokenId, TokenKind};

use crate::check::pattern::{Bound, Part};
use crate::check::{Checker, Expect, FieldsOf, Matched, Question};
use crate::hir::{BindingId, Borrow, Expr, ExprId, Pat, PatId};
use crate::program::error::{ClosureExit, FallibleForm, LangUse, SemaError};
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
    /// `catch e { … }`: the error bound by the name at the token, and the handler.
    Caught { name: TokenId, handler: NodeId },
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

    /// `expr`, of the type `found`, given where the function returns `expected`, wrapped in
    /// `Some` or `Ok` where `expected` is its result's `Option` or `Result` and `found` is no
    /// such type but the value's: a value that fits the result is returned as it is, and
    /// any other wrapped once. `None` where it is not wrapped.
    pub(super) fn wrapped(&mut self, expr: ExprId, found: TyId, expected: TyId) -> Option<ExprId> {
        let ret = self.resolved(self.ret);
        if expected != ret {
            return None;
        }
        let fallible = self.fallible(expected)?;
        if self.could_be(found, expected) || !self.could_be(found, fallible.value) {
            return None;
        }
        if !self.fits(found, fallible.value) {
            return None;
        }
        let node = self.node(expr);
        Some(self.variant_of(fallible, PRESENT, Some(expr), node))
    }

    /// What an operand takes from the place of an operator whose result has the operand's
    /// type: where the function returns it, what its `Option` or `Result` holds, as the
    /// result is wrapped.
    pub(super) fn operand_hint(&mut self, expect: Expect) -> Expect {
        let Some(ty) = expect.ty() else {
            return Expect::None;
        };
        if let Expect::Returned(_) = expect
            && self.resolved(ty) == self.resolved(self.ret)
            && let Some(fallible) = self.fallible(ty)
        {
            return Expect::Type(fallible.value);
        }
        Expect::Type(ty)
    }

    /// Whether a value of `found` could be one of `expected` once every type not known yet
    /// is: what binds no variable to answer, as [`wrapped`](Self::wrapped) asks it before
    /// [`fits`](Self::fits) binds them.
    fn could_be(&mut self, found: TyId, expected: TyId) -> bool {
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
                    && (0..self.names.program.args[args].len()).all(|nth| {
                        let program = &*self.names.program;
                        match (program.args[args][nth], program.args[other_args][nth]) {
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
                let len = self.names.program.tuples[fields].len();
                len == self.names.program.tuples[other].len()
                    && (0..len).all(|nth| {
                        let program = &*self.names.program;
                        let (a, b) = (program.tuples[fields][nth], program.tuples[other][nth]);
                        a.name == b.name && self.could_be(a.ty, b.ty)
                    })
            }
            _ => false,
        }
    }

    /// Whether a value a type holds is not known yet.
    fn is_inferred(&self, value: ValueId) -> bool {
        matches!(self.names.program.values[value], Value::Infer { .. })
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
                let mark = self.stack.len();
                self.stack.push(init);
                self.take_list(mark)
            }
            None => IdList::default(),
        };
        self.push(Expr::Variant { variant, inits }, fallible.ty, node)
    }

    /// `fail value`: `return Err(value)` in a function that returns a `Result`.
    pub(super) fn fail(&mut self, value: NodeId, node: NodeId) -> ExprId {
        if self.exit_in_closure(ClosureExit::Fail, node) {
            self.expr(value, Expect::Type(self.error));
            return self.error_expr(node);
        }
        self.jump_from_defer(usize::MAX, node);
        let ret = self
            .fallible(self.ret)
            .filter(|ret| ret.item == LangItem::Result);
        let Some(ret) = ret else {
            self.expr(value, Expect::Type(self.error));
            let at = self.names.at_token(self.names.first_token(node));
            self.names.error(SemaError::FailOutsideResult { at });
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
        if self.exit_in_closure(ClosureExit::Try, node) {
            self.expr(value, Expect::Type(self.error));
            return self.error_expr(node);
        }
        let token = self.names.last_token(node);
        let Some((scrutinee, fallible)) = self.taken_apart(value, FallibleForm::Try, node) else {
            return self.error_expr(node);
        };
        let ret = self
            .fallible(self.ret)
            .filter(|ret| ret.item == fallible.item);
        let Some(ret) = ret else {
            let at = self.names.at_token(token);
            let item = fallible.item;
            self.names.error(SemaError::TryReturn { item, at });
            return self.error_expr(node);
        };
        self.jump_from_defer(usize::MAX, node);
        self.split(scrutinee, fallible, token, Absent::Returned(ret), node)
    }

    /// `value else otherwise`: what `Some` or `Ok` holds, or `otherwise`, where a `Result`'s
    /// error is dropped.
    pub(super) fn else_(&mut self, value: NodeId, otherwise: NodeId, node: NodeId) -> ExprId {
        let last = self.names.last_token(value);
        let token = self.names.token_after(last, TokenKind::KwElse);
        let Some((scrutinee, fallible)) = self.taken_apart(value, FallibleForm::Else, node) else {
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
    /// bound to `name` in it.
    pub(super) fn catch(
        &mut self,
        value: NodeId,
        name: TokenId,
        handler: NodeId,
        node: NodeId,
    ) -> ExprId {
        let last = self.names.last_token(value);
        let token = self.names.token_after(last, TokenKind::KwCatch);
        let taken =
            self.taken_apart(value, FallibleForm::Catch, node)
                .filter(|(scrutinee, fallible)| {
                    if fallible.item == LangItem::Result {
                        return true;
                    }
                    let (ty, at) = (fallible.ty, self.names.at(self.node(*scrutinee)));
                    let form = FallibleForm::Catch;
                    self.names.error(SemaError::NotFallible { form, ty, at });
                    false
                });
        let Some((scrutinee, fallible)) = taken else {
            self.expr(handler, Expect::Type(self.error));
            return self.error_expr(node);
        };
        self.split(
            scrutinee,
            fallible,
            token,
            Absent::Caught { name, handler },
            node,
        )
    }

    /// The value at `value`, which `form` takes apart: of the library's `Option` or
    /// `Result`, and, where `form` drops a `Result`'s error, one whose error is not
    /// must-close. `None` where it is no such value, which is reported.
    fn taken_apart(
        &mut self,
        value: NodeId,
        form: FallibleForm,
        node: NodeId,
    ) -> Option<(ExprId, Fallible)> {
        let scrutinee = self.place(value, Expect::None);
        let ty = self.known(self.tys[scrutinee], value);
        let fallible = self.fallible_of(Part::given(ty), form, value, node)?;
        Some((scrutinee, fallible))
    }

    /// `part`, the value at `value`, as [`taken_apart`](Self::taken_apart) takes it.
    fn fallible_of(
        &mut self,
        part: Part,
        form: FallibleForm,
        value: NodeId,
        node: NodeId,
    ) -> Option<Fallible> {
        let ty = part.ty;
        // `Never` is no `Option` or `Result` either, as Rust's `!` implements no `Try`.
        let Some(fallible) = self.fallible(ty) else {
            if self.kind(ty) != TyKind::Error {
                let at = self.names.at(value);
                self.names.error(SemaError::NotFallible { form, ty, at });
            }
            return None;
        };
        // What is behind a reference is left where it is.
        if let (FallibleForm::Else | FallibleForm::IfLet, Some(error)) = (form, fallible.error)
            && part.lent.is_none()
        {
            let at = self.names.at(node);
            if self.names.program.is_must_close(error) {
                self.names.error(SemaError::ErrorDropped {
                    form,
                    ty: error,
                    at,
                });
                return None;
            }
            self.ask(error, at, Question::ErrorDropped(form));
        }
        Some(fallible)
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
        let bound = self.pat_bound.len();
        let scope = self.names.locals_mark();
        let (present, held) = self.bound_variant(fallible, PRESENT, token, fallible.value, node);
        let value = self.push(Expr::Binding(held), fallible.value, node);
        let value = self.given(value, Expect::Returned(fallible.value), Borrow::Mutable);
        self.names.leave(scope);
        let present = self.push(
            Expr::Arm {
                pat: present,
                value,
            },
            fallible.value,
            node,
        );

        let scope = self.names.locals_mark();
        let (pat, value) = match absent {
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
                let wild = fallible
                    .error
                    .map(|error| self.push_pat(Pat::Wild, error, node));
                let pat = self.variant_pat(fallible, ABSENT, wild, node);
                (pat, self.expr(otherwise, Expect::Type(fallible.value)))
            }
            Absent::Caught { name, handler } => {
                let error = fallible.error.expect("`catch` takes a `Result`");
                let (pat, _) = self.bound_variant(fallible, ABSENT, name, error, node);
                (pat, self.expr(handler, Expect::Type(fallible.value)))
            }
        };
        self.names.leave(scope);
        let value_ty = self.ty(value);
        let absent = self.push(Expr::Arm { pat, value }, value_ty, node);

        let pats = [present, absent].map(|arm| match self.exprs[arm] {
            Expr::Arm { pat, .. } => pat,
            _ => unreachable!("pushed as arms"),
        });
        let scrutinee = self.scrutinee(scrutinee, &pats, bound);
        self.pat_bound.truncate(bound);
        let mark = self.stack.len();
        self.stack.extend([present, absent]);
        let arms = self.take_list(mark);
        self.push(Expr::Match { scrutinee, arms }, fallible.value, node)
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
        self.pat_bound.push(Bound {
            binding,
            lent: None,
        });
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
            Some(held) => self.pat_lists.push(&[held]),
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
        if self.is_same(error, ret_error) {
            return value;
        }
        let Ok(from) = self.lang_method(LangItem::From, "from", LangUse::Operator, node) else {
            return self.error_expr(node);
        };
        let args = [Arg::Ty(ret_error), Arg::Ty(error)];
        self.lang_call(from, &args, &[value], node)
    }

    /// `if let pattern = value { then } else { otherwise }`: `then` where `Some` or `Ok`
    /// holds a value, which `pattern` matches whole, and `otherwise`, or nothing, where it
    /// does not; a `Result`'s error is dropped.
    pub(super) fn if_let(
        &mut self,
        pattern: NodeId,
        value: NodeId,
        then: NodeId,
        otherwise: Option<NodeId>,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let scrutinee = self.place(value, Expect::None);
        let ty = self.known(self.tys[scrutinee], value);
        let (part, layers) = self.behind_references(Part::given(ty));
        let form = FallibleForm::IfLet;
        let Some(fallible) = self.fallible_of(part, form, value, node) else {
            let (bound, scope) = (self.pat_bound.len(), self.names.locals_mark());
            self.pattern_top(pattern, Part::given(self.error));
            self.pat_bound.truncate(bound);
            self.expr(then, Expect::Type(self.error));
            self.names.leave(scope);
            if let Some(otherwise) = otherwise {
                self.expr(otherwise, Expect::Type(self.error));
            }
            return self.error_expr(node);
        };
        let bound = self.pat_bound.len();
        let scope = self.names.locals_mark();
        let part = Part {
            ty: fallible.value,
            ..part
        };
        let held = self.pattern_top(pattern, part);
        self.matched.push(Matched::Pat(held));
        let present = self.variant_pat(fallible, PRESENT, Some(held), node);
        let present = self.through_layers(present, &layers, node);
        let then_expect = match otherwise {
            Some(_) => expect,
            // With no `else` there is no value where nothing is held.
            None => Expect::Discard,
        };
        let then = self.expr(then, then_expect);
        self.names.leave(scope);
        let then_ty = self.ty(then);
        let wild = fallible
            .error
            .map(|error| self.push_pat(Pat::Wild, error, node));
        let absent = self.variant_pat(fallible, ABSENT, wild, node);
        let absent = self.through_layers(absent, &layers, node);
        let (otherwise, ty) = match otherwise {
            Some(otherwise) => self.otherwise(then, otherwise, expect),
            None => (self.constant(Value::Unit, self.unit, node), self.unit),
        };
        let scrutinee = self.scrutinee(scrutinee, &[present, absent], bound);
        self.pat_bound.truncate(bound);
        let present = self.push(
            Expr::Arm {
                pat: present,
                value: then,
            },
            then_ty,
            node,
        );
        let otherwise_ty = self.ty(otherwise);
        let absent = self.push(
            Expr::Arm {
                pat: absent,
                value: otherwise,
            },
            otherwise_ty,
            node,
        );
        let mark = self.stack.len();
        self.stack.extend([present, absent]);
        let arms = self.take_list(mark);
        self.push(Expr::Match { scrutinee, arms }, ty, node)
    }
}
