//! What the program keeps of closures and `fn` types: the captures of each closure type, and
//! what a call through a `fn` depends on.

use alloc::vec::Vec;

use hype_collections::Id;

use crate::program::Program;
use crate::program::signature::ResultSource;
use crate::program::ty::{ArgsId, ClosureTy, FnTy, TyId, TyKind, TysId};

impl Program {
    /// The captures of a closure type a body holds, as a tuple of them, or `()`.
    pub(crate) fn captures(&self, closure: TyId) -> TyId {
        *self
            .closure_tuples
            .get(&closure)
            .expect("a closure type a body holds has its captures")
    }

    /// Finds the captures of a closure type, with its arguments put in, where they are not
    /// found yet: of a closure whose captures are known.
    pub(crate) fn fill_closure(&mut self, closure: TyId) {
        if self.closure_tuples.contains_key(&closure) {
            return;
        }
        let TyKind::Closure(ClosureTy { def, args }) = self.types[closure] else {
            unreachable!("a closure's captures are a closure type's");
        };
        let declared = *self
            .closure_captures
            .get(&def)
            .expect("a closure's captures are known once its body is checked");
        let captures = self.subst(declared, args);
        self.closure_tuples.insert(closure, captures);
    }

    /// Each of a list of types with the arguments `args` put in.
    pub(crate) fn subst_tys(&mut self, tys: TysId, args: ArgsId) -> TysId {
        let mut substituted = Vec::with_capacity(self.ty_lists[tys].len());
        for nth in 0..self.ty_lists[tys].len() {
            substituted.push(self.subst(self.ty_lists[tys][nth], args));
        }
        self.ty_lists.intern(&substituted)
    }

    /// A `fn` type with the arguments `args` put in.
    pub(crate) fn subst_fn(&mut self, fn_ty: FnTy, args: ArgsId) -> FnTy {
        FnTy {
            params: self.subst_tys(fn_ty.params, args),
            ret: self.subst(fn_ty.ret, args),
        }
    }

    /// The parameters of a function or a `fn`'s, `params`, that its result, `ret`, depends on
    /// by `DESIGN.md`'s rule: each reference parameter, where the result holds a reference,
    /// counted from `first`, where the first of `params` stands among what the call is given.
    pub(crate) fn function_result_from(
        &mut self,
        params: TysId,
        ret: TyId,
        first: u32,
    ) -> Id<[ResultSource]> {
        let sources: Vec<ResultSource> = self.result_borrows(params, ret, first).collect();
        self.result_sources.intern(&sources)
    }

    /// What [`Self::function_result_from`] finds, before it is kept.
    pub(crate) fn result_borrows(
        &self,
        params: TysId,
        ret: TyId,
        first: u32,
    ) -> impl Iterator<Item = ResultSource> + '_ {
        let holds = self.region_count(ret) > 0;
        (first..)
            .zip(&self.ty_lists[params])
            .filter(move |&(_, &ty)| {
                let is_reference = matches!(self.types[ty], TyKind::Ref { .. });
                holds && is_reference && self.effect_of_pair(ty).is_none()
            })
            .map(|(nth, _)| ResultSource::Borrow(nth))
    }
}
