use hyperion_collections::{Id, IndexMap};
use hyperion_source::FileId;
use hyperion_syntax::TokenId;

use crate::def::DefId;
use crate::package::{PackageId, PathId, Symbol};
use crate::reported::Reported;

pub type ModuleId = Id<Module>;

/// One source file of a package.
#[derive(Debug)]
pub struct Module {
    pub(crate) package: PackageId,
    pub(crate) path: PathId,
    pub(crate) file: FileId,
    /// What the file declares, each under its name.
    pub(crate) items: IndexMap<Symbol, DefId>,
    /// What its `use` lines bring in, each under the last name of its path. No name is in
    /// both maps.
    pub(crate) imports: IndexMap<Symbol, Import>,
}

/// One `use` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Import {
    pub(crate) target: Result<Entity, Reported>,
    /// The last name of its path.
    pub(crate) name: TokenId,
}

/// What a name a module declares stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entity {
    Module(ModuleId),
    Def(DefId),
}

impl Module {
    pub const fn file(&self) -> FileId {
        self.file
    }
}
