//! Where a package's program starts: its `main`, and what its result ends the program with.

use alloc::vec::Vec;

use hype_collections::index;
use hype_source::Location;
use hype_syntax::{IntType, Mutability, Passing, Visibility};

use crate::mir::Mir;
use crate::program::Program;
use crate::program::def::{Def, DefKind, Parent};
use crate::program::effect::UsedEffect;
use crate::program::error::{LangUse, SemaError};
use crate::program::instance::{Instance, InstanceId};
use crate::program::lang::LangItem;
use crate::program::lazy::Lazy;
use crate::program::signature::Signature;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, ArgsId, DynTy, TyId, TyKind};

/// What a `main` returns.
#[derive(Debug, Clone, Copy)]
enum MainResult {
    /// Nothing, or a `u8`.
    Status,
    /// A `Result` of either, whose `Err` is of the type `error`.
    Fallible { error: TyId },
}

impl Program {
    /// Finds each package's `fn main`, in its module `main`, and makes the instance of it its
    /// run starts at, or reports why there is none.
    pub(super) fn entries(&mut self) {
        let main = self.symbols.intern("main");
        let path = self.paths.intern(&[main]);
        for package in self.packages.ids() {
            let module = self.packages[package].modules.get(&path);
            let def = module.and_then(|&module| self.modules[module].items.get(&main));
            let Some(&def) = def.filter(|&&def| self.defs[def].kind == DefKind::Fn) else {
                continue;
            };
            let at = self.def_location(def);
            if self.written_generic_count(def) != 0 {
                self.errors.push(SemaError::GenericMain { at });
                continue;
            }
            // One that could not be read is reported as that.
            let Lazy::Done(Ok(signature)) = self.signatures[def] else {
                continue;
            };
            let heap = self.lang.get(LangItem::Heap);
            let is_heap =
                |ty: TyId| matches!(self.types[ty], TyKind::Adt { def, .. } if Some(def) == heap);
            let written = index::to_usize(self.written_count(signature));
            let params = &self.ty_lists[signature.params][..written];
            let is_taken = params.len() <= 1 && params.iter().all(|&param| is_heap(param));
            let ends = self.main_result(signature.ret);
            if !is_taken || ends.is_none() {
                self.errors.push(SemaError::MainSignature { at });
            }
            if let Some(MainResult::Fallible { error }) = ends {
                self.main_error(error, at);
            }
            let Some(args) = self.default_implementations(signature, at) else {
                continue;
            };
            let instance = self.instances.intern(Instance { def, args });
            self.packages[package].entry = Some(instance);
            // One with an error has no body, and is reported.
            if args != Self::NO_ARGS && self.generic_mirs.contains_key(&def) {
                let made = self.instantiate(instance);
                made.expect("its generic body is kept");
            }
            if let Some(MainResult::Fallible { error }) = ends
                && self.errors.is_empty()
            {
                let started = self.start(instance, error);
                self.packages[package].entry = Some(started);
            }
        }
    }

    /// The type of the default implementation of each effect `main` uses, of `signature`, as the
    /// arguments of its instance: `None` where one has none, which is reported at `at`.
    fn default_implementations(&mut self, signature: Signature, at: Location) -> Option<ArgsId> {
        let mut args = Vec::new();
        let mut is_whole = true;
        for nth in 0..self.effects[signature.effects].len() {
            let UsedEffect {
                def: effect,
                passing,
            } = self.effects[signature.effects][nth];
            if passing == Passing::Dyn {
                self.errors.push(SemaError::MainDyn { effect, at });
                is_whole = false;
                continue;
            }
            if let Some(&block) = self.effect_defaults.get(&effect) {
                let header = self.impls[block].header();
                let header = header.expect("a default's header was read");
                args.push(Arg::Ty(self.self_arg(header)));
            } else {
                self.errors.push(SemaError::MainEffect { effect, at });
                is_whole = false;
            }
        }
        is_whole.then(|| self.args.intern(&args))
    }

    /// What `ret` is as the type a `main` returns: `None` where no program ends with one.
    fn main_result(&mut self, ret: TyId) -> Option<MainResult> {
        let u8_ty = self.types.intern(TyKind::Int(IntType::U8));
        let is_status = |ty: TyId| ty == u8_ty || self.types[ty] == TyKind::Unit;
        if is_status(ret) {
            return Some(MainResult::Status);
        }
        let TyKind::Adt { def, args } = self.types[ret] else {
            return None;
        };
        if self.lang.get(LangItem::Result) != Some(def) {
            return None;
        }
        let error = self.args_ty(args, 1);
        is_status(self.args_ty(args, 0)).then_some(MainResult::Fallible { error })
    }

    /// Holds the type of a `main`'s error to what ends the program with one: it is shown, and
    /// then dropped. An error is reported at `at`.
    fn main_error(&mut self, ty: TyId, at: Location) {
        for item in [LangItem::Show, LangItem::MainFailed] {
            if self.lang.get(item).is_none() {
                let by = LangUse::MainError;
                self.errors.push(SemaError::LangMissing { item, by, at });
                return;
            }
        }
        if self.is_must_close(ty) {
            self.errors.push(SemaError::MainErrorKept { ty, at });
            return;
        }
        let def = self.lang.get(LangItem::Show).expect("found above");
        let args = self.args.intern(&[Arg::Ty(ty)]);
        if self.solve(TraitRef { def, args }, 0..0).is_err() {
            self.errors.push(SemaError::MainErrorHidden { ty, at });
        }
    }

    /// The function a program starts at whose `main`, `main`, returns a `Result` with an
    /// `error`: it calls `main`, and returns the status. Its body is the compiler's, written where `main` is.
    fn start(&mut self, main: InstanceId, error: TyId) -> InstanceId {
        let Def { module, node, .. } = self.defs[self.instances[main].def];
        let name = self.symbols.intern("start");
        let def = self.push_def(Def {
            kind: DefKind::Fn,
            name,
            module,
            node,
            visibility: Visibility::Private,
            parent: Parent::Module,
        });
        let row = self.generics.push(0..0);
        debug_assert_eq!(row, def);
        let row = self.bounds.push(0..0);
        debug_assert_eq!(row, def);
        let ret = self.types.intern(TyKind::Int(IntType::U8));
        let signature = self.signature(self.instances[main].def);
        self.signatures[def] = Lazy::Done(Ok(Signature {
            params: self.ty_lists.intern(&[]),
            ret,
            effects: Self::NO_EFFECTS,
            ..signature
        }));
        self.bodies[def] = Lazy::Done(Ok(()));
        let show = self.lang.get(LangItem::Show);
        let shown = self.types.intern(TyKind::Dyn(DynTy {
            def: show.expect("an error is shown by it"),
            args: Self::NO_ARGS,
        }));
        let error = self.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee: error,
        });
        let shown = self.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee: shown,
        });
        let mir = Mir::of_start(self, main, error, shown, node);
        self.prepare(&mir, def);
        let instance = self.instances.intern(Instance {
            def,
            args: Self::NO_ARGS,
        });
        self.keep_mir(instance, mir);
        instance
    }
}
