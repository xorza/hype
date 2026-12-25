use alloc::string::String;
use alloc::vec::Vec;

use collections::StrInterner;
use source::Span;
use syntax::{Ast, Node};

use crate::dependency::Dependency;
use crate::entries::{Entry, Reader};
use crate::error::{Form, ManifestError, ManifestFile};
use crate::package_list::PackageList;
use crate::package_name::PackageName;
use crate::package_option::PackageOption;
use crate::workspace::Workspace;

/// What a `package.hype` states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    name: PackageName,
    /// Where the name is written.
    name_at: Span,
    executable: Option<Executable>,
    unsafe_code: UnsafeCode,
    allow_unsafe: Option<PackageList>,
    dependencies: Vec<Dependency>,
    options: Vec<PackageOption>,
}

/// The name a package gives its executable.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Executable {
    name: String,
    /// Where it is written.
    at: Span,
}

/// Whether a package may hold `unsafe` blocks and `extern` functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnsafeCode {
    /// What a manifest without the `unsafe` key states.
    #[default]
    Refused,
    Allowed,
}

/// Whether a workspace lists a package.
#[derive(Debug, Clone, Copy)]
pub enum Standing<'w> {
    Alone,
    /// It does: `None` where the workspace's own file has errors, so what it shares is not known.
    Member(Option<&'w Workspace>),
}

/// A key of a package's manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Name,
    Version,
    Executable,
    Unsafe,
    AllowUnsafe,
    Dependencies,
    Pins,
    Options,
}

impl Key {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "name" => Self::Name,
            "version" => Self::Version,
            "executable" => Self::Executable,
            "unsafe" => Self::Unsafe,
            "allow_unsafe" => Self::AllowUnsafe,
            "dependencies" => Self::Dependencies,
            "pins" => Self::Pins,
            "options" => Self::Options,
            _ => return None,
        })
    }
}

impl Manifest {
    pub const FILE: &str = "package.hype";
    /// The name of the package that every other one sees and no manifest names.
    pub const CORE: &str = "hype.core";

    /// Reads the tree of a manifest, `text` the text it was parsed from, of a package that
    /// stands as `standing`. Everything wrong is appended to `errors`, and a manifest with an
    /// error, one of syntax among them, is none.
    pub fn read(
        ast: &Ast,
        text: &str,
        standing: Standing<'_>,
        symbols: &mut StrInterner,
        errors: &mut Vec<ManifestError>,
    ) -> Option<Self> {
        let mut reader = Reader::new(ast, text, symbols, errors);
        let entries = reader.entries(ManifestFile::Package, Key::from_name);
        let entry = |key| Entry::find(&entries, key);
        let mut name = None;
        if let Some(Entry { value, .. }) = entry(Key::Name) {
            if let Some(written) = reader.string(value) {
                let at = ast.span(text, value);
                name = PackageName::new(written).map(|name| (name, at));
                if name.is_none() {
                    reader.error(ManifestError::NameForm { at });
                }
            }
        } else if ast.errors().is_empty() {
            // Else a line that is no entry may be the one that names the package.
            reader.error(ManifestError::NoName);
        }
        if let Some(Entry { value, .. }) = entry(Key::Version) {
            // What a version is is read where a package is fetched at one.
            reader.string(value);
        }
        let mut executable = None;
        if let Some(Entry { value, .. }) = entry(Key::Executable)
            && let Some(written) = reader.string(value)
        {
            let at = ast.span(text, value);
            if PackageName::is_part(written) {
                let name = String::from(written);
                executable = Some(Executable { name, at });
            } else {
                reader.error(ManifestError::ExecutableForm { at });
            }
        }
        let mut unsafe_code = UnsafeCode::default();
        if let Some(Entry { value, .. }) = entry(Key::Unsafe) {
            match ast.node(value) {
                Node::True => unsafe_code = UnsafeCode::Allowed,
                Node::False => unsafe_code = UnsafeCode::Refused,
                _ => reader.expected(Form::Bool, value),
            }
        }
        let allow_unsafe = entry(Key::AllowUnsafe)
            .map(|Entry { value, .. }| PackageList::read(&mut reader, value));
        let dependencies = entry(Key::Dependencies)
            .map(|Entry { value, .. }| Dependency::read_all(&mut reader, value, Some(standing)));
        let options = entry(Key::Options)
            .map(|Entry { value, .. }| PackageOption::read_all(&mut reader, value));
        match standing {
            Standing::Alone => {
                if let Some(Entry { key_at: at, .. }) = entry(Key::Pins) {
                    reader.error(ManifestError::Unsupported { at });
                }
            }
            Standing::Member(_) => {
                for key in [Key::AllowUnsafe, Key::Pins] {
                    if let Some(Entry { key_at: at, .. }) = entry(key) {
                        reader.error(ManifestError::OfWorkspace { at });
                    }
                }
            }
        }
        if reader.is_wrong {
            return None;
        }
        let (name, name_at) = name?;
        Some(Self {
            name,
            name_at,
            executable,
            unsafe_code,
            allow_unsafe,
            dependencies: dependencies.unwrap_or_default(),
            options: options.unwrap_or_default(),
        })
    }

    pub const fn name(&self) -> &PackageName {
        &self.name
    }

    /// Where the name is written.
    pub const fn name_at(&self) -> Span {
        self.name_at
    }

    /// The name of the package's executable: the package's part of its own where none is written.
    pub fn executable_name(&self) -> &str {
        let written = self.executable.as_ref();
        written.map_or_else(|| self.name.package(), |executable| &executable.name)
    }

    /// Where the name of the executable is written.
    pub fn executable_at(&self) -> Option<Span> {
        self.executable.as_ref().map(|executable| executable.at)
    }

    pub const fn unsafe_code(&self) -> UnsafeCode {
        self.unsafe_code
    }

    /// The packages that may have `unsafe` code where this one is built.
    pub const fn allow_unsafe(&self) -> Option<&PackageList> {
        self.allow_unsafe.as_ref()
    }

    /// The packages it depends on, in the order written.
    pub fn dependencies(&self) -> &[Dependency] {
        &self.dependencies
    }

    /// The options it declares, in the order written: its module `options`.
    pub fn options(&self) -> &[PackageOption] {
        &self.options
    }
}
