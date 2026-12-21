use alloc::string::String;
use alloc::vec::Vec;

use hype_collections::{StrInterner, index};
use hype_source::{FileId, Location, Span};
use hype_syntax::{Ast, Node, NodeId};

use crate::program::error::{ManifestError, ManifestValue, SemaError};
use crate::program::module::Module;
use crate::program::package::Symbol;
use crate::program::package_name::PackageName;
use crate::program::reported::Reported;

/// What a `package.hype` states, read from its tree once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    name: PackageName,
    unsafe_code: UnsafeCode,
    dependencies: Vec<Dependency>,
}

/// A package another depends on, as its manifest's `dependencies` names it:
/// `std: (path: "../std")`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// What `use` paths into it start with.
    pub name: Symbol,
    /// Its folder, as written: from the folder of the manifest that names it, where it is not
    /// absolute. The driver finds it.
    pub path: String,
    /// Where its name is written.
    pub at: Span,
}

/// Whether a package may hold `unsafe` blocks and `extern` functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnsafeCode {
    /// What a manifest without the `unsafe` key states.
    #[default]
    Refused,
    Allowed,
}

/// A key a manifest has.
#[derive(Clone, Copy)]
enum Key {
    Name,
    Version,
    Unsafe,
    Dependencies,
    Pins,
}

impl Key {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "name" => Self::Name,
            "version" => Self::Version,
            "unsafe" => Self::Unsafe,
            "dependencies" => Self::Dependencies,
            "pins" => Self::Pins,
            _ => return None,
        })
    }
}

impl Manifest {
    /// Reads the tree of a manifest, `text` the text it was parsed from. Every line that is
    /// wrong is reported, and a manifest with one, with no `name` or with a syntax error is
    /// no manifest. What `dependencies` and `pins` state is not read yet, and is reported so.
    pub(crate) fn read(
        ast: &Ast,
        text: &str,
        file: FileId,
        symbols: &mut StrInterner,
        errors: &mut Vec<SemaError>,
    ) -> Result<Self, Reported> {
        let Node::Manifest { entries } = ast.node(ast.root()) else {
            unreachable!("the tree is `Ast::parse_manifest`'s");
        };
        let mut name = None;
        let mut unsafe_code = None;
        let mut dependencies = Vec::new();
        // A key that was set, or for `name` written at all: one that is wrong the first time
        // is not set by it.
        let (mut is_named, mut has_version, mut has_dependencies, mut has_pins) =
            (false, false, false, false);
        let mut is_wrong = !ast.errors().is_empty();
        for &entry in ast.list(entries) {
            // A line the parser reported is an `Error` node.
            let Node::Entry { key, value } = ast.node(entry) else {
                continue;
            };
            let key_at = ast.tokens().span(text, key);
            let value_at = ast.span(text, value);
            let key = Key::from_name(ast.tokens().text(text, key));
            is_named |= matches!(key, Some(Key::Name));
            let is_set = match key {
                Some(Key::Name) => name.is_some(),
                Some(Key::Version) => has_version,
                Some(Key::Unsafe) => unsafe_code.is_some(),
                Some(Key::Dependencies) => has_dependencies,
                Some(Key::Pins) => has_pins,
                None => false,
            };
            let expected = |value| ManifestError::Expected {
                value,
                at: value_at,
            };
            let error = match (key, ast.node(value)) {
                (None, _) => ManifestError::UnknownKey { at: key_at },
                (Some(_), _) if is_set => ManifestError::DuplicateKey { at: key_at },
                (Some(_), Node::Error) => continue,
                (Some(Key::Name), _) => match Self::string(ast, text, value) {
                    Some(written) => match PackageName::new(written) {
                        Some(package) => {
                            name = Some(package);
                            continue;
                        }
                        None => ManifestError::NameForm { at: value_at },
                    },
                    None => expected(ManifestValue::Str),
                },
                // What a version is is read where a package is fetched at one.
                (Some(Key::Version), _) => match Self::string(ast, text, value) {
                    Some(_) => {
                        has_version = true;
                        continue;
                    }
                    None => expected(ManifestValue::Str),
                },
                (Some(Key::Unsafe), Node::True) => {
                    unsafe_code = Some(UnsafeCode::Allowed);
                    continue;
                }
                (Some(Key::Unsafe), Node::False) => {
                    unsafe_code = Some(UnsafeCode::Refused);
                    continue;
                }
                (Some(Key::Unsafe), _) => expected(ManifestValue::Bool),
                (Some(Key::Dependencies), _) => {
                    has_dependencies = true;
                    let read =
                        Self::read_dependencies(ast, text, value, symbols, &mut dependencies);
                    match read {
                        Ok(()) => continue,
                        Err(Wrong::Manifest(error)) => error,
                        Err(Wrong::Unsupported(span)) => {
                            let at = Location { file, span };
                            errors.push(SemaError::Unsupported { at });
                            is_wrong = true;
                            continue;
                        }
                    }
                }
                (Some(Key::Pins), _) => {
                    has_pins = true;
                    let at = Location { file, span: key_at };
                    errors.push(SemaError::Unsupported { at });
                    continue;
                }
            };
            errors.push(SemaError::Manifest { file, error });
            is_wrong = true;
        }
        // A line that is no entry may be the one that names the package.
        if !is_named && ast.errors().is_empty() {
            let error = ManifestError::NoName;
            errors.push(SemaError::Manifest { file, error });
        }
        match name {
            Some(name) if !is_wrong => Ok(Self {
                name,
                unsafe_code: unsafe_code.unwrap_or_default(),
                dependencies,
            }),
            _ => Err(Reported(())),
        }
    }

    /// Reads `dependencies`, `value`, into `out`: a named tuple, a field a dependency, each
    /// `(path: "…")`, each name once. The first that is wrong is what is reported.
    fn read_dependencies(
        ast: &Ast,
        text: &str,
        value: NodeId,
        symbols: &mut StrInterner,
        out: &mut Vec<Dependency>,
    ) -> Result<(), Wrong> {
        let span = |node| ast.span(text, node);
        let fields = match ast.node(value) {
            Node::Tuple { fields } => ast.list(fields),
            // No dependency.
            Node::Unit => &[],
            _ => {
                return Err(Wrong::Manifest(ManifestError::Expected {
                    value: ManifestValue::Dependencies,
                    at: span(value),
                }));
            }
        };
        for &field in fields {
            let Node::Labeled { name, value } = ast.node(field) else {
                return Err(Wrong::Manifest(ManifestError::Expected {
                    value: ManifestValue::Dependencies,
                    at: span(field),
                }));
            };
            let at = ast.tokens().span(text, name);
            let written = ast.tokens().text(text, name);
            if !Module::is_name(written) {
                return Err(Wrong::Manifest(ManifestError::DependencyName { at }));
            }
            let name = symbols.intern(written);
            if out.iter().any(|dependency| dependency.name == name) {
                return Err(Wrong::Manifest(ManifestError::DuplicateDependency { at }));
            }
            let path = Self::source(ast, text, value)?;
            out.push(Dependency {
                name,
                path: String::from(path),
                at,
            });
        }
        Ok(())
    }

    /// Where a dependency is, `value`: `(path: "…")`, the one source read yet.
    fn source<'t>(ast: &Ast, text: &'t str, value: NodeId) -> Result<&'t str, Wrong> {
        let expected = || {
            Wrong::Manifest(ManifestError::Expected {
                value: ManifestValue::Source,
                at: ast.span(text, value),
            })
        };
        let Node::Tuple { fields } = ast.node(value) else {
            return Err(expected());
        };
        let [field] = *ast.list(fields) else {
            return Err(expected());
        };
        let Node::Labeled { name, value: path } = ast.node(field) else {
            return Err(expected());
        };
        match ast.tokens().text(text, name) {
            "path" => Self::string(ast, text, path).ok_or_else(|| {
                Wrong::Manifest(ManifestError::Expected {
                    value: ManifestValue::Str,
                    at: ast.span(text, path),
                })
            }),
            // A package fetched comes with fetching.
            "git" => Err(Wrong::Unsupported(ast.span(text, value))),
            _ => Err(expected()),
        }
    }

    /// The text of a string that is text alone, between its quotes as it is written.
    fn string<'t>(ast: &Ast, text: &'t str, value: NodeId) -> Option<&'t str> {
        let Node::Str { pieces } = ast.node(value) else {
            return None;
        };
        match *ast.list(pieces) {
            [] => Some(""),
            [piece] if ast.node(piece) == Node::StrText => {
                let span = ast.span(text, piece);
                Some(&text[index::to_usize(span.start())..index::to_usize(span.end())])
            }
            _ => None,
        }
    }

    pub const fn name(&self) -> &PackageName {
        &self.name
    }

    pub const fn unsafe_code(&self) -> UnsafeCode {
        self.unsafe_code
    }

    /// The packages it depends on, in the order written.
    pub fn dependencies(&self) -> &[Dependency] {
        &self.dependencies
    }
}

/// What is wrong with a value of a manifest: an error of the manifest, or what the compiler
/// does not read yet, at its span.
enum Wrong {
    Manifest(ManifestError),
    Unsupported(Span),
}
