use hype_collections::{Id, IndexMap};

use crate::program::def::DefId;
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
    pub(crate) modules: IndexMap<PathId, ModuleId>,
    /// The `fn main` of its module `main`, found by the check.
    pub(crate) entry: Option<DefId>,
}

impl Package {
    pub const fn manifest(&self) -> Result<&Manifest, Reported> {
        match &self.manifest {
            Ok(manifest) => Ok(manifest),
            Err(reported) => Err(*reported),
        }
    }
}
