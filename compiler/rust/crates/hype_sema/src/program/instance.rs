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

/// A default of a trait that an impl with no generic parameters takes: the trait's function,
/// the impl's arguments for the trait's parameters, and where the impl's header is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DefaultTaken {
    pub(crate) item: DefId,
    pub(crate) args: ArgsId,
    pub(crate) at: Location,
}

/// What an instance of a generic function was first reached by: a call, with the instance it is
/// written in, or with none the header of an impl that takes the function as a default, `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caller {
    pub(crate) instance: Option<InstanceId>,
    pub(crate) at: Location,
}
