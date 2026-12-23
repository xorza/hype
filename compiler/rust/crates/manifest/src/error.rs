use alloc::string::String;
use alloc::vec::Vec;

use source::{Diagnostic, FileId, Location, Place, Severity, Span};

/// What is wrong with a manifest. Each is about one file, which the reader of it knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestError {
    /// A package's with no `name`. It is about the file itself.
    NoName,
    /// A workspace's with no `members`. It is about the file itself.
    NoMembers,
    /// A `name` that is no owner and package. `at` is the value.
    NameForm { at: Span },
    /// An `executable` that is no name of one. `at` is the value.
    ExecutableForm { at: Span },
    /// A key the file does not have. `at` is the key.
    UnknownKey { of: ManifestFile, at: Span },
    /// A key written a second time. `at` is the second.
    DuplicateKey { at: Span },
    /// A value of another form than what it stands for takes. `at` is the value.
    Expected { form: Form, at: Span },
    /// A dependency named a second time. `at` is the second.
    DuplicateDependency { at: Span },
    /// A dependency by the name `core`. `at` is the name.
    CoreDependency { at: Span },
    /// An option named a second time. `at` is the second.
    DuplicateOption { at: Span },
    /// A member that is no folder of the workspace's. `at` is the member.
    MemberForm { at: Span },
    /// A member listed a second time. `at` is the second.
    DuplicateMember { at: Span },
    /// `workspace` in place of a source, in a package no workspace lists. `at` is the word.
    NoWorkspace { at: Span },
    /// A dependency taken from the workspace, which has none of the name. `at` is the name.
    NotShared { at: Span },
    /// A dependency with a source of its own, whose name the workspace has. `at` is the source.
    Restated { at: Span },
    /// A key of a member that its workspace has for all of them. `at` is the key.
    OfWorkspace { at: Span },
    /// A package listed a second time. `at` is the second.
    DuplicatePackage { at: Span },
    /// What the compiler does not read yet.
    Unsupported { at: Span },
}

/// The file an error is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestFile {
    Package,
    Workspace,
}

/// The form of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Bool,
    /// A string of text alone, with no substitution.
    Str,
    /// A named tuple, a field a dependency.
    Dependencies,
    /// Where a dependency is: `(path: "…")`.
    Source,
    /// A named tuple, a field an option.
    Options,
    /// What an option is.
    OptionValue,
    /// An array of the members' folders.
    Members,
    /// An array of packages' names.
    Packages,
}

impl ManifestError {
    /// The error as a reader sees it, in the file it is about.
    pub fn diagnostic(self, file: FileId) -> Diagnostic {
        let (message, span) = match self {
            Self::NoName => (
                "a manifest states its package's name, as `name = \"mona.game\"`",
                None,
            ),
            Self::NoMembers => (
                "a workspace lists its packages, as `members = [\"game\", \"library/std\"]`",
                None,
            ),
            Self::NameForm { at } => (
                "a package's name is an owner and a package, as `\"mona.game\"`: each a lowercase \
                 letter, then lowercase letters, digits and `_`, 32 at most, and no device of \
                 Windows, as `aux`",
                Some(at),
            ),
            Self::ExecutableForm { at } => (
                "an executable is named as `\"game\"`: a lowercase letter, then lowercase letters, \
                 digits and `_`, 32 at most, and no device of Windows, as `aux`",
                Some(at),
            ),
            Self::UnknownKey {
                of: ManifestFile::Package,
                at,
            } => ("a manifest has no key of this name", Some(at)),
            Self::UnknownKey {
                of: ManifestFile::Workspace,
                at,
            } => ("a workspace has no key of this name", Some(at)),
            Self::DuplicateKey { at } => ("this key is set twice", Some(at)),
            Self::Expected { form, at } => (form.expected(), Some(at)),
            Self::DuplicateDependency { at } => ("this dependency is named twice", Some(at)),
            Self::CoreDependency { at } => (
                "every package has `core` with no entry, and no other dependency is named so",
                Some(at),
            ),
            Self::DuplicateOption { at } => ("this option is named twice", Some(at)),
            Self::MemberForm { at } => (
                "a member is a folder in the workspace's own, as `\"library/std\"`, by a name \
                 that every system takes, or `\".\"` for that one",
                Some(at),
            ),
            Self::DuplicateMember { at } => (
                "this member is listed already, or differs from one by its capitals alone",
                Some(at),
            ),
            Self::NoWorkspace { at } => (
                "no workspace lists this package, so it has no dependency to take from one",
                Some(at),
            ),
            Self::NotShared { at } => ("the workspace has no dependency of this name", Some(at)),
            Self::Restated { at } => (
                "the workspace has a dependency of this name, which is taken by `workspace`",
                Some(at),
            ),
            Self::OfWorkspace { at } => (
                "a workspace lists this package, and has this key for all it lists, in \
                 `workspace.hype`",
                Some(at),
            ),
            Self::DuplicatePackage { at } => ("this package is listed twice", Some(at)),
            Self::Unsupported { at } => ("the compiler does not check this yet", Some(at)),
        };
        Diagnostic {
            severity: Severity::Error,
            message: String::from(message),
            place: span.map_or(Place::File(file), |span| {
                Place::Span(Location { file, span })
            }),
            notes: Vec::new(),
        }
    }
}

impl Form {
    const fn expected(self) -> &'static str {
        match self {
            Self::Bool => "expected `true` or `false`",
            Self::Str => "expected a string with no substitution",
            Self::Dependencies => {
                "expected a named tuple of dependencies, as `(std: (path: \"../std\"))`"
            }
            Self::Source => "expected where the package is, as `(path: \"../std\")`",
            Self::Options => {
                "expected a named tuple of options, as `(audio: false, tracks_max: 8_usize)`"
            }
            Self::OptionValue => "expected `true`, `false` or a number, as `8_usize`",
            Self::Members => "expected an array of folders, as `[\"game\", \"library/std\"]`",
            Self::Packages => "expected an array of packages' names, as `[\"hype.std\"]`",
        }
    }
}
