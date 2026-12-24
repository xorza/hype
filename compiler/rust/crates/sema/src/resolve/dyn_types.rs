//! Whether a `dyn` a program writes is of a trait that has one.

use alloc::vec::Vec;

use source::Location;

use crate::program::def::{DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::error::trait_error::TraitError;
use crate::program::ty::DynTy;
use crate::resolve::Resolver;

/// A `dyn` of a trait a program writes, at `at`, whose trait's functions may not be read yet: one
/// takes the `dyn` itself, as a node's next does.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DynWritten {
    pub(super) ty: DynTy,
    pub(super) at: Location,
}

impl Resolver<'_> {
    /// Reports each `dyn` written since there were `start` of them whose trait has a function no
    /// table holds. Those before are of a signature being read, which the functions of its trait
    /// may wait on.
    pub(crate) fn refuse_dyns(&mut self, start: usize) {
        while self.program.dyns_written.len() > start {
            let Some(DynWritten { ty, at }) = self.program.dyns_written.pop() else {
                return;
            };
            if !self.program.dyn_refusals.contains_key(&ty.def) {
                for held in self.program.dyn_traits(ty) {
                    let functions: Vec<DefId> = self
                        .program
                        .trait_items
                        .iter()
                        .filter(|&(&(owner, _), &item)| {
                            owner == held.def && self.program.defs[item].kind == DefKind::Fn
                        })
                        .map(|(_, &item)| item)
                        .collect();
                    for function in functions {
                        // One with an error is reported, and is no obstacle.
                        let _signature = self.signature(function);
                    }
                }
            }
            if let Some((function, why)) = self.program.dyn_refusal(ty) {
                self.error(SemaError::Trait(TraitError::NotDynCompatible {
                    dyn_def: ty.def,
                    function,
                    why,
                    at,
                }));
            }
        }
    }
}
