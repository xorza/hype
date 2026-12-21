use core::ops::Range;

use hype_syntax::NodeId;

use crate::program::package::Symbol;

/// A variant of an enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Variant {
    pub(crate) name: Symbol,
    /// Its run of the program's fields, in the order declared: none for one written with no
    /// fields. A field's offset is from the enum's start.
    pub(crate) fields: Range<u32>,
    /// Its declaration, in the tree of the enum's file.
    pub(crate) node: NodeId,
}
