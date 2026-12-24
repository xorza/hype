//! What the program keeps of closures and `fn` types: the captures of each closure type, and
//! which regions of a `fn`'s result and of its parameters are given.

use alloc::vec::Vec;
use core::ops::Range;

use crate::program::Program;
use crate::program::adt_region::DeclaredRegion;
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

    /// Each of a list of types with the arguments `args` put in, as [`subst_in`](Self::subst_in)
    /// does.
    pub(crate) fn subst_tys(
        &mut self,
        tys: TysId,
        args: ArgsId,
        env: Option<&Range<u32>>,
    ) -> TysId {
        let mut substituted = Vec::with_capacity(self.types.lists[tys].len());
        for nth in 0..self.types.lists[tys].len() {
            substituted.push(self.subst_in(self.types.lists[tys][nth], args, env));
        }
        self.types.lists.intern(&substituted)
    }

    /// A `fn` type with the arguments `args` put in, as [`subst_in`](Self::subst_in) does.
    pub(crate) fn subst_fn(&mut self, fn_ty: FnTy, args: ArgsId, env: Option<&Range<u32>>) -> FnTy {
        let ret = self.subst_in(fn_ty.ret, args, env);
        let params = self.subst_tys(fn_ty.params, args, env);
        FnTy {
            head: fn_ty.head,
            params,
            ret,
            given: self.given_through(fn_ty.ret, fn_ty.given, ret),
            given_params: self.given_params_through(fn_ty.params, fn_ty.given_params, params),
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
        let mut found = GivenRegions::new(&self.positions[given]);
        found.read(self, declared, ret);
        found.given
    }

    /// The given regions of a `fn`'s parameters, `params`, which are `declared`, whose given ones
    /// are `given`, with types put in for some of their parts.
    pub(crate) fn given_params_through(
        &mut self,
        declared: TysId,
        given: PositionsId,
        params: TysId,
    ) -> PositionsId {
        if declared == params {
            return given;
        }
        let found = self.given_params_in(declared, given, params);
        self.positions.intern(&found)
    }

    /// What [`Self::given_params_through`] finds, before it is kept.
    pub(crate) fn given_params_in(
        &self,
        declared: TysId,
        given: PositionsId,
        params: TysId,
    ) -> Vec<u32> {
        let mut found = GivenRegions::new(&self.positions[given]);
        for (&declared, &param) in self.types.lists[declared]
            .iter()
            .zip(&self.types.lists[params])
        {
            found.read(self, declared, param);
        }
        found.given
    }
}

/// The given regions of types read one after another, each as declared and as it is.
struct GivenRegions<'a> {
    /// Those of the types as declared.
    before: &'a [u32],
    given: Vec<u32>,
    /// How many regions the types read have, as declared and as they are.
    declared_count: u32,
    count: u32,
}

impl<'a> GivenRegions<'a> {
    const fn new(before: &'a [u32]) -> Self {
        Self {
            before,
            given: Vec::new(),
            declared_count: 0,
            count: 0,
        }
    }

    fn read(&mut self, program: &Program, declared: TyId, ty: TyId) {
        program.declared_regions(declared, ty, &mut |region, count| {
            if let DeclaredRegion::Written { .. } = region {
                let is_given = |nth: &u32| self.before.contains(&(self.declared_count + nth));
                let kept = (0..count).filter(is_given);
                self.given.extend(kept.map(|nth| self.count + nth));
                self.declared_count += count;
            } else {
                self.given.extend(self.count..self.count + count);
            }
            self.count += count;
        });
    }
}
