use collections::{Id, IndexMap};
use manifest::Manifest;
use source::FileId;

use crate::program::instance::InstanceId;
use crate::program::module::ModuleId;
use crate::program::reported::Reported;

/// A name, interned: two are equal exactly when their texts are.
pub type Symbol = Id<str>;
/// A module's path in its package, as `world.map`, interned.
pub type PathId = Id<[Symbol]>;
pub type PackageId = Id<Package>;

/// A folder with a manifest and the modules under its `src/`.
#[derive(Debug)]
pub struct Package {
    pub(crate) manifest: Result<Manifest, Reported>,
    /// The file of its manifest.
    pub(crate) manifest_file: FileId,
    pub(crate) modules: IndexMap<PathId, ModuleId>,
    /// The packages its manifest depends on, by the names its `use` paths start with.
    pub(crate) dependencies: IndexMap<Symbol, PackageId>,
    pub(crate) place: PackagePlace,
    /// The `fn main` of its module `main`, with the default implementation of each effect it
    /// uses, found by the check.
    pub(crate) entry: Option<InstanceId>,
}

/// What lists a package, and why it is in the program: what its files do not say.
#[derive(Debug, Clone, Copy)]
pub struct PackagePlace {
    /// The file of the workspace that lists it, where one does.
    pub workspace: Option<FileId>,
    pub role: Role,
}

/// Why a package is in the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// It is what is asked for: its tests may run, and it is told what of it is deprecated.
    Built,
    /// Another needs it.
    Dependency,
}

impl PackagePlace {
    /// The place of a package being built that no workspace lists.
    pub const ALONE: Self = Self {
        workspace: None,
        role: Role::Built,
    };
}

impl Package {
    /// The file of its manifest.
    pub const fn manifest_file(&self) -> FileId {
        self.manifest_file
    }

    /// The file of the workspace that lists it, where one does.
    pub const fn workspace(&self) -> Option<FileId> {
        self.place.workspace
    }

    pub const fn manifest(&self) -> Result<&Manifest, Reported> {
        match &self.manifest {
            Ok(manifest) => Ok(manifest),
            Err(reported) => Err(*reported),
        }
    }
}
