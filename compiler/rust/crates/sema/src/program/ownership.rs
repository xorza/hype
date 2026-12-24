//! What the end of a value of a type runs, and whether one is copied.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use collections::{IndexMap, index};
use syntax::Mutability;

use crate::program::def::{DefId, Parent};
use crate::program::destroys::Destroys;
use crate::program::lang::LangItem;
use crate::program::must_close::MustClose;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, Closing, Sizing, TyId, TyKind};
use crate::program::{Params, Program};

impl Program {
    /// Whether a value of the type is copied where a place that holds one is given away,
    /// where the bounds `env` of `predicates` hold: a number, a `bool`, `()`, a `&` and a
    /// tuple and an array of them, and a type that implements the library's `Copy`. Any
    /// other is given away with `.move()`, and a `&mut` is lent or moved.
    pub(crate) fn is_copy(&mut self, ty: TyId, env: Range<u32>) -> bool {
        match self.copy_rule(ty) {
            CopyRule::Copied => true,
            CopyRule::Moved => false,
            CopyRule::Parts(parts) => parts
                .into_iter()
                .all(|part| self.is_copy(part, env.clone())),
            CopyRule::Impl => self.lang.get(LangItem::Copy).is_some_and(|copy| {
                let args = self.types.args.intern(&[Arg::Ty(ty)]);
                self.solve(TraitRef { def: copy, args }, env).is_ok()
            }),
        }
    }

    /// A type that is neither `Copy` nor a text and that a value of `ty` refers to, through however
    /// many references, where there is one.
    pub(crate) fn moved_behind(&mut self, ty: TyId) -> Option<TyId> {
        let mut seen = IndexMap::new();
        let mut open = vec![ty];
        while let Some(ty) = open.pop() {
            if seen.insert(ty, ()).is_some() {
                continue;
            }
            self.fill(ty);
            match self.types[ty] {
                TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } => {
                    let lent = match self.types[pointee] {
                        TyKind::Str => continue,
                        TyKind::Slice(elem) => elem,
                        _ => pointee,
                    };
                    if !self.is_copy(ty, 0..0) {
                        return Some(ty);
                    }
                    if !self.is_copy(lent, 0..0) {
                        return Some(lent);
                    }
                    open.push(lent);
                }
                TyKind::Adt { .. } => {
                    let fields = self.field_tys.get(&ty).expect("filled in above");
                    let fields = index::to_usize(fields.start)..index::to_usize(fields.end);
                    open.extend_from_slice(&self.substituted[fields]);
                }
                TyKind::Tuple(fields) => {
                    open.extend(self.types.tuples[fields].iter().map(|field| field.ty));
                }
                TyKind::Array { elem, .. } => open.push(elem),
                TyKind::Closure(_) => open.push(self.captures(ty)),
                _ => {}
            }
        }
        None
    }

    /// Whether a value of the type has no size the type states: a `Str`, a slice, a `dyn`, a
    /// closure as the `fn` that hides it, or a parameter or an associated type marked `@unsized`,
    /// which may stand for one. A `fn` held by value is no such value: it is two words that lend one.
    pub(crate) fn is_unsized(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_) | TyKind::Fn(_) => true,
            TyKind::Param(param) => param.marks.sizing == Sizing::Unsized,
            TyKind::Assoc(assoc) => self.unsized_assocs.contains_key(&assoc.item),
            _ => false,
        }
    }

    /// What the language says of copying a value of the type.
    pub(crate) fn copy_rule(&self, ty: TyId) -> CopyRule {
        match self.types[ty] {
            // A literal with no type yet is a number, and an error is reported once.
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Ptr { .. }
            | TyKind::Infer(_)
            | TyKind::Error => CopyRule::Copied,
            // One whose arguments are not all known is asked of again, as a variable is.
            TyKind::Assoc(_) if self.types.facts(ty).holds_infer => CopyRule::Copied,
            TyKind::Ref { mutability, .. } => match mutability {
                Mutability::Shared => CopyRule::Copied,
                Mutability::Mutable => CopyRule::Moved,
            },
            // A closure is written where a `fn` is taken, and moved there.
            TyKind::Str
            | TyKind::Slice(_)
            | TyKind::Dyn(_)
            | TyKind::Fn(_)
            | TyKind::Closure(_) => CopyRule::Moved,
            TyKind::Tuple(fields) => CopyRule::Parts(
                self.types.tuples[fields]
                    .iter()
                    .map(|field| field.ty)
                    .collect(),
            ),
            TyKind::Array { elem, .. } => CopyRule::Parts(vec![elem]),
            TyKind::Adt { .. } | TyKind::Param(_) | TyKind::Assoc(_) => CopyRule::Impl,
        }
    }

    /// Whether the end of a value of the type is written as a drop: a struct's and an
    /// enum's, which is where what they hold ends, a tuple's and a closure's that holds one,
    /// a `fn` held by value, which owns what its closure captured, and one that may be any type.
    pub(crate) fn needs_drop(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Adt { .. } | TyKind::Param(_) | TyKind::Assoc(_) | TyKind::Fn(_) => true,
            TyKind::Closure(_) => self.needs_drop(self.captures(ty)),
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.needs_drop(field.ty)),
            TyKind::Array { elem, .. } => self.needs_drop(elem),
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Slice(_)
            | TyKind::Dyn(_)
            | TyKind::Ref { .. }
            | TyKind::Ptr { .. }
            | TyKind::Infer(_)
            | TyKind::Error => false,
        }
    }

    /// Whether a struct or an enum, `def`, has a destructor of its own: an impl of `Destroy`
    /// for some arguments at the least.
    pub(crate) fn has_destructor(&self, def: DefId) -> bool {
        self.destroys.get(&def) == Some(&Destroys::Own)
    }

    /// Whether ending a value of the type may run a destructor: a struct's or an enum's that
    /// [`destroys`](Self::destroys) holds, or that holds such an argument by value, as a
    /// tuple, an array and a closure may; a type parameter may be any type. A `fn` by value is
    /// a loan of its closure, whose captures end where it is written.
    pub(crate) fn may_destroy(&self, ty: TyId) -> bool {
        self.destroys_with(ty, Params::AsMarked)
    }

    /// [`may_destroy`](Self::may_destroy), with each type parameter taken as `params` says.
    fn destroys_with(&self, ty: TyId, params: Params) -> bool {
        match self.types[ty] {
            TyKind::Adt { def, args } => {
                let start = index::to_usize(self.generics[def].start);
                self.destroys.contains_key(&def)
                    || self.types.args[args].iter().enumerate().any(|(nth, &arg)| {
                        matches!(arg, Arg::Ty(arg) if self.generic_params[start + nth].held.by_value
                            && self.destroys_with(arg, params))
                    })
            }
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.destroys_with(field.ty, params)),
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => self.destroys_with(elem, params),
            TyKind::Closure(_) => self.destroys_with(self.captures(ty), params),
            // Any type may stand behind it, and any may an impl give.
            TyKind::Dyn(_) | TyKind::Assoc(_) => true,
            TyKind::Param(_) => params == Params::AsMarked,
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Fn(_)
            | TyKind::Ref { .. }
            | TyKind::Ptr { .. }
            | TyKind::Infer(_)
            | TyKind::Error => false,
        }
    }

    /// Whether a value of the type is must-close: of a struct or an enum that is, or that
    /// holds a must-close argument by value, a tuple that holds one, or a type parameter
    /// marked `@must_close`, whose argument may be one.
    pub(crate) fn is_must_close(&self, ty: TyId) -> bool {
        self.closes(ty, Params::AsMarked)
    }

    /// [`is_must_close`](Self::is_must_close), with each type parameter taken as `params`
    /// says.
    fn closes(&self, ty: TyId, params: Params) -> bool {
        match self.types[ty] {
            TyKind::Adt { def, args } => {
                let start = index::to_usize(self.generics[def].start);
                self.must_close.contains_key(&def)
                    || self.types.args[args].iter().enumerate().any(|(nth, &arg)| {
                        matches!(arg, Arg::Ty(arg) if self.generic_params[start + nth].held.by_value
                            && self.closes(arg, params))
                    })
            }
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.closes(field.ty, params)),
            TyKind::Array { elem, .. } => self.closes(elem, params),
            TyKind::Param(param) => {
                params == Params::AsMarked && param.marks.closing == Closing::MustClose
            }
            // No closure captures one, whose captures are not known until its body's end.
            _ => false,
        }
    }

    /// Finds each struct and enum that holds a must-close value, once every one's fields are
    /// read: one more each round but the last.
    pub(crate) fn find_must_close(&mut self) {
        for _ in 0..=self.defs.len() {
            let mut is_changed = false;
            for def in self.defs.ids() {
                if self.must_close.contains_key(&def) {
                    continue;
                }
                let Some(fields) = self.adt_fields(def) else {
                    continue;
                };
                // A field of a parameter makes the type must-close where its argument is.
                if self
                    .fields(fields)
                    .iter()
                    .any(|field| self.closes(field.ty, Params::Dropped))
                {
                    self.must_close.insert(def, MustClose::Holds);
                    is_changed = true;
                }
            }
            if !is_changed {
                return;
            }
        }
        unreachable!("each round but the last finds a struct or an enum");
    }

    /// Finds each struct and enum that holds a value whose ending may run a destructor, once
    /// every impl of `Destroy` is read: one more each round but the last.
    pub(crate) fn find_destroys(&mut self) {
        for _ in 0..=self.defs.len() {
            let mut is_changed = false;
            for def in self.defs.ids() {
                if self.destroys.contains_key(&def) {
                    continue;
                }
                let Some(fields) = self.adt_fields(def) else {
                    continue;
                };
                // A field of a parameter destroys where its argument does.
                if self
                    .fields(fields)
                    .iter()
                    .any(|field| self.destroys_with(field.ty, Params::Dropped))
                {
                    self.destroys.insert(def, Destroys::Holds);
                    is_changed = true;
                }
            }
            if !is_changed {
                return;
            }
        }
        unreachable!("each round but the last finds a struct or an enum");
    }

    /// Whether the function `def` is a destructor: `Destroy`'s, or an impl's of it.
    pub(crate) fn is_destructor(&self, def: DefId) -> bool {
        let Some(destroy) = self.lang.get(LangItem::Destroy) else {
            return false;
        };
        match self.defs[def].parent {
            Parent::Trait(owner) => owner == destroy,
            Parent::Impl(block) => self.impls[block]
                .header()
                .is_some_and(|header| header.def == destroy),
            Parent::Module | Parent::Body(_) => false,
        }
    }
}

/// What the language says of copying a value of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CopyRule {
    Copied,
    Moved,
    /// Copied where each of these is.
    Parts(Vec<TyId>),
    /// Copied where an impl of the library's `Copy`, or a bound, says.
    Impl,
}
