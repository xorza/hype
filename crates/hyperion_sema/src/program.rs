use alloc::vec::Vec;

use hyperion_collections::{IndexMap, SideTable, SliceInterner, StrInterner, Table};
use hyperion_source::{FileId, SourceFile};
use hyperion_syntax::Ast;

use crate::error::SemaError;
use crate::manifest::Manifest;
use crate::module::{Module, ModuleId};
use crate::package::{Package, PackageId, Symbol};

/// Everything known about the packages being compiled, and the one owner of it. It reads no
/// file: whoever does hands each one over as its text.
#[derive(Debug, Default)]
pub struct Program {
    files: Table<SourceFile>,
    /// The tree of each file, parsed as the file is added.
    asts: SideTable<SourceFile, Ast>,
    symbols: StrInterner,
    paths: SliceInterner<Symbol>,
    packages: Table<Package>,
    modules: Table<Module>,
    errors: Vec<SemaError>,
}

impl Program {
    /// Adds a package by its manifest, which is parsed and read here.
    pub fn add_package(&mut self, manifest: SourceFile) -> PackageId {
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
        assert!(!path.is_empty(), "a module has a name");
        let ast = Ast::parse(file.text());
        let file = self.files.push(file);
        self.add_ast(file, ast);
        let symbols: Vec<Symbol> = path.iter().map(|name| self.symbols.intern(name)).collect();
        let path = self.paths.intern(&symbols);
        let module = self.modules.push(Module { file });
        let previous = self.packages[package].modules.insert(path, module);
        assert!(previous.is_none(), "a package has one module at a path");
        module
    }

    fn add_ast(&mut self, file: FileId, ast: Ast) {
        let row = self.asts.push(ast);
        debug_assert_eq!(row, file);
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

    /// What is wrong with the program beyond its syntax, which each tree holds.
    pub fn errors(&self) -> &[SemaError] {
        &self.errors
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;

    use hyperion_source::Span;
    use hyperion_syntax::Node;

    use super::*;
    use crate::error::{ManifestError, ManifestValue};
    use crate::manifest::UnsafeCode;
    use crate::reported::Reported;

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
        assert_eq!(program.errors(), []);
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
            .errors()
            .iter()
            .map(|&SemaError::Manifest { file: at, error }| {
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
        for error in program.errors() {
            error.diagnostic().render(program.files(), &mut out);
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
        assert_eq!(program.errors(), []);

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
