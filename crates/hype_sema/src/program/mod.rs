use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::fmt::Write;
use core::ops::Range;

use hype_collections::{
    Id, IndexMap, Interner, SideTable, SliceInterner, StrInterner, Table, index,
};
use hype_source::{Diagnostic, FileId, LineCol, Location, Place, SourceFile};
use hype_syntax::{Ast, BitWidth, IntType, Mutability, Node, NodeId, Signedness, TokenId};
use hype_target::Target;

use crate::check::Checker;
use crate::mir::destroy::Destroyer;
use crate::mir::operators::Operators;
use crate::mir::{BlockId, Callee, Mir, Operand, Projection, Rvalue, Slot, Statement, Terminator};
use crate::program::adt_region::{AdtRegion, Variance};
use crate::program::comptime::{Comptime, Global, GlobalId};
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::destroys::Destroys;
use crate::program::error::{DynWhy, SemaError};
use crate::program::field::Field;
use crate::program::generic_param::{GenericParam, Held};
use crate::program::impl_block::{ImplBlock, ImplId, ImplOf, Owner};
use crate::program::instance::{Caller, Instance, InstanceId};
use crate::program::intrinsic::Intrinsic;
use crate::program::lang::{LangItem, LangItems, LangTy};
use crate::program::layout_marker::LayoutMarker;
use crate::program::lazy::Lazy;
use crate::program::manifest::Manifest;
use crate::program::module::{Module, ModuleId};
use crate::program::must_close::MustClose;
use crate::program::package::{Package, PackageId, Symbol};
use crate::program::reported::Reported;
use crate::program::signature::{Arity, ResultSource, Signature};
use crate::program::solve::{Called, Source, Unmet};
use crate::program::trait_ref::{Bound, TraitRef};
use crate::program::ty::{
    Arg, ArgsId, AssocTy, Closing, ClosureTy, DynTy, FnTy, ParamTy, TupleField, TupleId, TyId,
    TyKind, TysId, VarKind,
};
use crate::program::variant::Variant;
use crate::program::vtable::VTable;
use crate::resolve::Local;
use crate::resolve::Resolver;
use crate::resolve::collect::Collector;
use crate::value::layout::Layout;
use crate::value::panic_kind::PanicKind;
use crate::value::scalar::{Repr, Scalar};
use crate::value::{Value, ValueId, ValueText};

pub(crate) mod adt_region;
pub(crate) mod builtin;
pub(crate) mod closure;
pub(crate) mod comptime;
pub(crate) mod def;
pub(crate) mod destroys;
pub(crate) mod error;
pub(crate) mod field;
pub(crate) mod generic_param;
pub(crate) mod impl_block;
pub(crate) mod instance;
pub(crate) mod intrinsic;
pub(crate) mod lang;
pub(crate) mod lang_operator;
pub(crate) mod layout_marker;
pub(crate) mod lazy;
pub(crate) mod manifest;
pub(crate) mod module;
pub(crate) mod must_close;
pub(crate) mod package;
pub(crate) mod package_name;
pub(crate) mod reported;
pub(crate) mod signature;
pub(crate) mod solve;
pub(crate) mod trait_ref;
pub(crate) mod ty;
pub(crate) mod variant;
pub(crate) mod vtable;

/// Everything known about the packages being compiled, and the one owner of it. It reads no
/// file: whoever does hands each one over as its text.
#[derive(Debug)]
pub struct Program {
    /// What the program is compiled for, which `target()` gives it.
    pub(crate) target: Target,
    pub(crate) files: Table<SourceFile>,
    /// The tree of each file, parsed as the file is added.
    pub(crate) asts: SideTable<SourceFile, Ast>,
    /// The module each file is the text of: none for a manifest.
    file_modules: SideTable<SourceFile, Option<ModuleId>>,
    /// Every name, and the text of every string literal.
    pub(crate) symbols: StrInterner,
    pub(crate) paths: SliceInterner<Symbol>,
    pub(crate) packages: Table<Package>,
    pub(crate) modules: Table<Module>,
    pub(crate) defs: Table<Def>,
    pub(crate) impls: Table<ImplBlock>,
    /// The function of each name that a type's `impl` blocks declare.
    pub(crate) methods: IndexMap<(Owner, Symbol), DefId>,
    /// The method or associated type of each name that a trait declares.
    pub(crate) trait_items: IndexMap<(DefId, Symbol), DefId>,
    /// The function or associated type of each name an impl of a trait declares.
    pub(crate) impl_items: IndexMap<(ImplId, Symbol), DefId>,
    /// The type each associated type of an impl of a trait is, read with the impl's header.
    pub(crate) assoc_values: IndexMap<DefId, Result<TyId, Reported>>,
    /// Every impl of a trait whose header is read without an error, by its trait, in order.
    pub(crate) trait_impls: Vec<(DefId, ImplId)>,
    /// The bounds of every definition and `impl` block, each one's a run: a definition's
    /// has its block's or its trait's first.
    pub(crate) predicates: Vec<Bound>,
    /// Each definition's run of `predicates`: a trait's holds what it bounds `Self` by.
    pub(crate) bounds: SideTable<Def, Range<u32>>,
    /// Each `impl` block's run of `predicates`.
    pub(crate) impl_bounds: SideTable<ImplBlock, Range<u32>>,
    /// Where each impl that asked in turn for a trait not met is written, each error's a run.
    pub(crate) unmet_chains: Vec<Location>,
    /// What [`solve`](Self::solve) found of each goal that holds nothing being inferred, by
    /// the goal and the run of `predicates` that held: found once every impl is listed.
    pub(crate) solutions: IndexMap<(TraitRef, u32, u32), Result<Source, Unmet>>,
    /// The library items the compiler must find, each where a package declares it.
    pub(crate) lang: LangItems,
    pub(crate) types: Interner<TyKind>,
    pub(crate) ty_lists: SliceInterner<TyId>,
    pub(crate) tuples: SliceInterner<TupleField>,
    pub(crate) args: SliceInterner<Arg>,
    pub(crate) values: Interner<Value>,
    /// The generic parameters of every definition and `impl` block, each one's a run.
    pub(crate) generic_params: Vec<GenericParam>,
    /// Each definition's run of `generic_params`: a function of an `impl` block has the
    /// block's, then its own.
    pub(crate) generics: SideTable<Def, Range<u32>>,
    /// Each `impl` block's run of `generic_params`.
    pub(crate) impl_generics: SideTable<ImplBlock, Range<u32>>,
    /// What each function's declaration states, read when first asked for.
    pub(crate) signatures: SideTable<Def, Lazy<Signature>>,
    /// Each function's run of the parameters its result depends on, by `Signature`.
    pub(crate) result_sources: SliceInterner<ResultSource>,
    /// The fields of every struct read so far, each struct's a run in the order declared.
    pub(crate) fields: Vec<Field>,
    /// Each struct's run of `fields`, read when first asked for.
    pub(crate) struct_fields: SideTable<Def, Lazy<Range<u32>>>,
    /// Where each struct's field of a name is in the struct.
    pub(crate) field_indices: IndexMap<(DefId, Symbol), u32>,
    /// The variants of every enum read so far, each enum's a run in the order declared.
    pub(crate) variants: Vec<Variant>,
    /// Each enum's run of `variants`, read when first asked for.
    pub(crate) enum_variants: SideTable<Def, Lazy<Range<u32>>>,
    /// Where each enum's variant of a name is in the enum.
    pub(crate) variant_indices: IndexMap<(DefId, Symbol), u32>,
    /// Each struct and enum that is must-close, found once every one's fields are read.
    pub(crate) must_close: IndexMap<DefId, MustClose>,
    /// The structs and enums whose value may run a destructor where it ends, for some
    /// arguments at the least.
    pub(crate) destroys: IndexMap<DefId, Destroys>,
    /// The region of each struct and enum that holds a reference, found once every one's
    /// fields are read.
    pub(crate) adt_regions: IndexMap<DefId, AdtRegion>,
    /// The type of each field of a struct or an enum with arguments, its arguments put in
    /// for its parameters, as a run of `substituted`, in the order of its fields' run: a type
    /// a body holds, and every one it holds by value.
    pub(crate) field_tys: IndexMap<TyId, Range<u32>>,
    pub(crate) substituted: Vec<TyId>,
    /// The layout of each struct and enum of no parameter that has one. Any other type has
    /// its own by what it is: [`layout`](Self::layout) gives both.
    pub(crate) layouts: IndexMap<TyId, Layout>,
    /// Where each field of a struct or an enum that has a layout starts in it, as a run of
    /// `field_offsets` in the order of its fields' run.
    pub(crate) offsets: IndexMap<TyId, Range<u32>>,
    pub(crate) field_offsets: Vec<u64>,
    /// Every instance of a function a body without an error is, or calls.
    pub(crate) instances: Interner<Instance>,
    /// The call each instance of a generic function was first reached by.
    pub(crate) callers: IndexMap<InstanceId, Caller>,
    /// The body of each instance that was checked without an error, or of a generic function
    /// with its arguments put in: what runs.
    pub(crate) mirs: IndexMap<InstanceId, Mir>,
    /// The body of each generic function checked without an error, its parameters in it.
    pub(crate) generic_mirs: IndexMap<DefId, Mir>,
    /// What each instance of a generic function with a body states, its arguments put in.
    pub(crate) instance_signatures: IndexMap<InstanceId, Signature>,
    /// The table of each type a body that runs makes a `dyn` of, each one's instances a run
    /// of `vtable_slots`, in the order of `vtable_runs`.
    pub(crate) vtables: Interner<VTable>,
    pub(crate) vtable_runs: Vec<Range<u32>>,
    pub(crate) vtable_slots: Vec<InstanceId>,
    /// Whether each trait a `dyn` is made of is one a table holds every function of, and
    /// where not, the first function it cannot hold and why: asked once a body makes one.
    pub(crate) dyn_refusals: IndexMap<DefId, Option<(DefId, DynWhy)>>,
    /// What each closure captures, as a tuple of a field for each, by the name it has in
    /// the body: `&T`, `&mut T` or `T`, in the types of the body's own parameters. `()`
    /// where it captures nothing.
    pub(crate) closure_captures: IndexMap<DefId, TyId>,
    /// The function the compiler supplies that each function marked `@intrinsic` is, where
    /// it supplies one of its name.
    pub(crate) intrinsics: IndexMap<DefId, Result<Intrinsic, Reported>>,
    /// The captures of each closure type a body holds, with its arguments put in.
    pub(crate) closure_tuples: IndexMap<TyId, TyId>,
    /// Whether each function's body is checked, which is done when first asked for: by the
    /// check of every one, or by a comptime value that runs it.
    pub(crate) bodies: SideTable<Def, Lazy<()>>,
    /// What each `comptime` binding and condition computes, when first named.
    pub(crate) comptimes: SideTable<Def, Lazy<Comptime>>,
    /// The comptime values being computed, the innermost last: each waits on the next.
    pub(crate) comptime_chain: Vec<DefId>,
    /// The values comptime computed that are bytes, each one's a run of `global_bytes`.
    pub(crate) globals: Table<Global>,
    pub(crate) global_bytes: Vec<u8>,
    /// Whether every struct's and enum's fields are read, and what holds them is known, so a
    /// body is checked and a comptime value computed.
    pub(crate) are_structs_read: bool,
    pub(crate) limits: Limits,
    /// The text of each body checked, where the check is asked for it, as it is checked.
    pub(crate) hir_dump: Option<String>,
    /// What is wrong with the program beyond its syntax, which each tree holds.
    pub(crate) errors: Vec<SemaError>,
    is_checked: bool,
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

/// How far the check goes before it stops with an error: what a test lowers to reach it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    /// How many instances a program has at most.
    pub(crate) instance_count_max: usize,
    /// How many steps of the interpreter one comptime value takes at most.
    pub(crate) fuel: u64,
}

impl Limits {
    /// The bounds of a compiler's run: large enough that written code does not reach them,
    /// small enough that a program that would is an error, and not a hang.
    pub(crate) const RUN: Self = Self {
        instance_count_max: Program::INSTANCE_COUNT_MAX,
        fuel: 100_000_000,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self::RUN
    }
}

impl Program {
    /// A program with no package yet, compiled for `target`.
    pub fn new(target: Target) -> Self {
        Self {
            target,
            files: Table::default(),
            asts: SideTable::default(),
            file_modules: SideTable::default(),
            symbols: StrInterner::default(),
            paths: SliceInterner::default(),
            packages: Table::default(),
            modules: Table::default(),
            defs: Table::default(),
            impls: Table::default(),
            methods: IndexMap::default(),
            trait_items: IndexMap::default(),
            impl_items: IndexMap::default(),
            assoc_values: IndexMap::default(),
            trait_impls: Vec::new(),
            predicates: Vec::new(),
            bounds: SideTable::default(),
            impl_bounds: SideTable::default(),
            unmet_chains: Vec::new(),
            solutions: IndexMap::default(),
            lang: LangItems::default(),
            types: Interner::default(),
            ty_lists: SliceInterner::default(),
            tuples: SliceInterner::default(),
            args: SliceInterner::default(),
            values: Interner::default(),
            generic_params: Vec::new(),
            generics: SideTable::default(),
            impl_generics: SideTable::default(),
            signatures: SideTable::default(),
            result_sources: SliceInterner::default(),
            fields: Vec::new(),
            struct_fields: SideTable::default(),
            field_indices: IndexMap::default(),
            variants: Vec::new(),
            enum_variants: SideTable::default(),
            variant_indices: IndexMap::default(),
            must_close: IndexMap::default(),
            destroys: IndexMap::default(),
            adt_regions: IndexMap::default(),
            field_tys: IndexMap::default(),
            substituted: Vec::new(),
            layouts: IndexMap::default(),
            offsets: IndexMap::default(),
            field_offsets: Vec::new(),
            instances: Interner::default(),
            callers: IndexMap::default(),
            mirs: IndexMap::default(),
            generic_mirs: IndexMap::default(),
            instance_signatures: IndexMap::default(),
            vtables: Interner::default(),
            vtable_runs: Vec::new(),
            vtable_slots: Vec::new(),
            dyn_refusals: IndexMap::default(),
            closure_captures: IndexMap::default(),
            intrinsics: IndexMap::default(),
            closure_tuples: IndexMap::default(),
            bodies: SideTable::default(),
            comptimes: SideTable::default(),
            comptime_chain: Vec::new(),
            globals: Table::default(),
            global_bytes: Vec::new(),
            are_structs_read: false,
            limits: Limits::default(),
            hir_dump: None,
            errors: Vec::new(),
            is_checked: false,
        }
    }

    /// What the program is compiled for.
    pub const fn target(&self) -> Target {
        self.target
    }

    /// Adds a package by its manifest, which is parsed and read here, and the name of the
    /// folder it is in.
    pub fn add_package(&mut self, manifest: SourceFile, folder: &str) -> PackageId {
        assert!(!self.is_checked, "a checked program takes no package");
        let ast = Ast::parse_manifest(manifest.text());
        let file = self.files.push(manifest);
        let text = self.files[file].text();
        let manifest = Manifest::read(&ast, text, file, &mut self.symbols, &mut self.errors);
        self.add_ast(file, ast, None);
        self.packages.push(Package {
            manifest,
            manifest_file: file,
            folder: String::from(folder),
            modules: IndexMap::new(),
            dependencies: IndexMap::new(),
            is_dependency: false,
            entry: None,
        })
    }

    /// States that `from` reaches `to` by the name `name`, one of the dependencies its
    /// manifest names, as the driver found it.
    pub fn add_dependency(&mut self, from: PackageId, name: Symbol, to: PackageId) {
        assert!(!self.is_checked, "a checked program takes no package");
        assert_ne!(from, to, "a package depends on another");
        let previous = self.packages[from].dependencies.insert(name, to);
        assert!(previous.is_none(), "a package names each dependency once");
        self.packages[to].is_dependency = true;
    }

    /// Adds a module to a package, parsing its file. `path` is the module's path in the
    /// package, a part the name of a folder or of the file, as `["world", "map"]` for
    /// `src/world/map.hype`: not empty, and not one the package already has a module at. A
    /// part that is not written as a name is an error of the program, about the file.
    pub fn add_module(&mut self, package: PackageId, path: &[&str], file: SourceFile) -> ModuleId {
        assert!(!self.is_checked, "a checked program takes no module");
        assert!(!path.is_empty(), "a module has a name");
        let ast = Ast::parse(file.text());
        let file = self.files.push(file);
        let names = path;
        let symbols: Vec<Symbol> = names.iter().map(|name| self.symbols.intern(name)).collect();
        let path = self.paths.intern(&symbols);
        let module = self.modules.push(Module {
            package,
            path,
            file,
            items: IndexMap::new(),
            imports: IndexMap::new(),
        });
        self.add_ast(file, ast, Some(module));
        for (&part, name) in symbols.iter().zip(names) {
            if !Module::is_name(name) {
                self.errors.push(SemaError::ModuleName { module, part });
            }
        }
        let previous = self.packages[package].modules.insert(path, module);
        assert!(previous.is_none(), "a package has one module at a path");
        module
    }

    fn add_ast(&mut self, file: FileId, ast: Ast, module: Option<ModuleId>) {
        let row = self.asts.push(ast);
        debug_assert_eq!(row, file);
        let row = self.file_modules.push(module);
        debug_assert_eq!(row, file);
    }

    /// Checks every module added, once: what is wrong is in
    /// [`diagnostics`](Self::diagnostics) after it, and a function with nothing wrong has its
    /// body ready to run.
    /// A program with a syntax error is not checked: a tree with a part missing is not what
    /// was written, and an error found in it could be an error of the tree alone. As Go's
    /// compiler stops after the parser where a file does not parse.
    pub fn check(&mut self) {
        self.check_into(Limits::RUN);
    }

    /// [`check`](Self::check), and appends the body of each function that has nothing wrong
    /// as it is checked, with the type of every expression: what a test of the checker
    /// reads. A body lives no longer than its check, so this is the one time it can be
    /// written.
    pub fn check_with_hir(&mut self, hir: &mut String) {
        self.hir_dump = Some(String::new());
        self.check_into(Limits::RUN);
        hir.push_str(&self.hir_dump.take().expect("set above"));
    }

    /// How deep instances of generic functions are made inside one another: as rustc's
    /// `recursion_limit`, large enough that written code does not reach it, small enough
    /// that a function that makes a new instance of itself forever is an error and not a
    /// hang.
    pub(crate) const INSTANCE_DEPTH_MAX: u32 = 128;

    /// How many instances a program has at most. The depth holds no number, as two calls a
    /// level reach 2^128 under it: past this one a program is an error, not a check that
    /// runs out of memory.
    pub(crate) const INSTANCE_COUNT_MAX: usize = 1 << 20;

    /// The arguments of a definition with no generic parameters: the first list, as
    /// [`check_into`](Self::check_into) interns it first.
    pub(crate) const NO_ARGS: ArgsId = Id::new(0);

    fn check_into(&mut self, limits: Limits) {
        assert!(!self.is_checked, "a program is checked once");
        self.is_checked = true;
        self.limits = limits;
        let no_args = self.args.intern(&[]);
        assert_eq!(
            no_args,
            Self::NO_ARGS,
            "the first list interned is the empty one"
        );
        // The type of each tag an enum may have, which a body that reads one names.
        for bits in [8, 16, 32] {
            let width = BitWidth::new(bits).expect("8, 16 and 32 bits are widths");
            self.types.intern(TyKind::Int(IntType::Bits {
                signedness: Signedness::Unsigned,
                width,
            }));
        }
        if self.asts.iter().any(|ast| !ast.errors().is_empty()) {
            return;
        }
        // Each pass starts at the first module, and a program with none has nothing in it.
        let Some(first) = self.modules.ids().next() else {
            return;
        };
        Collector { program: self }.run();
        let mut resolver = Resolver::new(self, first);
        resolver.generics();
        resolver.imports();
        resolver.impls();
        resolver.bounds();
        resolver.assoc_values();
        resolver.coherence();
        resolver.structs();
        if resolver.lang_shapes().is_err() {
            return;
        }
        resolver.trait_impls();
        resolver.program.are_structs_read = true;
        Checker::new(resolver).run();
        self.entries();
        let roots = self.mirs.keys().map(|&root| (root, 0)).collect();
        // Every body is checked, and one with an error reported, so what is not reached is
        // not asked for.
        if self.reach_instances(roots).is_err() {
            self.assert_reported();
        }
    }

    /// Holds what a [`Reported`] says where a part of the program is left out for it: some
    /// error was told. So a wrong program that nothing is said of stops the compiler and is
    /// never taken for a right one, as rustc's
    /// [`delayed_bug`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_errors/struct.DiagCtxtHandle.html#method.delayed_bug)
    /// does.
    pub(crate) fn assert_reported(&self) {
        assert!(
            !self.errors.is_empty(),
            "a part of the program is wrong, and no error says so"
        );
    }

    /// What the `comptime` binding or condition `def` computes, named at `at`: computed the
    /// first time, once every struct and enum is read, where the body around it, if any,
    /// declared the names of `scope`. One that waits on itself, or on more than
    /// [`COMPTIME_DEPTH_MAX`](Self::COMPTIME_DEPTH_MAX) others, is reported there.
    pub(crate) fn comptime(
        &mut self,
        def: DefId,
        at: Location,
        scope: &[(Symbol, Local)],
    ) -> Result<Comptime, Reported> {
        assert!(
            self.are_structs_read,
            "a comptime value is computed once every struct is read"
        );
        match self.comptimes[def] {
            Lazy::Done(done) => return done,
            Lazy::Running => {
                self.errors.push(SemaError::ComptimeCycle { def, at });
                return Err(Reported(()));
            }
            Lazy::Pending => {}
        }
        if self.comptime_chain.len() == Self::COMPTIME_DEPTH_MAX {
            self.errors.push(SemaError::ComptimeTooDeep {
                max: Self::COMPTIME_DEPTH_MAX,
                at,
            });
            return Err(Reported(()));
        }
        self.comptimes[def] = Lazy::Running;
        self.comptime_chain.push(def);
        let done = Checker::evaluate(self, def, scope);
        self.comptime_chain.pop();
        self.comptimes[def] = Lazy::Done(done);
        done
    }

    /// How many comptime values wait on each other at most: as deep as instances are made,
    /// for the same reason.
    pub(crate) const COMPTIME_DEPTH_MAX: usize = 128;

    /// How many calls a comptime value makes inside one another at most: deep enough for
    /// written code, shallow enough that a recursion that never ends is soon an error.
    pub(crate) const COMPTIME_CALLS_MAX: u32 = 10_000;

    /// Adds a definition, with a row of each table that holds one a definition and is not
    /// read by a pass of its own.
    pub(crate) fn push_def(&mut self, def: Def) -> DefId {
        let id = self.defs.push(def);
        let signature = self.signatures.push(Lazy::Pending);
        debug_assert_eq!(signature, id);
        let fields = self.struct_fields.push(Lazy::Pending);
        debug_assert_eq!(fields, id);
        let variants = self.enum_variants.push(Lazy::Pending);
        debug_assert_eq!(variants, id);
        let body = self.bodies.push(Lazy::Pending);
        debug_assert_eq!(body, id);
        let comptime = self.comptimes.push(Lazy::Pending);
        debug_assert_eq!(comptime, id);
        id
    }

    /// Finds each package's `fn main`, in its module `main`, and reports one that takes or
    /// returns something.
    fn entries(&mut self) {
        let main = self.symbols.intern("main");
        let path = self.paths.intern(&[main]);
        for package in self.packages.ids() {
            let module = self.packages[package].modules.get(&path);
            let def = module.and_then(|&module| self.modules[module].items.get(&main));
            let Some(&def) = def.filter(|&&def| self.defs[def].kind == DefKind::Fn) else {
                continue;
            };
            self.packages[package].entry = Some(def);
            if !self.generics[def].is_empty() {
                let at = self.def_location(def);
                self.errors.push(SemaError::GenericMain { at });
                continue;
            }
            self.instances.intern(Instance {
                def,
                args: Self::NO_ARGS,
            });
            // One that could not be read is reported as that.
            let heap = self.lang.get(LangItem::Heap);
            let is_heap =
                |ty: TyId| matches!(self.types[ty], TyKind::Adt { def, .. } if Some(def) == heap);
            if let Lazy::Done(Ok(signature)) = self.signatures[def]
                && let params = &self.ty_lists[signature.params]
                && (params.len() > 1
                    || !params.iter().all(|&param| is_heap(param))
                    || self.types[signature.ret] != TyKind::Unit)
            {
                let at = self.def_location(def);
                self.errors.push(SemaError::MainSignature { at });
            }
        }
    }

    /// Whether the program is checked and nothing is wrong with it, so every function has
    /// its body, and the program runs.
    pub fn is_sound(&self) -> bool {
        self.is_checked
            && self.errors.is_empty()
            && self.asts.iter().all(|ast| ast.errors().is_empty())
    }

    /// The function a package's run starts at: the `fn main` of `src/main.hype`, where the
    /// package has one. For a program that is checked.
    pub fn entry(&self, package: PackageId) -> Option<InstanceId> {
        assert!(self.is_checked, "the entry is found by the check");
        let def = self.packages[package].entry?;
        self.instances.get(&Instance {
            def,
            args: Self::NO_ARGS,
        })
    }

    /// What an instance is: its function and the arguments of the function's parameters.
    pub fn instance(&self, instance: InstanceId) -> Instance {
        self.instances[instance]
    }

    /// Makes every instance the bodies of `roots` reach, with how deep inside others each
    /// root was made, and each one's body: a function's checked where it is not yet, and a
    /// generic one's with its arguments put in, breadth first, so each is reached as shallow
    /// as it can be. Each call is changed to the instance it calls. An instance made
    /// [`INSTANCE_DEPTH_MAX`](Self::INSTANCE_DEPTH_MAX) deep inside others, or past the
    /// limit of them, is reported, and is not made. A function whose body is being checked
    /// is in a circle with the comptime value that runs it, which is reported. Where an
    /// instance reached has no body, as its function has an error, the result is that.
    pub(crate) fn reach_instances(
        &mut self,
        mut queue: Vec<(InstanceId, u32)>,
    ) -> Result<(), Reported> {
        let mut reached = Ok(());
        let mut queued: IndexMap<InstanceId, ()> =
            queue.iter().map(|&(root, _)| (root, ())).collect();
        let mut calls = Vec::new();
        let mut tables = Vec::new();
        let mut reaches = Vec::new();
        let mut cursor = 0;
        while let Some(&(caller, depth)) = queue.get(cursor) {
            cursor += 1;
            calls.clear();
            tables.clear();
            reaches.clear();
            let mir = self.mirs.get(&caller).expect("walked as it has a body");
            for block in mir.blocks.ids() {
                let node = mir.blocks[block].node;
                if let Terminator::Call { callee, .. } = mir.blocks[block].terminator {
                    calls.push((block, callee, node));
                }
                for &statement in mir.statements(block) {
                    match statement {
                        Statement::Assign(_, Rvalue::Erase { operand, ty }) => {
                            let (Operand::Copy(place) | Operand::Move(place)) = operand else {
                                unreachable!("a reference erased is no constant");
                            };
                            let reference = mir.place_ty(self, place);
                            tables.push((self.pointee(reference), ty, node));
                        }
                        Statement::Assign(_, Rvalue::Own { place, ty }) => {
                            tables.push((mir.place_ty(self, place), ty, node));
                        }
                        _ => {}
                    }
                }
            }
            for &(block, callee, node) in &calls {
                match callee {
                    Callee::Item { def, args } => {
                        let Ok(called) = self.instance_of(def, args) else {
                            reached = Err(Reported(()));
                            continue;
                        };
                        let written = match called {
                            Called::Instance(called) => {
                                let instance = self.reached_by(called, caller, node);
                                reaches.push((instance, node));
                                Callee::Instance(instance)
                            }
                            Called::Virtual { slot } => {
                                let signature = self.signature(def);
                                // What it takes after `self`, which the table's function
                                // takes as the first word of the reference to the `dyn`.
                                let params = self.ty_lists[signature.params][1..].to_vec();
                                let params = self.ty_lists.intern(&params);
                                let (params, ret) = (
                                    self.subst_tys(params, args),
                                    self.subst(signature.ret, args),
                                );
                                self.virtual_callee(params, ret, slot)
                            }
                        };
                        self.rewrite_callee(caller, block, written);
                    }
                    Callee::Fn(FnTy { params, ret }) => {
                        let written = self.virtual_callee(params, ret, 0);
                        self.rewrite_callee(caller, block, written);
                    }
                    Callee::Instance(instance) => reaches.push((instance, node)),
                    Callee::Virtual { .. } => {}
                }
            }
            // A table calls each instance it holds wherever it is made.
            for &(ty, of, node) in &tables {
                if self.vtables.get(&VTable { ty, of }).is_some() {
                    continue;
                }
                let start = index::from_usize(self.vtable_slots.len());
                let dyn_ty = match self.types[of] {
                    TyKind::Dyn(dyn_ty) => dyn_ty,
                    TyKind::Fn(_) => {
                        let TyKind::Closure(ClosureTy { def, args }) = self.types[ty] else {
                            unreachable!("a `fn` is made of a closure");
                        };
                        let instance = self.reached_by(Instance { def, args }, caller, node);
                        self.vtable_slots.push(instance);
                        reaches.push((instance, node));
                        self.vtables.intern(VTable { ty, of });
                        self.vtable_runs
                            .push(start..index::from_usize(self.vtable_slots.len()));
                        continue;
                    }
                    _ => unreachable!("a table is of a `dyn` or a `fn`"),
                };
                for (def, trait_args) in self.dyn_slots(dyn_ty) {
                    let mut args = self.args[trait_args].to_vec();
                    args[0] = Arg::Ty(ty);
                    let args = self.args.intern(&args);
                    let called = match self.instance_of(def, args) {
                        Ok(Called::Instance(called)) => called,
                        Ok(Called::Virtual { .. }) => {
                            unreachable!("a `dyn` is made of a type with a table of its own")
                        }
                        // The impl that would give it is reported.
                        Err(reported) => {
                            reached = Err(reported);
                            continue;
                        }
                    };
                    let instance = self.reached_by(called, caller, node);
                    self.vtable_slots.push(instance);
                    reaches.push((instance, node));
                }
                self.vtables.intern(VTable { ty, of });
                self.vtable_runs
                    .push(start..index::from_usize(self.vtable_slots.len()));
            }
            for &(instance, node) in &reaches {
                if queued.contains_key(&instance) {
                    continue;
                }
                let Instance { def, args } = self.instances[instance];
                if self.defs[def].kind == DefKind::ExternFn {
                    continue;
                }
                // An executable's heap is the library's, which the runtime calls.
                if let Some(intrinsic) = self.intrinsic_of(instance) {
                    let runtime = match intrinsic {
                        Intrinsic::HeapAlloc => self.lang.get(LangItem::RuntimeAlloc),
                        Intrinsic::HeapFree => self.lang.get(LangItem::RuntimeFree),
                        _ => None,
                    };
                    if let Some(runtime) = runtime {
                        let called = Instance {
                            def: runtime,
                            args: Self::NO_ARGS,
                        };
                        let runtime = self.reached_by(called, caller, node);
                        // One with an error has no body, and is reported.
                        if !self.mirs.contains_key(&runtime) {
                            reached = Err(Reported(()));
                        } else if !queued.contains_key(&runtime) {
                            queued.insert(runtime, ());
                            queue.push((runtime, depth));
                        }
                    }
                    continue;
                }
                let called = Instance { def, args };
                let is_operator = self.builtin_operator(called).is_some();
                if !is_operator && let Err(error) = self.body(def, node, caller) {
                    reached = Err(error);
                    continue;
                }
                if !self.mirs.contains_key(&instance) {
                    if self.args[args].is_empty() {
                        // Its function has an error, which is reported.
                        reached = Err(Reported(()));
                        continue;
                    }
                    if depth + 1 > Self::INSTANCE_DEPTH_MAX {
                        self.errors.push(SemaError::InstanceTooDeep { instance });
                        reached = Err(Reported(()));
                        continue;
                    }
                    if index::to_usize(self.mirs.len()) >= self.limits.instance_count_max {
                        let at = self.location(self.instances[caller].def, node);
                        let max = self.limits.instance_count_max;
                        self.errors.push(SemaError::TooManyInstances { at, max });
                        return Err(Reported(()));
                    }
                    let signature = self.signature(def);
                    let signature = Signature {
                        params: self.subst_tys(signature.params, args),
                        ret: self.subst(signature.ret, args),
                        ..signature
                    };
                    let mir = if is_operator {
                        let at = self.defs[def].node;
                        let params = &self.ty_lists[signature.params];
                        Mir::of_operator(called, params, signature.ret, at)
                    } else {
                        // One whose generic function has an error has no body, which is
                        // reported.
                        let Some(generic) = self.generic_mirs.get(&def) else {
                            reached = Err(Reported(()));
                            continue;
                        };
                        let mut mir = generic.clone();
                        mir.substitute(self, args);
                        mir
                    };
                    self.prepare(&mir, def);
                    self.keep_mir(instance, mir);
                    self.instance_signatures.insert(instance, signature);
                }
                let depth = if self.args[args].is_empty() {
                    depth
                } else {
                    depth + 1
                };
                queued.insert(instance, ());
                queue.push((instance, depth));
            }
        }
        reached
    }

    /// The instance `called` is, which the body of `caller` calls at `node`: the first to call
    /// one of a generic function is kept, to say how it was reached.
    fn reached_by(&mut self, called: Instance, caller: InstanceId, node: NodeId) -> InstanceId {
        let is_new = self.instances.get(&called).is_none();
        let instance = self.instances.intern(called);
        if is_new && !self.args[called.args].is_empty() {
            let at = self.location(self.instances[caller].def, node);
            self.callers.insert(
                instance,
                Caller {
                    instance: caller,
                    at,
                },
            );
        }
        instance
    }

    /// The call of the function in the slot `slot` of a table, which takes `params` after
    /// what it is called on and returns `ret`: it is given the first word of the reference to
    /// the `dyn`, or of the `fn`, as each function a table holds takes where its value is.
    fn virtual_callee(&mut self, params: TysId, ret: TyId, slot: u32) -> Callee {
        let unit = self.types.intern(TyKind::Unit);
        let first = self.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee: unit,
        });
        let mut all = Vec::with_capacity(self.ty_lists[params].len() + 1);
        all.push(first);
        all.extend_from_slice(&self.ty_lists[params]);
        Callee::Virtual {
            params: self.ty_lists.intern(&all),
            ret,
            slot,
        }
    }

    /// Writes what the call that ends `block` of the body of `caller` runs.
    fn rewrite_callee(&mut self, caller: InstanceId, block: BlockId, written: Callee) {
        let mir = self.mirs.get_mut(&caller).expect("walked as it has a body");
        let Terminator::Call { callee, .. } = &mut mir.blocks[block].terminator else {
            unreachable!("found as a call");
        };
        *callee = written;
    }

    /// The body of the function `def`, called at `node` of `caller`, checked where it is not
    /// yet. One being checked waits on the comptime value being computed, which runs it: the
    /// value needs itself.
    fn body(&mut self, def: DefId, node: NodeId, caller: InstanceId) -> Result<(), Reported> {
        match self.bodies[def] {
            Lazy::Pending => {
                Checker::check_body(self, def);
                Ok(())
            }
            Lazy::Running => {
                let at = self.location(self.instances[caller].def, node);
                let comptime = *self
                    .comptime_chain
                    .last()
                    .expect("a body is run by a comptime value");
                self.errors
                    .push(SemaError::ComptimeCycle { def: comptime, at });
                Err(Reported(()))
            }
            Lazy::Done(_) => Ok(()),
        }
    }

    /// The name an item is declared under.
    pub fn name(&self, def: DefId) -> &str {
        &self.symbols[self.defs[def].name]
    }

    /// Every file added, manifests among them, in the order they were.
    pub const fn files(&self) -> &Table<SourceFile> {
        &self.files
    }

    pub fn ast(&self, file: FileId) -> &Ast {
        &self.asts[file]
    }

    pub fn package(&self, package: PackageId) -> &Package {
        &self.packages[package]
    }

    /// Writes what a path in `package` starts with: nothing in the package being built, and
    /// its folder's name in a dependency, as `std/`.
    fn package_folder(&self, package: PackageId, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Package {
            ref folder,
            is_dependency,
            ..
        } = self.packages[package];
        if is_dependency {
            write!(f, "{folder}/")?;
        }
        Ok(())
    }

    pub fn module(&self, module: ModuleId) -> &Module {
        &self.modules[module]
    }

    /// Every error of the program as a reader sees it, in the one order they print in: file
    /// by file as the files were added, in a file by place, and at one place the syntax's
    /// before the rest.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        for (file, ast) in self.files.ids().zip(&self.asts) {
            diagnostics.extend(ast.errors().iter().map(|error| error.diagnostic(file)));
        }
        diagnostics.extend(self.errors.iter().map(|error| error.diagnostic(self)));
        // Stable, so what is equal stays in the order above.
        // What is about a file itself comes before what is in it.
        diagnostics.sort_by_key(|diagnostic| match diagnostic.place {
            Place::File(file) => (file, None),
            Place::Span(Location { file, span }) => (file, Some((span.start(), span.end()))),
        });
        diagnostics
    }

    /// Appends the body of every function that has one, in the order declared, as the
    /// blocks it runs in: a generic one's with its parameters, as it is checked, and after
    /// them each instance's. What a test of the lowering reads.
    pub fn dump_mir(&self, out: &mut String) {
        let written = "a `String` takes every write";
        for def in self.defs.ids() {
            let instance = Instance {
                def,
                args: Self::NO_ARGS,
            };
            let mir = match self.instances.get(&instance) {
                Some(instance) => self.mirs.get(&instance),
                None => self.generic_mirs.get(&def),
            };
            if let Some(mir) = mir {
                writeln!(out, "{}", self.def_path(def)).expect(written);
                mir.dump(self, out);
            }
        }
        // Then each instance of a generic function, in the order they are made.
        for (&instance, mir) in &self.mirs {
            if !self.args[self.instances[instance].args].is_empty() {
                writeln!(out, "{}", self.instance_path(instance)).expect(written);
                mir.dump(self, out);
            }
        }
    }

    /// The body of an instance of a program with nothing wrong, which runs.
    pub fn mir(&self, instance: InstanceId) -> &Mir {
        let mir = self.mirs.get(&instance);
        mir.expect("an instance of a program that runs has its body")
    }

    /// Every instance with a body: each function with no generic parameters in the order
    /// declared, then each instance of a generic one as it was reached. For a program with
    /// nothing wrong.
    pub fn bodies(&self) -> impl Iterator<Item = (InstanceId, &Mir)> {
        self.mirs.iter().map(|(&instance, mir)| (instance, mir))
    }

    /// The function the compiler supplies an instance is of, where it is one.
    pub fn intrinsic_of(&self, instance: InstanceId) -> Option<Intrinsic> {
        match self.intrinsics.get(&self.instances[instance].def) {
            Some(&Ok(intrinsic)) => Some(intrinsic),
            _ => None,
        }
    }

    /// The instance of the library's function an executable's `heap_alloc` or `heap_free`
    /// calls, where the library declares it and a call of the heap reached it.
    pub fn runtime_function(&self, intrinsic: Intrinsic) -> Option<InstanceId> {
        let item = match intrinsic {
            Intrinsic::HeapAlloc => LangItem::RuntimeAlloc,
            Intrinsic::HeapFree => LangItem::RuntimeFree,
            _ => return None,
        };
        let def = self.lang.get(item)?;
        self.instances.get(&Instance {
            def,
            args: Self::NO_ARGS,
        })
    }

    /// The positions of `Option`'s variants: `Some`'s, then `None`'s.
    pub(crate) fn option_variants(&self) -> (u32, u32) {
        let variants = LangItem::Option.variants();
        let position = |name: &str| {
            let found = variants.iter().position(|variant| variant.name == name);
            index::from_usize(found.expect("`Option` has `Some` and `None`"))
        };
        (position("Some"), position("None"))
    }

    /// Whether an instance is of an external function, which has no body.
    pub fn is_extern(&self, instance: InstanceId) -> bool {
        self.defs[self.instances[instance].def].kind == DefKind::ExternFn
    }

    /// The types of a list a call through a table names.
    pub fn ty_list(&self, tys: TysId) -> &[TyId] {
        &self.ty_lists[tys]
    }

    /// The types an instance of a program with nothing wrong takes, and the type it
    /// returns.
    /// Whether a call of the function `def` gives it arguments past its parameters.
    pub fn arity(&self, def: DefId) -> Arity {
        self.signature(def).arity
    }

    pub fn signature_types(&self, instance: InstanceId) -> (&[TyId], TyId) {
        let Instance { def, args } = self.instances[instance];
        let signature = if self.args[args].is_empty() {
            self.signature(def)
        } else {
            *self
                .instance_signatures
                .get(&instance)
                .expect("an instance with a body has its signature")
        };
        (&self.ty_lists[signature.params], signature.ret)
    }

    /// Whether a type is `Never`, which no value has.
    pub fn is_never(&self, ty: TyId) -> bool {
        self.types[ty] == TyKind::Never
    }

    /// How a value of a type in a checked body is held.
    pub fn repr(&self, ty: TyId) -> Repr {
        match self.types[ty] {
            TyKind::Bool => Repr::Scalar(Scalar::Bool),
            TyKind::Int(ty) => Repr::Scalar(Scalar::Int(ty)),
            TyKind::Float(ty) => Repr::Scalar(Scalar::Float(ty)),
            TyKind::Unit | TyKind::Never => Repr::Scalar(Scalar::Unit),
            // A closure's value is held in memory however small, so a function called
            // through a table is given where it is.
            TyKind::Adt { .. } | TyKind::Tuple(_) | TyKind::Array { .. } | TyKind::Closure(_) => {
                Repr::Aggregate
            }
            // The second word of a reference to a `dyn` or a `fn`, and of a `fn` held by
            // value, is its table: in the interpreter the table's id, and its address in an
            // executable.
            TyKind::Ref { pointee, .. } => match self.types[pointee] {
                TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_) | TyKind::Fn(_) => {
                    Repr::Pair(Scalar::Pointer, Scalar::Int(IntType::Usize))
                }
                _ => Repr::Scalar(Scalar::Pointer),
            },
            TyKind::Fn(_) => Repr::Pair(Scalar::Pointer, Scalar::Int(IntType::Usize)),
            // One to a value of no size known is not written yet.
            TyKind::Ptr { .. } => Repr::Scalar(Scalar::Pointer),
            TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_) => {
                unreachable!("a `Str`, a slice and a `dyn` are reached through a reference alone")
            }
            kind @ (TyKind::Param(_) | TyKind::Assoc(_) | TyKind::Infer(_) | TyKind::Error) => {
                unreachable!("{kind:?} is the type of nothing in a body that runs")
            }
        }
    }

    /// A value a body names.
    pub fn value(&self, value: ValueId) -> Value {
        self.values[value]
    }

    /// The bytes a `comptime` binding computed, with their type.
    pub fn global(&self, global: GlobalId) -> (TyId, &[u8]) {
        let Global { ty, ref bytes, .. } = self.globals[global];
        let bytes = index::to_usize(bytes.start)..index::to_usize(bytes.end);
        (ty, &self.global_bytes[bytes])
    }

    /// The text of a string literal.
    pub fn text(&self, text: Id<str>) -> &str {
        &self.symbols[text]
    }

    /// What a reference, of the type `ty`, refers to.
    pub fn pointee(&self, ty: TyId) -> TyId {
        let (TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. }) = self.types[ty] else {
            unreachable!("only a reference and a pointer are read through");
        };
        pointee
    }

    /// Where the field at a position starts in a struct, a tuple or an array, `ty`, and its
    /// type: an array's at the position is its element there.
    pub fn field_slot(&self, ty: TyId, field: u32) -> Slot {
        let fields = match self.types[ty] {
            TyKind::Tuple(fields) => fields,
            TyKind::Closure(_) => return self.field_slot(self.captures(ty), field),
            TyKind::Array { elem, .. } => {
                return Slot {
                    offset: u64::from(field) * self.stride(elem),
                    ty: elem,
                };
            }
            _ => {
                return Slot {
                    offset: self.field_offset(ty, field),
                    ty: self.field_ty(ty, field),
                };
            }
        };
        let fields = &self.tuples[fields];
        let mut layout = Layout::EMPTY;
        let mut offset = 0;
        for field in &fields[..=index::to_usize(field)] {
            let of_field = self.layout(field.ty);
            let of_field = of_field.expect("a tuple of a checked body has its layout");
            (layout, offset) = layout
                .extend(of_field)
                .expect("a tuple of a checked body has its layout");
        }
        Slot {
            offset,
            ty: fields[index::to_usize(field)].ty,
        }
    }

    /// Where the field at a position of a variant of an enum, `ty`, starts in the enum, and
    /// its type.
    pub fn variant_field_slot(&self, ty: TyId, variant: u32, field: u32) -> Slot {
        let nth = self.variant_field_index(ty, variant, field);
        Slot {
            offset: self.field_offset(ty, nth),
            ty: self.variant_field_ty(ty, variant, field),
        }
    }

    /// Where the field at a position of the run of a struct's or an enum's fields, `ty`,
    /// which has a layout, starts in it.
    fn field_offset(&self, ty: TyId, field: u32) -> u64 {
        let run = self
            .offsets
            .get(&ty)
            .expect("a type of a body that runs is laid out");
        self.field_offsets[index::to_usize(run.start + field)]
    }

    /// The type of the integer an enum, `ty`, holds the position of its variant in.
    pub(crate) fn tag_ty(&self, ty: TyId) -> TyId {
        let tag = TyKind::Int(self.tag(ty));
        self.types
            .get(&tag)
            .expect("each tag's type is interned as the check starts")
    }

    /// The integer an enum, `ty`, holds the position of its variant in, at its start: the
    /// narrowest of 8, 16 and 32 bits that numbers every variant.
    pub fn tag(&self, ty: TyId) -> IntType {
        let count = self.variants_of(ty).len();
        let bits = if count <= 1 << 8 {
            8
        } else if count <= 1 << 16 {
            16
        } else {
            32
        };
        IntType::Bits {
            signedness: Signedness::Unsigned,
            width: BitWidth::new(bits).expect("8, 16 and 32 bits are widths"),
        }
    }

    /// Where a node of a function's body is written.
    pub fn location(&self, def: DefId, node: NodeId) -> Location {
        self.node_location(self.def_file(def), node)
    }

    /// A place in a function that ran, as all that is said of a run names it:
    /// `path:line:col`. The path is the module's under its package's folder, with `/` on
    /// every system, and never the name its file was read under: an executable holds nothing
    /// of the machine that built it, as Go's `-trimpath` records a file by its module
    /// ([`go build`](https://pkg.go.dev/cmd/go#hdr-Compile_packages_and_dependencies)).
    pub fn run_place(&self, at: Location) -> RunPlace<'_> {
        RunPlace {
            program: self,
            module: self.file_modules[at.file].expect("what runs is in a module's file"),
            at: self.files[at.file].line_col(at.span.start()),
        }
    }

    /// The line a panic at a place prints, without its end: `path:line:col: panic: ` and
    /// what failed. The interpreter's and a backend's are this one.
    pub fn panic_line(&self, kind: PanicKind, at: Location) -> PanicLine<'_> {
        PanicLine {
            place: self.run_place(at),
            kind,
        }
    }

    /// How a type's values lie in memory, or `None` for a type that is an error or holds
    /// one.
    pub fn layout(&self, ty: TyId) -> Option<Layout> {
        match self.types[ty] {
            TyKind::Bool => Some(Layout::BOOL),
            TyKind::Int(ty) => Some(Layout::int(ty)),
            TyKind::Float(ty) => Some(Layout::float(ty)),
            TyKind::Unit | TyKind::Never => Some(Layout::EMPTY),
            TyKind::Adt { .. } => self.layouts.get(&ty).copied(),
            TyKind::Param(_) | TyKind::Assoc(_) => None,
            TyKind::Tuple(fields) => {
                let mut layout = Layout::EMPTY;
                for field in &self.tuples[fields] {
                    (layout, _) = layout.extend(self.layout(field.ty)?)?;
                }
                layout.pad_to_align()
            }
            TyKind::Array { elem, len } => match self.values[len] {
                Value::Int { bits, .. } => self.layout(elem)?.repeat(bits),
                _ => None,
            },
            TyKind::Ref { pointee, .. } => Some(match self.types[pointee] {
                TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_) | TyKind::Fn(_) => {
                    Layout::WIDE_POINTER
                }
                _ => Layout::POINTER,
            }),
            TyKind::Fn(_) => Some(Layout::WIDE_POINTER),
            TyKind::Ptr { .. } => Some(Layout::POINTER),
            TyKind::Closure(_) => self.layout(self.captures(ty)),
            TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_) => {
                unreachable!("a `Str`, a slice and a `dyn` are reached through a reference alone")
            }
            TyKind::Infer(_) | TyKind::Error => None,
        }
    }

    /// How far apart the values of a type, which has a layout, lie in an array.
    pub fn stride(&self, ty: TyId) -> u64 {
        let layout = self.layout(ty);
        layout
            .expect("an element of a body that runs is laid out")
            .size
    }

    /// The number of values of an array or a slice type, `ty`, that the type states: an
    /// array's, and none for a slice, whose number its reference holds.
    pub fn array_len(&self, ty: TyId) -> Option<u64> {
        match self.types[ty] {
            TyKind::Array { len, .. } => {
                let Value::Int { bits, .. } = self.values[len] else {
                    unreachable!("an array of a body that runs has a number of values");
                };
                Some(bits)
            }
            TyKind::Slice(_) => None,
            _ => unreachable!("only an array or a slice has a number of values"),
        }
    }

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
                let args = self.args.intern(&[Arg::Ty(ty)]);
                self.solve(TraitRef { def: copy, args }, env).is_ok()
            }),
        }
    }

    /// What the language says of copying a value of the type.
    pub(crate) fn copy_rule(&self, ty: TyId) -> CopyRule {
        match self.types[ty] {
            // A literal with no type yet is a number, and an error is reported once.
            TyKind::Bool
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Ptr { .. }
            | TyKind::Infer(_)
            | TyKind::Error => CopyRule::Copied,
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
            TyKind::Tuple(fields) => {
                CopyRule::Parts(self.tuples[fields].iter().map(|field| field.ty).collect())
            }
            TyKind::Array { elem, .. } => CopyRule::Parts(vec![elem]),
            TyKind::Adt { .. } | TyKind::Param(_) | TyKind::Assoc(_) => CopyRule::Impl,
        }
    }

    /// Whether the end of a value of the type is written as a drop: a struct's and an
    /// enum's, which is where what they hold ends, a tuple's and a closure's that holds one,
    /// and a `fn` held by value, which owns what its closure captured.
    pub(crate) fn needs_drop(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Adt { .. } | TyKind::Param(_) | TyKind::Fn(_) => true,
            TyKind::Closure(_) => self.needs_drop(self.captures(ty)),
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| self.needs_drop(field.ty)),
            TyKind::Array { elem, .. } => self.needs_drop(elem),
            _ => false,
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
                    || self.args[args].iter().enumerate().any(|(nth, &arg)| {
                        matches!(arg, Arg::Ty(arg) if self.generic_params[start + nth].held.by_value
                            && self.destroys_with(arg, params))
                    })
            }
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| self.destroys_with(field.ty, params)),
            TyKind::Array { elem, .. } => self.destroys_with(elem, params),
            TyKind::Closure(_) => self.destroys_with(self.captures(ty), params),
            TyKind::Param(_) | TyKind::Assoc(_) => params == Params::AsMarked,
            TyKind::Bool
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Slice(_)
            | TyKind::Dyn(_)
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
                    || self.args[args].iter().enumerate().any(|(nth, &arg)| {
                        matches!(arg, Arg::Ty(arg) if self.generic_params[start + nth].held.by_value
                            && self.closes(arg, params))
                    })
            }
            TyKind::Closure(_) => self.closes(self.captures(ty), params),
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| self.closes(field.ty, params)),
            TyKind::Array { elem, .. } => self.closes(elem, params),
            TyKind::Param(param) => {
                params == Params::AsMarked && param.closing == Closing::MustClose
            }
            _ => false,
        }
    }

    /// The fields of a struct or of an enum's every variant, one run, where they are read.
    pub(crate) fn adt_fields(&self, def: DefId) -> Option<Range<u32>> {
        match self.defs[def].kind {
            DefKind::Struct => match &self.struct_fields[def] {
                Lazy::Done(Ok(fields)) => Some(fields.clone()),
                _ => None,
            },
            DefKind::Enum => match &self.enum_variants[def] {
                Lazy::Done(Ok(variants)) => {
                    let variants = &self.variants
                        [index::to_usize(variants.start)..index::to_usize(variants.end)];
                    Some(match (variants.first(), variants.last()) {
                        (Some(first), Some(last)) => first.fields.start..last.fields.end,
                        _ => 0..0,
                    })
                }
                _ => None,
            },
            _ => None,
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

    /// Finds the region of each struct and enum that holds a reference, once every one's
    /// fields are read and none holds itself by value. What one holds of its fields' only
    /// grows, from nothing to a region that holds a `&mut` and is invariant, so each round
    /// but the last makes one of the three steps for some struct or enum.
    pub(crate) fn find_adt_regions(&mut self) {
        let defs = self.defs.len();
        for _ in 0..=3 * defs {
            let mut is_changed = false;
            for def in self.defs.ids() {
                // One whose fields are an error holds what is reported.
                let Some(fields) = self.adt_fields(def) else {
                    continue;
                };
                let found = self
                    .fields(fields)
                    .iter()
                    .filter_map(|field| self.field_region(field.ty))
                    .reduce(AdtRegion::join);
                if let Some(found) = found
                    && self.adt_regions.get(&def) != Some(&found)
                {
                    self.adt_regions.insert(def, found);
                    is_changed = true;
                }
            }
            if !is_changed {
                return;
            }
        }
        unreachable!("each round but the last makes a step");
    }

    /// Finds how the fields of each generic struct and enum hold its type parameters, once
    /// every one's fields are read. What is found only grows, two flags a parameter, so
    /// each round but the last sets one.
    pub(crate) fn find_held_params(&mut self) {
        let params = self.generic_params.len();
        for _ in 0..=2 * params {
            let mut is_changed = false;
            for def in self.defs.ids() {
                if self.generics[def].is_empty() {
                    continue;
                }
                let Some(fields) = self.adt_fields(def) else {
                    continue;
                };
                for field in fields {
                    let ty = self.fields[index::to_usize(field)].ty;
                    let start = self.generics[def].start;
                    is_changed |= self.hold_params(start, ty, Held::BY_VALUE);
                }
            }
            if !is_changed {
                return;
            }
        }
        unreachable!("each round but the last sets a flag");
    }

    /// Marks each type parameter of the run at `start` that a field of the type `ty` holds,
    /// as `held` says the field holds the type: whether anything changed.
    fn hold_params(&mut self, start: u32, ty: TyId, held: Held) -> bool {
        match self.types[ty] {
            TyKind::Param(ParamTy { index, .. }) => {
                let param = &mut self.generic_params[index::to_usize(start + index)].held;
                let joined = param.join(held);
                let is_changed = *param != joined;
                *param = joined;
                is_changed
            }
            TyKind::Ref {
                mutability,
                pointee,
            }
            | TyKind::Ptr {
                mutability,
                pointee,
            } => {
                let held = Held {
                    by_value: false,
                    invariant: held.invariant || mutability == Mutability::Mutable,
                };
                self.hold_params(start, pointee, held)
            }
            TyKind::Tuple(fields) => {
                let mut is_changed = false;
                for nth in 0..self.tuples[fields].len() {
                    is_changed |= self.hold_params(start, self.tuples[fields][nth].ty, held);
                }
                is_changed
            }
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => self.hold_params(start, elem, held),
            TyKind::Adt { def, args } => {
                let mut is_changed = false;
                for nth in 0..self.args[args].len() {
                    let Arg::Ty(arg) = self.args[args][nth] else {
                        continue;
                    };
                    let inner =
                        self.generic_params[index::to_usize(self.generics[def].start) + nth].held;
                    let held = Held {
                        by_value: held.by_value && inner.by_value,
                        invariant: held.invariant || inner.invariant,
                    };
                    is_changed |= self.hold_params(start, arg, held);
                }
                is_changed
            }
            _ => false,
        }
    }

    /// What a field of the type gives its struct's region: every region of the field is the
    /// struct's one, which is invariant where any of them is.
    fn field_region(&self, ty: TyId) -> Option<AdtRegion> {
        let mut variance = None;
        self.region_variances(ty, Variance::Covariant, |each| {
            variance = Some(variance.map_or(each, |found: Variance| found.max(each)));
        });
        let holds_mut = match self.types[ty] {
            TyKind::Ref { mutability, .. } => mutability == Mutability::Mutable,
            // It owns what its closure captured, and changes it as it is called.
            TyKind::Fn(_) => true,
            TyKind::Closure(_) => self
                .field_region(self.captures(ty))
                .is_some_and(|region| region.holds_mut),
            TyKind::Adt { def, args } => self
                .adt_region(def, args)
                .is_some_and(|region| region.holds_mut),
            TyKind::Tuple(fields) => self
                .tuple_region(fields)
                .is_some_and(|region| region.holds_mut),
            TyKind::Array { elem, .. }
            | TyKind::Slice(elem)
            | TyKind::Ptr { pointee: elem, .. } => self
                .field_region(elem)
                .is_some_and(|region| region.holds_mut),
            _ => false,
        };
        variance.map(|variance| AdtRegion {
            holds_mut,
            variance,
        })
    }

    /// The one region of a struct or an enum with its arguments: its fields' own, and every
    /// region of a type argument, which is invariant where the parameter stands behind a
    /// `&mut`. A parameter has none in the body it is declared for: what a call gives it is
    /// held to the call.
    fn adt_region(&self, def: DefId, args: ArgsId) -> Option<AdtRegion> {
        let mut region = self.adt_regions.get(&def).copied();
        for (nth, &arg) in self.args[args].iter().enumerate() {
            let Arg::Ty(arg) = arg else {
                continue;
            };
            let Some(mut inner) = self.field_region(arg) else {
                continue;
            };
            let param = &self.generic_params[index::to_usize(self.generics[def].start) + nth];
            if param.held.invariant {
                inner.variance = Variance::Invariant;
            }
            region = Some(region.map_or(inner, |region| region.join(inner)));
        }
        region
    }

    /// Each region of a type in its order, with how it relates where a value of the type is
    /// given to a place of it, under `outer`: a reference's own, then those of what it refers
    /// to, then a struct's one.
    pub(crate) fn region_variances(
        &self,
        ty: TyId,
        outer: Variance,
        mut each: impl FnMut(Variance),
    ) {
        let (mut ty, mut variance) = (ty, outer);
        loop {
            match self.types[ty] {
                TyKind::Ref {
                    mutability,
                    pointee,
                } => {
                    each(variance);
                    if mutability == Mutability::Mutable {
                        variance = Variance::Invariant;
                    }
                    ty = pointee;
                }
                // No loan: the regions of what it points to, as Rust's `*const T` is
                // covariant in `T` and `*mut T` invariant.
                TyKind::Ptr {
                    mutability,
                    pointee,
                } => {
                    if mutability == Mutability::Mutable {
                        variance = Variance::Invariant;
                    }
                    ty = pointee;
                }
                // How long what its closure captured lives, which no call of it gives out:
                // `fn` is `dyn Trait + 'a` to Rust.
                TyKind::Fn(_) => {
                    each(variance);
                    return;
                }
                // Its captures, as a tuple of them.
                TyKind::Closure(_) => ty = self.captures(ty),
                TyKind::Adt { def, args } => {
                    if let Some(region) = self.adt_region(def, args) {
                        each(variance.max(region.variance));
                    }
                    return;
                }
                // A struct with no name, which has one region as a struct does.
                TyKind::Tuple(fields) => {
                    if let Some(region) = self.tuple_region(fields) {
                        each(variance.max(region.variance));
                    }
                    return;
                }
                // Its values, which have one region as a struct's fields do.
                TyKind::Array { elem, .. } | TyKind::Slice(elem) => {
                    if let Some(region) = self.field_region(elem) {
                        each(variance.max(region.variance));
                    }
                    return;
                }
                _ => return,
            }
        }
    }

    /// The one region of a tuple whose fields hold a reference.
    fn tuple_region(&self, fields: TupleId) -> Option<AdtRegion> {
        self.tuples[fields]
            .iter()
            .filter_map(|field| self.field_region(field.ty))
            .reduce(AdtRegion::join)
    }

    /// How many regions a type has: one a reference, and a struct's, an enum's or a tuple's
    /// one.
    pub(crate) fn region_count(&self, ty: TyId) -> u32 {
        let mut count = 0;
        self.region_variances(ty, Variance::Covariant, |_| count += 1);
        count
    }

    /// How many fields a struct whose fields are read, or a tuple, `ty`, has.
    pub(crate) fn field_count(&self, ty: TyId) -> u32 {
        match self.types[ty] {
            TyKind::Tuple(fields) => index::from_usize(self.tuples[fields].len()),
            TyKind::Closure(_) => match self.types[self.captures(ty)] {
                TyKind::Tuple(fields) => index::from_usize(self.tuples[fields].len()),
                _ => 0,
            },
            _ => {
                let fields = self.struct_run(ty);
                fields.end - fields.start
            }
        }
    }

    /// The type of the field at a position in a struct whose fields are read, or a tuple:
    /// a struct's with its arguments put in, for a type a body holds.
    pub(crate) fn field_ty(&self, ty: TyId, field: u32) -> TyId {
        match self.types[ty] {
            TyKind::Tuple(fields) => self.tuples[fields][index::to_usize(field)].ty,
            TyKind::Closure(_) => self.field_ty(self.captures(ty), field),
            _ => self.adt_field_ty(ty, field),
        }
    }

    /// The type of the field at a position of a variant of an enum, `ty`, whose variants
    /// are read: with its arguments put in, for a type a body holds.
    pub(crate) fn variant_field_ty(&self, ty: TyId, variant: u32, field: u32) -> TyId {
        self.adt_field_ty(ty, self.variant_field_index(ty, variant, field))
    }

    /// The position of a variant's field among the fields of every variant of its enum.
    fn variant_field_index(&self, ty: TyId, variant: u32, field: u32) -> u32 {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a variant is an enum's");
        };
        let all = self
            .adt_fields(def)
            .expect("an enum whose variants are read");
        self.variants_of(ty)[index::to_usize(variant)].fields.start + field - all.start
    }

    /// The type of the field at a position of the run of a struct's or an enum's fields.
    fn adt_field_ty(&self, ty: TyId, field: u32) -> TyId {
        let TyKind::Adt { def, args } = self.types[ty] else {
            unreachable!("a field is a struct's, an enum's or a tuple's");
        };
        if self.args[args].is_empty() {
            let fields = self
                .adt_fields(def)
                .expect("a field of a type whose fields are read");
            return self.fields[index::to_usize(fields.start + field)].ty;
        }
        let run = self
            .field_tys
            .get(&ty)
            .expect("a type with arguments that a body holds has its fields' types");
        self.substituted[index::to_usize(run.start + field)]
    }

    /// The run of `fields` of a struct, `ty`, whose fields are read.
    fn struct_run(&self, ty: TyId) -> Range<u32> {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a field is a struct's or a tuple's");
        };
        let Lazy::Done(Ok(fields)) = &self.struct_fields[def] else {
            unreachable!("a field is of a struct whose fields are read");
        };
        fields.clone()
    }

    /// The variants of an enum, `ty`, whose variants are read.
    pub(crate) fn variants_of(&self, ty: TyId) -> &[Variant] {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a variant is an enum's");
        };
        self.variants(def)
    }

    /// The variants of the enum `def`, whose variants are read.
    pub(crate) fn variants(&self, def: DefId) -> &[Variant] {
        let Lazy::Done(Ok(variants)) = &self.enum_variants[def] else {
            unreachable!("a variant is of an enum whose variants are read");
        };
        &self.variants[index::to_usize(variants.start)..index::to_usize(variants.end)]
    }

    /// The fields of a variant of an enum, `ty`, whose variants are read, as declared: their
    /// types are [`variant_field_ty`](Self::variant_field_ty)'s.
    pub(crate) fn variant_fields(&self, ty: TyId, variant: u32) -> &[Field] {
        let fields = self.variants_of(ty)[index::to_usize(variant)]
            .fields
            .clone();
        self.fields(fields)
    }

    pub(crate) fn variant_name(&self, ty: TyId, variant: u32) -> &str {
        &self.symbols[self.variants_of(ty)[index::to_usize(variant)].name]
    }

    /// Whether a type is an enum.
    pub(crate) fn is_enum(&self, ty: TyId) -> bool {
        matches!(self.types[ty], TyKind::Adt { def, .. } if self.defs[def].kind == DefKind::Enum)
    }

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
            TyKind::Dyn(DynTy { def, args: inner }) => {
                let args = self.subst_args(inner, args);
                self.types.intern(TyKind::Dyn(DynTy { def, args }))
            }
            TyKind::Bool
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
            TyKind::Fn(FnTy { params, ret }) => {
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
    /// parameters has its fields' found where they are read. Types are held by value
    /// without a circle, so this ends.
    pub(crate) fn fill(&mut self, ty: TyId) {
        match self.types[ty] {
            TyKind::Adt { def, args } => {
                if self.args[args].is_empty() || self.field_tys.contains_key(&ty) {
                    return;
                }
                // One whose fields are an error holds what is reported.
                let Some(fields) = self.adt_fields(def) else {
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
                    self.fill(self.substituted[index::to_usize(nth)]);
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

    /// Finds what [`fill`](Self::fill) does for every type a body's places have: its
    /// locals', and what each reference on the way to a place refers to. A local of a type
    /// too large to lay out, which no struct holds, is reported at the function, `def`.
    pub(crate) fn prepare(&mut self, mir: &Mir, def: DefId) {
        let errors = self.errors.len();
        for local in mir.locals.ids() {
            let ty = mir.locals[local].ty;
            self.fill(ty);
            if self.is_concrete(ty) && self.layout(ty).is_none() && !self.has_reported(ty) {
                let is_new = self.errors[errors..].iter().all(
                    |error| !matches!(*error, SemaError::ValueTooLarge { ty: found, .. } if found == ty),
                );
                if is_new {
                    let at = self.def_location(def);
                    self.errors.push(SemaError::ValueTooLarge { ty, at });
                }
            }
        }
        mir.places(|place| {
            let mut ty = mir.locals[place.local].ty;
            for &step in mir.projection(place) {
                ty = match step {
                    Projection::Deref => {
                        let pointee = self.pointee(ty);
                        self.fill(pointee);
                        pointee
                    }
                    Projection::Field(field) => self.field_ty(ty, field),
                    Projection::VariantField { variant, field } => {
                        self.variant_field_ty(ty, variant, field)
                    }
                    Projection::Index(_) => self.elem(ty),
                    Projection::Range { .. } => {
                        let elem = self.elem(ty);
                        self.types.intern(TyKind::Slice(elem))
                    }
                };
            }
        });
    }

    /// The type of the values of an array or a slice.
    pub fn elem(&self, ty: TyId) -> TyId {
        match self.types[ty] {
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => elem,
            _ => unreachable!("only an array or a slice is indexed"),
        }
    }

    /// Lays out a struct or an enum, `ty`, whose fields' types have layouts, or reports it
    /// too large: a struct's fields lie at their alignment, in the order declared; an enum
    /// is its tag, then each variant's fields so, all from one offset, the tag's end at the
    /// largest alignment of them. One with a field of no layout, as its type is an error,
    /// has none either.
    pub(crate) fn lay_out(&mut self, ty: TyId) {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a struct or an enum is laid out");
        };
        let start = index::from_usize(self.field_offsets.len());
        let layout = match self.defs[def].kind {
            DefKind::Struct => self.lay_out_fields(ty, 0..self.field_count(ty), 0),
            _ => self.lay_out_enum(ty),
        };
        match layout.map(Layout::pad_to_align) {
            Ok(Some(layout)) => {
                self.layouts.insert(ty, layout);
                let end = index::from_usize(self.field_offsets.len());
                self.offsets.insert(ty, start..end);
            }
            Ok(None) | Err(Unlaid::TooLarge) => {
                self.field_offsets.truncate(index::to_usize(start));
                let at = self.def_location(def);
                self.errors.push(SemaError::TooLarge { at });
            }
            Err(Unlaid::Reported) => {
                self.assert_reported();
                self.field_offsets.truncate(index::to_usize(start));
            }
        }
    }

    /// Lays out the fields at the positions `fields` of the run of a struct's or an enum's,
    /// `ty`, one after another as a struct's, each at `base` and its offset in the run, its
    /// offset pushed: the struct, not padded at its end.
    fn lay_out_fields(
        &mut self,
        ty: TyId,
        fields: Range<u32>,
        base: u64,
    ) -> Result<Layout, Unlaid> {
        let mut layout = Layout::EMPTY;
        for field in fields {
            let field_ty = self.adt_field_ty(ty, field);
            let Some(of_field) = self.layout(field_ty) else {
                return Err(if self.has_reported(field_ty) {
                    Unlaid::Reported
                } else {
                    Unlaid::TooLarge
                });
            };
            let (extended, offset) = layout.extend(of_field).ok_or(Unlaid::TooLarge)?;
            self.field_offsets.push(base + offset);
            layout = extended;
        }
        Ok(layout)
    }

    /// Whether a type with no layout has none for what is reported: an error, or a struct or
    /// an enum with none, each of which reports why. A tuple of them has none as its fields
    /// do, or as it is too large.
    fn has_reported(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Error | TyKind::Adt { .. } => true,
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| self.layout(field.ty).is_none() && self.has_reported(field.ty)),
            TyKind::Array { elem, .. } => self.layout(elem).is_none() && self.has_reported(elem),
            _ => false,
        }
    }

    fn lay_out_enum(&mut self, ty: TyId) -> Result<Layout, Unlaid> {
        let tag = Layout::int(self.tag(ty));
        let variants = self.variants_of(ty).len();
        let runs = |program: &Self, nth: usize| {
            let TyKind::Adt { def, .. } = program.types[ty] else {
                unreachable!("an enum is laid out");
            };
            let all = program
                .adt_fields(def)
                .expect("an enum whose variants are read");
            let fields = &program.variants_of(ty)[nth].fields;
            fields.start - all.start..fields.end - all.start
        };
        // Each payload apart first, for the alignment they share: their offsets are pushed
        // again below, from where the payload starts.
        let start = self.field_offsets.len();
        let mut payload = Layout::EMPTY;
        for nth in 0..variants {
            let of_variant = self.lay_out_fields(ty, runs(self, nth), 0)?;
            payload = Layout {
                size: payload.size.max(of_variant.size),
                align: payload.align.max(of_variant.align),
            };
        }
        self.field_offsets.truncate(start);
        let (layout, base) = tag.extend(payload).ok_or(Unlaid::TooLarge)?;
        for nth in 0..variants {
            self.lay_out_fields(ty, runs(self, nth), base)?;
        }
        Ok(layout)
    }

    /// A tuple of the fields, sorted here by their names' text: the type, or the error type
    /// where a field's type is the error, as a tuple with something wrong in it is wrong
    /// whole. No two fields have one name.
    pub(crate) fn tuple(&mut self, fields: &mut [TupleField]) -> TyId {
        debug_assert!(!fields.is_empty(), "`()` is no tuple of fields");
        if fields
            .iter()
            .any(|field| self.types[field.ty] == TyKind::Error)
        {
            return self.types.intern(TyKind::Error);
        }
        let symbols = &self.symbols;
        fields.sort_unstable_by(|a, b| symbols[a.name].cmp(&symbols[b.name]));
        debug_assert!(fields.windows(2).all(|pair| pair[0].name != pair[1].name));
        let fields = self.tuples.intern(fields);
        self.types.intern(TyKind::Tuple(fields))
    }

    /// What a function of a program with nothing wrong declares of its types.
    pub(crate) fn signature(&self, def: DefId) -> Signature {
        let Lazy::Done(Ok(signature)) = self.signatures[def] else {
            unreachable!("a function of a program with no error has its signature");
        };
        signature
    }

    /// Whether an item of a trait, `def`, is a function with a body.
    pub(crate) fn has_default(&self, def: DefId) -> bool {
        matches!(
            self.asts[self.def_file(def)].node(self.defs[def].node),
            Node::Fn { body: Some(_), .. }
        )
    }

    /// The file a definition is declared in.
    pub(crate) fn def_file(&self, def: DefId) -> FileId {
        self.modules[self.defs[def].module].file
    }

    /// Keeps the body of `instance`, whose types are known, with its drops written out, and
    /// its calls of a number's operators.
    pub(crate) fn keep_mir(&mut self, instance: InstanceId, mut mir: Mir) {
        Operators::run(self, &mut mir);
        Destroyer::run(self, &mut mir);
        self.mirs.insert(instance, mir);
    }

    /// Whether `ty`, of a function of a trait, is the one `shape` states.
    pub(crate) fn is_lang_ty(&self, ty: TyId, shape: LangTy) -> bool {
        let is_param =
            |ty: TyId, nth| matches!(self.types[ty], TyKind::Param(param) if param.index == nth);
        match (shape, self.types[ty]) {
            (LangTy::SelfTy, _) => is_param(ty, 0),
            (LangTy::Param(nth), _) => is_param(ty, nth + 1),
            (LangTy::Assoc(name), TyKind::Assoc(AssocTy { item, args })) => {
                self.symbols[self.defs[item].name] == *name
                    && matches!(self.args[args], [Arg::Ty(of), ..] if is_param(of, 0))
            }
            (
                LangTy::Ref(shared, inner),
                TyKind::Ref {
                    mutability,
                    pointee,
                },
            ) => mutability == shared && self.is_lang_ty(pointee, *inner),
            (LangTy::Option(inner), TyKind::Adt { def, args }) => {
                self.lang.get(LangItem::Option) == Some(def)
                    && matches!(self.args[args], [Arg::Ty(value)] if self.is_lang_ty(value, *inner))
            }
            (LangTy::Item(item), TyKind::Adt { def, args }) => {
                self.lang.get(item) == Some(def) && args == Self::NO_ARGS
            }
            (LangTy::Bool, TyKind::Bool) | (LangTy::Unit, TyKind::Unit) => true,
            _ => false,
        }
    }

    /// Whether `ty` is `Option[inner]`.
    pub(crate) fn is_option_of(&self, ty: TyId, inner: TyId) -> bool {
        match self.types[ty] {
            TyKind::Adt { def, args } => {
                self.lang.get(LangItem::Option) == Some(def) && self.args[args] == [Arg::Ty(inner)]
            }
            _ => false,
        }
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

    /// Whether the struct `def` is marked `@layout(c)`, read from its declaration: a struct
    /// is asked of the structs it holds before their fields are read.
    pub(crate) fn has_c_layout(&self, def: DefId) -> bool {
        let file = self.def_file(def);
        let (ast, text) = (&self.asts[file], self.files[file].text());
        let Node::Struct { attributes, .. } = ast.node(self.defs[def].node) else {
            return false;
        };
        let attributes = ast.list(attributes);
        attributes
            .iter()
            .any(|&attribute| LayoutMarker::read(ast, text, attribute) == LayoutMarker::C)
    }

    /// The fields of a struct whose fields are read.
    pub(crate) fn fields(&self, fields: Range<u32>) -> &[Field] {
        &self.fields[index::to_usize(fields.start)..index::to_usize(fields.end)]
    }

    /// The field at a position in a struct, `ty`, whose fields are read.
    pub(crate) fn field(&self, ty: TyId, field: u32) -> Field {
        self.fields(self.struct_run(ty))[index::to_usize(field)]
    }

    pub(crate) fn field_name(&self, ty: TyId, field: u32) -> &str {
        &self.symbols[self.field_symbol(ty, field)]
    }

    /// The name of the field at a position in a struct whose fields are read, a tuple, or a
    /// closure: the name of what it captures there.
    pub(crate) fn field_symbol(&self, ty: TyId, field: u32) -> Symbol {
        match self.types[ty] {
            TyKind::Tuple(fields) => self.tuples[fields][index::to_usize(field)].name,
            TyKind::Closure(_) => self.field_symbol(self.captures(ty), field),
            _ => self.field(ty, field).name,
        }
    }

    pub(crate) fn node_location(&self, file: FileId, node: NodeId) -> Location {
        let span = self.asts[file].span(self.files[file].text(), node);
        Location { file, span }
    }

    pub(crate) fn token_location(&self, file: FileId, token: TokenId) -> Location {
        let span = self.asts[file]
            .tokens()
            .span(self.files[file].text(), token);
        Location { file, span }
    }

    /// Where a definition's name is written.
    pub(crate) fn def_location(&self, def: DefId) -> Location {
        let file = self.def_file(def);
        self.token_location(file, self.defs[def].name_token(&self.asts[file]))
    }

    /// Where a field's name is written. `owner` is its struct.
    pub(crate) fn field_location(&self, owner: DefId, field: &Field) -> Location {
        let file = self.modules[self.defs[owner].module].file;
        let Node::FieldDecl { name, .. } = self.asts[file].node(field.node) else {
            unreachable!("a field's node is its declaration");
        };
        self.node_location(file, name)
    }

    /// A definition by its module's path and its name, as `world.map.load`, a function of a
    /// type with the type's name between them, as `world.map.Tile.new`.
    pub const fn def_path(&self, def: DefId) -> DefPath<'_> {
        DefPath { program: self, def }
    }

    /// An instance by its definition's path and its arguments, as `world.map.Grid.new[i32]`.
    pub const fn instance_path(&self, instance: InstanceId) -> InstancePath<'_> {
        InstancePath {
            program: self,
            instance,
        }
    }

    /// A definition by its name in its module: `load`, and `Tile.new` for a function of a
    /// type.
    pub(crate) const fn item_name(&self, def: DefId) -> ItemName<'_> {
        ItemName { program: self, def }
    }

    /// The type whose `impl` block of its functions declares a function, where one does.
    pub(crate) fn owner(&self, def: DefId) -> Option<Owner> {
        let block = self.defs[def].parent.block()?;
        match self.impls[block].of {
            ImplOf::Type {
                target: Lazy::Done(Ok(owner)),
                ..
            } => Some(owner),
            ImplOf::Trait { .. } => None,
            ImplOf::Type { .. } => unreachable!("a function of a block for no type is not checked"),
        }
    }

    /// A trait with its arguments but `Self`, as a program writes it: `` `Mul[Vec2]` ``.
    pub(crate) fn trait_name(&self, trait_ref: TraitRef) -> String {
        let name = &self.symbols[self.defs[trait_ref.def].name];
        let args = ArgsText {
            program: self,
            args: &self.args[trait_ref.args][1..],
        };
        alloc::format!("`{name}{args}`")
    }

    /// The type of the argument `nth` of `args`, which is a type's.
    pub(crate) fn args_ty(&self, args: ArgsId, nth: usize) -> TyId {
        match self.args[args][nth] {
            Arg::Ty(ty) => ty,
            Arg::Value(_) => unreachable!("the argument is a type parameter's"),
        }
    }

    /// The type as a program writes it.
    pub(crate) const fn ty_name(&self, ty: TyId) -> TyName<'_> {
        TyName { program: self, ty }
    }

    /// Generic arguments as a program writes them, `[i32, 4]`: nothing for none.
    pub(crate) fn args_text(&self, args: ArgsId) -> ArgsText<'_> {
        ArgsText {
            program: self,
            args: &self.args[args],
        }
    }

    /// A value a body names, as a program writes it.
    pub(crate) fn value_text(&self, value: ValueId) -> ValueText<'_> {
        ValueText {
            value: self.values[value],
            texts: &self.symbols,
        }
    }

    /// The type as a sentence names it: in backticks, or a literal's that nothing states by
    /// what the literal is.
    pub(crate) fn ty_phrase(&self, ty: TyId) -> String {
        match self.types[ty] {
            TyKind::Infer(var) => String::from(match var.kind {
                VarKind::Int => "an integer",
                VarKind::Float => "a float",
                VarKind::Any => "a type not known yet",
            }),
            _ => alloc::format!("`{}`", self.ty_name(ty)),
        }
    }
}

/// What a type parameter is taken as, where whether a type is must-close, or may run a
/// destructor, is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Params {
    /// As what its argument may be: a value of a marked one may be must-close, and of any
    /// one may run a destructor.
    AsMarked,
    /// As one that drops: what a type holds through a parameter is its argument's, which
    /// the type with its arguments is asked.
    Dropped,
}

/// The line a panic prints.
#[derive(Debug, Clone, Copy)]
pub struct PanicLine<'p> {
    place: RunPlace<'p>,
    kind: PanicKind,
}

impl fmt::Display for PanicLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { place, kind } = self;
        write!(f, "{place}: panic: {kind}")
    }
}

/// A place in a function that ran, shown as `path:line:col`.
#[derive(Debug, Clone, Copy)]
pub struct RunPlace<'p> {
    program: &'p Program,
    module: ModuleId,
    at: LineCol,
}

impl fmt::Display for RunPlace<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            program,
            module,
            at: LineCol { line, col },
        } = *self;
        program.package_folder(program.modules[module].package, f)?;
        f.write_str(Module::FOLDER)?;
        for &part in &program.paths[program.modules[module].path] {
            write!(f, "/{}", &program.symbols[part])?;
        }
        let extension = Module::EXTENSION;
        write!(f, ".{extension}:{}:{}", line + 1, col + 1)
    }
}

/// Why a struct or an enum has no layout.
enum Unlaid {
    /// A field's type has none, for what is reported where it is.
    Reported,
    /// It is larger than any value may be.
    TooLarge,
}

/// A definition, shown by its module's path and its name.
#[derive(Debug, Clone, Copy)]
pub struct DefPath<'p> {
    program: &'p Program,
    def: DefId,
}

impl fmt::Display for DefPath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let module = self.program.defs[self.def].module;
        let package = self.program.modules[module].package;
        self.program.package_folder(package, f)?;
        for &part in &self.program.paths[self.program.modules[module].path] {
            write!(f, "{}.", &self.program.symbols[part])?;
        }
        self.program.item_name(self.def).fmt(f)
    }
}

/// A definition, shown by its name in its module.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ItemName<'p> {
    program: &'p Program,
    def: DefId,
}

impl fmt::Display for ItemName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let program = self.program;
        let symbols = &program.symbols;
        match program.defs[self.def].parent {
            Parent::Module => {}
            Parent::Body(owner) => write!(f, "{}.", program.item_name(owner))?,
            Parent::Trait(owner) => write!(f, "{}.", &symbols[program.defs[owner].name])?,
            // As rustc writes a function of an impl of a trait: `<Point as Eq>`.
            Parent::Impl(block) => match (program.impls[block].header(), program.owner(self.def)) {
                (Some(header), _) => write!(
                    f,
                    "<{} as {}>.",
                    program.ty_name(program.self_arg(header)),
                    program.trait_name(header).trim_matches('`')
                )?,
                (None, Some(Owner::Adt(owner))) => {
                    write!(f, "{}.", &symbols[program.defs[owner].name])?;
                }
                (None, Some(Owner::Builtin(ty))) => write!(f, "{}.", program.ty_name(ty))?,
                (None, Some(Owner::Array)) => f.write_str("Array.")?,
                (None, Some(Owner::Ptr(Mutability::Shared))) => f.write_str("*T.")?,
                (None, Some(Owner::Ptr(Mutability::Mutable))) => f.write_str("*mut T.")?,
                (None, None) => unreachable!("a block's function has its type"),
            },
        }
        f.write_str(&symbols[program.defs[self.def].name])
    }
}

/// An instance, shown by its definition's path and its arguments.
#[derive(Debug, Clone, Copy)]
pub struct InstancePath<'p> {
    program: &'p Program,
    instance: InstanceId,
}

impl fmt::Display for InstancePath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Instance { def, args } = self.program.instance(self.instance);
        let program = self.program;
        write!(f, "{}{}", program.def_path(def), program.args_text(args))
    }
}

/// Generic arguments, shown as a program writes them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ArgsText<'p> {
    program: &'p Program,
    args: &'p [Arg],
}

impl fmt::Display for ArgsText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let args = self.args;
        for (nth, &arg) in args.iter().enumerate() {
            f.write_str(if nth == 0 { "[" } else { ", " })?;
            match arg {
                Arg::Ty(ty) => write!(f, "{}", self.program.ty_name(ty))?,
                Arg::Value(value) => write!(f, "{}", self.program.value_text(value))?,
            }
        }
        if args.is_empty() {
            return Ok(());
        }
        f.write_str("]")
    }
}

/// A type, shown as a program writes it.
pub(crate) struct TyName<'p> {
    program: &'p Program,
    ty: TyId,
}

impl fmt::Display for TyName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.program.types[self.ty] {
            TyKind::Bool => f.write_str("bool"),
            TyKind::Int(ty) => ty.fmt(f),
            TyKind::Float(ty) => ty.fmt(f),
            TyKind::Unit => f.write_str("()"),
            TyKind::Never => f.write_str("Never"),
            TyKind::Str => f.write_str("Str"),
            TyKind::Array { elem, len } => {
                let program = self.program;
                write!(
                    f,
                    "Array[{}, {}]",
                    program.ty_name(elem),
                    program.value_text(len)
                )
            }
            TyKind::Slice(elem) => write!(f, "[{}]", self.program.ty_name(elem)),
            TyKind::Ptr {
                mutability,
                pointee,
            } => {
                let word = match mutability {
                    Mutability::Shared => "",
                    Mutability::Mutable => "mut ",
                };
                write!(f, "*{word}{}", self.program.ty_name(pointee))
            }
            TyKind::Dyn(DynTy { def, args }) => {
                let program = self.program;
                let name = &program.symbols[program.defs[def].name];
                write!(f, "dyn {name}{}", program.args_text(args))
            }
            TyKind::Fn(FnTy { params, ret }) => {
                let program = self.program;
                f.write_str("fn(")?;
                for (nth, &param) in program.ty_lists[params].iter().enumerate() {
                    if nth > 0 {
                        f.write_str(", ")?;
                    }
                    program.ty_name(param).fmt(f)?;
                }
                f.write_str(")")?;
                if program.types[ret] != TyKind::Unit {
                    write!(f, " -> {}", program.ty_name(ret))?;
                }
                Ok(())
            }
            TyKind::Closure(ClosureTy { def, args }) => {
                let program = self.program;
                write!(f, "{}{}", program.def_path(def), program.args_text(args))
            }
            TyKind::Adt { def, args } => {
                let program = self.program;
                let name = &program.symbols[program.defs[def].name];
                write!(f, "{name}{}", program.args_text(args))
            }
            TyKind::Param(param) => f.write_str(&self.program.symbols[param.name]),
            TyKind::Assoc(assoc) => {
                let program = self.program;
                let item = &program.symbols[program.defs[assoc.item].name];
                write!(
                    f,
                    "{}.{item}",
                    program.ty_name(program.args_ty(assoc.args, 0))
                )
            }
            TyKind::Tuple(fields) => {
                f.write_str("(")?;
                for (nth, field) in self.program.tuples[fields].iter().enumerate() {
                    if nth > 0 {
                        f.write_str(", ")?;
                    }
                    let name = &self.program.symbols[field.name];
                    write!(f, "{name}: {}", self.program.ty_name(field.ty))?;
                }
                f.write_str(")")
            }
            TyKind::Ref {
                mutability,
                pointee,
            } => {
                f.write_str(match mutability {
                    Mutability::Shared => "&",
                    Mutability::Mutable => "&mut ",
                })?;
                self.program.ty_name(pointee).fmt(f)
            }
            TyKind::Infer(var) => f.write_str(match var.kind {
                VarKind::Int => "{integer}",
                VarKind::Float => "{float}",
                VarKind::Any => "_",
            }),
            TyKind::Error => f.write_str("{error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::ToString;

    use hype_source::Span;

    use super::*;
    use crate::program::error::{ManifestError, ManifestValue};
    use crate::program::manifest::{Dependency, UnsafeCode};
    use crate::value::int;

    fn file(name: &str, text: &str) -> SourceFile {
        SourceFile::new(String::from(name), String::from(text)).unwrap()
    }

    /// A program of one package with this manifest.
    fn package(manifest: &str) -> (Program, PackageId) {
        let mut program = Program::new(Target::from_name("aarch64-linux").unwrap());
        let package = program.add_package(file("package.hype", manifest), "program");
        (program, package)
    }

    /// `manifest` and a line that names its package, after it: what the manifest holds
    /// stands where it is written.
    fn named(manifest: &str) -> String {
        format!("{manifest}\nname = \"mona.game\"\n")
    }

    fn unsafe_code(manifest: &str) -> UnsafeCode {
        let (program, package) = package(&named(manifest));
        assert_eq!(program.errors, []);
        program.package(package).manifest().unwrap().unsafe_code()
    }

    #[test]
    fn a_manifest_states_whether_unsafe_code_is_allowed() {
        assert_eq!(unsafe_code(""), UnsafeCode::Refused);
        assert_eq!(unsafe_code("// Nothing set.\n\n"), UnsafeCode::Refused);
        assert_eq!(unsafe_code("unsafe = true"), UnsafeCode::Allowed);
        assert_eq!(unsafe_code("unsafe = false\n"), UnsafeCode::Refused);
    }

    #[test]
    fn a_manifest_names_its_package() {
        for (manifest, expected) in [
            ("name = \"mona.game\"", "game"),
            (
                "version = \"0.3.0\"\nname = \"hype.std\"\nunsafe = true\n",
                "std",
            ),
            // A version is a string, whatever it holds.
            ("name = \"a.b\"\nversion = \"\"", "b"),
            ("name = \"a.b\"\nversion = \"one\\n\"", "b"),
        ] {
            let (program, package) = package(manifest);
            assert_eq!(program.errors, [], "{manifest}");
            let manifest = program.package(package).manifest().unwrap();
            assert_eq!(manifest.name().package(), expected);
        }
    }

    /// The errors of a manifest that is wrong, its file the program's first.
    fn manifest_errors(manifest: &str) -> Vec<ManifestError> {
        let (program, package) = package(manifest);
        assert_eq!(program.package(package).manifest(), Err(Reported(())));
        let file = program.files().ids().next().unwrap();
        program
            .errors
            .iter()
            .map(|error| {
                let &SemaError::Manifest { file: at, error } = error else {
                    panic!("{error:?} is no error of a manifest");
                };
                assert_eq!(at, file);
                error
            })
            .collect()
    }

    #[test]
    fn each_wrong_line_of_a_manifest_is_an_error() {
        // `title` is bytes 0..5.
        assert_eq!(
            manifest_errors(&named("title = \"game\"")),
            [ManifestError::UnknownKey {
                at: Span::new(0, 5)
            }]
        );
        // The second `unsafe` is bytes 14..20; which value it has does not matter.
        assert_eq!(
            manifest_errors(&named("unsafe = true\nunsafe = true\n")),
            [ManifestError::DuplicateKey {
                at: Span::new(14, 20)
            }]
        );
        // `1` is byte 9, `(a: true)` bytes 9..18.
        assert_eq!(
            manifest_errors(&named("unsafe = 1")),
            [ManifestError::Expected {
                value: ManifestValue::Bool,
                at: Span::new(9, 10)
            }]
        );
        assert_eq!(
            manifest_errors(&named("unsafe = (a: true)")),
            [ManifestError::Expected {
                value: ManifestValue::Bool,
                at: Span::new(9, 18)
            }]
        );
        // Every line is read: `a` at 0..1, the second `unsafe` at 20..26, `b` at 35..36.
        assert_eq!(
            manifest_errors(&named("a = 1\nunsafe = true\nunsafe = false\nb = 2\n")),
            [
                ManifestError::UnknownKey {
                    at: Span::new(0, 1)
                },
                ManifestError::DuplicateKey {
                    at: Span::new(20, 26)
                },
                ManifestError::UnknownKey {
                    at: Span::new(35, 36)
                },
            ]
        );
        // A key wrong the first time is not set by it.
        assert_eq!(
            manifest_errors(&named("unsafe = 1\nunsafe = true")),
            [ManifestError::Expected {
                value: ManifestValue::Bool,
                at: Span::new(9, 10)
            }]
        );
        // A version is a string of text alone: `1` is byte 10, `true` bytes 10..14, the
        // string with a substitution bytes 10..16. The second `version` is bytes 16..23.
        for (manifest, end) in [
            ("version = 1", 11),
            ("version = true", 14),
            ("version = \"${a}\"", 16),
        ] {
            assert_eq!(
                manifest_errors(&named(manifest)),
                [ManifestError::Expected {
                    value: ManifestValue::Str,
                    at: Span::new(10, end)
                }],
                "{manifest}"
            );
        }
        assert_eq!(
            manifest_errors(&named("version = \"1\"\nversion = \"1\"")),
            [ManifestError::DuplicateKey {
                at: Span::new(14, 21)
            }]
        );
    }

    #[test]
    fn a_manifest_is_held_to_its_packages_name() {
        // With none, the error is about the file.
        for manifest in [
            "",
            "// Nothing set.\n",
            "unsafe = true\nversion = \"1.0.0\"\n",
        ] {
            assert_eq!(
                manifest_errors(manifest),
                [ManifestError::NoName],
                "{manifest}"
            );
        }
        // No owner and package: the value is bytes 7..end. Nothing, one part, three, a
        // capital, and an escape, which is no letter of a name.
        for (manifest, end) in [
            ("name = \"\"", 9),
            ("name = \"game\"", 13),
            ("name = \"mona.game.extra\"", 24),
            ("name = \"Mona.game\"", 18),
            ("name = \"mona.g\\x61me\"", 21),
        ] {
            assert_eq!(
                manifest_errors(manifest),
                [ManifestError::NameForm {
                    at: Span::new(7, end)
                }],
                "{manifest}"
            );
        }
        // No string of text alone.
        for (manifest, end) in [
            ("name = 1", 8),
            ("name = mona.game", 16),
            ("name = \"${a}.b\"", 15),
        ] {
            assert_eq!(
                manifest_errors(manifest),
                [ManifestError::Expected {
                    value: ManifestValue::Str,
                    at: Span::new(7, end)
                }],
                "{manifest}"
            );
        }
        // One that is wrong does not name the package, and the next one does: the manifest
        // is wrong all the same. A second after one that is right is bytes 15..19.
        assert_eq!(
            manifest_errors("name = \"game\"\nname = \"mona.game\""),
            [ManifestError::NameForm {
                at: Span::new(7, 13)
            }]
        );
        assert_eq!(
            manifest_errors("name = \"a.b\"\nname = \"a.b\""),
            [ManifestError::DuplicateKey {
                at: Span::new(13, 17)
            }]
        );
    }

    /// The dependencies a manifest names, each as its name, its path and the span of its
    /// name.
    fn dependencies(manifest: &str) -> Vec<(String, String, Span)> {
        let (program, package) = package(&named(manifest));
        assert_eq!(program.errors, [], "{manifest}");
        let manifest = program.package(package).manifest().unwrap();
        let dependencies = manifest.dependencies().iter();
        let each = |dependency: &Dependency| {
            let name = String::from(&program.symbols[dependency.name]);
            (name, dependency.path.clone(), dependency.at)
        };
        dependencies.map(each).collect()
    }

    #[test]
    fn a_manifest_names_its_dependencies_in_their_order() {
        let entry = |name: &str, path: &str, start, end| {
            (
                String::from(name),
                String::from(path),
                Span::new(start, end),
            )
        };
        assert_eq!(dependencies(""), []);
        assert_eq!(dependencies("dependencies = ()"), []);
        // `std` is bytes 16..19, after `dependencies = (`.
        assert_eq!(
            dependencies("dependencies = (std: (path: \"../std\"))"),
            [entry("std", "../std", 16, 19)]
        );
        // `json` starts at 16 + `std: (path: "/lib/std"), `, 25 bytes: 41..45.
        assert_eq!(
            dependencies("dependencies = (std: (path: \"/lib/std\"), json: (path: \"\"))"),
            [entry("std", "/lib/std", 16, 19), entry("json", "", 41, 45)]
        );
    }

    #[test]
    fn each_wrong_dependency_is_an_error() {
        let expected = |value, start, end| ManifestError::Expected {
            value,
            at: Span::new(start, end),
        };
        // The value is bytes 15..20; each case's wrong part is reported, and the first alone.
        for (manifest, error) in [
            (
                "dependencies = \"std\"",
                expected(ManifestValue::Dependencies, 15, 20),
            ),
            (
                "dependencies = (1, 2)",
                expected(ManifestValue::Dependencies, 16, 17),
            ),
            (
                "dependencies = (a: 1)",
                expected(ManifestValue::Source, 19, 20),
            ),
            (
                "dependencies = (a: (b: \"x\"))",
                expected(ManifestValue::Source, 19, 27),
            ),
            (
                "dependencies = (a: (path: \"x\", path: \"y\"))",
                expected(ManifestValue::Source, 19, 41),
            ),
            (
                "dependencies = (a: (path: 1))",
                expected(ManifestValue::Str, 26, 27),
            ),
            (
                "dependencies = (a: (path: \"x\"), a: (path: \"y\"))",
                ManifestError::DuplicateDependency {
                    at: Span::new(32, 33),
                },
            ),
        ] {
            assert_eq!(manifest_errors(&named(manifest)), [error], "{manifest}");
        }
    }

    #[test]
    fn what_a_manifest_fetches_and_pins_is_not_read_yet() {
        // A git source is bytes 19..41, `pins` bytes 0..4 of the next line, 43 bytes on.
        let manifest = named("dependencies = (a: (git: \"https://x.org\"))\npins = ()");
        let (program, id) = package(&manifest);
        let file = program.files().ids().next().unwrap();
        let at = |start, end| Location {
            file,
            span: Span::new(start, end),
        };
        assert_eq!(
            program.errors,
            [
                SemaError::Unsupported { at: at(19, 41) },
                SemaError::Unsupported { at: at(43, 47) },
            ]
        );
        assert_eq!(program.package(id).manifest(), Err(Reported(())));
    }

    #[test]
    fn a_manifest_with_a_syntax_error_is_no_manifest() {
        // The tree holds the error, so the program adds none: a line that is no entry may be
        // the one that names the package.
        for manifest in [
            "unsafe true",
            "unsafe =",
            "= true",
            "unsafe = true false",
            "name \"a.b\"",
        ] {
            assert_eq!(manifest_errors(manifest), [], "{manifest}");
            let (program, _) = package(manifest);
            let file = program.files().ids().next().unwrap();
            assert_eq!(program.ast(file).errors().len(), 1, "{manifest}");
        }
    }

    #[test]
    fn an_error_prints_at_its_place() {
        let printed = |manifest: &str| {
            let (program, _) = package(manifest);
            let mut out = String::new();
            for error in &program.errors {
                error.diagnostic(&program).render(program.files(), &mut out);
            }
            out
        };
        assert_eq!(
            printed("unsafe = true\ntitle = 1\n"),
            "package.hype:2:1: error: a manifest has no key of this name\ntitle = 1\n^^^^^\n\
             package.hype: error: a manifest states its package's name, as \
             `name = \"mona.game\"`\n"
        );
        assert_eq!(
            printed("name = \"game\"\n"),
            "package.hype:1:8: error: a package's name is an owner and a package, as \
             `\"mona.game\"`: each a lowercase letter, then lowercase letters, digits and `_`, \
             32 at most\nname = \"game\"\n       ^^^^^^\n"
        );
        assert_eq!(
            printed("name = \"a.b\"\nversion = 1\n"),
            "package.hype:2:11: error: expected a string with no substitution\nversion = 1\n          ^\n"
        );
    }

    /// The layout of the struct `name` of a program checked, and where each field starts.
    #[test]
    fn a_result_depends_on_what_design_md_s_rules_say() {
        use ResultSource::{Borrow, Inner};

        let (mut program, package) = package(&named(""));
        // `DESIGN.md`'s Lifetimes example, `Buf` standing in for a `Vec`: it owns what it
        // holds.
        let main = "
struct Player { hp: i64 }
struct Buf { first: i64 }
struct Parser { input: &Str, pos: usize }
struct Cursor { bytes: &mut i64 }
struct Lexer { parser: Parser }
struct Deep { cursor: Cursor }
struct Shown { cursor: &Cursor }
struct Node { next: &Node, back: &mut Node }

fn pick(a: &Str, b: &Str) -> &Str { a }
fn with_input(s: &Str) -> Parser { Parser(input: s, pos: 0) }
fn count(s: &Str, n: i64) -> i64 { n }
fn constant() -> &Str { \"text\" }
fn unowned(p: Parser, s: &Str) -> &Str { s }
fn mixed(n: i64, a: &mut i64, p: Parser, b: &&Str) -> &i64 { a }

impl Player {
    fn name(self: &Self) -> &Str { \"Ann\" }
    fn heal(self: &mut Self, by: i64) { }
}
impl Buf {
    fn first(self: &Self) -> &i64 { &self.first }
}
impl Parser {
    fn next(self: &mut Self) -> &Str { self.input }
    fn into_input(self: Self) -> &Str { self.input }
    fn set_input(self: &mut Self, s: &Str) { }
}
impl Cursor {
    fn rest(self: &mut Self) -> &mut i64 { &mut *self.bytes }
    fn bytes(self: &Self) -> &i64 { &*self.bytes }
    fn into_rest(self: Self) -> &mut i64 { self.bytes }
}
impl Lexer {
    fn lexed(self: &Self) -> &Str { self.parser.input }
}
impl Deep {
    fn deep(self: &Self) -> &i64 { &*self.cursor.bytes }
}
impl Shown {
    fn shown(self: &Self) -> &i64 { &*self.cursor.bytes }
}
";
        program.add_module(package, &["main"], file("src/main.hype", main));
        program.check();
        assert_eq!(program.errors, []);
        let def = |name: &str| {
            program
                .defs
                .ids()
                .find(|&def| program.name(def) == name)
                .unwrap()
        };
        let sources = |name| &program.result_sources[program.signature(def(name)).result_from];
        let region = |name| program.adt_regions.get(&def(name)).copied();
        let region_of = |holds_mut, variance| {
            Some(AdtRegion {
                holds_mut,
                variance,
            })
        };

        assert_eq!(region("Player"), None);
        assert_eq!(region("Buf"), None);
        assert_eq!(region("Parser"), region_of(false, Variance::Covariant));
        // A `&mut` to what has no region leaves the struct's covariant.
        assert_eq!(region("Cursor"), region_of(true, Variance::Covariant));
        // A struct held by value gives what it holds; one behind a `&` has its `&mut` read
        // through a `&`.
        assert_eq!(region("Lexer"), region_of(false, Variance::Covariant));
        assert_eq!(region("Deep"), region_of(true, Variance::Covariant));
        assert_eq!(region("Shown"), region_of(false, Variance::Covariant));
        // A `&mut` to what has the struct's region could write a shorter one into it.
        assert_eq!(region("Node"), region_of(true, Variance::Invariant));

        // A function's result depends on every reference parameter, and on nothing where
        // it holds no reference or no parameter is one: a struct of references by value is
        // none.
        assert_eq!(sources("pick"), [Borrow(0), Borrow(1)]);
        assert_eq!(sources("with_input"), [Borrow(0)]);
        assert_eq!(sources("count"), []);
        assert_eq!(sources("constant"), []);
        assert_eq!(sources("unowned"), [Borrow(1)]);
        assert_eq!(sources("mixed"), [Borrow(1), Borrow(3)]);
        // A method of a struct that owns, or holds a `&mut`, depends on `self`.
        assert_eq!(sources("name"), [Borrow(0)]);
        assert_eq!(sources("heal"), []);
        assert_eq!(sources("first"), [Borrow(0)]);
        assert_eq!(sources("rest"), [Borrow(0)]);
        assert_eq!(sources("bytes"), [Borrow(0)]);
        assert_eq!(sources("deep"), [Borrow(0)]);
        // A view's, on what `self` refers to; and so a method that takes `self` by value,
        // whose borrow there is none of.
        assert_eq!(sources("next"), [Inner(0)]);
        assert_eq!(sources("into_input"), [Inner(0)]);
        assert_eq!(sources("set_input"), []);
        assert_eq!(sources("into_rest"), [Inner(0)]);
        assert_eq!(sources("lexed"), [Inner(0)]);
        assert_eq!(sources("shown"), [Inner(0)]);
    }

    fn struct_layout(program: &mut Program, name: &str) -> (Option<Layout>, Vec<u64>) {
        let def = program.defs.ids().find(|&def| program.name(def) == name);
        let ty = program.types.intern(TyKind::Adt {
            def: def.unwrap(),
            args: Program::NO_ARGS,
        });
        // A struct with no layout has no offsets either.
        let layout = program.layout(ty);
        let count = if layout.is_some() {
            program.field_count(ty)
        } else {
            0
        };
        let offsets = (0..count).map(|field| program.field_slot(ty, field).offset);
        (layout, offsets.collect())
    }

    #[test]
    fn a_struct_lays_its_fields_out_in_the_order_declared() {
        let (mut program, package) = package(&named(""));
        let main = "
struct Outer { a: u8, inner: Mixed, e: Empty, z: i64 }
struct Empty { }
struct Mixed { a: u8, b: u32, c: u8 }
struct Odd { a: i9, b: bool, c: u33, d: f32, e: () }
struct Wrong { a: u8, b: Missing }
struct Holder { a: Wrong }
struct Node { a: u8, next: &Node, b: u8, back: &mut Outer }
struct Texts { a: u8, name: &Str, b: u8, lent: &&Str }
struct Arrays { a: u8, bytes: Array[u8, 3], words: Array[i64, 2], view: &[u16], none: Array[u32, 0] }
trait Shape { fn area(self: &Self) -> i64 }
struct Shapes { a: u8, shape: &dyn Shape, b: u8, changed: &mut dyn Shape }
";
        program.add_module(package, &["main"], file("src/main.hype", main));
        program.check();
        let layout = |size, align| Some(Layout { size, align });
        let mut of = |name| struct_layout(&mut program, name);

        assert_eq!(of("Empty"), (layout(0, 1), Vec::new()));
        // `b` at the next 4 after 1, `c` after it, and the 9 bytes padded to a 4.
        assert_eq!(of("Mixed"), (layout(12, 4), Vec::from([0, 4, 8])));
        // An `i9` is 2 bytes and a `u33` 8, at the next 8 after 3; the 20 bytes padded to
        // an 8.
        assert_eq!(of("Odd"), (layout(24, 8), Vec::from([0, 2, 8, 16, 20])));
        // `Mixed` at its 4; `Empty` takes nothing at 16, where `z` is too.
        assert_eq!(of("Outer"), (layout(24, 8), Vec::from([0, 4, 16, 16])));
        // A field with an error leaves the struct, and what holds it, without a layout.
        assert_eq!(of("Wrong").0, None);
        assert_eq!(of("Holder").0, None);
        // A reference is 8 bytes at an 8 whatever it refers to, itself included: `next` at
        // the next 8 after 1, `b` at 16, `back` at the next 8 after 17.
        assert_eq!(of("Node"), (layout(32, 8), Vec::from([0, 8, 16, 24])));
        // A reference to a `Str` is two words, its address and its length, at an 8: `name`
        // at the next 8 after 1, `b` 16 bytes on at 24, and `lent`, a reference to one, 8
        // bytes at the next 8 after 25.
        assert_eq!(of("Texts"), (layout(40, 8), Vec::from([0, 8, 24, 32])));
        // An array is its values one after the other, at their alignment: three bytes at 1,
        // two `i64`s in 16 bytes at the next 8 after 4. A reference to a slice is two words at
        // an 8, at 24; an array of no values takes nothing, at 40, and its `u32`'s 4 is the
        // struct's alignment no more than the 8 before it.
        assert_eq!(of("Arrays"), (layout(40, 8), Vec::from([0, 1, 8, 24, 40])));
        // A reference to a `dyn` is two words, its address and its table's, at an 8: `shape`
        // at the next 8 after 1, `b` 16 bytes on at 24, `changed` at the next 8 after 25.
        assert_eq!(of("Shapes"), (layout(48, 8), Vec::from([0, 8, 24, 32])));
        let arrays = program
            .defs
            .ids()
            .find(|&def| program.name(def) == "Arrays");
        let arrays = program.types.intern(TyKind::Adt {
            def: arrays.unwrap(),
            args: Program::NO_ARGS,
        });
        let words = program.field_slot(arrays, 2).ty;
        assert_eq!(program.field_slot(words, 1).offset, 8);
        assert_eq!(program.array_len(words), Some(2));
        let text = program.types.intern(TyKind::Str);
        let text_ref = program.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee: text,
        });
        let len = Scalar::Int(IntType::Usize);
        assert_eq!(program.repr(text_ref), Repr::Pair(Scalar::Pointer, len));
        assert_eq!(Repr::PAIR_SECOND, 8);
        let lent = program.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee: text_ref,
        });
        assert_eq!(program.repr(lent), Repr::Scalar(Scalar::Pointer));
    }

    #[test]
    fn an_enum_is_its_tag_then_its_largest_payload_at_one_offset() {
        let (mut program, package) = package(&named(""));
        // `count` variants, the first with the fields `payload`, the others with none.
        let numbered = |name: &str, count: usize, payload: &str| {
            let mut text = format!("enum {name} {{ V0 {payload}");
            for nth in 1..count {
                write!(text, ", V{nth}").unwrap();
            }
            text.push_str(" }\n");
            text
        };
        let mut main = String::from(
            "
enum Two { A, B }
enum Wide { A { x: u8 }, B { y: u64, z: u16 } }
struct Holder { t: (b: bool, a: i32), c: u8 }
",
        );
        for (name, count, payload) in [
            ("One", 1, ""),
            ("OneHolds", 1, "{ x: u32 }"),
            ("Byte", 256, ""),
            ("ByteHolds", 256, "{ x: u8 }"),
            ("Short", 257, ""),
            ("ShortHolds", 257, "{ x: u8 }"),
        ] {
            main.push_str(&numbered(name, count, payload));
        }
        program.add_module(package, &["main"], file("src/main.hype", &main));
        program.check();
        assert_eq!(program.diagnostics(), []);
        let layout = |size, align| Some(Layout { size, align });
        let of = |program: &mut Program, name: &str| {
            let def = program.defs.ids().find(|&def| program.name(def) == name);
            let ty = program.types.intern(TyKind::Adt {
                def: def.unwrap(),
                args: Program::NO_ARGS,
            });
            let offsets: Vec<Vec<u64>> = (0..program.variants_of(ty).len())
                .map(|variant| {
                    let variant = u32::try_from(variant).unwrap();
                    let count = u32::try_from(program.variant_fields(ty, variant).len()).unwrap();
                    (0..count)
                        .map(|field| program.variant_field_slot(ty, variant, field).offset)
                        .collect()
                })
                .take(2)
                .collect();
            (program.tag(ty).bits(), program.layout(ty), offsets)
        };
        let none = Vec::new;

        // A tag of 8 bits numbers up to 256 variants, one variant included, and of 16 bits
        // the 257th.
        assert_eq!(of(&mut program, "One"), (8, layout(1, 1), [none()].into()));
        assert_eq!(
            of(&mut program, "Two"),
            (8, layout(1, 1), [none(), none()].into())
        );
        assert_eq!(
            of(&mut program, "Byte"),
            (8, layout(1, 1), [none(), none()].into())
        );
        assert_eq!(
            of(&mut program, "Short"),
            (16, layout(2, 2), [none(), none()].into())
        );
        // The payload at the next 4 after the tag's byte: 4 + 4 bytes.
        assert_eq!(
            of(&mut program, "OneHolds"),
            (8, layout(8, 4), [Vec::from([4])].into())
        );
        // A `u8` after the tag's byte, and after its two bytes, padded to the tag's 2.
        assert_eq!(
            of(&mut program, "ByteHolds"),
            (8, layout(2, 1), [Vec::from([1]), none()].into())
        );
        assert_eq!(
            of(&mut program, "ShortHolds"),
            (16, layout(4, 2), [Vec::from([2]), none()].into())
        );
        // `B` is the largest payload, a `u64` and a `u16` padded to 16 bytes at an 8; every
        // payload starts at the next 8 after the tag, `A`'s `x` too.
        assert_eq!(
            of(&mut program, "Wide"),
            (
                8,
                layout(24, 8),
                [Vec::from([8]), Vec::from([8, 16])].into()
            )
        );

        // A tuple's fields lie in the order of their names: `a` at 0 and `b` at 4, 8 bytes
        // at a 4, and `c` after them.
        let (holder, offsets) = struct_layout(&mut program, "Holder");
        assert_eq!((holder, offsets), (layout(12, 4), Vec::from([0, 8])));
        let def = program
            .defs
            .ids()
            .find(|&def| program.name(def) == "Holder");
        let holder = program.types.intern(TyKind::Adt {
            def: def.unwrap(),
            args: Program::NO_ARGS,
        });
        let tuple = program.field_ty(holder, 0);
        let slots = [program.field_slot(tuple, 0), program.field_slot(tuple, 1)];
        assert_eq!(slots.map(|slot| slot.offset), [0, 4]);
        assert_eq!(&program.symbols[program.field_symbol(tuple, 0)], "a");
        assert_eq!(&program.symbols[program.field_symbol(tuple, 1)], "b");
    }

    /// A program of one module, `main`, checked within `limits`.
    fn checked_within(main: &str, limits: Limits) -> Program {
        let (mut program, package) = package("name = \"test.program\"");
        program.add_module(package, &["main"], file("src/main.hype", main));
        program.check_into(limits);
        program
    }

    /// A program of one module, `main`, checked to at most `count_max` instances.
    fn instanced(main: &str, count_max: usize) -> Program {
        let limits = Limits {
            instance_count_max: count_max,
            ..Limits::RUN
        };
        checked_within(main, limits)
    }

    fn rendered(program: &Program) -> String {
        let mut errors = String::new();
        for diagnostic in program.diagnostics() {
            diagnostic.render(program.files(), &mut errors);
        }
        errors
    }

    #[test]
    fn a_comptime_value_is_computed_within_its_fuel() {
        // `_0 = 1_i32`, then `return`: two steps.
        let main = "comptime ONE = 1_i32";
        let fuel = |fuel| Limits {
            fuel,
            ..Limits::RUN
        };
        assert_eq!(checked_within(main, fuel(2)).diagnostics(), []);
        assert_eq!(
            rendered(&checked_within(main, fuel(1))),
            "src/main.hype:1:10: error: computing `ONE` takes more than 1 steps
comptime ONE = 1_i32
         ^^^
"
        );
    }

    const PAIRS: &str = "struct Pair[A, B] { first: A, second: B }
fn pair[A, B](first: A, second: B) -> Pair[A, B] {
    Pair(first: first.move(), second: second.move())
}
fn both[T](x: T, y: T) -> Pair[T, T] { pair(x.move(), y.move()) }
fn unused[T](x: T) -> T { x }
fn main() {
    let a = both(1_i64, 2)
    let b = both(3_i64, 4)
    let c = pair(true, 5_u8)
    let d = both(true, false)
}";

    #[test]
    fn a_program_makes_each_instance_its_bodies_reach_once() {
        let mut program = instanced(PAIRS, Program::INSTANCE_COUNT_MAX);
        assert_eq!(program.diagnostics(), []);
        // `main`, the one function of no parameters; then what it calls, in its order, the
        // second `both[i64]` the first's instance; then what those call, breadth first.
        // `unused`, which nothing calls, has none.
        let made: Vec<String> = program
            .mirs
            .keys()
            .map(|&instance| program.instance_path(instance).to_string())
            .collect();
        assert_eq!(
            made,
            [
                "main.main",
                "main.both[i64]",
                "main.pair[bool, u8]",
                "main.both[bool]",
                "main.pair[i64, i64]",
                "main.pair[bool, bool]",
            ]
        );
        assert_eq!(program.instances.len(), 6);
        // Each call is of its instance.
        for mir in program.mirs.values() {
            for block in &mir.blocks {
                if let Terminator::Call { callee, .. } = block.terminator {
                    assert!(matches!(callee, Callee::Instance(_)));
                }
            }
        }

        // An instance's types are laid out as its arguments say: a `bool` and a `u8` in two
        // bytes, two `i64`s at 0 and 8.
        let pair = program
            .defs
            .ids()
            .find(|&def| program.name(def) == "Pair")
            .unwrap();
        let arg = |program: &mut Program, ty| Arg::Ty(program.types.intern(ty));
        let bool_ty = arg(&mut program, TyKind::Bool);
        let u8_ty = arg(&mut program, TyKind::Int(int::named("u8")));
        let i64_ty = arg(&mut program, TyKind::Int(int::named("i64")));
        for (args, layout, offsets) in [
            ([bool_ty, u8_ty], Layout { size: 2, align: 1 }, [0, 1]),
            ([i64_ty, i64_ty], Layout { size: 16, align: 8 }, [0, 8]),
        ] {
            let args = program.args.intern(&args);
            let ty = program.types.get(&TyKind::Adt { def: pair, args }).unwrap();
            assert_eq!(program.layout(ty), Some(layout));
            let found = [0, 1].map(|field| program.field_slot(ty, field).offset);
            assert_eq!(found, offsets);
        }
    }

    #[test]
    fn instances_past_the_bound_are_reported_at_the_call_that_makes_the_next() {
        // `main` and the three instances it makes are four: `both[i64]` makes the fifth.
        let program = instanced(PAIRS, 4);
        assert_eq!(
            rendered(&program),
            "src/main.hype:5:40: error: this call makes an instance of a generic function past \
             the 4 a program may have
fn both[T](x: T, y: T) -> Pair[T, T] { pair(x.move(), y.move()) }
                                       ^^^^^^^^^^^^^^^^^^^^^^^^
"
        );
        // One more is the whole program.
        assert_eq!(instanced(PAIRS, 6).diagnostics(), []);
        assert_eq!(instanced(PAIRS, 5).diagnostics().len(), 1);
    }

    #[test]
    fn a_module_is_parsed_as_it_is_added() {
        let (mut program, package) = package(&named(""));
        let main = program.add_module(package, &["main"], file("src/main.hype", "fn main() { }"));
        let map = program.add_module(
            package,
            &["world", "map"],
            file("src/world/map.hype", "fn load( { }"),
        );
        // The same name under another parent is another module.
        let other = program.add_module(package, &["map"], file("src/map.hype", ""));
        assert_ne!(map, other);

        let names: Vec<_> = program.files().iter().map(SourceFile::name).collect();
        assert_eq!(
            names,
            [
                "package.hype",
                "src/main.hype",
                "src/world/map.hype",
                "src/map.hype"
            ]
        );
        let main_ast = program.ast(program.module(main).file());
        assert!(matches!(
            main_ast.node(main_ast.root()),
            Node::File { items } if items.len() == 1
        ));
        assert_eq!(main_ast.errors(), []);
        assert_eq!(program.ast(program.module(map).file()).errors().len(), 1);
        assert_eq!(program.errors, []);

        // Another package may have a module at the same path.
        let second = program.add_package(file("b/package.hype", "name = \"test.program\""), "b");
        program.add_module(second, &["main"], file("b/src/main.hype", ""));

        // A panic names a module's file by the module's path, whatever name it was read
        // under: here the third character of the second line.
        let deep = program.add_module(package, &["a", "b", "c"], file("C:\\x\\y.hype", "\n  x"));
        let line = |module: ModuleId, kind, start| {
            let at = Location {
                file: program.module(module).file(),
                span: Span::new(start, start),
            };
            program.panic_line(kind, at).to_string()
        };
        assert_eq!(
            line(deep, PanicKind::Overflow, 3),
            "src/a/b/c.hype:2:3: panic: integer overflow"
        );
        assert_eq!(
            line(main, PanicKind::DivisionByZero, 0),
            "src/main.hype:1:1: panic: division by zero"
        );
    }

    #[test]
    #[should_panic(expected = "a package has one module at a path")]
    fn two_modules_at_one_path_are_refused() {
        let (mut program, package) = package(&named(""));
        program.add_module(package, &["a", "b"], file("src/a/b.hype", ""));
        program.add_module(package, &["a", "b"], file("src/a/b.hype", ""));
    }

    #[test]
    #[should_panic(expected = "a module has a name")]
    fn a_module_without_a_name_is_refused() {
        let (mut program, package) = package(&named(""));
        program.add_module(package, &[], file("src/.hype", ""));
    }
}
