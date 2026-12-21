use hyperion_collections::Id;
use hyperion_source::FileId;

pub type ModuleId = Id<Module>;

/// One source file of a package.
#[derive(Debug)]
pub struct Module {
    pub(crate) file: FileId,
}

impl Module {
    pub const fn file(&self) -> FileId {
        self.file
    }
}
