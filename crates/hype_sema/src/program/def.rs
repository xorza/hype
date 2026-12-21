use hype_collections::Id;
use hype_syntax::{Ast, Node, NodeId, TokenId, Visibility};

use crate::program::impl_block::ImplId;
use crate::program::module::ModuleId;
use crate::program::package::Symbol;

pub type DefId = Id<Def>;

/// An item a module declares under a name, or a function of an `impl` block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Def {
    pub(crate) kind: DefKind,
    pub(crate) name: Symbol,
    pub(crate) module: ModuleId,
    /// The item in the tree of the module's file.
    pub(crate) node: NodeId,
    pub(crate) visibility: Visibility,
    /// The `impl` block it is declared in: of a function of a type.
    pub(crate) impl_block: Option<ImplId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DefKind {
    Fn,
    ExternFn,
    Struct,
    Enum,
    Trait,
    Effect,
    /// A `comptime` binding, of a module or of a body, or the condition of a `comptime if`,
    /// which has no name: a value the program computes as it is compiled. One of a body is
    /// declared where the check meets it, as rustc gives an anonymous constant its own
    /// [`DefId`](https://rustc-dev-guide.rust-lang.org/hir.html#identifiers-in-the-hir).
    Comptime,
}

impl Def {
    /// Where the item's name is written, in `ast`, the tree of its module's file: for the
    /// condition of a `comptime if`, its `comptime`.
    pub(crate) fn name_token(&self, ast: &Ast) -> TokenId {
        match ast.node(self.node) {
            Node::Comptime { .. } => ast.token_range(self.node).0,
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
