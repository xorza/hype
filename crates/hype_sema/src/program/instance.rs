use hype_collections::Id;
use hype_source::Location;

use crate::program::def::DefId;
use crate::program::ty::ArgsId;

pub type InstanceId = Id<Instance>;

/// A function with an argument for each of its generic parameters: what runs and what is
/// compiled. A function with none is one instance, of no arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Instance {
    pub def: DefId,
    pub args: ArgsId,
}

/// The call an instance of a generic function was first reached by: the instance it is
/// written in, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caller {
    pub(crate) instance: InstanceId,
    pub(crate) at: Location,
}
