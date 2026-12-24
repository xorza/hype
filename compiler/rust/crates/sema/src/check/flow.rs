use alloc::vec::Vec;

use crate::program::ty::TyId;

/// What a closure's body has of its own, apart from the body it is written in.
#[derive(Debug)]
pub(super) struct Flow {
    /// What the function, or the closure of it being checked, returns: `None` in a `comptime` value,
    /// which no function is around.
    pub(super) ret: Option<TyId>,
    /// The loops around the place being checked, the innermost last.
    pub(super) loops: Vec<LoopFrame>,
    /// How many loops were around the deferred call being checked, where one is: a jump
    /// leaves no deferred call.
    pub(super) defer_loops: Option<usize>,
}

impl Flow {
    pub(super) const fn new(ret: Option<TyId>) -> Self {
        Self {
            ret,
            loops: Vec::new(),
            defer_loops: None,
        }
    }
}

/// A loop around the place being checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoopFrame {
    /// One that runs, and whether a `break` leaves it.
    Runs { has_break: bool },
    /// A `comptime for`, which is no loop as the program runs.
    Unrolled,
}
