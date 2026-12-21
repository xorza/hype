use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::fmt::Write;
use core::ops::Range;

use hyperion_collections::{
    IndexMap, Interner, SideTable, SliceInterner, StrInterner, Table, index,
};
use hyperion_source::{Diagnostic, FileId, Location, SourceFile};
use hyperion_syntax::{Ast, Mutability, Node, NodeId, TokenId};

use crate::check::Checker;
use crate::collect::Collector;
use crate::def::{Def, DefId};
use crate::error::SemaError;
use crate::field::Field;
use crate::hir::Hir;
use crate::lazy::Lazy;
use crate::manifest::Manifest;
use crate::module::{Module, ModuleId};
use crate::package::{Package, PackageId, Symbol};
use crate::reported::Reported;
use crate::resolve::Resolver;
use crate::signature::Signature;
use crate::ty::{LiteralKind, TyId, TyKind};
use crate::value::Value;

/// Everything known about the packages being compiled, and the one owner of it. It reads no
/// file: whoever does hands each one over as its text.
#[derive(Debug, Default)]
pub struct Program {
    pub(crate) files: Table<SourceFile>,
    /// The tree of each file, parsed as the file is added.
    pub(crate) asts: SideTable<SourceFile, Ast>,
    pub(crate) symbols: StrInterner,
    pub(crate) paths: SliceInterner<Symbol>,
    pub(crate) packages: Table<Package>,
    pub(crate) modules: Table<Module>,
    pub(crate) defs: Table<Def>,
    pub(crate) types: Interner<TyKind>,
    pub(crate) ty_lists: SliceInterner<TyId>,
    pub(crate) values: Interner<Value>,
    /// What each function's declaration states, read when first asked for.
    pub(crate) signatures: SideTable<Def, Lazy<Signature>>,
    /// The fields of every struct read so far, each struct's a run in the order declared.
    pub(crate) fields: Vec<Field>,
    /// Each struct's run of `fields`, read when first asked for.
    pub(crate) struct_fields: SideTable<Def, Lazy<Range<u32>>>,
    /// Where each struct's field of a name is in the struct.
    pub(crate) field_indices: IndexMap<(DefId, Symbol), u32>,
    /// The body of each function checked.
    pub(crate) hirs: IndexMap<DefId, Hir>,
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
        self.add_ast(file, ast);
        self.packages.push(Package {
            manifest,
            modules: IndexMap::new(),
        })
    }

    /// Adds a module to a package, parsing its file. `path` is the module's path in the
    /// package, a name a part, as `["world", "map"]` for `src/world/map.hype`: not empty, and
    /// not one the package already has a module at.
    pub fn add_module(&mut self, package: PackageId, path: &[&str], file: SourceFile) -> ModuleId {
        assert!(!self.is_checked, "a checked program takes no module");
        assert!(!path.is_empty(), "a module has a name");
        let ast = Ast::parse(file.text());
        let file = self.files.push(file);
        self.add_ast(file, ast);
        let symbols: Vec<Symbol> = path.iter().map(|name| self.symbols.intern(name)).collect();
        let path = self.paths.intern(&symbols);
        let module = self.modules.push(Module {
            package,
            path,
            file,
            items: IndexMap::new(),
            imports: IndexMap::new(),
        });
        let previous = self.packages[package].modules.insert(path, module);
        assert!(previous.is_none(), "a package has one module at a path");
        module
    }

    fn add_ast(&mut self, file: FileId, ast: Ast) {
        let row = self.asts.push(ast);
        debug_assert_eq!(row, file);
    }

    /// Checks every module added, once: what is wrong is in
    /// [`diagnostics`](Self::diagnostics) after it.
    /// A program with a syntax error is not checked: a tree with a part missing is not what
    /// was written, and an error found in it could be an error of the tree alone. As Go's
    /// compiler stops after the parser where a file does not parse.
    pub fn check(&mut self) {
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
        resolver.structs();
        Checker::new(resolver).run();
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
        diagnostics.sort_by_key(|diagnostic| {
            let location = diagnostic.location;
            (location.file, location.span.start(), location.span.end())
        });
        diagnostics
    }

    /// Appends every function's body checked, as text: each expression with its type.
    pub fn dump_hir(&self, out: &mut String) {
        let written = "a `String` takes every write";
        for (&def, hir) in &self.hirs {
            write!(out, "{}(", self.def_path(def)).expect(written);
            for (nth, binding) in (0..hir.param_count).zip(&hir.bindings) {
                if nth > 0 {
                    out.push_str(", ");
                }
                if binding.mutability == Mutability::Mutable {
                    out.push_str("mut ");
                }
                let name = &self.symbols[binding.name];
                write!(out, "{name}: {}", self.ty_name(binding.ty)).expect(written);
            }
            let Ok(signature) = self.signature(def) else {
                unreachable!("a body is checked under its signature");
            };
            writeln!(out, ") -> {}", self.ty_name(signature.ret)).expect(written);
            hir.dump(self, out);
        }
    }

    /// The signature of a function whose body is checked.
    fn signature(&self, def: DefId) -> Result<Signature, Reported> {
        match self.signatures[def] {
            Lazy::Done(signature) => signature,
            Lazy::Pending => unreachable!("every function is checked"),
        }
    }

    /// The fields of a struct whose fields are read.
    pub(crate) fn fields(&self, fields: Range<u32>) -> &[Field] {
        &self.fields[index::to_usize(fields.start)..index::to_usize(fields.end)]
    }

    /// The name of the field at a position in a struct, `ty`, whose fields are read.
    pub(crate) fn field_name(&self, ty: TyId, field: u32) -> &str {
        let TyKind::Adt { def } = self.types[ty] else {
            unreachable!("a field is a struct's");
        };
        let Lazy::Done(Ok(fields)) = &self.struct_fields[def] else {
            unreachable!("a field is of a struct whose fields are read");
        };
        &self.symbols[self.fields(fields.clone())[index::to_usize(field)].name]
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
        let def = &self.defs[def];
        let file = self.modules[def.module].file;
        self.token_location(file, def.name_token(&self.asts[file]))
    }

    /// Where a field's name is written. `owner` is its struct.
    pub(crate) fn field_location(&self, owner: DefId, field: &Field) -> Location {
        let file = self.modules[self.defs[owner].module].file;
        let Node::FieldDecl { name, .. } = self.asts[file].node(field.node) else {
            unreachable!("a field's node is its declaration");
        };
        self.node_location(file, name)
    }

    /// A definition by its module's path and its name, as `world.map.load`.
    pub(crate) const fn def_path(&self, def: DefId) -> DefPath<'_> {
        DefPath { program: self, def }
    }

    /// The type as a program writes it.
    pub(crate) const fn ty_name(&self, ty: TyId) -> TyName<'_> {
        TyName { program: self, ty }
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

/// A definition, shown by its module's path and its name.
pub(crate) struct DefPath<'p> {
    program: &'p Program,
    def: DefId,
}

impl fmt::Display for DefPath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Def { name, module, .. } = self.program.defs[self.def];
        for &part in &self.program.paths[self.program.modules[module].path] {
            write!(f, "{}.", &self.program.symbols[part])?;
        }
        f.write_str(&self.program.symbols[name])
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
            TyKind::Adt { def } => f.write_str(&self.program.symbols[self.program.defs[def].name]),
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
    use hyperion_source::Span;

    use super::*;
    use crate::error::{ManifestError, ManifestValue};
    use crate::manifest::UnsafeCode;

    fn file(name: &str, text: &str) -> SourceFile {
        SourceFile::new(String::from(name), String::from(text)).unwrap()
    }

    /// A program of one package with this manifest.
    fn package(manifest: &str) -> (Program, PackageId) {
        let mut program = Program::default();
        let package = program.add_package(file("package.hype", manifest));
        (program, package)
    }

    fn unsafe_code(manifest: &str) -> UnsafeCode {
        let (program, package) = package(manifest);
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
        // `name` is bytes 0..4.
        assert_eq!(
            manifest_errors("name = \"game\""),
            [ManifestError::UnknownKey {
                at: Span::new(0, 4)
            }]
        );
        // The second `unsafe` is bytes 14..20; which value it has does not matter.
        assert_eq!(
            manifest_errors("unsafe = true\nunsafe = true\n"),
            [ManifestError::DuplicateKey {
                at: Span::new(14, 20)
            }]
        );
        // `1` is byte 9, `(a: true)` bytes 9..18.
        assert_eq!(
            manifest_errors("unsafe = 1"),
            [ManifestError::Expected {
                value: ManifestValue::Bool,
                at: Span::new(9, 10)
            }]
        );
        assert_eq!(
            manifest_errors("unsafe = (a: true)"),
            [ManifestError::Expected {
                value: ManifestValue::Bool,
                at: Span::new(9, 18)
            }]
        );
        // Every line is read: `a` at 0..1, the second `unsafe` at 20..26, `b` at 35..36.
        assert_eq!(
            manifest_errors("a = 1\nunsafe = true\nunsafe = false\nb = 2\n"),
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
            manifest_errors("unsafe = 1\nunsafe = true"),
            [ManifestError::Expected {
                value: ManifestValue::Bool,
                at: Span::new(9, 10)
            }]
        );
    }

    #[test]
    fn a_manifest_with_a_syntax_error_is_no_manifest() {
        // The tree holds the error, so the program adds none.
        for manifest in ["unsafe true", "unsafe =", "= true", "unsafe = true false"] {
            assert_eq!(manifest_errors(manifest), [], "{manifest}");
            let (program, _) = package(manifest);
            let file = program.files().ids().next().unwrap();
            assert_eq!(program.ast(file).errors().len(), 1, "{manifest}");
        }
    }

    #[test]
    fn an_error_prints_at_its_place() {
        let (program, _) = package("unsafe = true\nname = 1\n");
        let mut out = String::new();
        for error in &program.errors {
            error.diagnostic(&program).render(program.files(), &mut out);
        }
        assert_eq!(
            out,
            "package.hype:2:1: error: a manifest has no key of this name\nname = 1\n^^^^\n"
        );
    }

    #[test]
    fn a_module_is_parsed_as_it_is_added() {
        let (mut program, package) = package("");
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
        let second = program.add_package(file("b/package.hype", ""));
        program.add_module(second, &["main"], file("b/src/main.hype", ""));
    }

    #[test]
    #[should_panic(expected = "a package has one module at a path")]
    fn two_modules_at_one_path_are_refused() {
        let (mut program, package) = package("");
        program.add_module(package, &["a", "b"], file("src/a/b.hype", ""));
        program.add_module(package, &["a", "b"], file("src/a/b.hype", ""));
    }

    #[test]
    #[should_panic(expected = "a module has a name")]
    fn a_module_without_a_name_is_refused() {
        let (mut program, package) = package("");
        program.add_module(package, &[], file("src/.hype", ""));
    }
}
