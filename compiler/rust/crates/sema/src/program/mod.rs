use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::borrow::Borrow;
use core::fmt;
use core::fmt::Write;
use core::ops::Range;

use collections::{
    BitSet, Id, IndexMap, Interner, SideTable, SliceInterner, StrInterner, Table, index,
};
use manifest::{Dependency, Manifest, ManifestError, Standing, UnsafeCode, Workspace};
use source::{Diagnostic, FileId, Location, Note, SourceFile};
use syntax::{
    Ast, BitWidth, IntType, Node, NodeId, Safety, Signedness, TokenId, Tokens, Visibility, is_name,
};
use target::Target;

use crate::check::Checker;
use crate::mir::Mir;
use crate::mir::destroy::Destroyer;
use crate::mir::operators::Operators;
use crate::program::adt_region::AdtRegion;
use crate::program::comptime_value::{Comptime, ComptimeOf, Global, GlobalId, GlobalLink};
use crate::program::condition::{ConditionId, Conditions};
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::destroys::Destroys;
use crate::program::error::SemaError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::package_error::PackageError;
use crate::program::error::trait_error::DynWhy;
use crate::program::field::Field;
use crate::program::generic_param::GenericParam;
use crate::program::impl_block::{ImplBlock, ImplId, ImplOf, Owner};
use crate::program::instance::{Caller, DefaultTaken, Instance, InstanceId};
use crate::program::instances::RunBy;
use crate::program::intrinsic::Intrinsic;
use crate::program::lang::{LangItem, LangItems, LangTy};
use crate::program::layouts::Laid;
use crate::program::lazy::Lazy;
use crate::program::module::{Module, ModuleId};
use crate::program::must_close::MustClose;
use crate::program::named_type::NamedType;
use crate::program::named_values::{NamedAt, UnsureFn};
use crate::program::options::{Options, Shared};
use crate::program::package::{Package, PackageId, PackagePlace, Role, Symbol};
use crate::program::reported::Reported;
use crate::program::result_source::ResultSource;
use crate::program::shape::Shape;
use crate::program::signature::{Arity, Signature};
use crate::program::solve::{AssocWalk, Source, Step, Unmet};
use crate::program::specialize::InstanceErrors;
use crate::program::trait_ref::{Bound, BoundedAssoc, TraitRef, UnreadBound};
use crate::program::ty::{
    Arg, ArgsId, AssocTy, DynTy, FnTy, PositionsId, TupleField, TyId, TyKind, TysId,
};
use crate::program::types::Types;
use crate::program::used_effect::{EffectsId, UsedEffect};
use crate::program::variant::Variant;
use crate::program::vtable::Tables;
use crate::program::warning::Warning;
use crate::resolve::collect::Collector;
use crate::resolve::dyn_types::DynWritten;
use crate::resolve::{Local, Resolver};
use crate::value::{Value, ValueId};

mod adt;
pub(crate) mod adt_region;
pub(crate) mod assoc_regions;
pub(crate) mod audience;
pub(crate) mod builtin;
pub(crate) mod closure;
pub(crate) mod comptime_value;
pub(crate) mod condition;
pub(crate) mod def;
pub(crate) mod deprecated;
pub(crate) mod destroys;
pub(crate) mod effect_holds;
pub(crate) mod entry;
pub(crate) mod error;
pub(crate) mod field;
pub(crate) mod generic_param;
pub(crate) mod hint;
pub(crate) mod impl_block;
pub(crate) mod impl_constant;
pub(crate) mod instance;
pub(crate) mod instances;
pub(crate) mod intrinsic;
pub(crate) mod lang;
pub(crate) mod lang_operator;
pub(crate) mod layout_marker;
mod layouts;
pub(crate) mod lazy;
pub(crate) mod module;
pub(crate) mod must_close;
pub(crate) mod named_type;
pub(crate) mod named_values;
pub(crate) mod names;
pub(crate) mod options;
pub(crate) mod ownership;
pub(crate) mod package;
pub(crate) mod reflected;
mod regions;
pub(crate) mod reported;
pub(crate) mod result_source;
pub(crate) mod second_word;
pub(crate) mod shape;
pub(crate) mod signature;
pub(crate) mod solve;
mod specialize;
mod subst;
pub(crate) mod trait_ref;
pub(crate) mod ty;
pub(crate) mod types;
mod unsafe_packages;
pub(crate) mod used_effect;
pub(crate) mod variant;
pub(crate) mod vtable;
pub(crate) mod warning;

/// Everything known about the packages being compiled, and the one owner of it. It reads no
/// file: whoever does hands each one over as its text.
#[derive(Debug)]
pub struct Program {
    /// What the program is compiled for, which `target_os()` and `target_arch()` give it.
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
    /// The package that every other one sees by the name `core`: the first of its name.
    pub(crate) core: Option<PackageId>,
    /// The workspaces its packages are members of, by their files.
    workspaces: IndexMap<FileId, Result<Workspace, Reported>>,
    pub(crate) modules: Table<Module>,
    /// The files that hold what this compiler does not know, whole: the one it builds holds those of `core`.
    unknown_files: Vec<UnknownFile>,
    pub(crate) defs: Table<Def>,
    pub(crate) impls: Table<ImplBlock>,
    /// The function of each name that a type's `impl` blocks declare.
    pub(crate) methods: IndexMap<(Owner, Symbol), DefId>,
    /// The constant of each name that they declare: a `comptime` binding, named after the type.
    pub(crate) constants: IndexMap<(Owner, Symbol), DefId>,
    /// The default of each field that has one, by its struct and its name.
    pub(crate) field_defaults: IndexMap<(DefId, Symbol), DefId>,
    /// Whether `methods` and `constants` are found.
    pub(crate) are_members_found: bool,
    /// The method or associated type of each name that a trait declares.
    pub(crate) trait_items: IndexMap<(DefId, Symbol), DefId>,
    /// Each function of a trait by its name, with the trait: sorted by the name, then the trait.
    pub(crate) trait_functions: Vec<(Symbol, DefId)>,
    /// The function or associated type of each name an impl of a trait declares.
    pub(crate) impl_items: IndexMap<(ImplId, Symbol), DefId>,
    /// Those of `impl_items` that are reported as none of their trait's, so no call runs one.
    pub(crate) misfits: IndexMap<DefId, ()>,
    /// The associated types that an impl lacks, by name, which is reported.
    pub(crate) lacked_assocs: IndexMap<(ImplId, Symbol), ()>,
    /// The associated types of traits marked `@unsized`, which an impl may give a type of no size of
    /// its own.
    pub(crate) unsized_assocs: IndexMap<DefId, ()>,
    /// The type each associated type of an impl of a trait is, read with the impl's header.
    pub(crate) assoc_values: IndexMap<DefId, Lazy<TyId>>,
    /// Every impl of a trait whose header is read without an error, by its trait, in order.
    pub(crate) trait_impls: Vec<(DefId, ImplId)>,
    /// The bounds of every definition and `impl` block, each one's a run: a definition's
    /// has its block's or its trait's first.
    pub(crate) predicates: Vec<Bound>,
    /// The bounds that name no trait, which are reported.
    pub(crate) unread_bounds: Vec<UnreadBound>,
    /// The types with arguments named before the bounds they state could be asked for.
    pub(crate) named_types: Vec<NamedType>,
    /// Each associated type with a bound of its own.
    pub(crate) bounded_assocs: Vec<BoundedAssoc>,
    /// The types whose fields are being filled in, each held by value by the one before it.
    pub(crate) filling: Vec<TyId>,
    /// Each definition's run of `predicates`: a trait's holds what it bounds `Self` by.
    pub(crate) bounds: SideTable<Def, Range<u32>>,
    /// Each `impl` block's run of `predicates`.
    pub(crate) impl_bounds: SideTable<ImplBlock, Range<u32>>,
    /// What asked in turn for a trait not met, each error's a run.
    pub(crate) unmet_chains: Vec<Step>,
    pub(crate) assoc_walk: AssocWalk,
    /// What [`solve`](Self::solve) found of each goal that holds nothing being inferred, by
    /// the goal and the run of `predicates` that held: found once every impl is listed.
    pub(crate) solutions: IndexMap<(TraitRef, u32, u32), Result<Source, Unmet>>,
    /// The library items the compiler must find, each where a package declares it.
    pub(crate) lang: LangItems,
    /// The effects each function uses, and none, the first list.
    pub(crate) effects: SliceInterner<UsedEffect>,
    /// The effects of each function that declares any, read with the bounds.
    pub(crate) uses: IndexMap<DefId, Result<EffectsId, Reported>>,
    /// The bound of each effect's implementation by the effect, in `predicates`: what the
    /// value of a `with` is held to.
    pub(crate) effect_bounds: IndexMap<DefId, u32>,
    /// The impl of each effect marked `@default`, on a type with no fields: what a program
    /// starts with.
    pub(crate) effect_defaults: IndexMap<DefId, ImplId>,
    pub(crate) options: Options,
    pub(crate) types: Types,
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
    /// Each list of regions of a `fn`'s result, or of its parameters, that `FnTy` names.
    pub(crate) positions: SliceInterner<u32>,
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
    /// The enums marked `@non_exhaustive`: outside their package a `match` covers the variants
    /// they may gain.
    pub(crate) non_exhaustive: BitSet<Def>,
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
    /// Each struct and enum [`fill`](Self::fill) met whose fields are an error, or that holds
    /// one of those by value.
    pub(crate) broken_tys: IndexMap<TyId, ()>,
    pub(crate) substituted: Vec<TyId>,
    /// How each struct and enum of no parameter that has a layout lies. Any other type has
    /// its own by what it is: [`layout`](Self::layout) gives both.
    pub(crate) laid: IndexMap<TyId, Laid>,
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
    /// The definition whose body is each instance's of a function that reflects, made as the
    /// instance is checked.
    pub(crate) specializations: IndexMap<InstanceId, DefId>,
    /// The instance each of those definitions, and each comptime value in one, is of.
    pub(crate) specialized: IndexMap<DefId, InstanceId>,
    /// The table of each type a body that runs makes a `dyn` or a `fn` of.
    pub(crate) tables: Tables,
    /// Each `dyn` written whose trait is not asked yet whether it has one.
    pub(crate) dyns_written: Vec<DynWritten>,
    /// Whether each trait a `dyn` is written of is one a table holds every function of, and
    /// where not, the first function it cannot hold and why.
    pub(crate) dyn_refusals: IndexMap<DefId, Option<(DefId, DynWhy)>>,
    /// The trait's function that each function of an impl gives, for what the impl has the trait's
    /// parameters stand for: what a caller knows it by.
    pub(crate) trait_fns: IndexMap<DefId, Instance>,
    /// What each closure captures, as a tuple of a field for each, by the name it has in
    /// the body: `&T`, `&mut T` or `T`, in the types of the body's own parameters. `()`
    /// where it captures nothing.
    pub(crate) closure_captures: IndexMap<DefId, TyId>,
    /// The effects each closure holds what is passed for, each by the name of the field.
    pub(crate) closure_effects: IndexMap<DefId, Vec<(Symbol, DefId)>>,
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
    /// What each constant of an `impl` block with parameters computes, for the arguments of each
    /// instance the program uses.
    pub(crate) instance_comptimes: IndexMap<InstanceId, Lazy<Comptime>>,
    /// The type each name for one stands for.
    pub(crate) type_names: SideTable<Def, Lazy<TyId>>,
    /// The comptime values being computed, the innermost last: each waits on the next.
    pub(crate) comptime_chain: Vec<DefId>,
    /// The values comptime computed that are bytes, each one's a run of `global_bytes`.
    pub(crate) globals: Table<Global>,
    /// The data that holds a number, a `bool` or a text, by the value.
    pub(crate) value_globals: IndexMap<ValueId, GlobalId>,
    pub(crate) global_bytes: Vec<u8>,
    /// The references in them, each global's a run.
    pub(crate) global_links: Vec<GlobalLink>,
    /// The structs and enums whose fields' types name a value: it is computed after they are read.
    pub(crate) value_fields: IndexMap<DefId, ()>,
    /// Where each value that a type holds the name of is named.
    pub(crate) named_at: IndexMap<ValueId, Vec<NamedAt>>,
    pub(crate) unsure_fns: Vec<UnsureFn>,
    /// Whether every struct's and enum's fields are read, and what holds them is known, so a
    /// body is checked and a comptime value computed.
    pub(crate) are_structs_read: bool,
    pub(crate) limits: Limits,
    /// The text of each body checked, where the check is asked for it, as it is checked.
    pub(crate) hir_dump: Option<String>,
    /// What is wrong with the program beyond its syntax, which each tree holds.
    pub(crate) errors: Vec<SemaError>,
    /// Each struct with a `comptime if` or a `comptime for` among its members. Its own fields
    /// are those of every branch and of one turn of every loop, where a type a loop's field has
    /// stands as the parameter it is a field of: what any type of it may hold. Those of one type
    /// are its shape's.
    pub(crate) derived: BitSet<Def>,
    pub(crate) shapes: IndexMap<TyId, Shape>,
    /// The program's own markers, a comptime value each, those of one item together.
    pub(crate) markers: Vec<DefId>,
    /// The run of `markers` each field, variant, type and function that has any has, by its node.
    pub(crate) marker_runs: IndexMap<(FileId, NodeId), Range<u32>>,
    /// What `@deprecated` says of each function, type, trait, effect, `comptime` binding, field
    /// and variant that has it, by its node.
    deprecated: IndexMap<(FileId, NodeId), Symbol>,
    /// Where each thing is there.
    pub(crate) conditions: Conditions,
    warnings: Vec<Warning>,
    pub(crate) defaults_taken: Vec<DefaultTaken>,
    /// The errors of each instance that has any, one inside another before it.
    pub(crate) instance_errors: Vec<InstanceErrors>,
    is_checked: bool,
}

/// How far the check goes before it stops with an error: what a test lowers to reach it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limits {
    /// How many instances a program has at most.
    pub(crate) instance_count_max: usize,
    /// How many steps of the interpreter one comptime value takes at most.
    pub(crate) fuel: u64,
    /// How many turns the `comptime for` loops of one body are unrolled to at most.
    pub(crate) turn_count_max: u32,
}

impl Limits {
    /// The bounds of a compiler's run: large enough that written code does not reach them,
    /// small enough that a program that would is an error, and not a hang.
    pub(crate) const RUN: Self = Self {
        instance_count_max: Program::INSTANCE_COUNT_MAX,
        fuel: 100_000_000,
        turn_count_max: 10_000,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Self::RUN
    }
}

/// The file of a module that holds what this compiler does not know.
#[derive(Debug)]
struct UnknownFile {
    package: PackageId,
    path: Vec<String>,
    text: String,
    /// Whether the program has no such module.
    is_left_out: bool,
}

/// The path in its package of the file of the module at `path`.
fn module_path<S: Borrow<str>>(path: &[S]) -> String {
    format!(
        "{}/{}.{}",
        Module::FOLDER,
        path.join("/"),
        Module::EXTENSION
    )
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
            core: None,
            workspaces: IndexMap::default(),
            modules: Table::default(),
            defs: Table::default(),
            impls: Table::default(),
            methods: IndexMap::default(),
            constants: IndexMap::default(),
            field_defaults: IndexMap::default(),
            are_members_found: false,
            trait_items: IndexMap::default(),
            impl_items: IndexMap::default(),
            misfits: IndexMap::default(),
            lacked_assocs: IndexMap::default(),
            unsized_assocs: IndexMap::default(),
            assoc_values: IndexMap::default(),
            trait_functions: Vec::new(),
            trait_impls: Vec::new(),
            predicates: Vec::new(),
            unread_bounds: Vec::new(),
            named_types: Vec::new(),
            bounded_assocs: Vec::new(),
            filling: Vec::new(),
            bounds: SideTable::default(),
            impl_bounds: SideTable::default(),
            unmet_chains: Vec::new(),
            assoc_walk: AssocWalk::default(),
            solutions: IndexMap::default(),
            lang: LangItems::default(),
            effects: SliceInterner::default(),
            uses: IndexMap::default(),
            effect_bounds: IndexMap::default(),
            effect_defaults: IndexMap::default(),
            options: Options::default(),
            types: Types::default(),
            generic_params: Vec::new(),
            generics: SideTable::default(),
            impl_generics: SideTable::default(),
            signatures: SideTable::default(),
            result_sources: SliceInterner::default(),
            positions: SliceInterner::default(),
            fields: Vec::new(),
            struct_fields: SideTable::default(),
            field_indices: IndexMap::default(),
            variants: Vec::new(),
            enum_variants: SideTable::default(),
            variant_indices: IndexMap::default(),
            must_close: IndexMap::default(),
            non_exhaustive: BitSet::new(0),
            destroys: IndexMap::default(),
            adt_regions: IndexMap::default(),
            field_tys: IndexMap::default(),
            broken_tys: IndexMap::default(),
            substituted: Vec::new(),
            laid: IndexMap::default(),
            field_offsets: Vec::new(),
            instances: Interner::default(),
            callers: IndexMap::default(),
            mirs: IndexMap::default(),
            generic_mirs: IndexMap::default(),
            instance_signatures: IndexMap::default(),
            specializations: IndexMap::default(),
            specialized: IndexMap::default(),
            tables: Tables::default(),
            dyns_written: Vec::new(),
            dyn_refusals: IndexMap::default(),
            trait_fns: IndexMap::default(),
            closure_captures: IndexMap::default(),
            closure_effects: IndexMap::default(),
            intrinsics: IndexMap::default(),
            closure_tuples: IndexMap::default(),
            bodies: SideTable::default(),
            comptimes: SideTable::default(),
            instance_comptimes: IndexMap::default(),
            value_globals: IndexMap::default(),
            type_names: SideTable::default(),
            comptime_chain: Vec::new(),
            globals: Table::default(),
            global_bytes: Vec::new(),
            global_links: Vec::new(),
            value_fields: IndexMap::default(),
            named_at: IndexMap::default(),
            unsure_fns: Vec::new(),
            are_structs_read: false,
            limits: Limits::default(),
            hir_dump: None,
            errors: Vec::new(),
            derived: BitSet::new(0),
            shapes: IndexMap::default(),
            markers: Vec::new(),
            marker_runs: IndexMap::default(),
            deprecated: IndexMap::default(),
            conditions: Conditions::new(),
            warnings: Vec::new(),
            defaults_taken: Vec::new(),
            instance_errors: Vec::new(),
            is_checked: false,
            unknown_files: Vec::new(),
        }
    }

    /// What the program is compiled for.
    pub const fn target(&self) -> Target {
        self.target
    }

    /// Adds a workspace by its file, which is parsed and read here.
    pub fn add_workspace(&mut self, file: SourceFile) -> FileId {
        assert!(!self.is_checked, "a checked program takes no workspace");
        let ast = Ast::parse_manifest(file.text());
        let file = self.files.push(file);
        let text = self.files[file].text();
        let mut errors = Vec::new();
        let workspace = Workspace::read(&ast, text, &mut self.symbols, &mut errors);
        self.add_manifest_errors(file, errors);
        self.add_ast(file, ast, None);
        self.workspaces.insert(file, workspace.ok_or(Reported(())));
        file
    }

    fn add_manifest_errors(&mut self, file: FileId, errors: Vec<ManifestError>) {
        let errors = errors.into_iter();
        self.errors
            .extend(errors.map(|error| SemaError::Package(PackageError::Manifest { file, error })));
    }

    /// Adds a package by its manifest, which is parsed and read here, and its place. One
    /// that declares the name of a package added before is an error of the program.
    pub fn add_package(&mut self, manifest: SourceFile, place: PackagePlace) -> PackageId {
        assert!(!self.is_checked, "a checked program takes no package");
        let ast = Ast::parse_manifest(manifest.text());
        let file = self.files.push(manifest);
        let text = self.files[file].text();
        let standing = match place.workspace {
            None => Standing::Alone,
            Some(workspace) => {
                let workspace = self.workspaces.get(&workspace);
                Standing::Member(workspace.expect("the file of a workspace").as_ref().ok())
            }
        };
        let mut errors = Vec::new();
        let manifest = Manifest::read(&ast, text, standing, &mut self.symbols, &mut errors);
        self.add_manifest_errors(file, errors);
        self.add_ast(file, ast, None);
        let first = manifest.as_ref().and_then(|manifest| {
            let mut packages = self.packages.ids();
            packages.find(|&id| {
                let other = self.packages[id].manifest();
                other.is_ok_and(|other| other.name() == manifest.name())
            })
        });
        let is_core = manifest
            .as_ref()
            .is_some_and(|manifest| manifest.name().text() == Manifest::CORE);
        let options = manifest.as_ref().map_or(&[][..], Manifest::options);
        let declares_options = !options.is_empty();
        let package = self.packages.push(Package {
            manifest: manifest.ok_or(Reported(())),
            manifest_file: file,
            modules: IndexMap::new(),
            dependencies: IndexMap::new(),
            place,
            entry: None,
        });
        if let Some(first) = first {
            self.errors
                .push(SemaError::Package(PackageError::PackageTwice {
                    package,
                    first,
                }));
        } else if is_core {
            self.core = Some(package);
        }
        if declares_options {
            let path = [self.symbols.intern(Module::OPTIONS)];
            let module = self.push_module(package, &path, file);
            let path = self.modules[module].path;
            self.packages[package].modules.insert(path, module);
        }
        package
    }

    /// States that the dependency `name` of the file of a workspace is `package`, whose options it
    /// may set, as the driver found it.
    pub fn add_shared(&mut self, workspace: FileId, name: Symbol, package: PackageId) {
        assert!(!self.is_checked, "a checked program takes no package");
        self.options.shared.push(Shared {
            workspace,
            name,
            package,
        });
    }

    /// States that `from` reaches `to` by the name `name`, one of the dependencies its
    /// manifest names, as the driver found it.
    pub fn add_dependency(&mut self, from: PackageId, name: Symbol, to: PackageId) {
        assert!(!self.is_checked, "a checked program takes no package");
        assert_ne!(from, to, "a package depends on another");
        let previous = self.packages[from].dependencies.insert(name, to);
        assert!(previous.is_none(), "a package names each dependency once");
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
        let module = self.push_module(package, &symbols, file);
        self.add_ast(file, ast, Some(module));
        for (&part, name) in symbols.iter().zip(names) {
            if !is_name(name) {
                self.errors
                    .push(SemaError::Package(PackageError::ModuleName {
                        module,
                        part,
                    }));
            }
        }
        if names[0] == Dependency::CORE {
            self.errors
                .push(SemaError::Package(PackageError::CoreModule { module }));
        }
        let path = self.modules[module].path;
        let modules = &mut self.packages[package].modules;
        if let Some(&first) = modules.get(&path) {
            let first = self.modules[first].file;
            let manifest = self.packages[package].manifest_file;
            assert_eq!(first, manifest, "a package has one module at a path");
            self.errors
                .push(SemaError::Package(PackageError::OptionsModule { module }));
        } else {
            modules.insert(path, module);
        }
        module
    }

    /// Adds what this compiler knows of a module, as [`Tokens`] tells it: nothing of one that is left out, nor of those in
    /// its folder, which are added after it.
    pub fn add_known_module(&mut self, package: PackageId, path: &[&str], file: SourceFile) {
        let unknown = |file: &SourceFile, is_left_out| UnknownFile {
            package,
            path: path.iter().copied().map(String::from).collect(),
            text: String::from(file.text()),
            is_left_out,
        };
        let is_below = |above: &UnknownFile| {
            above.is_left_out
                && above.package == package
                && path.len() > above.path.len()
                && above
                    .path
                    .iter()
                    .zip(path)
                    .all(|(above, name)| above == name)
        };
        let known = Tokens::without_halves(file.text());
        if self.unknown_files.iter().any(is_below)
            || Tokens::leaves_out(known.as_deref().unwrap_or_else(|| file.text()))
        {
            self.unknown_files.push(unknown(&file, true));
            return;
        }
        let file = match known {
            Some(known) => {
                self.unknown_files.push(unknown(&file, false));
                SourceFile::new(String::from(file.name()), known).expect("it is as long")
            }
            None => file,
        };
        self.add_module(package, path, file);
    }

    /// The package `core`, where the program has it.
    pub const fn core(&self) -> Option<PackageId> {
        self.core
    }

    /// Whether `def` is of a `core` that is not what is built, as the compiler brings it: its bodies
    /// are checked as they are reached, since an error in one would be of the compiler and not of
    /// the program, and no dump has them.
    pub(crate) fn is_brought(&self, def: DefId) -> bool {
        self.core.is_some_and(|core| {
            self.modules[self.defs[def].module].package == core
                && self.packages[core].place.role == Role::Dependency
        })
    }

    /// The files of `core`, each one's path in the package before its text, the manifest first.
    pub(crate) fn core_files(&self) -> Vec<String> {
        let Some(id) = self.core else {
            return Vec::new();
        };
        let core = &self.packages[id];
        let text = |file: FileId| String::from(self.files[file].text());
        let of_core = || self.unknown_files.iter().filter(|file| file.package == id);
        let mut files = vec![String::from(Manifest::FILE), text(core.manifest_file)];
        for (&path, &module) in &core.modules {
            let names = self.paths[path].iter().map(|&name| &self.symbols[name]);
            let names: Vec<&str> = names.collect();
            files.push(module_path(&names));
            let whole = of_core().find(|file| file.path == names);
            files.push(
                whole.map_or_else(|| text(self.modules[module].file), |file| file.text.clone()),
            );
        }
        for file in of_core().filter(|file| file.is_left_out) {
            files.extend([module_path(&file.path), file.text.clone()]);
        }
        files
    }

    /// Declares the module at `path` of a package, whose items `file` holds.
    fn push_module(&mut self, package: PackageId, path: &[Symbol], file: FileId) -> ModuleId {
        let parent = self.paths.intern(&path[..path.len() - 1]);
        let path = self.paths.intern(path);
        self.modules.push(Module {
            package,
            path,
            parent,
            file,
            items: IndexMap::new(),
            tests: IndexMap::new(),
            imports: IndexMap::new(),
        })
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

    /// The effects of a function that uses none: the first list, as
    /// [`check_into`](Self::check_into) interns it first.
    pub(crate) const NO_EFFECTS: EffectsId = Id::new(0);

    /// The given regions of a `fn` type as it is written: the first list, as
    /// [`check_into`](Self::check_into) interns it first.
    pub(crate) const NO_POSITIONS: PositionsId = Id::new(0);

    fn check_into(&mut self, limits: Limits) {
        assert!(!self.is_checked, "a program is checked once");
        self.is_checked = true;
        self.limits = limits;
        let no_args = self.types.args.intern(&[]);
        assert_eq!(
            no_args,
            Self::NO_ARGS,
            "the first list interned is the empty one"
        );
        let no_effects = self.effects.intern(&[]);
        assert_eq!(
            no_effects,
            Self::NO_EFFECTS,
            "the first list interned is the empty one"
        );
        let no_given = self.positions.intern(&[]);
        assert_eq!(
            no_given,
            Self::NO_POSITIONS,
            "the first list interned is the empty one"
        );
        let no_sources = self.result_sources.intern(&[]);
        assert_eq!(
            no_sources,
            Self::NO_SOURCES,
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
        self.hold_to_unsafe_lists();
        if self.asts.iter().any(|ast| !ast.errors().is_empty()) {
            return;
        }
        // Each pass starts at the first module, and a program with none has nothing in it.
        let Some(first) = self.modules.ids().next() else {
            return;
        };
        Collector { program: self }.run();
        self.set_options();
        let mut resolver = Resolver::new(self, first);
        resolver.generics();
        resolver.imports();
        resolver.conditions();
        resolver.find_type_names();
        resolver.type_bounds();
        resolver.impls();
        resolver.bounds();
        resolver.assoc_values();
        resolver.coherence();
        resolver.drop_in_place();
        let nested = resolver.structs();
        if resolver.lang_shapes().is_err() {
            return;
        }
        resolver.trait_impls();
        self.hold_named(&[]);
        self.are_structs_read = true;
        // Each after those it holds, so none waits on the depth they nest to.
        for def in nested {
            let args = Self::NO_ARGS;
            let ty = self.types.intern(TyKind::Adt { def, args });
            self.fill(ty);
        }
        Resolver::new(self, first).settle_values();
        Resolver::new(self, first).refuse_dyns(0);
        Resolver::new(self, first).type_names();
        self.compute_conditions();
        Checker::new(Resolver::new(self, first)).run();
        self.check_defaults();
        self.entries();
        Resolver::new(self, first).refuse_dyns(0);
        let roots = self.mirs.keys().map(|&root| (root, 0)).collect();
        // Every body is checked, and one with an error reported, so what is not reached is
        // not asked for.
        if self.reach_instances(roots, RunBy::Executable).is_err() {
            self.assert_reported();
        }
    }

    /// Keeps the bounds that one item or `impl` block states, one run.
    pub(crate) fn keep_bounds(&mut self, bounds: &[Bound]) -> Range<u32> {
        let start = index::from_usize(self.predicates.len());
        self.predicates.extend_from_slice(bounds);
        start..index::from_usize(self.predicates.len())
    }

    /// The bounds `def` states of its parameters.
    pub(crate) fn bounds_of(&self, def: DefId) -> &[Bound] {
        let run = self.bounds[def].clone();
        &self.predicates[index::to_usize(run.start)..index::to_usize(run.end)]
    }

    /// Reports what is wrong where no pass is at hand to.
    fn report(&mut self, error: SemaError) -> Reported {
        self.errors.push(error);
        Reported(())
    }

    /// Declares what the `comptime` binding or condition at `node`, under `name`, computes, in
    /// the scope of `owner`, a function or a struct: a generic parameter is named in the body
    /// or the members of one instance alone, where each stands for its argument, so it has none.
    /// `known` holds where it is written.
    pub(crate) fn push_comptime(
        &mut self,
        owner: DefId,
        name: Symbol,
        node: NodeId,
        known: ConditionId,
    ) -> DefId {
        let Def { module, parent, .. } = self.defs[owner];
        let def = self.push_computed(module, parent, name, node);
        if let Some(&instance) = self.specialized.get(&owner) {
            self.specialized.insert(def, instance);
        }
        self.conditions.set_def(def, known);
        def
    }

    /// Declares what `node` of `module` computes, under `name`, with no generic parameter.
    pub(crate) fn push_computed(
        &mut self,
        module: ModuleId,
        parent: Parent,
        name: Symbol,
        node: NodeId,
    ) -> DefId {
        let def = self.push_def(Def {
            kind: DefKind::Comptime,
            name,
            module,
            node,
            visibility: Visibility::Private,
            parent,
        });
        let row = self.generics.push(0..0);
        debug_assert_eq!(row, def);
        let row = self.bounds.push(0..0);
        debug_assert_eq!(row, def);
        def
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
        self.computed(ComptimeOf::Def(def), at, |program| {
            Checker::evaluate(program, def, scope)
        })
    }

    /// What `of`, named at `at`, computes: what `compute` gives, asked for once.
    pub(crate) fn computed(
        &mut self,
        of: ComptimeOf,
        at: Location,
        compute: impl FnOnce(&mut Self) -> Result<Comptime, Reported>,
    ) -> Result<Comptime, Reported> {
        let (def, found) = match of {
            ComptimeOf::Def(def) => (def, self.comptimes[def]),
            ComptimeOf::Instance(instance) => {
                let found = self.instance_comptimes.get(&instance).copied();
                (self.instances[instance].def, found.unwrap_or(Lazy::Pending))
            }
        };
        match found {
            Lazy::Done(done) => return done,
            Lazy::Running => return Err(self.comptime_cycle(def, at)),
            Lazy::Pending => {}
        }
        if self.comptime_chain.len() == Self::COMPTIME_DEPTH_MAX {
            self.errors
                .push(SemaError::Comptime(ComptimeError::ComptimeTooDeep {
                    max: Self::COMPTIME_DEPTH_MAX,
                    at,
                }));
            return Err(Reported(()));
        }
        self.keep_computed(of, Lazy::Running);
        self.comptime_chain.push(def);
        let done = compute(self);
        self.comptime_chain.pop();
        self.keep_computed(of, Lazy::Done(done));
        done
    }

    fn keep_computed(&mut self, of: ComptimeOf, computed: Lazy<Comptime>) {
        match of {
            ComptimeOf::Def(def) => self.comptimes[def] = computed,
            ComptimeOf::Instance(instance) => {
                self.instance_comptimes.insert(instance, computed);
            }
        }
    }

    /// Reports that what `def` computes, or its type, needs itself, named at `at`.
    pub(crate) fn comptime_cycle(&mut self, def: DefId, at: Location) -> Reported {
        self.report(SemaError::Comptime(ComptimeError::ComptimeCycle {
            def,
            at,
        }))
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
        let type_name = self.type_names.push(Lazy::Pending);
        debug_assert_eq!(type_name, id);
        id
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
        self.packages[package].entry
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

    /// What a workspace's file states, by the file.
    pub fn workspace(&self, file: FileId) -> Result<&Workspace, Reported> {
        let workspace = self.workspaces.get(&file).expect("the file of a workspace");
        workspace.as_ref().map_err(|&reported| reported)
    }

    pub fn package(&self, package: PackageId) -> &Package {
        &self.packages[package]
    }

    /// Writes what a path in `package` starts with: the name it declares, as `hype.std/`, and
    /// nothing where it is the one package being built.
    fn package_prefix(&self, package: PackageId, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids = self.packages.ids();
        let mut built = ids.filter(|&id| self.packages[id].place.role == Role::Built);
        if built.next() == Some(package) && built.next().is_none() {
            return Ok(());
        }
        match self.packages[package].manifest() {
            Ok(manifest) => write!(f, "{}/", manifest.name().text()),
            // Such a program does not run: an error alone names what is in it.
            Err(_) => f.write_str("{error}/"),
        }
    }

    pub fn module(&self, module: ModuleId) -> &Module {
        &self.modules[module]
    }

    /// Every error and every warning of the program as a reader sees it, in the one order they
    /// print in: file by file as the files were added, in a file by place, and at one place the
    /// syntax's before the rest and the warnings last.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        for (file, ast) in self.files.ids().zip(&self.asts) {
            diagnostics.extend(ast.errors().iter().map(|error| error.diagnostic(file)));
        }
        diagnostics.extend(self.errors.iter().enumerate().map(|(nth, error)| {
            let mut diagnostic = error.diagnostic(self);
            for of in &self.instance_errors {
                if of.errors.contains(&nth) {
                    self.note_instance(of.instance, &mut diagnostic.notes);
                }
            }
            diagnostic
        }));
        diagnostics.extend(self.warning_diagnostics());
        // Stable, so what is equal stays in the order above.
        diagnostics.sort_by_key(|diagnostic| diagnostic.place);
        // One body checked for several instances, or a loop's for several turns, is wrong in the
        // same way in each: it is told once.
        let mut shown: Vec<Diagnostic> = Vec::with_capacity(diagnostics.len());
        for diagnostic in diagnostics {
            let mut same_place = shown
                .iter()
                .rev()
                .take_while(|other| other.place == diagnostic.place);
            if !same_place.any(|other| other.message == diagnostic.message) {
                shown.push(diagnostic);
            }
        }
        shown
    }

    /// Says that what is wrong is so in `instance` alone, and how the program comes to it.
    fn note_instance(&self, instance: InstanceId, notes: &mut Vec<Note>) {
        let Instance { def, args } = self.instances[instance];
        let (name, args) = (self.item_name(def), self.args_text(args));
        let caller = self.callers.get(&instance);
        notes.push(Note {
            message: format!("found in the instance `{name}{args}`"),
            location: caller.map(|caller| caller.at),
        });
        if let Some(caller) = caller.and_then(|caller| caller.instance) {
            self.note_callers(caller, notes);
        }
    }

    /// Adds the calls on the way to an instance, from the one that makes the first instance,
    /// each place once: a function that makes a new instance of itself calls from one place.
    pub(crate) fn note_callers(&self, instance: InstanceId, notes: &mut Vec<Note>) {
        let mut chain = Vec::new();
        let mut at = instance;
        while let Some(caller) = self.callers.get(&at) {
            chain.push((caller.at, at));
            let Some(caller) = caller.instance else {
                break;
            };
            at = caller;
        }
        chain.reverse();
        for (nth, &(call, made)) in chain.iter().enumerate() {
            if chain[..nth].iter().all(|&(seen, _)| seen != call) {
                let name = self.item_name(self.instances[made].def);
                notes.push(Note {
                    message: format!("an instance of `{name}` is made here"),
                    location: Some(call),
                });
            }
        }
    }

    /// Appends the body of every function that has one, in the order declared, as the
    /// blocks it runs in: a generic one's with its parameters, as it is checked, and after
    /// them each instance's. What a test of the lowering reads.
    pub fn dump_mir(&self, out: &mut String) {
        let written = "a `String` takes every write";
        for def in self.defs.ids().filter(|&def| !self.is_brought(def)) {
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
            let Instance { def, args } = self.instances[instance];
            if !self.types.args[args].is_empty() && !self.is_brought(def) {
                writeln!(out, "{}", self.instance_path(self.instance(instance))).expect(written);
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

    /// The function the compiler supplies an instance is of, where it is one a call of it
    /// runs with no body: `drop_in_place` has one, which a table names.
    pub fn intrinsic_of(&self, instance: InstanceId) -> Option<Intrinsic> {
        match self.intrinsics.get(&self.instances[instance].def) {
            Some(&Ok(intrinsic)) if intrinsic != Intrinsic::DropInPlace => Some(intrinsic),
            _ => None,
        }
    }

    /// The instance of the library's function that a call of an intrinsic runs in an executable,
    /// where the library declares it and a call of the intrinsic reached it.
    pub fn runtime_function(&self, intrinsic: Intrinsic) -> Option<InstanceId> {
        self.lang_instance(intrinsic.runtime()?)
    }

    /// The instance of what an executable's panic calls before it prints, where the library
    /// declares it.
    pub fn panic_lock(&self) -> Option<InstanceId> {
        self.lang_instance(LangItem::RuntimePanicLock)
    }

    /// The instance of what an executable calls before its first function, where the library
    /// declares it.
    pub fn runtime_start(&self) -> Option<InstanceId> {
        self.lang_instance(LangItem::RuntimeStart)
    }

    /// The instance of a function of the library's with no generic parameter.
    fn lang_instance(&self, item: LangItem) -> Option<InstanceId> {
        let def = self.lang.get(item)?;
        self.instances.get(&Instance {
            def,
            args: Self::NO_ARGS,
        })
    }

    /// Whether an instance is of an external function, which has no body.
    pub fn is_extern(&self, instance: InstanceId) -> bool {
        self.defs[self.instances[instance].def].kind == DefKind::ExternFn
    }

    /// The types of a list a call through a table names.
    pub fn ty_list(&self, tys: TysId) -> &[TyId] {
        &self.types.lists[tys]
    }

    /// The types an instance of a program with nothing wrong takes, and the type it
    /// returns.
    /// Whether a call of the function `def` gives it arguments past its parameters.
    pub fn arity(&self, def: DefId) -> Arity {
        self.signature(def).arity
    }

    pub fn signature_types(&self, instance: InstanceId) -> (&[TyId], TyId) {
        let Instance { def, args } = self.instances[instance];
        let signature = if self.types.args[args].is_empty() {
            self.signature(def)
        } else {
            *self
                .instance_signatures
                .get(&instance)
                .expect("an instance with a body has its signature")
        };
        (&self.types.lists[signature.params], signature.ret)
    }

    /// Whether a type is `Never`, which no value has.
    pub fn is_never(&self, ty: TyId) -> bool {
        self.types[ty] == TyKind::Never
    }

    /// A value a body names.
    pub fn value(&self, value: ValueId) -> Value {
        self.types.values[value]
    }

    /// The text of a string literal.
    pub fn text(&self, text: Id<str>) -> &str {
        &self.symbols[text]
    }

    /// How many bytes the text has, as a reference to it holds beside where it is.
    pub(crate) fn text_len(&self, text: Id<str>) -> u64 {
        u64::try_from(self.text(text).len()).expect("a `usize` is 64 bits at most")
    }

    /// What a reference, of the type `ty`, refers to.
    pub fn pointee(&self, ty: TyId) -> TyId {
        let (TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. }) = self.types[ty] else {
            unreachable!("only a reference and a pointer are read through");
        };
        pointee
    }

    /// Where a node of a function's body is written.
    pub fn location(&self, def: DefId, node: NodeId) -> Location {
        self.node_location(self.def_file(def), node)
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
        let fields = self.types.tuples.intern(fields);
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

    /// Whether `ty`, of a signature or a field of the lang item `item`, is the one `shape`
    /// states.
    pub(crate) fn is_lang_ty(&self, item: LangItem, ty: TyId, shape: LangTy) -> bool {
        let is_param =
            |ty: TyId, nth| matches!(self.types[ty], TyKind::Param(param) if param.index == nth);
        match (shape, self.types[ty]) {
            (LangTy::SelfTy, _) => is_param(ty, 0),
            // A trait's first parameter is its `Self`.
            (LangTy::Param(nth), _) => is_param(ty, nth + u32::from(item.kind() == DefKind::Trait)),
            (LangTy::Assoc(name), TyKind::Assoc(AssocTy { item, args })) => {
                self.symbols[self.defs[item].name] == *name
                    && matches!(self.types.args[args], [Arg::Ty(of), ..] if is_param(of, 0))
            }
            (
                LangTy::Ref(shared, inner),
                TyKind::Ref {
                    mutability,
                    pointee,
                },
            ) => mutability == shared && self.is_lang_ty(item, pointee, *inner),
            (
                LangTy::Pointer(stated, inner),
                TyKind::Ptr {
                    mutability,
                    pointee,
                },
            ) => mutability == stated && self.is_lang_ty(item, pointee, *inner),
            (LangTy::Slice(inner), TyKind::Slice(elem)) => self.is_lang_ty(item, elem, *inner),
            (LangTy::Array(inner, nth), TyKind::Array { elem, len }) => {
                self.is_lang_ty(item, elem, *inner)
                    && matches!(self.types.values[len], Value::Param { index, .. } if index == nth)
            }
            (LangTy::Fn(inner), TyKind::Fn(FnTy { params, ret, .. })) => {
                self.types[ret] == TyKind::Unit
                    && matches!(self.types.lists[params], [param] if self.is_lang_ty(item, param, *inner))
            }
            (LangTy::Option(inner), TyKind::Adt { def, args }) => {
                self.lang.get(LangItem::Option) == Some(def)
                    && matches!(self.types.args[args], [Arg::Ty(value)] if self.is_lang_ty(item, value, *inner))
            }
            (LangTy::Result(value, error), TyKind::Adt { def, args }) => {
                self.lang.get(LangItem::Result) == Some(def)
                    && matches!(self.types.args[args], [Arg::Ty(of), Arg::Ty(or)]
                        if self.is_lang_ty(item, of, *value) && self.is_lang_ty(item, or, *error))
            }
            (LangTy::Item(named), TyKind::Adt { def, args })
            | (LangTy::Dyn(named), TyKind::Dyn(DynTy { def, args, .. })) => {
                self.lang.get(named) == Some(def) && args == Self::NO_ARGS
            }
            (LangTy::Int(stated), TyKind::Int(ty)) => stated == ty,
            (LangTy::Float(stated), TyKind::Float(ty)) => stated == ty,
            (LangTy::Bool, TyKind::Bool)
            | (LangTy::Char, TyKind::Char)
            | (LangTy::Str, TyKind::Str)
            | (LangTy::Never, TyKind::Never)
            | (LangTy::Unit, TyKind::Unit) => true,
            _ => false,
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
    pub fn def_location(&self, def: DefId) -> Location {
        let file = self.def_file(def);
        self.token_location(file, self.defs[def].name_token(&self.asts[file]))
    }

    /// Where the header of an impl of a trait is shown: the trait a derive names, or the
    /// written impl's trait.
    pub(crate) fn header_location(&self, block: ImplId) -> Location {
        let ImplBlock { module, node, of } = self.impls[block];
        let file = self.modules[module].file;
        let shown = match of {
            ImplOf::Trait { derived: None, .. } => match self.asts[file].node(node) {
                Node::Impl {
                    implemented: Some(implemented),
                    ..
                } => implemented,
                _ => node,
            },
            _ => node,
        };
        self.node_location(file, shown)
    }

    /// Whether a trait is an `unsafe trait`, whose impls each promise what no check finds. An effect
    /// is none.
    pub(crate) fn trait_safety(&self, def: DefId) -> Safety {
        let Def { module, node, .. } = self.defs[def];
        match self.asts[self.modules[module].file].node(node) {
            Node::Trait { safety, .. } => safety,
            _ => Safety::Safe,
        }
    }

    /// Whether the package of `module` does not allow unsafe code.
    pub(crate) fn is_unsafe_refused(&self, module: ModuleId) -> bool {
        // A manifest that is wrong states nothing, so nothing is refused by it.
        self.packages[self.modules[module].package]
            .manifest()
            .is_ok_and(|manifest| manifest.unsafe_code() == UnsafeCode::Refused)
    }

    /// Where a field's name is written. `owner` is its struct.
    pub(crate) fn field_location(&self, owner: DefId, field: &Field) -> Location {
        let file = self.modules[self.defs[owner].module].file;
        let Node::FieldDecl { name, .. } = self.asts[file].node(field.node) else {
            unreachable!("a field's node is its declaration");
        };
        self.node_location(file, name)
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

#[cfg(test)]
mod tests;
