use collections::Id;
use syntax::{Ast, Node, NodeId, TokenId, Visibility};

use crate::program::impl_block::ImplId;
use crate::program::module::ModuleId;
use crate::program::package::Symbol;

pub type DefId = Id<Def>;

/// An item a module declares under a name, or an item of a trait or of an `impl` block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Def {
    pub(crate) kind: DefKind,
    pub(crate) name: Symbol,
    pub(crate) module: ModuleId,
    /// The item in the tree of the module's file.
    pub(crate) node: NodeId,
    pub(crate) visibility: Visibility,
    pub(crate) parent: Parent,
}

/// What an item is declared in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parent {
    /// Its module, under its name.
    Module,
    /// An `impl` block: a function of a type, or an item of an impl of a trait.
    Impl(ImplId),
    /// A trait, `def`: a method, with its body where it has a default, or an associated type.
    Trait(DefId),
    /// A struct: the default of one of its fields.
    Struct(DefId),
    /// The body of the function `def`: a closure written in it.
    Body(DefId),
}

impl Parent {
    /// The `impl` block it is, where it is one.
    pub(crate) const fn block(self) -> Option<ImplId> {
        match self {
            Self::Impl(block) => Some(block),
            Self::Module | Self::Trait(_) | Self::Struct(_) | Self::Body(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DefKind {
    Fn,
    ExternFn,
    Struct,
    Enum,
    Trait,
    /// `type Output`, of a trait, or `type Output = Tile`, of an impl of one.
    AssocType,
    Effect,
    /// A `comptime` binding, of a module or of a body, the default of a field, a marker of the
    /// program's own, or the condition of an `@when` or a `comptime if` or the arm a `comptime match` picks, which have no name: a
    /// value the program computes as it is compiled. One of a body is
    /// declared where the check meets it, as rustc gives an anonymous constant its own
    /// [`DefId`](https://rustc-dev-guide.rust-lang.org/hir.html#identifiers-in-the-hir).
    Comptime,
    /// A `comptime` binding of a module that names a type: `comptime TyId = Id[TyKind]`.
    TypeName,
    /// A closure, the function a body writes in itself, declared where the check meets it
    /// as a body's comptime value is. Its name is `{closure#N}`, the closures of its body
    /// counted from 0.
    Closure,
}

impl Def {
    /// Where the item's name is written, in `ast`, the tree of its module's file: for the
    /// condition of a `comptime if` and for a `comptime match`, the `comptime`, for a marker its value, for an `@when` its condition, and for a
    /// closure, which a function named as a value is one of, where it starts.
    pub(crate) fn name_token(&self, ast: &Ast) -> TokenId {
        if self.kind == DefKind::Closure {
            return ast.token_range(self.node).0;
        }
        match ast.node(self.node) {
            Node::Comptime { .. } | Node::If { .. } => ast.token_range(self.node).0,
            Node::Fn { name, .. }
            | Node::Test { name, .. }
            | Node::Struct { name, .. }
            | Node::Enum { name, .. }
            | Node::Trait { name, .. }
            | Node::Effect { name, .. }
            | Node::ComptimeLet { name, .. }
            | Node::Labeled { name, .. }
            | Node::AssocType { name, .. } => name,
            Node::FieldDecl { name, .. } => ast.token_range(name).0,
            Node::Attribute { value: named } | Node::When { condition: named } => {
                ast.token_range(named).0
            }
            node => unreachable!("{node:?} declares no name"),
        }
    }
}
