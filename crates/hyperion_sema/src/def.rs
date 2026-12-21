use hyperion_collections::Id;
use hyperion_syntax::{Ast, Node, NodeId, TokenId, Visibility};

use crate::module::ModuleId;
use crate::package::Symbol;

pub(crate) type DefId = Id<Def>;

/// An item a module declares under a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Def {
    pub(crate) kind: DefKind,
    pub(crate) name: Symbol,
    pub(crate) module: ModuleId,
    /// The item in the tree of the module's file.
    pub(crate) node: NodeId,
    pub(crate) visibility: Visibility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DefKind {
    Fn,
    ExternFn,
    Struct,
    Enum,
    Trait,
    Effect,
    /// A `comptime` binding of a module.
    Comptime,
}

impl Def {
    /// Where the item's name is written, in `ast`, the tree of its module's file.
    pub(crate) fn name_token(&self, ast: &Ast) -> TokenId {
        match ast.node(self.node) {
            Node::Fn { name, .. }
            | Node::Struct { name, .. }
            | Node::Enum { name, .. }
            | Node::Trait { name, .. }
            | Node::Effect { name, .. }
            | Node::ComptimeLet { name, .. } => name,
            node => unreachable!("{node:?} declares no name"),
        }
    }
}
