//! Whether a value fits the place it is given to, and what makes it fit.

use alloc::vec::Vec;
use core::mem;

use source::Location;
use syntax::{Mutability, NodeId};

use crate::check::body_tables::{Asked, PutOff, Question};
use crate::check::{Change, Checker, Expect, Reach, Use};
use crate::hir::{Borrow, Env, Expr, ExprId};
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::check_error::CheckError;
use crate::program::error::place_error::PlaceError;
use crate::program::lang::LangItem;
use crate::program::ty::{
    Arg, ArgsId, AssocTy, DynTy, FnHead, FnTy, InferVar, PositionsId, TyId, TyKind, VarKind,
};
use crate::program::unbuilt::Unbuilt;
use crate::value::{Value, ValueId};

impl Checker<'_> {
    /// What an expression is where its value is given away. A place's value is copied where
    /// its type is, and a `&mut` lent: as shared where a `&` is taken, as a `&mut` in no place
    /// is there too. Anything else a place holds stays, unless the function returns it:
    /// `.move()` gives it away.
    pub(super) fn given(&mut self, expr: ExprId, expect: Expect, lend: Borrow) -> ExprId {
        if expect == Expect::Discard {
            return expr;
        }
        let reach = self.reach(expr);
        let (ty, node) = (self.ty(expr), self.node(expr));
        if let TyKind::Ref {
            mutability: Mutability::Mutable,
            pointee,
        } = self.kind(ty)
        {
            let taken = expect.ty().map(|taken| self.resolved(taken));
            let mutability = match taken.map(|taken| self.kind(taken)) {
                Some(TyKind::Ref { mutability, .. }) => mutability,
                _ => Mutability::Mutable,
            };
            if reach.is_none() && mutability == Mutability::Mutable {
                return expr;
            }
            let place = self.push(Expr::Deref(expr), pointee, node);
            if mutability == Mutability::Mutable {
                self.changeable(place, Change::Borrow);
            }
            let ty = self.names.reference(mutability, pointee);
            let borrow = match mutability {
                Mutability::Shared => Borrow::Shared,
                Mutability::Mutable => lend,
            };
            return self.push(Expr::Ref { borrow, place }, ty, node);
        }
        let Some(reach) = reach else {
            return expr;
        };
        if reach == Reach::Owned && matches!(expect, Expect::Returned(_)) {
            return self.taken(expr);
        }
        if !self.allowed(ty, self.names.at(node), Use::Given(reach)) {
            self.body.tys[expr] = self.error;
        }
        expr
    }

    /// A value a method whose `self` is the value takes whole: moved out of a place whose
    /// type is not copied.
    pub(super) fn taken(&mut self, expr: ExprId) -> ExprId {
        let (ty, node) = (self.ty(expr), self.node(expr));
        let is_copy = self.names.program.is_copy(ty, self.names.env());
        match self.reach(expr) {
            Some(Reach::Owned) if !is_copy => self.push(Expr::Move(expr), ty, node),
            Some(Reach::Owned) if self.is_open(ty) => {
                let moved = self.push(Expr::Move(expr), ty, node);
                self.ask(ty, self.names.at(node), Question::Moved(moved));
                moved
            }
            Some(
                reach @ (Reach::Borrowed(_)
                | Reach::Indexed
                | Reach::Captured(..)
                | Reach::Guarded(_)),
            ) => {
                if !self.allowed(ty, self.names.at(node), Use::Given(reach)) {
                    self.body.tys[expr] = self.error;
                }
                expr
            }
            _ => expr,
        }
    }

    /// Whether a value of `ty` may be used so, at `at`, which is reported where it may not. A type
    /// not known yet is taken to allow it, and is asked again at the body's end.
    pub(super) fn allowed(&mut self, ty: TyId, at: Location, of: Use) -> bool {
        if let Some(error) = self.refusal(ty, at, of) {
            self.names.error(error);
            return false;
        }
        self.ask(ty, at, Question::Allowed(of));
        true
    }

    /// The error of a value of `ty` used so at `at`, where the type does not allow it.
    fn refusal(&mut self, ty: TyId, at: Location, of: Use) -> Option<SemaError> {
        let is_allowed = match of {
            Use::Given(_) | Use::Bound(_) => self.names.program.is_copy(ty, self.names.env()),
            Use::Dropped | Use::ErrorDropped | Use::Captured => {
                !self.names.program.is_must_close(ty)
            }
        };
        (!is_allowed).then(|| match of {
            Use::Given(reach) => self.not_copied(ty, reach, at),
            Use::Bound(reach) => self.not_bound(ty, reach, at),
            Use::Dropped => SemaError::Place(PlaceError::DropMustClose { ty, at }),
            Use::ErrorDropped => SemaError::Check(CheckError::ErrorDropped { ty, at }),
            Use::Captured => SemaError::Place(PlaceError::CaptureMustClose { ty, at }),
        })
    }

    /// The error of a place of the type `ty`, which is not copied, whose value is given to
    /// another at `at` with no `.move()`.
    fn not_copied(&self, ty: TyId, reach: Reach, at: Location) -> SemaError {
        match reach {
            _ if matches!(self.kind(ty), TyKind::Slice(_)) => {
                SemaError::Place(PlaceError::SliceValue { at })
            }
            _ if matches!(self.kind(ty), TyKind::Dyn(_)) => {
                SemaError::Place(PlaceError::DynValue { ty, at })
            }
            Reach::Borrowed(through) => {
                SemaError::Place(PlaceError::MoveOutOfReference { through, at })
            }
            Reach::Indexed => SemaError::Place(PlaceError::MoveOutOfIndex { at }),
            Reach::Captured(binding, why) => self.out_of_capture(binding, why, at),
            Reach::Guarded(binding) => self.taken_in_guard(binding, at),
            Reach::Owned => SemaError::Place(PlaceError::NotCopyable { ty, at }),
        }
    }

    /// Notes what was asked of `ty` at `at` and taken to be so, to be asked again at the
    /// body's end, where an argument in it is not known yet.
    pub(super) fn ask(&mut self, ty: TyId, at: Location, what: Question) {
        if self.is_open(ty) {
            self.body.asked.push(Asked { ty, at, what });
        }
    }

    /// Whether the type holds an argument nothing states yet.
    fn is_open(&mut self, ty: TyId) -> bool {
        self.holds_var(ty, |var| var.kind == VarKind::Any)
    }

    /// The type `ty` of what is written at `node`, whose use is found by what it is. One
    /// that nothing states yet is reported, and is the error from here on.
    pub(super) fn known(&mut self, ty: TyId, node: NodeId) -> TyId {
        let ty = self.known_or_assoc(ty, node);
        if self.is_open_assoc(ty) {
            return self.not_known(ty, node);
        }
        ty
    }

    /// As [`known`](Self::known), where a trait may give the use: an associated type has its
    /// bounds, whatever the arguments it is of turn out to be.
    pub(super) fn known_or_assoc(&mut self, ty: TyId, node: NodeId) -> TyId {
        let ty = self.resolved(ty);
        match self.kind(ty) {
            TyKind::Infer(var) if var.kind == VarKind::Any => self.not_known(ty, node),
            _ => ty,
        }
    }

    /// As [`known`](Self::known), of what the function of the trait `item` is called on, where there is
    /// one: an associated type of a bound that gives the trait has the function, whatever it is.
    pub(super) fn known_for(&mut self, ty: TyId, item: Option<LangItem>, node: NodeId) -> TyId {
        let ty = self.known_or_assoc(ty, node);
        if self.is_open_assoc(ty) && !item.is_some_and(|item| self.is_bounded_by(ty, item)) {
            return self.not_known(ty, node);
        }
        ty
    }

    /// Reports that nothing states yet what the type `ty` of what is written at `node` is, and
    /// gives the error, which it is from here on.
    pub(super) fn not_known(&mut self, ty: TyId, node: NodeId) -> TyId {
        let at = self.names.at(node);
        self.names
            .error(SemaError::Check(CheckError::TypeNotKnown { at }));
        self.forget_ty(ty);
        self.error
    }

    /// Whether `ty`, resolved, is an associated type of an argument nothing states yet.
    pub(super) fn is_open_assoc(&self, ty: TyId) -> bool {
        matches!(self.kind(ty), TyKind::Assoc(_)) && self.names.program.types.facts(ty).holds_infer
    }

    /// Compares again the types put off, for as long as one tells more of another. One that
    /// differs is reported where it was taken as the other.
    pub(super) fn settle_put_off(&mut self) {
        loop {
            let put_off = mem::take(&mut self.body.put_off);
            for &PutOff {
                found,
                expected,
                at,
            } in &put_off
            {
                let [found, expected] = [found, expected].map(|ty| self.resolved(ty));
                if !self.fits(found, expected, at) {
                    self.names.error(SemaError::Check(CheckError::Mismatch {
                        expected,
                        found,
                        at,
                    }));
                    self.forget_ty(found);
                    self.forget_ty(expected);
                }
            }
            // What is put off again is resolved, so each round but the last knows more of a type.
            if self.body.put_off == put_off {
                return;
            }
        }
    }

    /// Asks each question of the body again, of the types as they are known now.
    pub(super) fn settle_asked(&mut self) {
        for nth in 0..self.body.asked.len() {
            let Asked { ty, at, what } = self.body.asked[nth];
            let ty = self.resolved(ty);
            if ty == self.error {
                continue;
            }
            let error = match what {
                Question::Moved(moved) => {
                    if self.names.program.is_copy(ty, self.names.env())
                        && let Expr::Move(place) = self.body.exprs[moved]
                    {
                        self.body.exprs[moved] = self.body.exprs[place];
                    }
                    continue;
                }
                Question::Returned { value, into } => {
                    let ret = self.ty(into);
                    let Some(fallible) = self.fallible(ret) else {
                        continue;
                    };
                    let held = match self.wrapped_in(value, ty, fallible) {
                        Some(wrapped) => wrapped,
                        None => self.held_to(value, Expect::Type(ret)),
                    };
                    self.body.exprs[into] = self.body.exprs[held];
                    self.body.tys[into] = self.body.tys[held];
                    continue;
                }
                Question::Converted { error, into } => {
                    let made = self.ty(into);
                    self.body.exprs[into] = if made == ty || made == self.error {
                        self.body.exprs[error]
                    } else {
                        let call = self.converted_by_from(error, made, self.node(into));
                        self.body.exprs[call]
                    };
                    continue;
                }
                Question::Allowed(of) => match self.refusal(ty, at, of) {
                    Some(error) => error,
                    None => continue,
                },
                Question::Discarded if !matches!(self.kind(ty), TyKind::Unit | TyKind::Never) => {
                    self.discarded(ty, at)
                }
                Question::Discarded => continue,
            };
            self.names.error(error);
        }
        self.body.asked.clear();
    }

    /// The error of a value of `ty` that a statement at `at` would lose.
    fn discarded(&self, ty: TyId, at: Location) -> SemaError {
        if self.names.program.is_must_close(ty) {
            // `.drop()` does not end it.
            SemaError::Place(PlaceError::NotClosed { name: None, at })
        } else {
            SemaError::Check(CheckError::UnusedResult { at })
        }
    }

    /// Holds an expression to what its place takes.
    pub(super) fn held_to(&mut self, expr: ExprId, expect: Expect) -> ExprId {
        let found = self.ty(expr);
        let at = self.node(expr);
        let mark = self.body.put_off.len();
        let error = match expect {
            Expect::None => return expr,
            Expect::Type(expected)
            | Expect::Returned(expected)
            | Expect::Boxed { ty: expected, .. } => {
                let expected = self.resolved(expected);
                if let Expect::Returned(_) = expect
                    && let Some(wrapped) = self.wrapped(expr, found, expected)
                {
                    return wrapped;
                }
                if self.fits(found, expected, self.names.at(at)) {
                    let is_put_off = self.body.put_off.len() > mark;
                    if is_put_off && !self.names.program.types.facts(expected).holds_infer {
                        // What holds the value is not told of too, where it differs.
                        self.body.tys[expr] = expected;
                    }
                    if let Expect::Returned(_) = expect
                        && self.is_err_returned(expr, expected)
                    {
                        let at = self.names.at(at);
                        self.names
                            .error(SemaError::Check(CheckError::ErrReturned { at }));
                    }
                    return expr;
                }
                if let Some(given) = self.closure_given(expr, found, expected) {
                    return given;
                }
                if self.is_unsized_to(found, expected, at) {
                    return self.push(Expr::Unsize(expr), expected, at);
                }
                if self.is_unmarked_to(found, expected, self.names.at(at)) {
                    return self.push(Expr::Unmark(expr), expected, at);
                }
                if self.is_pointer_to(found, expected, self.names.at(at)) {
                    return self.push(Expr::Pointer(expr), expected, at);
                }
                self.body.put_off.truncate(mark);
                let types = [expected, found].map(|ty| self.resolved(ty));
                // What the other type would have stated is not told of again. A number alone is: it
                // may need a type for the two to be one.
                for ty in types {
                    if !matches!(self.kind(ty), TyKind::Infer(_)) {
                        self.forget_ty(ty);
                    }
                }
                SemaError::Check(CheckError::Mismatch {
                    expected: types[0],
                    found: types[1],
                    at: self.names.at(at),
                })
            }
            Expect::Discard => match self.kind(found) {
                TyKind::Unit | TyKind::Never | TyKind::Error => return expr,
                // A literal with no type is reported as that, at the end of its statement.
                TyKind::Infer(_) | TyKind::Assoc(_)
                    if self.names.program.types.facts(found).holds_infer =>
                {
                    self.ask(found, self.names.at(at), Question::Discarded);
                    return expr;
                }
                _ => self.discarded(found, self.names.at(at)),
            },
        };
        self.names.error(error);
        self.body.tys[expr] = self.error;
        expr
    }

    /// Whether a reference to an array, `found`, is taken as one to a slice of its values,
    /// `expected`, as `DESIGN.md` takes `&buf` where a `&[u8]` is stated: both of one
    /// mutability, of one type of values. Or a reference to a value of a type that implements
    /// a trait as one to a `dyn` of the trait, of one mutability too: one whose type does not
    /// implement it, or which the check does not take yet, is reported at `at`, and is taken
    /// all the same. And a `Box` of an array, of such a value or of a closure as one of a
    /// slice, of the `dyn` or of the closure's `fn`, of one allocator.
    fn is_unsized_to(&mut self, found: TyId, expected: TyId, at: NodeId) -> bool {
        let (array, slice) = match (self.kind(found), self.kind(expected)) {
            (
                TyKind::Ref {
                    mutability: found,
                    pointee: array,
                },
                TyKind::Ref {
                    mutability: expected,
                    pointee: slice,
                },
            ) if found == expected => (array, slice),
            (
                TyKind::Adt {
                    args: found_args, ..
                },
                TyKind::Adt { args, .. },
            ) => {
                let (Some(array), Some(slice)) = (self.boxed(found), self.boxed(expected)) else {
                    return false;
                };
                let program = &*self.names.program;
                let allocs = (
                    program.types.args[found_args][1],
                    program.types.args[args][1],
                );
                let (Arg::Ty(found), Arg::Ty(expected)) = allocs else {
                    unreachable!("a `Box`'s allocator is a type");
                };
                // One already so is no coercion, and what differs is told of the types whole.
                if !self.names.program.is_unsized(slice)
                    || !self.is_same(found, expected, self.names.at(at))
                {
                    return false;
                }
                (array, slice)
            }
            _ => return false,
        };
        let pointee = self.resolved(array);
        match (self.kind(pointee), self.kind(slice)) {
            (TyKind::Array { elem: found, .. }, TyKind::Slice(expected)) => {
                self.is_same(found, expected, self.names.at(at))
            }
            (TyKind::Closure(closure), TyKind::Fn(fn_ty)) => {
                // A `Box[fn]` is called as a `&fn` is.
                let env = match self.kind(found) {
                    TyKind::Ref {
                        mutability: Mutability::Mutable,
                        ..
                    } => Env::Mutable,
                    _ => Env::Shared,
                };
                self.closure_as(closure, pointee, fn_ty, env, at);
                true
            }
            // The effect's name alone gives a reference to an implementation: one in force, whose
            // `with` has seen that it holds no effect.
            (_, TyKind::Dyn(DynTy { def, .. })) if self.names.program.is_effect(def) => false,
            // One being inferred is not known to implement the trait.
            (TyKind::Infer(_), TyKind::Dyn(_)) => false,
            // One that differs in its marks alone is no other `dyn`, and what fewer marks do not
            // tell is that it lacks one. One of another trait is taken as one it builds on.
            (TyKind::Dyn(from), TyKind::Dyn(to))
                if (from.def, from.args) == (to.def, to.args) || !self.builds_on(from, to.def) =>
            {
                false
            }
            // Another value of no size the type states has no table of it, and a reference to it no
            // room for one: its second word is its own.
            (kind, TyKind::Dyn(_))
                if self.names.program.is_unsized(pointee) && !matches!(kind, TyKind::Dyn(_)) =>
            {
                false
            }
            (_, TyKind::Dyn(dyn_ty)) => {
                self.crosses(pointee, dyn_ty.threads, at);
                let at = self.names.at(at);
                self.dyn_made(dyn_ty, at);
                let goal = self.names.program.dyn_trait_ref(pointee, dyn_ty);
                let env = self.names.env();
                if let Err(unmet) = self.names.program.solve(goal, env) {
                    self.names.unmet(unmet, at, None);
                }
                true
            }
            _ => false,
        }
    }

    /// Whether the trait of `dyn_ty` builds on another, `def`, through any number of them.
    fn builds_on(&mut self, dyn_ty: DynTy, def: DefId) -> bool {
        let traits = self.names.program.dyn_traits(dyn_ty);
        traits[1..].iter().any(|held| held.def == def)
    }

    /// Whether `found` is `expected` but for what the `fn` or the `dyn` that it refers to, or a
    /// `Box` of it holds, or, a `fn`, it is, says more: more marks of threads at its end, or that
    /// it takes any reference where `expected` takes those of a type parameter's argument.
    fn is_unmarked_to(&mut self, found: TyId, expected: TyId, at: Location) -> bool {
        let (from, to) = match (self.kind(found), self.kind(expected)) {
            (
                TyKind::Ref {
                    mutability: from,
                    pointee: found,
                },
                TyKind::Ref {
                    mutability: to,
                    pointee: expected,
                },
            ) if from == to => (found, expected),
            (TyKind::Fn(_), TyKind::Fn(_)) => (found, expected),
            (
                TyKind::Adt {
                    args: found_args, ..
                },
                TyKind::Adt { args, .. },
            ) => {
                let (Some(from), Some(to)) = (self.boxed(found), self.boxed(expected)) else {
                    return false;
                };
                let program = &*self.names.program;
                let allocs = (
                    program.types.args[found_args][1],
                    program.types.args[args][1],
                );
                let (Arg::Ty(found), Arg::Ty(expected)) = allocs else {
                    unreachable!("a `Box`'s allocator is a type");
                };
                if !self.is_same(found, expected, at) {
                    return false;
                }
                (from, to)
            }
            _ => return false,
        };
        let (from, to) = (self.resolved(from), self.resolved(to));
        // `from` with the marks of `to`, and taking the references that `to` does, is `to`.
        let from = match (self.kind(from), self.kind(to)) {
            (TyKind::Fn(from), TyKind::Fn(to)) if from.head.threads.cover(to.head.threads) => {
                let positions = &self.names.program.positions;
                let given = &positions[to.given_params];
                let mut before = positions[from.given_params].iter();
                let takes_more = before.all(|at| given.contains(at));
                TyKind::Fn(FnTy {
                    head: FnHead {
                        threads: to.head.threads,
                        ..from.head
                    },
                    given_params: if takes_more {
                        to.given_params
                    } else {
                        from.given_params
                    },
                    ..from
                })
            }
            (TyKind::Dyn(from), TyKind::Dyn(to)) if from.threads.cover(to.threads) => {
                TyKind::Dyn(DynTy {
                    threads: to.threads,
                    ..from
                })
            }
            _ => return false,
        };
        let from = self.names.intern(from);
        self.is_same(from, to, at)
    }

    /// Whether a reference or a pointer, `found`, is taken where a pointer to what it refers
    /// to, `expected`, is: a `&T` or a `*mut T` as a `*T`, a `&mut T` as either, as Rust
    /// coerces them
    /// ([reference: coercion types](https://doc.rust-lang.org/reference/type-coercions.html#coercion-types)).
    fn is_pointer_to(&mut self, found: TyId, expected: TyId, at: Location) -> bool {
        let TyKind::Ptr {
            mutability: to,
            pointee: expected,
        } = self.kind(expected)
        else {
            return false;
        };
        let (TyKind::Ref {
            mutability: from,
            pointee: found,
        }
        | TyKind::Ptr {
            mutability: from,
            pointee: found,
        }) = self.kind(found)
        else {
            return false;
        };
        (from == Mutability::Mutable || to == Mutability::Shared)
            && self.is_same(found, expected, at)
    }

    /// Reports a `dyn` made at `at` of arguments the check does not take yet: one with a reference
    /// in it, now or once a parameter is given one, would need the regions a `dyn` hides.
    pub(super) fn dyn_made(&mut self, dyn_ty: DynTy, at: Location) {
        let program = &mut *self.names.program;
        let is_plain = program.types.args[dyn_ty.args]
            .iter()
            .all(|&arg| match arg {
                Arg::Ty(ty) => program.is_concrete(ty) && program.region_count(ty) == 0,
                Arg::Value(_) => true,
            });
        if !is_plain {
            self.names.error(SemaError::Unbuilt {
                what: Unbuilt::DynArgs,
                at,
            });
        }
    }

    /// Whether a value of the type `found` is taken where `expected` is, at `at`, both resolved. A
    /// literal's type that is not stated yet becomes the other.
    pub(super) fn fits(&mut self, found: TyId, expected: TyId, at: Location) -> bool {
        match (self.kind(found), self.kind(expected)) {
            (TyKind::Error, _) => {
                self.forget_ty(expected);
                true
            }
            (_, TyKind::Error) => {
                self.forget_ty(found);
                true
            }
            (TyKind::Never, _) => true,
            _ => self.is_same(found, expected, at),
        }
    }

    /// Whether two types are one: what a reference refers to is of exactly the type it
    /// states, where a value of `Never` is taken as any. A type that is not stated yet
    /// becomes the other: a literal's where that is a number of its kind, a generic
    /// argument's where that does not hold it. Where an argument not known yet decides, they
    /// are taken as one, and compared again at the body's end: what differs then is told of at
    /// `at`.
    pub(super) fn is_same(&mut self, found: TyId, expected: TyId, at: Location) -> bool {
        let mut is_open = false;
        let is_same = self.unify(found, expected, &mut is_open);
        if is_same && is_open {
            self.body.put_off.push(PutOff {
                found,
                expected,
                at,
            });
        }
        is_same
    }

    /// As [`is_same`](Self::is_same), which leaves to its caller what an argument not known yet
    /// decides, and sets `is_open` then.
    pub(super) fn unify(&mut self, found: TyId, expected: TyId, is_open: &mut bool) -> bool {
        let mut found = self.body.infer.resolve(&self.names.program.types, found);
        let mut expected = self.body.infer.resolve(&self.names.program.types, expected);
        for ty in [&mut found, &mut expected] {
            if let TyKind::Assoc(_) = self.kind(*ty) {
                *ty = self.resolved(*ty);
            }
        }
        if found == expected {
            return true;
        }
        let takes = |var: VarKind, ty: TyKind| match (var, ty) {
            (VarKind::Int, TyKind::Int(_)) | (VarKind::Float, TyKind::Float(_)) => true,
            (_, TyKind::Infer(other)) => other.kind == var,
            _ => false,
        };
        match (self.kind(found), self.kind(expected)) {
            (TyKind::Infer(var), _) if var.kind == VarKind::Any => {
                self.bind_any(var.index, found, expected, is_open)
            }
            (_, TyKind::Infer(var)) if var.kind == VarKind::Any => {
                self.bind_any(var.index, expected, found, is_open)
            }
            (TyKind::Infer(var), other) if takes(var.kind, other) => {
                self.body.infer.bind(var, expected);
                true
            }
            (other, TyKind::Infer(var)) if takes(var.kind, other) => {
                self.body.infer.bind(var, found);
                true
            }
            (
                TyKind::Ref {
                    mutability: found_mutability,
                    pointee: found,
                },
                TyKind::Ref {
                    mutability: expected_mutability,
                    pointee: expected,
                },
            ) => found_mutability == expected_mutability && self.unify(found, expected, is_open),
            (
                TyKind::Ptr {
                    mutability: found_mutability,
                    pointee: found,
                },
                TyKind::Ptr {
                    mutability: expected_mutability,
                    pointee: expected,
                },
            ) => found_mutability == expected_mutability && self.unify(found, expected, is_open),
            (TyKind::Tuple(found), TyKind::Tuple(expected)) => {
                let count = self.names.program.types.tuples[found].len();
                count == self.names.program.types.tuples[expected].len()
                    && (0..count).all(|nth| {
                        let (found, expected) = (
                            self.names.program.types.tuples[found][nth],
                            self.names.program.types.tuples[expected][nth],
                        );
                        found.name == expected.name && self.unify(found.ty, expected.ty, is_open)
                    })
            }
            (
                TyKind::Adt {
                    def: found_def,
                    args: found,
                },
                TyKind::Adt {
                    def: expected_def,
                    args: expected,
                },
            ) => found_def == expected_def && self.unify_args(found, expected, is_open),
            (TyKind::Dyn(found), TyKind::Dyn(expected)) => {
                found.def == expected.def
                    && found.threads == expected.threads
                    && self.unify_args(found.args, expected.args, is_open)
            }
            (TyKind::Fn(found), TyKind::Fn(expected)) => {
                self.takes_and_returns(found, expected, is_open)
                    && found.head == expected.head
                    && self.settled_given(found.ret, found.given)
                        == self.settled_given(expected.ret, expected.given)
                    && self.settled_given_params(found) == self.settled_given_params(expected)
            }
            (
                TyKind::Array {
                    elem: found,
                    len: found_len,
                },
                TyKind::Array {
                    elem: expected,
                    len: expected_len,
                },
            ) => {
                self.unify(found, expected, is_open) && self.is_same_value(found_len, expected_len)
            }
            (TyKind::Slice(found), TyKind::Slice(expected)) => self.unify(found, expected, is_open),
            _ if self.is_open_assoc(found) || self.is_open_assoc(expected) => {
                *is_open = true;
                true
            }
            _ => false,
        }
    }

    /// Whether two `fn` types take the same types and return the same, whatever each says of
    /// their regions, as [`unify`](Self::unify) does.
    pub(super) fn takes_and_returns(
        &mut self,
        found: FnTy,
        expected: FnTy,
        is_open: &mut bool,
    ) -> bool {
        let count = self.names.program.types.lists[found.params].len();
        count == self.names.program.types.lists[expected.params].len()
            && (0..count).all(|nth| {
                let program = &self.names.program;
                let (found, expected) = (
                    program.types.lists[found.params][nth],
                    program.types.lists[expected.params][nth],
                );
                self.unify(found, expected, is_open)
            })
            && self.unify(found.ret, expected.ret, is_open)
    }

    /// The regions of a `fn`'s result, `ret`, that are given, as far as its type is known now.
    pub(super) fn settled_given(&mut self, ret: TyId, given: PositionsId) -> PositionsId {
        let found = self.resolved(ret);
        self.names.program.given_through(ret, given, found)
    }

    /// The regions of a `fn`'s parameters that are given, as far as their types are known now.
    fn settled_given_params(&mut self, fn_ty: FnTy) -> PositionsId {
        let mut resolved = Vec::new();
        for nth in 0..self.names.program.types.lists[fn_ty.params].len() {
            let param = self.names.program.types.lists[fn_ty.params][nth];
            resolved.push(self.resolved(param));
        }
        let program = &mut *self.names.program;
        let params = program.types.lists.intern(&resolved);
        program.given_params_through(fn_ty.params, fn_ty.given_params, params)
    }

    /// Whether the arguments of one definition's parameters are one, each binding what it
    /// can as [`unify`](Self::unify) does.
    fn unify_args(&mut self, found: ArgsId, expected: ArgsId, is_open: &mut bool) -> bool {
        let count = self.names.program.types.args[found].len();
        (0..count).all(|nth| {
            let program = &self.names.program;
            match (
                program.types.args[found][nth],
                program.types.args[expected][nth],
            ) {
                (Arg::Ty(found), Arg::Ty(expected)) => self.unify(found, expected, is_open),
                (Arg::Value(found), Arg::Value(expected)) => self.is_same_value(found, expected),
                _ => unreachable!("one parameter takes one kind of argument"),
            }
        })
    }

    /// Binds the generic argument's variable at `index`, the type `var`, to `ty`, where `ty`
    /// does not hold it: a type cannot hold itself. It may be an associated type of one that does,
    /// which sets `is_open`.
    fn bind_any(&mut self, index: u32, var: TyId, ty: TyId, is_open: &mut bool) -> bool {
        if self.holds_var(ty, |var| var.index == index) {
            let is_assoc = self.is_open_assoc(ty);
            *is_open |= is_assoc;
            return is_assoc;
        }
        let TyKind::Infer(var) = self.kind(var) else {
            unreachable!("a variable is bound");
        };
        self.body.infer.bind(var, ty);
        true
    }

    /// Whether a type holds a variable that `is_sought`, anywhere in it.
    fn holds_var(&mut self, ty: TyId, is_sought: impl Fn(InferVar) -> bool + Copy) -> bool {
        if !self.names.program.types.facts(ty).holds_infer {
            return false;
        }
        let ty = self.body.infer.resolve(&self.names.program.types, ty);
        match self.kind(ty) {
            TyKind::Infer(var) => is_sought(var),
            TyKind::Ref { pointee, .. }
            | TyKind::Ptr { pointee, .. }
            | TyKind::Array { elem: pointee, .. }
            | TyKind::Slice(pointee) => self.holds_var(pointee, is_sought),
            TyKind::Tuple(fields) => {
                (0..self.names.program.types.tuples[fields].len()).any(|nth| {
                    let field = self.names.program.types.tuples[fields][nth].ty;
                    self.holds_var(field, is_sought)
                })
            }
            TyKind::Adt { args, .. }
            | TyKind::Dyn(DynTy { args, .. })
            | TyKind::Assoc(AssocTy { args, .. }) => (0..self.names.program.types.args[args].len())
                .any(|nth| match self.names.program.types.args[args][nth] {
                    Arg::Ty(arg) => self.holds_var(arg, is_sought),
                    Arg::Value(_) => false,
                }),
            TyKind::Fn(FnTy { params, ret, .. }) => {
                (0..self.names.program.types.lists[params].len()).any(|nth| {
                    let param = self.names.program.types.lists[params][nth];
                    self.holds_var(param, is_sought)
                }) || self.holds_var(ret, is_sought)
            }
            _ => false,
        }
    }

    /// Whether two values of generic arguments are one. A value not stated yet becomes the
    /// other.
    fn is_same_value(&mut self, found: ValueId, expected: ValueId) -> bool {
        let values = &self.names.program.types.values;
        let (Ok(found), Ok(expected)) = (
            self.body.infer.resolve_value(values, found),
            self.body.infer.resolve_value(values, expected),
        ) else {
            return true;
        };
        if found == expected {
            return true;
        }
        match (values[found], values[expected]) {
            (Value::Infer { index, .. }, _) => self.body.infer.bind_value(index, Ok(expected)),
            (_, Value::Infer { index, .. }) => self.body.infer.bind_value(index, Ok(found)),
            _ => return false,
        }
        true
    }
}
