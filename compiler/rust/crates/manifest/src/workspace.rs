use alloc::string::String;
use alloc::vec::Vec;

use collections::StrInterner;
use source::Span;
use syntax::{Ast, Node, NodeId};

use crate::dependency::Dependency;
use crate::entries::{Entry, Reader};
use crate::error::{Form, ManifestError, ManifestFile};
use crate::package_list::PackageList;
use crate::portable_name::{PortableNames, is_portable};

/// What a `workspace.hype` states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    members: Vec<Member>,
    allow_unsafe: Option<PackageList>,
    dependencies: Vec<Dependency>,
}

/// A package of a workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Its folder from the workspace's, with a `/` between names, or [`Workspace::ROOT`].
    pub path: String,
    pub at: Span,
}

/// A key of a workspace's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Members,
    AllowUnsafe,
    Dependencies,
    Pins,
}

impl Key {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "members" => Self::Members,
            "allow_unsafe" => Self::AllowUnsafe,
            "dependencies" => Self::Dependencies,
            "pins" => Self::Pins,
            _ => return None,
        })
    }
}

impl Workspace {
    pub const FILE: &str = "workspace.hype";
    /// The member that lies in the workspace's own folder.
    pub const ROOT: &str = ".";

    /// Reads the tree of a workspace's file, `text` the text it was parsed from. Everything
    /// wrong is appended to `errors`, and a file with an error, one of syntax among them, is no
    /// workspace's.
    pub fn read(
        ast: &Ast,
        text: &str,
        symbols: &mut StrInterner,
        errors: &mut Vec<ManifestError>,
    ) -> Option<Self> {
        let mut reader = Reader::new(ast, text, symbols, errors);
        let entries = reader.entries(ManifestFile::Workspace, Key::from_name);
        let entry = |key| Entry::find(&entries, key);
        let mut members = Vec::new();
        if let Some(Entry { value, .. }) = entry(Key::Members) {
            members = Member::read_all(&mut reader, value);
        } else if ast.errors().is_empty() {
            // Else a line that is no entry may be the one that lists them.
            reader.error(ManifestError::NoMembers);
        }
        let allow_unsafe = entry(Key::AllowUnsafe)
            .map(|Entry { value, .. }| PackageList::read(&mut reader, value));
        let dependencies = entry(Key::Dependencies)
            .map(|Entry { value, .. }| Dependency::read_all(&mut reader, value, None));
        if let Some(Entry { key_at: at, .. }) = entry(Key::Pins) {
            reader.error(ManifestError::Unsupported { at });
        }
        (!reader.is_wrong).then(|| Self {
            members,
            allow_unsafe,
            dependencies: dependencies.unwrap_or_default(),
        })
    }

    /// Its packages, in the order written.
    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// The packages that may have `unsafe` code beside its members, whichever of those is built.
    pub const fn allow_unsafe(&self) -> Option<&PackageList> {
        self.allow_unsafe.as_ref()
    }

    /// What its members may take by `workspace`, in the order written.
    pub fn dependencies(&self) -> &[Dependency] {
        &self.dependencies
    }
}

impl Member {
    /// Reads `members`, `value`: an array of folders, each once on every system. Each that is wrong is reported.
    fn read_all(reader: &mut Reader<'_>, value: NodeId) -> Vec<Self> {
        let mut members: Vec<Self> = Vec::new();
        let mut names = PortableNames::default();
        let Node::Array { items } = reader.ast.node(value) else {
            reader.expected(Form::Members, value);
            return members;
        };
        for &item in reader.ast.list(items) {
            let Some(path) = reader.string(item) else {
                continue;
            };
            let at = reader.ast.span(reader.text, item);
            if !Self::is_path(path) {
                reader.error(ManifestError::MemberForm { at });
            } else if members.iter().any(|member| member.path == path)
                || (path != Workspace::ROOT && !names.add(path))
            {
                reader.error(ManifestError::DuplicateMember { at });
            } else {
                let path = String::from(path);
                members.push(Self { path, at });
            }
        }
        members
    }

    /// Whether `path` is written as a member is: names with a `/` between them, or
    /// [`Workspace::ROOT`]. So a folder is written one way, and every system takes it.
    fn is_path(path: &str) -> bool {
        path == Workspace::ROOT || path.split('/').all(is_portable)
    }
}
