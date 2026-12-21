use hype_collections::Id;
use hype_syntax::NodeId;

use crate::program::def::DefId;
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;

pub(crate) type ImplId = Id<ImplBlock>;

/// An `impl` block: the functions of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImplBlock {
    pub(crate) module: ModuleId,
    /// The block in the tree of the module's file.
    pub(crate) node: NodeId,
    /// The struct it is for, read once every module's names are known.
    pub(crate) target: Lazy<DefId>,
}
