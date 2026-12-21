use crate::program::ty::{TyId, TysId};

/// What a function's declaration states of its types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Signature {
    pub(crate) params: TysId,
    pub(crate) ret: TyId,
}
