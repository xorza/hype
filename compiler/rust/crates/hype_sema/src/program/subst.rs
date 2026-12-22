//! A generic type with its arguments put in for its parameters.

use alloc::vec::Vec;

use hype_collections::index;

use crate::program::Program;
use crate::program::ty::{Arg, ArgsId, AssocTy, ClosureTy, DynTy, FnTy, TupleField, TyId, TyKind};
use crate::value::{Value, ValueId};

impl Program {
    /// `ty` with the argument of each generic parameter in it, from `args`, put in. A
    /// reference to an error, and a tuple that holds one, is the error.
    pub(crate) fn subst(&mut self, ty: TyId, args: ArgsId) -> TyId {
        match self.types[ty] {
            TyKind::Param(param) => match self.args[args][index::to_usize(param.index)] {
                Arg::Ty(ty) => ty,
                Arg::Value(_) => unreachable!("a type parameter's argument is a type"),
            },
            TyKind::Assoc(AssocTy { item, args: inner }) => {
                let args = self.subst_args(inner, args);
                self.normalize(AssocTy { item, args })
            }
            TyKind::Adt { def, args: inner } => {
                let inner = self.subst_args(inner, args);
                self.types.intern(TyKind::Adt { def, args: inner })
            }
            TyKind::Closure(ClosureTy { def, args: inner }) => {
                let args = self.subst_args(inner, args);
                self.types.intern(TyKind::Closure(ClosureTy { def, args }))
            }
            TyKind::Fn(fn_ty) => {
                let fn_ty = self.subst_fn(fn_ty, args);
                self.types.intern(TyKind::Fn(fn_ty))
            }
            TyKind::Ref {
                mutability,
                pointee,
            } => {
                let pointee = self.subst(pointee, args);
                if self.types[pointee] == TyKind::Error {
                    return pointee;
                }
                self.types.intern(TyKind::Ref {
                    mutability,
                    pointee,
                })
            }
            TyKind::Ptr {
                mutability,
                pointee,
            } => {
                let pointee = self.subst(pointee, args);
                if self.types[pointee] == TyKind::Error {
                    return pointee;
                }
                self.types.intern(TyKind::Ptr {
                    mutability,
                    pointee,
                })
            }
            TyKind::Tuple(fields) => {
                let mut substituted = Vec::with_capacity(self.tuples[fields].len());
                for nth in 0..self.tuples[fields].len() {
                    let field = self.tuples[fields][nth];
                    substituted.push(TupleField {
                        name: field.name,
                        ty: self.subst(field.ty, args),
                    });
                }
                self.tuple(&mut substituted)
            }
            TyKind::Array { elem, len } => {
                let elem = self.subst(elem, args);
                if self.types[elem] == TyKind::Error {
                    return elem;
                }
                let len = self.subst_value(len, args);
                self.types.intern(TyKind::Array { elem, len })
            }
            TyKind::Slice(elem) => {
                let elem = self.subst(elem, args);
                if self.types[elem] == TyKind::Error {
                    return elem;
                }
                self.types.intern(TyKind::Slice(elem))
            }
            TyKind::Dyn(dyn_ty) => {
                let args = self.subst_args(dyn_ty.args, args);
                self.types.intern(TyKind::Dyn(DynTy { args, ..dyn_ty }))
            }
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Infer(_)
            | TyKind::Error => ty,
        }
    }

    /// Arguments with the argument of each generic parameter in them, from `args`, put in.
    pub(crate) fn subst_args(&mut self, inner: ArgsId, args: ArgsId) -> ArgsId {
        if self.args[inner].is_empty() {
            return inner;
        }
        let mut substituted = Vec::with_capacity(self.args[inner].len());
        for nth in 0..self.args[inner].len() {
            substituted.push(match self.args[inner][nth] {
                Arg::Ty(ty) => Arg::Ty(self.subst(ty, args)),
                Arg::Value(value) => Arg::Value(self.subst_value(value, args)),
            });
        }
        self.args.intern(&substituted)
    }

    /// A value with the argument of a value parameter, from `args`, put in where it is one.
    pub(crate) fn subst_value(&self, value: ValueId, args: ArgsId) -> ValueId {
        match self.values[value] {
            Value::Param { index, .. } => match self.args[args][index::to_usize(index)] {
                Arg::Value(value) => value,
                Arg::Ty(_) => unreachable!("a value parameter's argument is a value"),
            },
            _ => value,
        }
    }

    /// Whether a type holds no parameter and nothing unknown: a value of it is laid out.
    pub(crate) fn is_concrete(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Param(_) | TyKind::Assoc(_) | TyKind::Infer(_) | TyKind::Error => false,
            TyKind::Fn(FnTy { params, ret, .. }) => {
                self.ty_lists[params]
                    .iter()
                    .all(|&param| self.is_concrete(param))
                    && self.is_concrete(ret)
            }
            TyKind::Adt { args, .. }
            | TyKind::Dyn(DynTy { args, .. })
            | TyKind::Closure(ClosureTy { args, .. }) => {
                self.args[args].iter().all(|&arg| match arg {
                    Arg::Ty(ty) => self.is_concrete(ty),
                    Arg::Value(value) => !matches!(
                        self.values[value],
                        Value::Param { .. } | Value::Infer { .. }
                    ),
                })
            }
            TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } | TyKind::Slice(pointee) => {
                self.is_concrete(pointee)
            }
            TyKind::Array { elem, len } => {
                self.is_concrete(elem)
                    && !matches!(self.values[len], Value::Param { .. } | Value::Infer { .. })
            }
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .all(|field| self.is_concrete(field.ty)),
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str => true,
        }
    }

    /// Finds the types of the fields of a type a body holds, where it is a struct or an
    /// enum with arguments, and of each type it holds by value, which a body's places reach:
    /// and the layout of each of them that is concrete. A struct or an enum of no
    /// parameters has its found so once every one is read. Types are held by value without a
    /// circle, so this ends.
    pub(crate) fn fill(&mut self, ty: TyId) {
        match self.types[ty] {
            TyKind::Adt { args, .. } => {
                if self.field_tys.contains_key(&ty) {
                    return;
                }
                // One whose fields are an error holds what is reported.
                let Some(fields) = self.held_fields(ty) else {
                    self.broken_tys.insert(ty, ());
                    return;
                };
                let start = index::from_usize(self.substituted.len());
                for field in fields {
                    let declared = self.fields[index::to_usize(field)].ty;
                    let substituted = self.subst(declared, args);
                    self.substituted.push(substituted);
                }
                let run = start..index::from_usize(self.substituted.len());
                self.field_tys.insert(ty, run.clone());
                for nth in run {
                    let field = self.substituted[index::to_usize(nth)];
                    self.fill(field);
                    if self.is_broken(field) {
                        self.broken_tys.insert(ty, ());
                    }
                }
                if self.is_concrete(ty) {
                    self.lay_out(ty);
                }
            }
            TyKind::Tuple(fields) => {
                for nth in 0..self.tuples[fields].len() {
                    self.fill(self.tuples[fields][nth].ty);
                }
            }
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => self.fill(elem),
            TyKind::Closure(_) => {
                self.fill_closure(ty);
                self.fill(self.captures(ty));
            }
            _ => {}
        }
    }

    /// Whether the fields of `ty`, a type [`fill`](Self::fill) has met, or of one it holds by
    /// value, are an error: nothing reads them, so no body that holds one runs.
    pub(crate) fn is_broken(&self, ty: TyId) -> bool {
        if self.broken_tys.is_empty() {
            return false;
        }
        match self.types[ty] {
            TyKind::Adt { .. } => self.broken_tys.contains_key(&ty),
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| self.is_broken(field.ty)),
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => self.is_broken(elem),
            TyKind::Closure(_) => self.is_broken(self.captures(ty)),
            _ => false,
        }
    }
}
