use alloc::vec::Vec;
use core::mem;

use collections::{IndexMap, ListPool, SideTable, Table};
use source::Location;
use syntax::{NodeId, TokenId};

use crate::check::Use;
use crate::check::infer::InferTable;
use crate::hir::{Binding, Capture, ClosureBody, Expr, ExprId, Hir, Pat, PatId};
use crate::program::def::DefId;
use crate::program::ty::{ArgsId, DynTy, ThreadMarks, TyId};
use crate::resolve::MarkedArg;

/// What is known of the body being checked, which ends as it does.
#[derive(Debug, Default)]
pub(super) struct BodyTables {
    /// The function, or the comptime value, whose body is being checked.
    pub(super) function: Option<DefId>,
    pub(super) exprs: Table<Expr>,
    pub(super) tys: SideTable<Expr, TyId>,
    /// Where each expression is written, in the tree of the function's file.
    pub(super) nodes: SideTable<Expr, NodeId>,
    pub(super) lists: ListPool<Expr>,
    pub(super) bindings: Table<Binding>,
    /// Where each binding's name is written, by the binding's index.
    pub(super) binding_tokens: Vec<TokenId>,
    pub(super) pats: Table<Pat>,
    pub(super) pat_tys: SideTable<Pat, TyId>,
    pub(super) pat_nodes: SideTable<Pat, NodeId>,
    pub(super) pat_lists: ListPool<Pat>,
    /// How many patterns of a loop's variant, `v(a)`, the body has so far.
    pub(super) loop_variants: u32,
    /// The `let`s with a pattern, the `match`es and the patterns of `is` of the body,
    /// held to what they match once every literal has its value.
    pub(super) matched: Vec<Matched>,
    pub(super) infer: InferTable,
    /// The generic arguments of the body that were left to infer.
    pub(super) inferred: Vec<Inferred>,
    /// The type arguments of the body that a parameter's marks are asked of once each is
    /// known: each inferred one, and one a method takes from its receiver.
    pub(super) held: Vec<MarkedArg>,
    /// What was asked of a type of the body that a later statement may state.
    pub(super) asked: Vec<Asked>,
    /// The types taken as one that an argument not known yet decides.
    pub(super) put_off: Vec<PutOff>,
    /// The bounds of the body's calls.
    pub(super) obligations: Vec<Obligation>,
    /// The values hidden behind a `dyn`.
    pub(super) hidings: Vec<Hiding>,
    /// The values taken as ones that go to another thread.
    pub(super) crossings: Vec<Crossing>,
    /// The calls of the body that the compiler wrote to lend what a place leads to. One the program
    /// wrote is in none, and stays what it is.
    pub(super) lendings: IndexMap<ExprId, Lending>,
    /// How many turns the `comptime for` loops of the body are unrolled to so far.
    pub(super) turn_count: u32,
    /// The closures of the body, in the order written.
    pub(super) closures: Vec<ClosureBody>,
    /// What each closure of the body captures, each one's a run.
    pub(super) captures: Vec<Capture>,
    /// The closures of the body, which end as it does.
    pub(super) closure_defs: Vec<DefId>,
}

impl BodyTables {
    /// The body as its `Hir`, whose tables these are no more: `root` is its value.
    pub(super) fn take_hir(&mut self, param_count: u32, root: ExprId) -> Hir {
        Hir {
            exprs: mem::take(&mut self.exprs),
            tys: mem::take(&mut self.tys),
            nodes: mem::take(&mut self.nodes),
            lists: mem::take(&mut self.lists),
            bindings: mem::take(&mut self.bindings),
            pats: mem::take(&mut self.pats),
            pat_tys: mem::take(&mut self.pat_tys),
            pat_nodes: mem::take(&mut self.pat_nodes),
            pat_lists: mem::take(&mut self.pat_lists),
            param_count,
            root,
            closures: mem::take(&mut self.closures),
            captures: mem::take(&mut self.captures),
        }
    }
}

/// What patterns are held to what they match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Matched {
    /// A `let`, whose pattern matches every value.
    Let(ExprId),
    /// A `match`, whose arms cover every value. Those from `looped` on, after an arm of a loop's
    /// variant, may each be left with none, by the type.
    Match { expr: ExprId, looped: Option<usize> },
    /// An `is`, whose pattern leaves some value out, but for one of a loop's variant, which may
    /// be the only one of its type.
    Is { expr: ExprId, is_of_loop: bool },
    /// A pattern that matches every value of its type: a loop's, under `Some`.
    Pat(PatId),
}

/// Generic arguments of `def` left to infer where they are written at `node`: each is
/// stated by the end of the body, or reported.
#[derive(Debug, Clone, Copy)]
pub(super) struct Inferred {
    pub(super) def: DefId,
    pub(super) args: ArgsId,
    pub(super) node: NodeId,
}

/// What was done with a value whose type, `ty`, had an argument no statement before it states,
/// taken to be allowed: asked again once the body's types are known.
#[derive(Debug, Clone, Copy)]
pub(super) struct Asked {
    pub(super) ty: TyId,
    pub(super) at: Location,
    pub(super) what: Question,
}

/// Two types taken as one at `at`, of which one is or holds an associated type of an argument that no
/// statement before states: compared again once the body's types are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PutOff {
    pub(super) found: TyId,
    pub(super) expected: TyId,
    pub(super) at: Location,
}

/// What a type is asked where a value of it is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Question {
    Allowed(Use),
    /// Whether the place this expression moves is copied: the move is the place then.
    Moved(ExprId),
    /// Whether it is no value, as a statement's is.
    Discarded,
    /// Whether this value, which the function returns, is wrapped in the `Some` or the `Ok` of what
    /// it returns: `into`, taken to be it, is what is returned.
    Returned {
        value: ExprId,
        into: ExprId,
    },
    /// Whether this error, which a `?` of the body returns, is of the type of the function's: where
    /// it is not, `into`, taken to be it, is what `From.from` makes of it.
    Converted {
        error: ExprId,
        into: ExprId,
    },
}

/// What a call the compiler wrote lends, as shared until the place is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lending {
    /// What `Index.index` gives of what is indexed.
    Index,
    /// The value of a `Box`.
    Box,
}

/// A bound of a function called, the `bound` of the program's `predicates`, which its
/// arguments `args` at `node` are held to once the body's types are known.
#[derive(Debug, Clone, Copy)]
pub(super) struct Obligation {
    pub(super) bound: u32,
    pub(super) callee: DefId,
    pub(super) args: ArgsId,
    pub(super) node: NodeId,
}

/// A value of the type `ty` taken at `node` as a `dyn`, whose trait it is held to implement once
/// the body's types are known.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hiding {
    pub(super) ty: TyId,
    pub(super) dyn_ty: DynTy,
    pub(super) node: NodeId,
}

/// A value of the type `ty` taken at `node` as one of a `fn` or a `dyn` that says `threads`,
/// which it is held to once the body's types are known.
#[derive(Debug, Clone, Copy)]
pub(super) struct Crossing {
    pub(super) ty: TyId,
    pub(super) threads: ThreadMarks,
    pub(super) node: NodeId,
}
