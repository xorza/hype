//! Where a package's program starts: its `main` or one of its tests, and what the result ends the
//! program with.

use alloc::string::ToString;
use alloc::vec::Vec;
use core::fmt;

use collections::index;
use source::Location;
use syntax::{IntType, Mutability, Visibility};

use crate::mir::Mir;
use crate::program::Program;
use crate::program::condition::Conditions;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::SemaError;
use crate::program::error::effect_error::EffectError;
use crate::program::error::instance_error::InstanceError;
use crate::program::error::lang_error::{LangError, LangUse};
use crate::program::error::resolve_error::ResolveError;
use crate::program::instance::{Instance, InstanceId};
use crate::program::lang::LangItem;
use crate::program::lazy::Lazy;
use crate::program::package::{PackageId, Role, Symbol};
use crate::program::signature::Signature;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, ArgsId, DynTy, ThreadMarks, TyId, TyKind};
use crate::program::used_effect::{Passing, UsedEffect};
use crate::value::Value;

/// What a run starts at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entry {
    /// The `fn main` of the module `main`.
    Main,
    /// A `test "…"`.
    Test,
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Main => "`main`",
            Self::Test => "a test",
        })
    }
}

/// What a `main` or a test returns.
#[derive(Debug, Clone, Copy)]
enum EntryResult {
    /// Nothing, or a `u8` of a `main`.
    Status,
    /// A `Result` of either, whose `Err` is of the type `error`.
    Fallible { error: TyId },
}

/// The error a `main` or a test returns, by a reference to it, `error`, and as a `&dyn Show`,
/// `shown`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StartError {
    pub(crate) error: TyId,
    pub(crate) shown: TyId,
}

/// A test, and what runs it.
#[derive(Debug, Clone, Copy)]
struct TestRun {
    def: DefId,
    start: InstanceId,
}

impl Program {
    /// Finds each package's `fn main`, in its module `main`, and makes the instance of it its
    /// run starts at, or reports why there is none. Then as much for the tests: those of a
    /// dependency are held to their shape and never run.
    pub(super) fn entries(&mut self) {
        let main = self.symbols.intern("main");
        let path = self.paths.intern(&[main]);
        for package in self.packages.ids() {
            let module = self.packages[package].modules.get(&path);
            let def = module.and_then(|&module| self.modules[module].items.get(&main));
            let Some(&def) = def.filter(|&&def| self.defs[def].kind == DefKind::Fn) else {
                self.executable_of_nothing(package);
                continue;
            };
            if self.written_generic_count(def) != 0 {
                let at = self.def_location(def);
                self.errors
                    .push(SemaError::Instance(InstanceError::GenericMain { at }));
                continue;
            }
            if self.condition_of(def) != Conditions::ALWAYS {
                let at = self.def_location(def);
                self.errors
                    .push(SemaError::Resolve(ResolveError::WhenOfLanguage { at }));
                continue;
            }
            let Some((instance, ends)) = self.entry_instance(Entry::Main, def) else {
                continue;
            };
            self.packages[package].entry = Some(instance);
            if let Some(EntryResult::Fallible { error }) = ends
                && self.errors.is_empty()
            {
                let started = self.start(Entry::Main, instance, Some(error));
                self.packages[package].entry = Some(started);
            }
        }
        let tests: Vec<DefId> = self
            .modules
            .iter()
            .flat_map(|module| module.tests.values().copied())
            .collect();
        let mut runs = Vec::new();
        for def in tests {
            let package = self.modules[self.defs[def].module].package;
            let made = self.entry_instance(Entry::Test, def);
            if let Some((instance, Some(ends))) = made
                && self.errors.is_empty()
                && self.packages[package].place.role == Role::Built
                && self.is_test_there(def)
            {
                let error = match ends {
                    EntryResult::Status => None,
                    EntryResult::Fallible { error } => Some(error),
                };
                let start = self.start(Entry::Test, instance, error);
                runs.push((package, TestRun { def, start }));
            }
        }
        for package in self.packages.ids() {
            let runs = runs.iter().filter(|&&(of, _)| of == package);
            let runs: Vec<TestRun> = runs.map(|&(_, run)| run).collect();
            if !runs.is_empty() {
                self.start_tests(&runs);
            }
        }
    }

    /// Reports a name of an executable in the manifest of `package`, which has no `fn main`.
    fn executable_of_nothing(&mut self, package: PackageId) {
        let package = &self.packages[package];
        let file = package.manifest_file;
        if let Ok(manifest) = package.manifest()
            && let Some(span) = manifest.executable_at()
        {
            let at = Location { file, span };
            self.errors
                .push(SemaError::Instance(InstanceError::ExecutableOfNothing {
                    at,
                }));
        }
    }

    /// The instance of `def`, an `entry` of its package, with the default implementation of each
    /// effect it uses, and what it returns, where a run ends with that. An error is reported.
    fn entry_instance(
        &mut self,
        entry: Entry,
        def: DefId,
    ) -> Option<(InstanceId, Option<EntryResult>)> {
        let at = self.def_location(def);
        // One that could not be read is reported as that.
        let Lazy::Done(Ok(signature)) = self.signatures[def] else {
            return None;
        };
        let heap = self.lang.get(LangItem::Heap);
        let is_heap =
            |ty: TyId| matches!(self.types[ty], TyKind::Adt { def, .. } if Some(def) == heap);
        let written = index::to_usize(self.written_count(signature));
        let params = &self.types.lists[signature.params][..written];
        let is_taken = params.len() <= 1 && params.iter().all(|&param| is_heap(param));
        let ends = self.entry_result(entry, signature.ret);
        if !is_taken || ends.is_none() {
            self.errors
                .push(SemaError::Instance(InstanceError::EntrySignature {
                    entry,
                    at,
                }));
        }
        if let Some(EntryResult::Fallible { error }) = ends {
            self.entry_error(entry, error, at);
        }
        let args = self.default_implementations(entry, signature, at)?;
        let instance = self.instances.intern(Instance { def, args });
        // One with an error has no body, and is reported.
        if args != Self::NO_ARGS
            && self.generic_mirs.contains_key(&def)
            && !self.mirs.contains_key(&instance)
        {
            let made = self.instantiate(instance);
            made.expect("its generic body is kept");
        }
        Some((instance, ends))
    }

    /// The type of the default implementation of each effect `entry` uses, of `signature`, as the
    /// arguments of its instance: `None` where one has none, which is reported at `at`.
    fn default_implementations(
        &mut self,
        entry: Entry,
        signature: Signature,
        at: Location,
    ) -> Option<ArgsId> {
        let mut args = Vec::new();
        let mut is_whole = true;
        for nth in 0..self.effects[signature.effects].len() {
            let UsedEffect {
                def: effect,
                passing,
            } = self.effects[signature.effects][nth];
            if passing == Passing::Table {
                self.errors.push(SemaError::Effect(EffectError::EntryDyn {
                    entry,
                    effect,
                    at,
                }));
                is_whole = false;
                continue;
            }
            if let Some(&block) = self.effect_defaults.get(&effect) {
                let header = self.impls[block].header();
                let header = header.expect("a default's header was read");
                args.push(Arg::Ty(self.self_arg(header)));
            } else {
                self.errors
                    .push(SemaError::Effect(EffectError::EntryEffect {
                        entry,
                        effect,
                        at,
                    }));
                is_whole = false;
            }
        }
        is_whole.then(|| self.types.args.intern(&args))
    }

    /// What `ret` is as the type `entry` returns: `None` where no run ends with one.
    fn entry_result(&mut self, entry: Entry, ret: TyId) -> Option<EntryResult> {
        let u8_ty = self.types.intern(TyKind::Int(IntType::U8));
        let is_status =
            |ty: TyId| self.types[ty] == TyKind::Unit || entry == Entry::Main && ty == u8_ty;
        if is_status(ret) {
            return Some(EntryResult::Status);
        }
        let TyKind::Adt { def, args } = self.types[ret] else {
            return None;
        };
        if self.lang.get(LangItem::Result) != Some(def) {
            return None;
        }
        let error = self.args_ty(args, 1);
        is_status(self.args_ty(args, 0)).then_some(EntryResult::Fallible { error })
    }

    /// Holds the type of the error of an `entry` to what ends a run with one: it is shown, and
    /// then dropped. An error is reported at `at`.
    fn entry_error(&mut self, entry: Entry, ty: TyId, at: Location) {
        for item in [LangItem::Show, LangItem::MainFailed] {
            if self.lang.get(item).is_none() {
                let by = LangUse::EntryError(entry);
                self.errors
                    .push(SemaError::Lang(LangError::LangMissing { item, by, at }));
                return;
            }
        }
        if self.is_must_close(ty) {
            self.errors
                .push(SemaError::Instance(InstanceError::EntryErrorKept {
                    entry,
                    ty,
                    at,
                }));
            return;
        }
        let def = self.lang.get(LangItem::Show).expect("found above");
        let args = self.types.args.intern(&[Arg::Ty(ty)]);
        if self.solve(TraitRef { def, args }, 0..0).is_err() {
            self.errors
                .push(SemaError::Instance(InstanceError::EntryErrorHidden {
                    entry,
                    ty,
                    at,
                }));
        }
    }

    /// The function a run starts at that ends as `called`, an `entry`, does: it takes nothing,
    /// calls it, and returns the status. An error of the type `error` is shown first.
    fn start(&mut self, entry: Entry, called: InstanceId, error: Option<TyId>) -> InstanceId {
        let error = error.map(|error| {
            let show = self.lang.get(LangItem::Show);
            let shown = self.types.intern(TyKind::Dyn(DynTy {
                def: show.expect("an error is shown by it"),
                args: Self::NO_ARGS,
                threads: ThreadMarks::NONE,
            }));
            let [error, shown] = [error, shown].map(|pointee| {
                self.types.intern(TyKind::Ref {
                    mutability: Mutability::Shared,
                    pointee,
                })
            });
            StartError { error, shown }
        });
        let at = self.instances[called].def;
        let mir = Mir::of_start(self, called, error, self.defs[at].node);
        let name = match entry {
            Entry::Main => self.symbols.intern("start"),
            Entry::Test => {
                let name = alloc::format!("{}.start", self.item_name(at));
                self.symbols.intern(&name)
            }
        };
        self.push_start(name, at, mir)
    }

    /// Makes what an executable of the tests `runs` of a package starts at, which the compiler in Hype
    /// builds and this one prints alone. A library with nothing that says which to run is reported, but
    /// for the tests of `core`, which can name no library.
    fn start_tests(&mut self, runs: &[TestRun]) {
        let at = runs[0].def;
        for item in [LangItem::IsTest, LangItem::NoTest] {
            if self.lang.get(item).is_none() {
                if self.core == Some(self.modules[self.defs[at].module].package) {
                    return;
                }
                let (by, at) = (LangUse::Test, self.def_location(at));
                self.errors
                    .push(SemaError::Lang(LangError::LangMissing { item, by, at }));
                return;
            }
        }
        let tests: Vec<_> = runs
            .iter()
            .map(|&TestRun { def, start }| {
                let name = self.test_name(def).to_string();
                let name = Value::Str(self.symbols.intern(&name));
                (self.types.values.intern(name), start)
            })
            .collect();
        let mir = Mir::of_tests(self, &tests, self.defs[at].node);
        let name = self.symbols.intern("tests.start");
        self.push_start(name, at, mir);
    }

    /// Declares the function `name` of the compiler's own, written where `at` is, that takes
    /// nothing, returns a status and has the body `mir`.
    fn push_start(&mut self, name: Symbol, at: DefId, mir: Mir) -> InstanceId {
        let Def { module, node, .. } = self.defs[at];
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
        let signature = self.signature(at);
        self.signatures[def] = Lazy::Done(Ok(Signature {
            params: self.types.lists.intern(&[]),
            ret,
            effects: Self::NO_EFFECTS,
            ..signature
        }));
        self.bodies[def] = Lazy::Done(Ok(()));
        self.prepare(&mir, def)
            .expect("the body before `main` holds what is known alone");
        let instance = self.instances.intern(Instance {
            def,
            args: Self::NO_ARGS,
        });
        self.keep_mir(instance, mir);
        instance
    }
}
