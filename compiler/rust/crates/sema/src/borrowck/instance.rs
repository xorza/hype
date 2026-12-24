//! What the signature a caller knows a function by states of the regions of a body that sees more:
//! one of an impl, whose trait has a parameter or an associated type where the body has a reference,
//! and one instance of a function that reflects. Each region of a type parameter's is of the
//! argument, as a call holds it.

use alloc::vec::Vec;

use collections::{BitSet, index};

use crate::borrowck::regions::{Region, RegionId, Regions};
use crate::borrowck::{Body, Borrowck};
use crate::mir::{LocalId, Mir};
use crate::program::Program;
use crate::program::adt_region::{DeclaredRegion, Variance};
use crate::program::assoc_regions::{ArgRegions, OfRegion};
use crate::program::instance::Instance;
use crate::program::lazy::Lazy;
use crate::program::ty::Arg;

/// A region of the signature, and the one of a parameter's argument it is held to: the
/// argument's are counted from 0, one parameter's after another's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    region: RegionId,
    of: RegionId,
}

impl Body {
    /// What a caller knows the body's function by: the trait's where it is of an impl, or else the
    /// one it is an instance of. A closure's own signature, and a comptime value's, declares no
    /// parameter.
    pub(super) fn declared(self, program: &Program) -> Option<Instance> {
        if program.signatures[self.def] != Lazy::Done(Ok(self.signature)) {
            return None;
        }
        let of_trait = program.trait_fns.get(&self.def).copied();
        of_trait.or_else(|| program.specialized(self.def))
    }
}

impl Borrowck<'_> {
    /// What the region at a position of the result's is by the signature a caller knows, where that
    /// states no parameter for it: of a type parameter's argument or of an associated type.
    pub(super) fn param_region(&self, position: u32) -> Option<DeclaredRegion> {
        let Instance { def, .. } = self.body.declared(self.program)?;
        let ret = self.program.signature(def).ret;
        let mut next = 0;
        let mut found = None;
        self.program
            .declared_regions(ret, self.body.signature.ret, &mut |region, count| {
                let is_of = (next..next + count).contains(&position);
                if is_of && !matches!(region, DeclaredRegion::Written { .. }) {
                    found = Some(region);
                }
                next += count;
            });
        found
    }

    /// Adds that each region of a parameter that is of a type parameter's argument outlives
    /// every other one of the same: a call holds the first to outlive the argument's, and the
    /// argument's to outlive the second, as [`relate_declared`](Self::relate_declared) does, and
    /// those of two parameters that the bounds make [one](crate::borrowck::same_regions).
    pub(super) fn known_by_params(&self, known: &mut [BitSet<Region>]) {
        let (program, mir) = (self.program, self.mir);
        let Some(Instance { def, args }) = self.body.declared(program) else {
            return;
        };
        if program.types.args[args].is_empty() {
            return;
        }
        let same = self.same.of_call(def, args);
        let signature = program.signature(def);
        let mut next = 0;
        let groups: Vec<ArgRegions<RegionId>> = program.types.args[args]
            .iter()
            .map(|&arg| {
                let count = match arg {
                    Arg::Ty(ty) => program.region_count(ty),
                    Arg::Value(_) => 0,
                };
                let regions = (next..next + count).map(RegionId::new).collect();
                next += count;
                ArgRegions::new(arg, regions)
            })
            .collect();
        let mut handed = Vec::new();
        program.handed_params(signature.params, &mut handed);
        let (mut longs, mut shorts) = (Vec::new(), Vec::new());
        let params = program.types.lists[signature.params].iter();
        let locals = (0..=mir.param_count).map(LocalId::new);
        for (local, &declared) in locals.zip([&signature.ret].into_iter().chain(params)) {
            let is_result = local == Mir::RESULT;
            let (ty, regions) = (mir.locals[local].ty, self.regions.of_local(local));
            let mut variances = Vec::new();
            program.region_variances(ty, Variance::Covariant, &mut |variance| {
                variances.push(variance);
            });
            let mut found: Vec<OfRegion<RegionId>> = Vec::new();
            let mut position = 0;
            program.declared_regions(declared, ty, &mut |region, count| {
                match region {
                    DeclaredRegion::Param(param) => {
                        let own = &groups[index::to_usize(param)].regions;
                        let each = (position..position + count).zip(own);
                        found.extend(each.map(|(position, &region)| OfRegion {
                            position,
                            region: Some(region),
                        }));
                    }
                    DeclaredRegion::Assoc { declared, ty } => {
                        declared.regions(program, ty, &groups, position, &mut found);
                    }
                    DeclaredRegion::Inferred => unreachable!("a signature is declared"),
                    DeclaredRegion::Written { hides } => {
                        for position in position..position + count {
                            let variance = variances[index::to_usize(position)];
                            if !hides || !is_result && variance != Variance::Invariant {
                                continue;
                            }
                            for (param, group) in (0..).zip(&groups) {
                                if is_result || handed.contains(&param) {
                                    shorts.extend(group.regions.iter().map(|&of| Held {
                                        region: self.regions.nth(regions, position),
                                        of: same.first(of),
                                    }));
                                }
                            }
                        }
                    }
                }
                position += count;
            });
            for OfRegion { position, region } in found {
                let Some(region) = region else {
                    // A caller gives no other for it.
                    if !is_result {
                        let long = self.regions.nth(regions, position);
                        known[index::to_usize(long.index())].insert(Regions::CONSTANT);
                    }
                    continue;
                };
                let held = Held {
                    region: self.regions.nth(regions, position),
                    of: same.first(region),
                };
                if is_result {
                    shorts.push(held);
                } else {
                    longs.push(held);
                    if variances[index::to_usize(position)] == Variance::Invariant {
                        shorts.push(held);
                    }
                }
            }
        }
        for long in &longs {
            for short in shorts.iter().filter(|short| short.of == long.of) {
                known[index::to_usize(long.region.index())].insert(short.region);
            }
        }
    }
}
