//! What the program keeps of closures and `fn` types: the captures of each closure type, and
//! what a call through a `fn` depends on.

use alloc::vec::Vec;

use hype_collections::{Id, index};

use crate::program::Program;
use crate::program::adt_region::DeclaredRegion;
use crate::program::signature::ResultSource;
use crate::program::ty::{ArgsId, ClosureTy, FnTy, PositionsId, TyId, TyKind, TysId};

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
        let ret = self.subst(fn_ty.ret, args);
        FnTy {
            params: self.subst_tys(fn_ty.params, args),
            ret,
            from: fn_ty.from,
            given: self.given_through(fn_ty.ret, fn_ty.given, ret),
            threads: fn_ty.threads,
        }
    }

    /// The given regions of a `fn`'s result, `ret`, which is `declared`, whose given ones are
    /// `given`, with types put in for some of its parts.
    pub(crate) fn given_through(
        &mut self,
        declared: TyId,
        given: PositionsId,
        ret: TyId,
    ) -> PositionsId {
        if declared == ret {
            return given;
        }
        let found = self.given_in(declared, given, ret);
        self.positions.intern(&found)
    }

    /// What [`Self::given_through`] finds, before it is kept.
    pub(crate) fn given_in(&self, declared: TyId, given: PositionsId, ret: TyId) -> Vec<u32> {
        let before = &self.positions[given];
        let mut given = Vec::new();
        // The positions among the regions of the result as declared, and as it is.
        let (mut declared_next, mut next) = (0, 0);
        self.declared_regions(declared, ret, &mut |region, count| {
            if let DeclaredRegion::Written { .. } = region {
                let kept = (0..count).filter(|nth| before.contains(&(declared_next + nth)));
                given.extend(kept.map(|nth| next + nth));
                declared_next += count;
            } else {
                given.extend(next..next + count);
            }
            next += count;
        });
        given
    }

    /// The parameters of a function or a `fn`, of the type `fn_ty`, that its result depends on
    /// where the result holds a reference of the call's: those `from` names, and by `DESIGN.md`'s
    /// rule each reference parameter. They are counted from `first`, where the first of them
    /// stands among what the call is given.
    pub(crate) fn function_result_from(&mut self, fn_ty: FnTy, first: u32) -> Id<[ResultSource]> {
        let sources: Vec<ResultSource> = self.result_borrows(fn_ty, first).collect();
        self.result_sources.intern(&sources)
    }

    /// What [`Self::function_result_from`] finds, before it is kept.
    pub(crate) fn result_borrows(
        &self,
        fn_ty: FnTy,
        first: u32,
    ) -> impl Iterator<Item = ResultSource> + '_ {
        let given = self.positions[fn_ty.given].len();
        let holds = index::to_usize(self.region_count(fn_ty.ret)) > given;
        let named = &self.positions[fn_ty.from];
        (0..)
            .zip(&self.ty_lists[fn_ty.params])
            .filter(move |&(nth, &ty)| {
                holds
                    && if named.is_empty() {
                        matches!(self.types[ty], TyKind::Ref { .. })
                            && self.effect_of_pair(ty).is_none()
                    } else {
                        named.contains(&nth)
                    }
            })
            .map(move |(nth, &ty)| match self.types[ty] {
                TyKind::Ref { .. } => ResultSource::Borrow(first + nth),
                _ => ResultSource::Whole(first + nth),
            })
    }
}
