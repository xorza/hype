use alloc::vec::Vec;
use core::mem;

use source::Location;

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::trait_ref::BoundsOf;
use crate::program::ty::ArgsId;
use crate::resolve::Resolver;
use crate::value::ValueId;

/// A struct or an enum named with its arguments, which are to meet the bounds it states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NamedType {
    pub(crate) def: DefId,
    pub(crate) args: ArgsId,
    /// What names it, whose own bounds its parameters have: `None` where none are in scope.
    pub(crate) of: Option<BoundsOf>,
    pub(crate) at: Location,
}

impl Program {
    /// Holds the types named before one of the values their arguments name could be computed, each
    /// of whose are now among `known`, to the bounds they state.
    pub(crate) fn hold_named(&mut self, known: &[ValueId]) {
        let mut held = Vec::new();
        let mut kept = Vec::new();
        for named in mem::take(&mut self.named_types) {
            let mut values = Vec::new();
            for &arg in &self.types.args[named.args] {
                self.types.values_named(arg, &mut values);
            }
            let is_known = values.iter().all(|value| known.contains(value));
            if is_known { &mut held } else { &mut kept }.push(named);
        }
        self.named_types = kept;
        for named in held {
            let args = self.subst_args(named.args, Self::NO_ARGS);
            let module = self.defs[named.def].module;
            Resolver::new(self, module).hold_elsewhere(NamedType { args, ..named });
        }
    }
}
