use alloc::string::String;
use alloc::vec::Vec;

use collections::Id;
use source::Span;
use syntax::{Node, NodeId};

use crate::entries::Reader;
use crate::error::{Form, ManifestError};
use crate::package::Standing;
use crate::package_option::PackageOption;

/// A package another depends on, as `dependencies` names it: `std: (path: "../std")`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// What `use` paths into it start with.
    pub name: Id<str>,
    /// Its folder, as written: from `base`, where it is not absolute. The driver finds it.
    pub path: String,
    pub base: PathBase,
    /// The options of it that the file sets: what a workspace sets is in its own alone.
    pub options: Vec<PackageOption>,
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
    /// What every package calls [`Manifest::CORE`](crate::Manifest::CORE) with no entry.
    pub const CORE: &str = "core";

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
            if written == Self::CORE {
                reader.error(ManifestError::CoreDependency { at });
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
        let Some(shares) = standing.filter(|_| is_shared) else {
            if shared.is_some() {
                reader.error(ManifestError::Restated { at: value_at });
                return None;
            }
            let (path, options) = Self::entry(reader, value, standing)?;
            return Some(Self {
                name,
                path,
                base: PathBase::Package,
                options,
                at,
            });
        };
        match shares {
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
            options: Vec::new(),
            at,
        })
    }

    /// Reads an entry of a package that stands as `standing`, or of a workspace: where the
    /// dependency is, `(path: "…")`, the one source read yet, and the options set beside it. What is
    /// wrong with it is reported.
    fn entry(
        reader: &mut Reader<'_>,
        value: NodeId,
        standing: Option<Standing<'_>>,
    ) -> Option<(String, Vec<PackageOption>)> {
        let ast = reader.ast;
        let fields = match ast.node(value) {
            Node::Tuple { fields } => ast.list(fields),
            _ => &[],
        };
        let mut options = None;
        let mut sources = Vec::new();
        for &field in fields {
            let Node::Labeled { name, value } = ast.node(field) else {
                reader.expected(Form::Source, value);
                return None;
            };
            match ast.tokens().text(reader.text, name) {
                "options" if options.is_none() => {
                    if let Some(Standing::Member(_)) = standing {
                        let at = ast.tokens().span(reader.text, name);
                        reader.error(ManifestError::OfWorkspace { at });
                        return None;
                    }
                    options = Some(PackageOption::read_all(reader, value));
                }
                name => sources.push((name, value)),
            }
        }
        let path = match *sources {
            [("path", path)] => reader.string(path).map(String::from),
            // A package fetched comes with fetching.
            [("git", _), ..] => {
                let at = ast.span(reader.text, value);
                reader.error(ManifestError::Unsupported { at });
                None
            }
            _ => {
                reader.expected(Form::Source, value);
                None
            }
        };
        Some((path?, options.unwrap_or_default()))
    }
}
