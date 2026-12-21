use alloc::vec::Vec;

use hype_collections::index;
use hype_source::{FileId, Location};
use hype_syntax::{Ast, Node, NodeId};

use crate::program::error::{ManifestError, ManifestValue, SemaError};
use crate::program::package_name::PackageName;
use crate::program::reported::Reported;

/// What a `package.hype` states, read from its tree once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    name: PackageName,
    unsafe_code: UnsafeCode,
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
        errors: &mut Vec<SemaError>,
    ) -> Result<Self, Reported> {
        let Node::Manifest { entries } = ast.node(ast.root()) else {
            unreachable!("the tree is `Ast::parse_manifest`'s");
        };
        let mut name = None;
        let mut unsafe_code = None;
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
                (Some(key @ (Key::Dependencies | Key::Pins)), _) => {
                    match key {
                        Key::Dependencies => has_dependencies = true,
                        _ => has_pins = true,
                    }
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
            }),
            _ => Err(Reported(())),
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
}
