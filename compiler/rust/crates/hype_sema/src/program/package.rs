use alloc::string::String;

use hype_collections::{Id, IndexMap};
use hype_source::FileId;

use crate::program::entry::Tests;
use crate::program::instance::InstanceId;
use crate::program::manifest::Manifest;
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
    /// The name of its folder, which a panic in it names its file under where it is a
    /// dependency: `std/src/vec.hype`.
    pub(crate) folder: String,
    pub(crate) modules: IndexMap<PathId, ModuleId>,
    /// The packages its manifest depends on, by the names its `use` paths start with.
    pub(crate) dependencies: IndexMap<Symbol, PackageId>,
    /// Whether another package depends on it, so it is not the one being built.
    pub(crate) is_dependency: bool,
    /// The `fn main` of its module `main`, with the default implementation of each effect it
    /// uses, found by the check.
    pub(crate) entry: Option<InstanceId>,
    /// Its tests, where it is the package being built and has one, found by the check.
    pub(crate) tests: Option<Tests>,
}

impl Package {
    pub const fn manifest(&self) -> Result<&Manifest, Reported> {
        match &self.manifest {
            Ok(manifest) => Ok(manifest),
            Err(reported) => Err(*reported),
        }
    }
}
