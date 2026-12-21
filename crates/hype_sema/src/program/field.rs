use hype_syntax::{NodeId, Visibility};

use crate::program::package::Symbol;
use crate::program::ty::TyId;

/// A field of a struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) name: Symbol,
    pub(crate) ty: TyId,
    pub(crate) visibility: Visibility,
    /// Where it starts in a value of the struct, in bytes, once the struct is laid out.
    pub(crate) offset: u64,
    /// Its declaration, in the tree of the struct's file.
    pub(crate) node: NodeId,
}
