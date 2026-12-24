//! A generic type with its arguments put in for its parameters.

use alloc::vec::Vec;
use core::ops::Range;

use collections::index;

use crate::program::Program;
use crate::program::comptime_value::{Comptime, ComptimeValue};
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::instance_error::InstanceError;
use crate::program::lazy::Lazy;
use crate::program::ty::{Arg, ArgsId, AssocTy, ClosureTy, DynTy, TupleField, TyId, TyKind};
use crate::value::{Value, ValueId};

impl Program {
    /// `ty` with the argument of each generic parameter in it, from `args`, put in. A
    /// reference to an error, and a tuple that holds one, is the error. With no arguments a
    /// parameter stays itself.
    pub(crate) fn subst(&mut self, ty: TyId, args: ArgsId) -> TyId {
        self.subst_in(ty, args, None)
    }

    /// What [`subst`](Self::subst) gives, with each associated type of a parameter in it as
    /// [`normalize_in`](Self::normalize_in) gives it where the bounds `env` hold.
    pub(crate) fn subst_in(&mut self, ty: TyId, args: ArgsId, env: Option<&Range<u32>>) -> TyId {
        let facts = self.types.facts(ty);
        if !(facts.holds_param || facts.holds_assoc || facts.names_value) {
            return ty;
        }
        match self.types[ty] {
            TyKind::Param(_) if args == Self::NO_ARGS => ty,
            TyKind::Param(param) => match self.types.args[args][index::to_usize(param.index)] {
                Arg::Ty(ty) => ty,
                Arg::Value(_) => unreachable!("a type parameter's argument is a type"),
            },
            TyKind::Assoc(AssocTy { item, args: inner }) => {
                let args = self.subst_args_in(inner, args, env);
                let assoc = AssocTy { item, args };
                match env {
                    Some(env) => self.normalize_in(assoc, env),
                    None => self.normalize(assoc),
                }
            }
            TyKind::Adt { def, args: inner } => {
                let inner = self.subst_args_in(inner, args, env);
                self.types.intern(TyKind::Adt { def, args: inner })
            }
            TyKind::Closure(ClosureTy { def, args: inner }) => {
                let args = self.subst_args_in(inner, args, env);
                self.types.intern(TyKind::Closure(ClosureTy { def, args }))
            }
            TyKind::Fn(fn_ty) => {
                let fn_ty = self.subst_fn(fn_ty, args, env);
                self.types.intern(TyKind::Fn(fn_ty))
            }
            TyKind::Ref {
                mutability,
                pointee,
            } => {
                let pointee = self.subst_in(pointee, args, env);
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
                let pointee = self.subst_in(pointee, args, env);
                if self.types[pointee] == TyKind::Error {
                    return pointee;
                }
                self.types.intern(TyKind::Ptr {
                    mutability,
                    pointee,
                })
            }
            TyKind::Tuple(fields) => {
                let mut substituted = Vec::with_capacity(self.types.tuples[fields].len());
                for nth in 0..self.types.tuples[fields].len() {
                    let field = self.types.tuples[fields][nth];
                    substituted.push(TupleField {
                        name: field.name,
                        ty: self.subst_in(field.ty, args, env),
                    });
                }
                self.tuple(&mut substituted)
            }
            TyKind::Array { elem, len } => {
                let elem = self.subst_in(elem, args, env);
                if self.types[elem] == TyKind::Error {
                    return elem;
                }
                let len = self.subst_value(len, args);
                self.types.intern(TyKind::Array { elem, len })
            }
            TyKind::Slice(elem) => {
                let elem = self.subst_in(elem, args, env);
                if self.types[elem] == TyKind::Error {
                    return elem;
                }
                self.types.intern(TyKind::Slice(elem))
            }
            TyKind::Dyn(dyn_ty) => {
                let args = self.subst_args_in(dyn_ty.args, args, env);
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
        self.subst_args_in(inner, args, None)
    }

    /// What [`subst_args`](Self::subst_args) gives, as [`subst_in`](Self::subst_in) does.
    pub(crate) fn subst_args_in(
        &mut self,
        inner: ArgsId,
        args: ArgsId,
        env: Option<&Range<u32>>,
    ) -> ArgsId {
        if self.types.args[inner].is_empty() {
            return inner;
        }
        let mut substituted = Vec::with_capacity(self.types.args[inner].len());
        for nth in 0..self.types.args[inner].len() {
            substituted.push(match self.types.args[inner][nth] {
                Arg::Ty(ty) => Arg::Ty(self.subst_in(ty, args, env)),
                Arg::Value(value) => Arg::Value(self.subst_value(value, args)),
            });
        }
        self.types.args.intern(&substituted)
    }

    /// A value with the argument of a value parameter, from `args`, put in where it is one, and
    /// what was computed in place of a binding's name.
    pub(crate) fn subst_value(&self, value: ValueId, args: ArgsId) -> ValueId {
        match self.types.values[value] {
            Value::Named { def, .. } => match self.comptimes[DefId::new(def)] {
                Lazy::Done(Ok(Comptime {
                    value: ComptimeValue::Value(value),
                    ..
                })) => value,
                _ => value,
            },
            Value::Param { .. } if args == Self::NO_ARGS => value,
            Value::Param { index, .. } => match self.types.args[args][index::to_usize(index)] {
                Arg::Value(value) => value,
                Arg::Ty(_) => unreachable!("a value parameter's argument is a value"),
            },
            _ => value,
        }
    }

    /// Whether a type holds no parameter and nothing unknown: a value of it is laid out.
    pub(crate) fn is_concrete(&self, ty: TyId) -> bool {
        self.types.facts(ty).is_concrete()
    }

    /// Finds the types of the fields of a type a body holds, where it is a struct or an
    /// enum with arguments, and of each type it holds by value, which a body's places reach:
    /// and the layout of each of them that is concrete. A struct or an enum of no
    /// parameters has its found so once every one is read. No declaration holds itself by value,
    /// but what an impl gives for an associated type may, which is reported.
    pub(crate) fn fill(&mut self, ty: TyId) {
        match self.types[ty] {
            TyKind::Adt { args, .. } => {
                if self.field_tys.contains_key(&ty) {
                    if let Some(nth) = self.filling.iter().position(|&open| open == ty)
                        && self.holds_itself(nth)
                    {
                        self.broken_tys.insert(ty, ());
                    }
                    return;
                }
                // One whose fields are an error holds what is reported.
                let Some(fields) = self.held_fields(ty) else {
                    self.broken_tys.insert(ty, ());
                    return;
                };
                // To find one may compute a value, which fills types of its own.
                let mut substituted = Vec::with_capacity(fields.len());
                let is_concrete = self.types.args_facts(args).is_concrete();
                for field in fields {
                    let declared = self.fields[index::to_usize(field)].ty;
                    let mut field = self.subst(declared, args);
                    // An argument has not the trait, which is reported where the type is named.
                    if is_concrete && self.types.facts(field).holds_assoc {
                        field = self.types.intern(TyKind::Error);
                    }
                    substituted.push(field);
                }
                let start = index::from_usize(self.substituted.len());
                self.substituted.extend(substituted);
                let run = start..index::from_usize(self.substituted.len());
                self.field_tys.insert(ty, run.clone());
                self.filling.push(ty);
                for nth in run {
                    let field = self.substituted[index::to_usize(nth)];
                    let is_endless =
                        self.filling.len() >= Self::FILL_DEPTH_MAX && self.holds_itself(0);
                    if !is_endless {
                        self.fill(field);
                    }
                    if is_endless || self.is_broken(field) {
                        self.broken_tys.insert(ty, ());
                    }
                }
                self.filling.pop();
                if self.is_concrete(ty) {
                    self.lay_out(ty);
                }
            }
            TyKind::Tuple(fields) => {
                for nth in 0..self.types.tuples[fields].len() {
                    self.fill(self.types.tuples[fields][nth].ty);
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

    /// How many types may hold one another by value where an impl gives one of them: past it, they
    /// have no end.
    const FILL_DEPTH_MAX: usize = 128;

    /// Reports the field that makes a type hold itself by value, of the types being filled in from
    /// the one at `first`: the first with an associated type in it, once a field. `false` where none
    /// has one, as then their declarations say where they end.
    fn holds_itself(&mut self, first: usize) -> bool {
        for nth in first..self.filling.len() {
            let ty = self.filling[nth];
            let TyKind::Adt { def, .. } = self.types[ty] else {
                unreachable!("a struct or an enum has fields");
            };
            let fields = self.adt_fields(def).expect("its fields are filled in");
            let mut fields = self.fields(fields).iter();
            let Some(&field) = fields.find(|field| self.types.facts(field.ty).holds_assoc) else {
                continue;
            };
            let at = self.field_location(def, &field);
            let is_same = |error: &SemaError| match *error {
                SemaError::Instance(InstanceError::HoldsItself { at: other, .. }) => other == at,
                _ => false,
            };
            if !self.errors.iter().any(is_same) {
                self.errors
                    .push(SemaError::Instance(InstanceError::HoldsItself { ty, at }));
            }
            return true;
        }
        false
    }

    /// Whether the fields of `ty`, a type [`fill`](Self::fill) has met, or of one it holds by
    /// value, are an error: nothing reads them, so no body that holds one runs.
    pub(crate) fn is_broken(&self, ty: TyId) -> bool {
        if self.broken_tys.is_empty() {
            return false;
        }
        match self.types[ty] {
            TyKind::Adt { .. } => self.broken_tys.contains_key(&ty),
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.is_broken(field.ty)),
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => self.is_broken(elem),
            TyKind::Closure(_) => self.is_broken(self.captures(ty)),
            _ => false,
        }
    }
}
