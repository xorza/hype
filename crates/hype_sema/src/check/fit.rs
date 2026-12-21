//! Whether a value fits the place it is given to, and what makes it fit.

use hype_source::Location;
use hype_syntax::{Mutability, NodeId};

use crate::check::{Change, Checker, Expect, Reach};
use crate::hir::{Borrow, Expr, ExprId};
use crate::program::error::SemaError;
use crate::program::ty::{Arg, ArgsId, DynTy, FnTy, TyId, TyKind, VarKind};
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
        if self.names.program.is_copy(ty, self.names.env()) {
            return expr;
        }
        let at = self.names.at(node);
        let error = match (reach, expect) {
            _ if matches!(self.kind(ty), TyKind::Slice(_)) => SemaError::SliceValue { at },
            _ if matches!(self.kind(ty), TyKind::Dyn(_)) => SemaError::DynValue { ty, at },
            (Reach::Borrowed(through), _) => SemaError::MoveOutOfReference { through, at },
            (Reach::Indexed, _) => SemaError::MoveOutOfIndex { at },
            (Reach::Captured(binding, why), _) => self.out_of_capture(binding, why, at),
            (Reach::Owned, Expect::Returned(_)) => return self.push(Expr::Move(expr), ty, node),
            (Reach::Owned, _) => SemaError::NotCopyable { ty, at },
        };
        self.names.error(error);
        self.tys[expr] = self.error;
        expr
    }

    /// A value a method whose `self` is the value takes whole: moved out of a place whose
    /// type is not copied.
    pub(super) fn taken(&mut self, expr: ExprId) -> ExprId {
        let (ty, node) = (self.ty(expr), self.node(expr));
        let is_copy = self.names.program.is_copy(ty, self.names.env());
        match self.reach(expr) {
            Some(Reach::Owned) if !is_copy => self.push(Expr::Move(expr), ty, node),
            Some(reach @ (Reach::Borrowed(_) | Reach::Indexed | Reach::Captured(..)))
                if !is_copy =>
            {
                let at = self.names.at(node);
                self.names.error(match reach {
                    _ if matches!(self.kind(ty), TyKind::Dyn(_)) => SemaError::DynValue { ty, at },
                    Reach::Indexed => SemaError::MoveOutOfIndex { at },
                    Reach::Captured(binding, why) => self.out_of_capture(binding, why, at),
                    Reach::Borrowed(through) => SemaError::MoveOutOfReference { through, at },
                    Reach::Owned => unreachable!("matched above"),
                });
                self.tys[expr] = self.error;
                expr
            }
            _ => expr,
        }
    }

    /// Holds an expression to what its place takes.
    pub(super) fn held_to(&mut self, expr: ExprId, expect: Expect) -> ExprId {
        let found = self.ty(expr);
        let at = self.node(expr);
        let error = match expect {
            Expect::None => return expr,
            Expect::Type(expected) | Expect::Returned(expected) => {
                let expected = self.resolved(expected);
                if let Expect::Returned(_) = expect
                    && let Some(wrapped) = self.wrapped(expr, found, expected)
                {
                    return wrapped;
                }
                if self.fits(found, expected) {
                    return expr;
                }
                if self.is_unsized_to(found, expected, at) {
                    return self.push(Expr::Unsize(expr), expected, at);
                }
                if self.is_pointer_to(found, expected) {
                    return self.push(Expr::Pointer(expr), expected, at);
                }
                SemaError::Mismatch {
                    expected,
                    found,
                    at: self.names.at(at),
                }
            }
            Expect::Discard => match self.kind(found) {
                // A literal with no type is reported as that, at the end of its statement.
                TyKind::Unit | TyKind::Never | TyKind::Error | TyKind::Infer(_) => return expr,
                // `.drop()` does not end it.
                _ if self.names.program.is_must_close(found) => SemaError::NotClosed {
                    name: None,
                    at: self.names.at(at),
                },
                _ => SemaError::UnusedResult {
                    at: self.names.at(at),
                },
            },
        };
        self.names.error(error);
        self.tys[expr] = self.error;
        expr
    }

    /// Whether a reference to an array, `found`, is taken as one to a slice of its values,
    /// `expected`, as `DESIGN.md` takes `&buf` where a `&[u8]` is stated: both of one
    /// mutability, of one type of values. Or a reference to a value of a type that implements
    /// a trait as one to a `dyn` of the trait, of one mutability too: one whose type does not
    /// implement it, or which the check does not take yet, is reported at `at`, and is taken
    /// all the same.
    fn is_unsized_to(&mut self, found: TyId, expected: TyId, at: NodeId) -> bool {
        let (
            TyKind::Ref {
                mutability: found_mutability,
                pointee: array,
            },
            TyKind::Ref {
                mutability: expected_mutability,
                pointee: slice,
            },
        ) = (self.kind(found), self.kind(expected))
        else {
            return false;
        };
        if found_mutability != expected_mutability {
            return false;
        }
        let pointee = self.resolved(array);
        match (self.kind(pointee), self.kind(slice)) {
            (TyKind::Array { elem: found, .. }, TyKind::Slice(expected)) => {
                self.is_same(found, expected)
            }
            // A value of no size the type states has no table of it; one being inferred is
            // not known to implement the trait.
            (TyKind::Str | TyKind::Slice(_) | TyKind::Infer(_), TyKind::Dyn(_)) => false,
            // A `dyn` taken as one of a trait it builds on is not checked yet.
            (TyKind::Dyn(_), TyKind::Dyn(_)) => {
                let at = self.names.at(at);
                self.names.error(SemaError::Unsupported { at });
                true
            }
            (_, TyKind::Dyn(dyn_ty)) => {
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

    /// Whether a reference or a pointer, `found`, is taken where a pointer to what it refers
    /// to, `expected`, is: a `&T` or a `*mut T` as a `*T`, a `&mut T` as either, as Rust
    /// coerces them
    /// ([reference: coercion types](https://doc.rust-lang.org/reference/type-coercions.html#coercion-types)).
    fn is_pointer_to(&mut self, found: TyId, expected: TyId) -> bool {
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
        (from == Mutability::Mutable || to == Mutability::Shared) && self.is_same(found, expected)
    }

    /// Reports a `dyn` made at `at` of a trait whose functions a table cannot all hold, or
    /// of arguments the check does not take yet: one with a reference in it, now or once a
    /// parameter is given one, would need the regions a `dyn` hides.
    pub(super) fn dyn_made(&mut self, dyn_ty: DynTy, at: Location) {
        let program = &mut *self.names.program;
        let is_plain = program.args[dyn_ty.args].iter().all(|&arg| match arg {
            Arg::Ty(ty) => program.is_concrete(ty) && program.region_count(ty) == 0,
            Arg::Value(_) => true,
        });
        if !is_plain {
            self.names.error(SemaError::Unsupported { at });
        } else if let Some((function, why)) = program.dyn_refusal(dyn_ty) {
            self.names.error(SemaError::NotDynCompatible {
                dyn_def: dyn_ty.def,
                function,
                why,
                at,
            });
        }
    }

    /// Whether a value of the type `found` is taken where `expected` is, both resolved. A
    /// literal's type that is not stated yet becomes the other.
    pub(super) fn fits(&mut self, found: TyId, expected: TyId) -> bool {
        match (self.kind(found), self.kind(expected)) {
            (TyKind::Infer(var), TyKind::Error) | (TyKind::Error, TyKind::Infer(var)) => {
                self.infer.bind(var, self.error);
                true
            }
            (TyKind::Error | TyKind::Never, _) | (_, TyKind::Error) => true,
            _ => self.is_same(found, expected),
        }
    }

    /// Whether two types are one: what a reference refers to is of exactly the type it
    /// states, where a value of `Never` is taken as any. A type that is not stated yet
    /// becomes the other: a literal's where that is a number of its kind, a generic
    /// argument's where that does not hold it.
    pub(super) fn is_same(&mut self, found: TyId, expected: TyId) -> bool {
        let mut found = self.infer.resolve(&self.names.program.types, found);
        let mut expected = self.infer.resolve(&self.names.program.types, expected);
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
                self.bind_any(var.index, found, expected)
            }
            (_, TyKind::Infer(var)) if var.kind == VarKind::Any => {
                self.bind_any(var.index, expected, found)
            }
            (TyKind::Infer(var), other) if takes(var.kind, other) => {
                self.infer.bind(var, expected);
                true
            }
            (other, TyKind::Infer(var)) if takes(var.kind, other) => {
                self.infer.bind(var, found);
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
            ) => found_mutability == expected_mutability && self.is_same(found, expected),
            (
                TyKind::Ptr {
                    mutability: found_mutability,
                    pointee: found,
                },
                TyKind::Ptr {
                    mutability: expected_mutability,
                    pointee: expected,
                },
            ) => found_mutability == expected_mutability && self.is_same(found, expected),
            (TyKind::Tuple(found), TyKind::Tuple(expected)) => {
                let count = self.names.program.tuples[found].len();
                count == self.names.program.tuples[expected].len()
                    && (0..count).all(|nth| {
                        let (found, expected) = (
                            self.names.program.tuples[found][nth],
                            self.names.program.tuples[expected][nth],
                        );
                        found.name == expected.name && self.is_same(found.ty, expected.ty)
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
            ) => found_def == expected_def && self.is_same_args(found, expected),
            (TyKind::Dyn(found), TyKind::Dyn(expected)) => {
                found.def == expected.def && self.is_same_args(found.args, expected.args)
            }
            (TyKind::Fn(found), TyKind::Fn(expected)) => {
                let count = self.names.program.ty_lists[found.params].len();
                count == self.names.program.ty_lists[expected.params].len()
                    && (0..count).all(|nth| {
                        let program = &self.names.program;
                        let (found, expected) = (
                            program.ty_lists[found.params][nth],
                            program.ty_lists[expected.params][nth],
                        );
                        self.is_same(found, expected)
                    })
                    && self.is_same(found.ret, expected.ret)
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
            ) => self.is_same(found, expected) && self.is_same_value(found_len, expected_len),
            (TyKind::Slice(found), TyKind::Slice(expected)) => self.is_same(found, expected),
            _ => false,
        }
    }

    /// Whether the arguments of one definition's parameters are one, each binding what it
    /// can as [`is_same`](Self::is_same) does.
    fn is_same_args(&mut self, found: ArgsId, expected: ArgsId) -> bool {
        let count = self.names.program.args[found].len();
        (0..count).all(|nth| {
            let program = &self.names.program;
            match (program.args[found][nth], program.args[expected][nth]) {
                (Arg::Ty(found), Arg::Ty(expected)) => self.is_same(found, expected),
                (Arg::Value(found), Arg::Value(expected)) => self.is_same_value(found, expected),
                _ => unreachable!("one parameter takes one kind of argument"),
            }
        })
    }

    /// Binds the generic argument's variable at `index`, the type `var`, to `ty`, where `ty`
    /// does not hold it: a type cannot hold itself.
    fn bind_any(&mut self, index: u32, var: TyId, ty: TyId) -> bool {
        if self.holds_var(ty, index) {
            return false;
        }
        let TyKind::Infer(var) = self.kind(var) else {
            unreachable!("a variable is bound");
        };
        self.infer.bind(var, ty);
        true
    }

    /// Whether a type holds the variable at `index`, anywhere in it.
    fn holds_var(&mut self, ty: TyId, index: u32) -> bool {
        let ty = self.infer.resolve(&self.names.program.types, ty);
        match self.kind(ty) {
            TyKind::Infer(var) => var.index == index,
            TyKind::Ref { pointee, .. }
            | TyKind::Ptr { pointee, .. }
            | TyKind::Array { elem: pointee, .. }
            | TyKind::Slice(pointee) => self.holds_var(pointee, index),
            TyKind::Tuple(fields) => (0..self.names.program.tuples[fields].len()).any(|nth| {
                let field = self.names.program.tuples[fields][nth].ty;
                self.holds_var(field, index)
            }),
            TyKind::Adt { args, .. } | TyKind::Dyn(DynTy { args, .. }) => {
                (0..self.names.program.args[args].len()).any(|nth| {
                    match self.names.program.args[args][nth] {
                        Arg::Ty(arg) => self.holds_var(arg, index),
                        Arg::Value(_) => false,
                    }
                })
            }
            TyKind::Fn(FnTy { params, ret }) => {
                (0..self.names.program.ty_lists[params].len()).any(|nth| {
                    let param = self.names.program.ty_lists[params][nth];
                    self.holds_var(param, index)
                }) || self.holds_var(ret, index)
            }
            _ => false,
        }
    }

    /// Whether two values of generic arguments are one. A value not stated yet becomes the
    /// other.
    fn is_same_value(&mut self, found: ValueId, expected: ValueId) -> bool {
        let values = &self.names.program.values;
        let (Ok(found), Ok(expected)) = (
            self.infer.resolve_value(values, found),
            self.infer.resolve_value(values, expected),
        ) else {
            return true;
        };
        if found == expected {
            return true;
        }
        match (values[found], values[expected]) {
            (Value::Infer { index, .. }, _) => self.infer.bind_value(index, Ok(expected)),
            (_, Value::Infer { index, .. }) => self.infer.bind_value(index, Ok(found)),
            _ => return false,
        }
        true
    }
}
