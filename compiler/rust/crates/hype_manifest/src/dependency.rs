use alloc::string::String;
use alloc::vec::Vec;

use hype_collections::Id;
use hype_source::Span;
use hype_syntax::{Node, NodeId, is_name};

use crate::entries::Reader;
use crate::error::{Form, ManifestError};
use crate::manifest::Standing;

/// A package another depends on, as `dependencies` names it: `std: (path: "../std")`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// What `use` paths into it start with.
    pub name: Id<str>,
    /// Its folder, as written: from `base`, where it is not absolute. The driver finds it.
    pub path: String,
    pub base: PathBase,
    /// Where its name is written.
    pub at: Span,
}

/// The folder a dependency's path starts at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathBase {
    /// The package's own, whose manifest states the path.
    Package,
    /// That of the workspace the package is a member of, which states the path.
    Workspace,
}

impl Dependency {
    /// What a member writes for a dependency its workspace states.
    const SHARED: &str = "workspace";

    /// Reads `dependencies`, `value`, of a package that stands as `standing`, or of a workspace,
    /// where there is none: a named tuple, a field a dependency, each name once. The first that
    /// is wrong is what is reported.
    pub(crate) fn read_all(
        reader: &mut Reader<'_>,
        value: NodeId,
        standing: Option<Standing<'_>>,
    ) -> Vec<Self> {
        let ast = reader.ast;
        let mut dependencies = Vec::new();
        let fields = match ast.node(value) {
            Node::Tuple { fields } => ast.list(fields),
            // No dependency.
            Node::Unit => &[],
            _ => {
                reader.expected(Form::Dependencies, value);
                return dependencies;
            }
        };
        for &field in fields {
            let Node::Labeled { name, value } = ast.node(field) else {
                reader.expected(Form::Dependencies, field);
                break;
            };
            let at = ast.tokens().span(reader.text, name);
            let written = ast.tokens().text(reader.text, name);
            if !is_name(written) {
                reader.error(ManifestError::DependencyName { at });
                break;
            }
            let name = reader.symbols.intern(written);
            if dependencies.iter().any(|it: &Self| it.name == name) {
                reader.error(ManifestError::DuplicateDependency { at });
                break;
            }
            let Some(dependency) = Self::read(reader, name, at, value, standing) else {
                break;
            };
            dependencies.push(dependency);
        }
        dependencies
    }

    /// Reads where the dependency `name`, written at `at`, is: `value`. `None` where that is
    /// wrong, which is reported, or where the workspace that states it is.
    fn read(
        reader: &mut Reader<'_>,
        name: Id<str>,
        at: Span,
        value: NodeId,
        standing: Option<Standing<'_>>,
    ) -> Option<Self> {
        let value_at = reader.ast.span(reader.text, value);
        let shared = match standing {
            Some(Standing::Member(Some(workspace))) => {
                workspace.dependencies().iter().find(|it| it.name == name)
            }
            _ => None,
        };
        let is_shared =
            reader.ast.node(value) == Node::Name && reader.written(value_at) == Self::SHARED;
        let Some(standing) = standing.filter(|_| is_shared) else {
            if shared.is_some() {
                reader.error(ManifestError::Restated { at: value_at });
                return None;
            }
            return Some(Self {
                name,
                path: Self::source(reader, value)?,
                base: PathBase::Package,
                at,
            });
        };
        match standing {
            Standing::Alone => reader.error(ManifestError::NoWorkspace { at: value_at }),
            Standing::Member(Some(_)) if shared.is_none() => {
                reader.error(ManifestError::NotShared { at });
            }
            // What the workspace shares is not known, as its file has errors.
            Standing::Member(_) => {}
        }
        shared.map(|shared| Self {
            name,
            path: shared.path.clone(),
            base: PathBase::Workspace,
            at,
        })
    }

    /// Where a dependency is, `value`: `(path: "…")`, the one source read yet. What is wrong with
    /// it is reported.
    fn source(reader: &mut Reader<'_>, value: NodeId) -> Option<String> {
        let ast = reader.ast;
        let source = match ast.node(value) {
            Node::Tuple { fields } => match *ast.list(fields) {
                [field] => match ast.node(field) {
                    Node::Labeled { name, value } => {
                        Some((ast.tokens().text(reader.text, name), value))
                    }
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        match source {
            Some(("path", path)) => reader.string(path).map(String::from),
            // A package fetched comes with fetching.
            Some(("git", _)) => {
                let at = ast.span(reader.text, value);
                reader.error(ManifestError::Unsupported { at });
                None
            }
            _ => {
                reader.expected(Form::Source, value);
                None
            }
        }
    }
}
