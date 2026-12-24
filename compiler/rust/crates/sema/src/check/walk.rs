use alloc::vec::Vec;
use core::ops::Range;

use syntax::NodeId;

use crate::check::closure::ClosureFrame;
use crate::check::effects::InForce;
use crate::check::pattern::{OrFrame, OrName, PatName};
use crate::hir::{ExprId, PatId};
use crate::program::ty::{Arg, TupleField, TyId};

/// What the check of a body is in the middle of, the innermost last: what stands around the place
/// being checked, and the lists being built. Nothing between two bodies.
#[derive(Debug, Default)]
pub(super) struct Walk {
    /// The expressions of the lists being built, the innermost last.
    pub(super) stack: Vec<ExprId>,
    /// Which fields the struct values being built have set, the innermost last.
    pub(super) set_fields: Vec<bool>,
    /// The call whose arguments are being checked, the innermost.
    pub(super) called: Option<Called>,
    /// The patterns of the lists being built, the innermost last.
    pub(super) pat_stack: Vec<PatId>,
    /// The pattern of each field of the struct, variant and tuple patterns being built, the
    /// innermost last: a run of the fields of each.
    pub(super) pat_slots: Vec<Option<PatId>>,
    /// The names the pattern being checked binds.
    pub(super) pat_names: Vec<PatName>,
    /// The `A | B` patterns being checked, the innermost last.
    pub(super) or_frames: Vec<OrFrame>,
    /// The names the first sides of `or_frames` bind.
    pub(super) or_names: Vec<OrName>,
    /// The sides of the `A | B` patterns being checked, each one's a run.
    pub(super) side_nodes: Vec<NodeId>,
    /// The fields of a tuple being built.
    pub(super) tuple_fields: Vec<TupleField>,
    /// The number literals of the statement being checked.
    pub(super) literals: Vec<Literal>,
    /// The operands of `-` in the statement being checked whose type is not stated yet.
    pub(super) negations: Vec<ExprId>,
    /// The arguments of the types being resolved, the innermost last.
    pub(super) arg_stack: Vec<Arg>,
    /// The bindings of the arm whose guard is being checked, by position, for each guard around
    /// the place being checked: a guard reads them alone.
    pub(super) guards: Vec<Range<u32>>,
    /// How many `unsafe` blocks are around the place being checked.
    pub(super) unsafe_depth: u32,
    /// The effects that may be used at the place being checked, the innermost last.
    pub(super) in_force: Vec<InForce>,
    /// The closure whose body is being checked.
    pub(super) closure_frames: Vec<ClosureFrame>,
    /// The condition of a `comptime if` or an `@when` that is being computed.
    pub(super) condition: Option<NodeId>,
}

impl Walk {
    /// Whether it is in the middle of nothing.
    pub(super) const fn is_empty(&self) -> bool {
        self.unsafe_depth == 0
            && self.stack.is_empty()
            && self.set_fields.is_empty()
            && self.pat_stack.is_empty()
            && self.pat_slots.is_empty()
            && self.pat_names.is_empty()
            && self.or_frames.is_empty()
            && self.or_names.is_empty()
            && self.side_nodes.is_empty()
            && self.tuple_fields.is_empty()
            && self.literals.is_empty()
            && self.negations.is_empty()
            && self.arg_stack.is_empty()
            && self.guards.is_empty()
            && self.in_force.is_empty()
            && self.closure_frames.is_empty()
    }
}

/// A call whose arguments are being checked: the type `ty` of its result, as the function declares
/// it with its parameters inferred, and what the place it is written in takes, `expected`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Called {
    pub(super) ty: TyId,
    pub(super) expected: TyId,
}

/// A number literal whose value is read at the end of its statement, when its type is known.
#[derive(Debug, Clone, Copy)]
pub(super) struct Literal {
    pub(super) expr: ExprId,
    /// The literal's own node, where `expr` is written as `-` before it.
    pub(super) node: NodeId,
    pub(super) is_negative: bool,
}
