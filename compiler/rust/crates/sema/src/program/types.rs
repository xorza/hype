use alloc::vec::Vec;
use core::ops::Index;

use collections::{Id, Interner, SideTable, SliceInterner};

use crate::program::ty::{
    Arg, ArgsId, AssocTy, ClosureTy, DynTy, FnTy, ParamTy, TupleField, TyId, TyKind,
};
use crate::value::{Value, ValueId};

/// The most nodes a type a program works with has: a function or an impl whose type doubles each
/// time it asks for itself passes no depth a walk of the type ends at.
pub(crate) const NODES_MAX: u32 = 65_536;

/// What is so of a type anywhere in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TyFacts {
    pub(crate) holds_param: bool,
    pub(crate) holds_assoc: bool,
    pub(crate) holds_infer: bool,
    pub(crate) holds_error: bool,
    /// Whether it holds the name of a value in place of the value, [`Value::Named`].
    pub(crate) names_value: bool,
    /// Whether it holds a closure's own type.
    pub(crate) holds_closure: bool,
    /// Whether it holds a `fn` that takes or gives a value of one.
    pub(crate) holds_fn_of_closure: bool,
    /// How many types it is written with, [`NODES_MAX`] + 1 where they are more.
    pub(crate) node_count: u32,
}

impl TyFacts {
    fn and(self, other: Self) -> Self {
        Self {
            holds_param: self.holds_param || other.holds_param,
            holds_assoc: self.holds_assoc || other.holds_assoc,
            holds_infer: self.holds_infer || other.holds_infer,
            holds_error: self.holds_error || other.holds_error,
            names_value: self.names_value || other.names_value,
            holds_closure: self.holds_closure || other.holds_closure,
            holds_fn_of_closure: self.holds_fn_of_closure || other.holds_fn_of_closure,
            node_count: (self.node_count + other.node_count).min(NODES_MAX + 1),
        }
    }

    /// Whether it holds no parameter and nothing unknown.
    pub(crate) const fn is_concrete(self) -> bool {
        !(self.holds_param
            || self.holds_assoc
            || self.holds_infer
            || self.holds_error
            || self.names_value)
    }
}

/// The types of a program, and the lists they are made of.
#[derive(Debug, Default)]
pub(crate) struct Types {
    kinds: Interner<TyKind>,
    facts: SideTable<TyKind, TyFacts>,
    pub(crate) lists: SliceInterner<TyId>,
    pub(crate) tuples: SliceInterner<TupleField>,
    pub(crate) args: SliceInterner<Arg>,
    pub(crate) values: Interner<Value>,
}

impl Types {
    /// The id of a type interned, or `None` where it is not.
    pub(crate) fn get(&self, kind: &TyKind) -> Option<TyId> {
        self.kinds.get(kind)
    }

    pub(crate) fn intern(&mut self, kind: TyKind) -> TyId {
        let ty = self.kinds.intern(kind);
        if ty.index() == self.facts.len() {
            let mut facts = TyFacts {
                holds_param: matches!(kind, TyKind::Param(_)),
                holds_assoc: matches!(kind, TyKind::Assoc(_)),
                holds_infer: matches!(kind, TyKind::Infer(_)),
                holds_error: kind == TyKind::Error,
                names_value: false,
                holds_closure: matches!(kind, TyKind::Closure(_)),
                holds_fn_of_closure: false,
                node_count: 1,
            };
            self.any_part(ty, |part| {
                facts = facts.and(self.arg_facts(part));
                false
            });
            facts.holds_fn_of_closure |= matches!(kind, TyKind::Fn(_)) && facts.holds_closure;
            let _: Id<TyKind> = self.facts.push(facts);
        }
        ty
    }

    pub(crate) fn facts(&self, ty: TyId) -> TyFacts {
        self.facts[ty]
    }

    /// What is so of any of some arguments, and of how many types they are.
    pub(crate) fn args_facts(&self, args: ArgsId) -> TyFacts {
        self.args[args]
            .iter()
            .fold(TyFacts::default(), |facts, &arg| {
                facts.and(self.arg_facts(arg))
            })
    }

    pub(crate) fn arg_facts(&self, arg: Arg) -> TyFacts {
        match arg {
            Arg::Ty(ty) => self.facts[ty],
            Arg::Value(value) => TyFacts {
                holds_param: matches!(self.values[value], Value::Param { .. }),
                holds_infer: matches!(self.values[value], Value::Infer { .. }),
                names_value: matches!(self.values[value], Value::Named { .. }),
                ..TyFacts::default()
            },
        }
    }

    /// Whether each of some arguments is known, and holds no parameter.
    pub(crate) fn are_concrete(&self, args: ArgsId) -> bool {
        let args = self.args[args].iter();
        args.copied().all(|arg| self.arg_facts(arg).is_concrete())
    }

    /// Whether each of some arguments is the generic parameter at its own position.
    pub(crate) fn are_params(&self, args: ArgsId) -> bool {
        (0..).zip(&self.args[args]).all(|(nth, &arg)| match arg {
            Arg::Ty(ty) => {
                matches!(self.kinds[ty], TyKind::Param(ParamTy { index, .. }) if index == nth)
            }
            Arg::Value(value) => {
                matches!(self.values[value], Value::Param { index, .. } if index == nth)
            }
        })
    }

    /// Whether `is_sought` holds of a type or a value `ty` is written with, one level down.
    pub(crate) fn any_part(&self, ty: TyId, mut is_sought: impl FnMut(Arg) -> bool) -> bool {
        match self.kinds[ty] {
            TyKind::Adt { args, .. }
            | TyKind::Assoc(AssocTy { args, .. })
            | TyKind::Dyn(DynTy { args, .. })
            | TyKind::Closure(ClosureTy { args, .. }) => {
                self.args[args].iter().any(|&arg| is_sought(arg))
            }
            TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } | TyKind::Slice(pointee) => {
                is_sought(Arg::Ty(pointee))
            }
            TyKind::Array { elem, len } => is_sought(Arg::Ty(elem)) || is_sought(Arg::Value(len)),
            TyKind::Fn(FnTy { params, ret, .. }) => {
                self.lists[params]
                    .iter()
                    .any(|&param| is_sought(Arg::Ty(param)))
                    || is_sought(Arg::Ty(ret))
            }
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| is_sought(Arg::Ty(field.ty))),
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Param(_)
            | TyKind::Infer(_)
            | TyKind::Error => false,
        }
    }

    /// Pushes to `out` each value of `arg` that is a [`Value::Named`].
    pub(crate) fn values_named(&self, arg: Arg, out: &mut Vec<ValueId>) {
        if !self.arg_facts(arg).names_value {
            return;
        }
        match arg {
            Arg::Value(value) => out.push(value),
            Arg::Ty(ty) => {
                self.any_part(ty, |part| {
                    self.values_named(part, out);
                    false
                });
            }
        }
    }

    /// Whether the parameter at the position `nth` is anywhere in `arg`.
    pub(crate) fn holds_param(&self, arg: Arg, nth: u32) -> bool {
        if !self.arg_facts(arg).holds_param {
            return false;
        }
        match arg {
            Arg::Value(value) => {
                matches!(self.values[value], Value::Param { index, .. } if index == nth)
            }
            Arg::Ty(ty) => match self.kinds[ty] {
                TyKind::Param(param) => param.index == nth,
                _ => self.any_part(ty, |part| self.holds_param(part, nth)),
            },
        }
    }
}

impl Index<TyId> for Types {
    type Output = TyKind;

    fn index(&self, ty: TyId) -> &TyKind {
        &self.kinds[ty]
    }
}
