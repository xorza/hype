use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::fmt::Write;
use core::ops::Range;

use hype_collections::{
    Id, IndexMap, Interner, SideTable, SliceInterner, StrInterner, Table, index,
};
use hype_source::{Diagnostic, FileId, LineCol, Location, Place, SourceFile};
use hype_syntax::{Ast, BitWidth, IntType, Mutability, Node, NodeId, Signedness, TokenId};

use crate::check::Checker;
use crate::mir::{Mir, Slot};
use crate::program::adt_region::{AdtRegion, Variance};
use crate::program::def::{Def, DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::field::Field;
use crate::program::impl_block::ImplBlock;
use crate::program::lazy::Lazy;
use crate::program::manifest::Manifest;
use crate::program::module::{Module, ModuleId};
use crate::program::must_close::MustClose;
use crate::program::package::{Package, PackageId, Symbol};
use crate::program::signature::{ResultSource, Signature};
use crate::program::ty::{LiteralKind, TupleField, TupleId, TyId, TyKind};
use crate::program::variant::Variant;
use crate::resolve::Resolver;
use crate::resolve::collect::Collector;
use crate::value::layout::Layout;
use crate::value::panic_kind::PanicKind;
use crate::value::scalar::{Repr, Scalar};
use crate::value::{Value, ValueId, ValueText};

pub(crate) mod adt_region;
pub(crate) mod builtin;
pub(crate) mod def;
pub(crate) mod error;
pub(crate) mod field;
pub(crate) mod impl_block;
pub(crate) mod lazy;
pub(crate) mod manifest;
pub(crate) mod module;
pub(crate) mod must_close;
pub(crate) mod package;
pub(crate) mod package_name;
pub(crate) mod reported;
pub(crate) mod signature;
pub(crate) mod ty;
pub(crate) mod variant;

/// Everything known about the packages being compiled, and the one owner of it. It reads no
/// file: whoever does hands each one over as its text.
#[derive(Debug, Default)]
pub struct Program {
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
    /// The function of each name that a struct's `impl` blocks declare.
    pub(crate) methods: IndexMap<(DefId, Symbol), DefId>,
    pub(crate) types: Interner<TyKind>,
    pub(crate) ty_lists: SliceInterner<TyId>,
    pub(crate) tuples: SliceInterner<TupleField>,
    pub(crate) values: Interner<Value>,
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
    /// The region of each struct and enum that holds a reference, found once every one's
    /// fields are read.
    pub(crate) adt_regions: IndexMap<DefId, AdtRegion>,
    /// The layout of each struct and enum that has one. Any other type has its own by what
    /// it is: [`layout`](Self::layout) gives both.
    pub(crate) layouts: IndexMap<TyId, Layout>,
    /// The body of each function that was checked without an error.
    pub(crate) mirs: IndexMap<DefId, Mir>,
    /// What is wrong with the program beyond its syntax, which each tree holds.
    pub(crate) errors: Vec<SemaError>,
    is_checked: bool,
}

impl Program {
    /// Adds a package by its manifest, which is parsed and read here.
    pub fn add_package(&mut self, manifest: SourceFile) -> PackageId {
        assert!(!self.is_checked, "a checked program takes no package");
        let ast = Ast::parse_manifest(manifest.text());
        let file = self.files.push(manifest);
        let manifest = Manifest::read(&ast, self.files[file].text(), file, &mut self.errors);
        self.add_ast(file, ast, None);
        self.packages.push(Package {
            manifest,
            modules: IndexMap::new(),
            entry: None,
        })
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
        self.check_into(None);
    }

    /// [`check`](Self::check), and appends the body of each function that has nothing wrong
    /// as it is checked, with the type of every expression: what a test of the checker
    /// reads. A body lives no longer than its check, so this is the one time it can be
    /// written.
    pub fn check_with_hir(&mut self, hir: &mut String) {
        self.check_into(Some(hir));
    }

    fn check_into(&mut self, hir: Option<&mut String>) {
        assert!(!self.is_checked, "a program is checked once");
        self.is_checked = true;
        if self.asts.iter().any(|ast| !ast.errors().is_empty()) {
            return;
        }
        // Each pass starts at the first module, and a program with none has nothing in it.
        let Some(first) = self.modules.ids().next() else {
            return;
        };
        Collector { program: self }.run();
        let mut resolver = Resolver::new(self, first);
        resolver.imports();
        resolver.impls();
        resolver.structs();
        Checker::new(resolver, hir).run();
        self.entries();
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
            // One that could not be read is reported as that.
            if let Lazy::Done(Ok(signature)) = self.signatures[def]
                && (!self.ty_lists[signature.params].is_empty()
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
    pub fn entry(&self, package: PackageId) -> Option<DefId> {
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

    pub fn package(&self, package: PackageId) -> &Package {
        &self.packages[package]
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

    /// Appends the body of every function that has one, as the blocks it runs in: what a
    /// test of the lowering reads.
    pub fn dump_mir(&self, out: &mut String) {
        for (&def, mir) in &self.mirs {
            writeln!(out, "{}", self.def_path(def)).expect("a `String` takes every write");
            mir.dump(self, out);
        }
    }

    /// The body of a function of a program with nothing wrong, which runs.
    pub fn mir(&self, def: DefId) -> &Mir {
        let mir = self.mirs.get(&def);
        mir.expect("a function of a program that runs has its body")
    }

    /// Every function with a body, in the order declared. For a program with nothing wrong.
    pub fn bodies(&self) -> impl Iterator<Item = (DefId, &Mir)> {
        self.mirs.iter().map(|(&def, mir)| (def, mir))
    }

    /// Whether a function is an external one, which has no body.
    pub fn is_extern(&self, def: DefId) -> bool {
        self.defs[def].kind == DefKind::ExternFn
    }

    /// The types a function of a program with nothing wrong takes, and the type it returns.
    pub fn signature_types(&self, def: DefId) -> (&[TyId], TyId) {
        let signature = self.signature(def);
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
            TyKind::Adt { .. } | TyKind::Tuple(_) => Repr::Aggregate,
            TyKind::Ref { pointee, .. } => match self.types[pointee] {
                TyKind::Str => Repr::Pair(Scalar::Pointer, Scalar::Int(IntType::Usize)),
                _ => Repr::Scalar(Scalar::Pointer),
            },
            TyKind::Str => unreachable!("a `Str` is reached through a reference alone"),
            kind @ (TyKind::Infer(_) | TyKind::Error) => {
                unreachable!("{kind:?} is the type of nothing in a checked body")
            }
        }
    }

    /// A value a body names.
    pub fn value(&self, value: ValueId) -> Value {
        self.values[value]
    }

    /// The text of a string literal.
    pub fn text(&self, text: Id<str>) -> &str {
        &self.symbols[text]
    }

    /// What a reference, of the type `ty`, refers to.
    pub fn pointee(&self, ty: TyId) -> TyId {
        let TyKind::Ref { pointee, .. } = self.types[ty] else {
            unreachable!("only a reference is read through");
        };
        pointee
    }

    /// Where the field at a position starts in a struct or a tuple, `ty`, and its type.
    pub fn field_slot(&self, ty: TyId, field: u32) -> Slot {
        let TyKind::Tuple(fields) = self.types[ty] else {
            let Field { offset, ty, .. } = self.field(ty, field);
            return Slot { offset, ty };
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
        let Field { offset, ty, .. } = self.variant_fields(ty, variant)[index::to_usize(field)];
        Slot { offset, ty }
    }

    /// The type of the integer an enum, `ty`, holds the position of its variant in.
    pub(crate) fn tag_ty(&self, ty: TyId) -> TyId {
        let tag = TyKind::Int(self.tag(ty));
        self.types
            .get(&tag)
            .expect("an enum's tag is interned where the enum is laid out")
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

    /// The line a panic at a place prints, without its end: `path:line:col: panic: ` and
    /// what failed. The interpreter's and a backend's are this one. The path is the module's
    /// under its package's folder, with `/` on every system, and never the name its file was
    /// read under: an executable holds nothing of the machine that built it, as Go's
    /// `-trimpath` records a file by its module
    /// ([`go build`](https://pkg.go.dev/cmd/go#hdr-Compile_packages_and_dependencies)).
    pub fn panic_line(&self, kind: PanicKind, at: Location) -> PanicLine<'_> {
        PanicLine {
            program: self,
            module: self.file_modules[at.file].expect("a panic is in a module's file"),
            at: self.files[at.file].line_col(at.span.start()),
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
            TyKind::Tuple(fields) => {
                let mut layout = Layout::EMPTY;
                for field in &self.tuples[fields] {
                    (layout, _) = layout.extend(self.layout(field.ty)?)?;
                }
                layout.pad_to_align()
            }
            TyKind::Ref { pointee, .. } => Some(match self.types[pointee] {
                TyKind::Str => Layout::WIDE_POINTER,
                _ => Layout::POINTER,
            }),
            TyKind::Str => unreachable!("a `Str` is reached through a reference alone"),
            TyKind::Infer(_) | TyKind::Error => None,
        }
    }

    /// Whether a value of the type is copied where a place that holds one is given away: a
    /// number, a `bool`, `()`, a `&` and a tuple of them. A struct and an enum are given away
    /// with `.move()`, and a `&mut` is lent or moved.
    pub(crate) fn is_copy(&self, ty: TyId) -> bool {
        match self.types[ty] {
            // A literal with no type yet is a number, and an error is reported once.
            TyKind::Bool
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Infer(_)
            | TyKind::Error => true,
            TyKind::Ref { mutability, .. } => mutability == Mutability::Shared,
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .all(|field| self.is_copy(field.ty)),
            TyKind::Adt { .. } | TyKind::Str => false,
        }
    }

    /// Whether the end of a value of the type is written as a drop: a struct's and an
    /// enum's, which is where what they hold ends, and a tuple's that holds one.
    pub(crate) fn needs_drop(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Adt { .. } => true,
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| self.needs_drop(field.ty)),
            _ => false,
        }
    }

    /// Whether a value of the type is must-close: of a struct or an enum that is, or a tuple
    /// that holds one.
    pub(crate) fn is_must_close(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Adt { def } => self.must_close.contains_key(&def),
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| self.is_must_close(field.ty)),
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
                if self
                    .fields(fields)
                    .iter()
                    .any(|field| self.is_must_close(field.ty))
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

    /// What a field of the type gives its struct's region: every region of the field is the
    /// struct's one, which is invariant where any of them is.
    fn field_region(&self, ty: TyId) -> Option<AdtRegion> {
        let mut variance = None;
        self.region_variances(ty, Variance::Covariant, |each| {
            variance = Some(variance.map_or(each, |found: Variance| found.max(each)));
        });
        let holds_mut = match self.types[ty] {
            TyKind::Ref { mutability, .. } => mutability == Mutability::Mutable,
            TyKind::Adt { def } => self
                .adt_regions
                .get(&def)
                .is_some_and(|region| region.holds_mut),
            TyKind::Tuple(fields) => self
                .tuple_region(fields)
                .is_some_and(|region| region.holds_mut),
            _ => false,
        };
        variance.map(|variance| AdtRegion {
            holds_mut,
            variance,
        })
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
                TyKind::Adt { def } => {
                    if let Some(region) = self.adt_regions.get(&def) {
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
        if let TyKind::Tuple(fields) = self.types[ty] {
            index::from_usize(self.tuples[fields].len())
        } else {
            let fields = self.struct_run(ty);
            fields.end - fields.start
        }
    }

    /// The type of the field at a position in a struct whose fields are read, or a tuple.
    pub(crate) fn field_ty(&self, ty: TyId, field: u32) -> TyId {
        match self.types[ty] {
            TyKind::Tuple(fields) => self.tuples[fields][index::to_usize(field)].ty,
            _ => self.field(ty, field).ty,
        }
    }

    /// The run of `fields` of a struct, `ty`, whose fields are read.
    fn struct_run(&self, ty: TyId) -> Range<u32> {
        let TyKind::Adt { def } = self.types[ty] else {
            unreachable!("a field is a struct's or a tuple's");
        };
        let Lazy::Done(Ok(fields)) = &self.struct_fields[def] else {
            unreachable!("a field is of a struct whose fields are read");
        };
        fields.clone()
    }

    /// The variants of an enum, `ty`, whose variants are read.
    pub(crate) fn variants_of(&self, ty: TyId) -> &[Variant] {
        let TyKind::Adt { def } = self.types[ty] else {
            unreachable!("a variant is an enum's");
        };
        let Lazy::Done(Ok(variants)) = &self.enum_variants[def] else {
            unreachable!("a variant is of an enum whose variants are read");
        };
        &self.variants[index::to_usize(variants.start)..index::to_usize(variants.end)]
    }

    /// The fields of a variant of an enum, `ty`, whose variants are read.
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
        matches!(self.types[ty], TyKind::Adt { def } if self.defs[def].kind == DefKind::Enum)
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

    /// The file a definition is declared in.
    pub(crate) fn def_file(&self, def: DefId) -> FileId {
        self.modules[self.defs[def].module].file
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

    /// The name of the field at a position in a struct whose fields are read, or a tuple.
    pub(crate) fn field_symbol(&self, ty: TyId, field: u32) -> Symbol {
        match self.types[ty] {
            TyKind::Tuple(fields) => self.tuples[fields][index::to_usize(field)].name,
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

    /// A definition by its name in its module: `load`, and `Tile.new` for a function of a
    /// type.
    pub(crate) const fn item_name(&self, def: DefId) -> ItemName<'_> {
        ItemName { program: self, def }
    }

    /// The struct whose `impl` block declares a function, where one does.
    pub(crate) fn owner(&self, def: DefId) -> Option<DefId> {
        let block = self.defs[def].impl_block?;
        let Lazy::Done(Ok(owner)) = self.impls[block].target else {
            unreachable!("a function of a block for no struct is not checked");
        };
        Some(owner)
    }

    /// The type as a program writes it.
    pub(crate) const fn ty_name(&self, ty: TyId) -> TyName<'_> {
        TyName { program: self, ty }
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
                LiteralKind::Int => "an integer",
                LiteralKind::Float => "a float",
            }),
            _ => alloc::format!("`{}`", self.ty_name(ty)),
        }
    }
}

/// The line a panic prints.
#[derive(Debug, Clone, Copy)]
pub struct PanicLine<'p> {
    program: &'p Program,
    module: ModuleId,
    at: LineCol,
    kind: PanicKind,
}

impl fmt::Display for PanicLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            program,
            module,
            at: LineCol { line, col },
            kind,
        } = *self;
        f.write_str(Module::FOLDER)?;
        for &part in &program.paths[program.modules[module].path] {
            write!(f, "/{}", &program.symbols[part])?;
        }
        let extension = Module::EXTENSION;
        write!(f, ".{extension}:{}:{}: panic: {kind}", line + 1, col + 1)
    }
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
        let symbols = &self.program.symbols;
        if let Some(owner) = self.program.owner(self.def) {
            write!(f, "{}.", &symbols[self.program.defs[owner].name])?;
        }
        f.write_str(&symbols[self.program.defs[self.def].name])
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
            TyKind::Adt { def } => f.write_str(&self.program.symbols[self.program.defs[def].name]),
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
                LiteralKind::Int => "{integer}",
                LiteralKind::Float => "{float}",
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
    use crate::program::manifest::UnsafeCode;
    use crate::program::reported::Reported;

    fn file(name: &str, text: &str) -> SourceFile {
        SourceFile::new(String::from(name), String::from(text)).unwrap()
    }

    /// A program of one package with this manifest.
    fn package(manifest: &str) -> (Program, PackageId) {
        let mut program = Program::default();
        let package = program.add_package(file("package.hype", manifest));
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

    #[test]
    fn what_a_manifest_depends_on_is_not_read_yet() {
        // `dependencies` is bytes 0..12 of a line of 35 and its end, so `pins` is bytes 36..40
        // of a line of 15 and its end, and the second `dependencies` bytes 52..64: a second
        // of either is its own error.
        let manifest =
            named("dependencies = (std: (path: \"std\"))\npins = (std: 1)\ndependencies = ()\n");
        let (program, id) = package(&manifest);
        let file = program.files().ids().next().unwrap();
        let at = |start, end| Location {
            file,
            span: Span::new(start, end),
        };
        assert_eq!(
            program.errors,
            [
                SemaError::Unsupported { at: at(0, 12) },
                SemaError::Unsupported { at: at(36, 40) },
                SemaError::Manifest {
                    file,
                    error: ManifestError::DuplicateKey {
                        at: Span::new(52, 64)
                    }
                },
            ]
        );
        assert_eq!(program.package(id).manifest(), Err(Reported(())));

        // With nothing else wrong the manifest is one, and the program has the error.
        let (program, id) = package(&named("pins = ()"));
        let file = program.files().ids().next().unwrap();
        assert_eq!(
            program.errors,
            [SemaError::Unsupported {
                at: Location {
                    file,
                    span: Span::new(0, 4)
                }
            }]
        );
        assert!(program.package(id).manifest().is_ok());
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
        let ty = program.types.intern(TyKind::Adt { def: def.unwrap() });
        let Lazy::Done(Ok(fields)) = program.struct_fields[def.unwrap()].clone() else {
            panic!("`{name}` is a struct whose fields are read");
        };
        let offsets = program.fields(fields).iter().map(|field| field.offset);
        (program.layout(ty), offsets.collect())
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
            let ty = program.types.intern(TyKind::Adt { def: def.unwrap() });
            let offsets: Vec<Vec<u64>> = (0..program.variants_of(ty).len())
                .map(|variant| {
                    let fields = program.variant_fields(ty, u32::try_from(variant).unwrap());
                    fields.iter().map(|field| field.offset).collect()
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
        let holder = program.types.intern(TyKind::Adt { def: def.unwrap() });
        let tuple = program.field_ty(holder, 0);
        let slots = [program.field_slot(tuple, 0), program.field_slot(tuple, 1)];
        assert_eq!(slots.map(|slot| slot.offset), [0, 4]);
        assert_eq!(&program.symbols[program.field_symbol(tuple, 0)], "a");
        assert_eq!(&program.symbols[program.field_symbol(tuple, 1)], "b");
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
        let second = program.add_package(file("b/package.hype", "name = \"test.program\""));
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
