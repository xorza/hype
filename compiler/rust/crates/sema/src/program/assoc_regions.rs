//! What the regions of an associated type's value are of: those of the type an impl gives it,
//! found through the impl, where a signature names `I.Item` alone.

use alloc::vec::Vec;
use core::ops::Range;

use collections::index;

use crate::program::Program;
use crate::program::adt_region::DeclaredRegion;
use crate::program::def::Parent;
use crate::program::lazy::Lazy;
use crate::program::ty::{Arg, AssocTy, TyId, TyKind};
use crate::value::Value;

/// A generic argument with the regions of the type it is, each an `R` to who asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArgRegions<R> {
    pub(crate) arg: Arg,
    pub(crate) regions: Vec<R>,
    /// Those of the body's own type parameters the type holds, which are of no reference it
    /// writes.
    pub(crate) lent: Vec<R>,
}

/// A region at a position of a type's, and one it is of: `None` where an impl gives the type as
/// one of no value's, `type Item = &Str` in an `impl Iterator for Digits`, whose references are to
/// the program's constant data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OfRegion<R> {
    pub(crate) position: u32,
    pub(crate) region: Option<R>,
}

impl<R> ArgRegions<R> {
    /// An argument as itself, whatever a body hides in it.
    pub(crate) const fn new(arg: Arg, regions: Vec<R>) -> Self {
        Self {
            arg,
            regions,
            lent: Vec::new(),
        }
    }
}

impl<R: Copy> OfRegion<R> {
    /// Adds to `found` that each of `positions` is of every one of `regions`.
    fn of_each(positions: Range<u32>, regions: &[R], found: &mut Vec<Self>) {
        for position in positions {
            if regions.is_empty() {
                found.push(Self {
                    position,
                    region: None,
                });
            }
            found.extend(regions.iter().map(|&region| Self {
                position,
                region: Some(region),
            }));
        }
    }
}

impl OfRegion<u32> {
    /// What the regions `regions`, by their positions among those of a type, are of where those of
    /// the type are of `whole`.
    pub(crate) fn through(regions: &[Self], whole: &[Self]) -> Vec<Self> {
        let mut found = Vec::new();
        for of in regions {
            match of.region {
                Some(nth) => found.extend(whole.iter().filter(|whole| whole.position == nth).map(
                    |whole| Self {
                        position: of.position,
                        ..*whole
                    },
                )),
                None => found.push(*of),
            }
        }
        found
    }
}

impl AssocTy {
    /// How many impls an associated type is found through, each one's given by the next: past
    /// it, a region is of everything it could be.
    const DEPTH_MAX: u32 = 32;

    /// What each region of `ty`, the type this one is for the arguments `env` of the parameters
    /// in scope, is of, to `found`, the positions counted from `first`: of the regions of an
    /// argument where the impl gives the argument, and of each one the impl's header writes
    /// where the impl writes a reference, or of none where the header writes none.
    pub(crate) fn regions<R: Copy>(
        self,
        program: &Program,
        ty: TyId,
        env: &[ArgRegions<R>],
        first: u32,
        found: &mut Vec<OfRegion<R>>,
    ) {
        self.regions_at(program, ty, env, first, 0, found);
    }

    fn regions_at<R: Copy>(
        self,
        program: &Program,
        ty: TyId,
        env: &[ArgRegions<R>],
        first: u32,
        depth: u32,
        found: &mut Vec<OfRegion<R>>,
    ) {
        let count = program.region_count(ty);
        if count == 0 {
            return;
        }
        if depth < Self::DEPTH_MAX
            && let Some((value, args, written)) = self.through_impl(program, env)
        {
            let mut next = first;
            program.declared_regions(value, ty, &mut |region, count| {
                match region {
                    DeclaredRegion::Param(param) => {
                        let regions = &args[index::to_usize(param)].regions;
                        found.extend((next..next + count).zip(regions).map(
                            |(position, &region)| OfRegion {
                                position,
                                region: Some(region),
                            },
                        ));
                    }
                    DeclaredRegion::Written { .. } => {
                        OfRegion::of_each(next..next + count, &written, found);
                    }
                    DeclaredRegion::Assoc { declared, ty } => {
                        declared.regions_at(program, ty, &args, next, depth + 1, found);
                    }
                    DeclaredRegion::Inferred => unreachable!("an impl's type is declared"),
                }
                next += count;
            });
            return;
        }
        let every = env.iter().flat_map(|arg| &arg.regions);
        let every: Vec<R> = every.copied().collect();
        OfRegion::of_each(first..first + count, &every, found);
    }

    /// What the impl gives this type, the impl's arguments with their regions, and the regions
    /// its header writes: `None` where the arguments name no impl, as a `dyn`'s.
    fn through_impl<R: Copy>(
        self,
        program: &Program,
        env: &[ArgRegions<R>],
    ) -> Option<(TyId, Vec<ArgRegions<R>>, Vec<R>)> {
        let Parent::Trait(trait_def) = program.defs[self.item].parent else {
            unreachable!("an associated type is a trait's");
        };
        let mut given: Vec<&ArgRegions<R>> = Vec::new();
        for &arg in &program.types.args[self.args] {
            let param = match arg {
                Arg::Ty(ty) => match program.types[ty] {
                    TyKind::Param(param) => param.index,
                    _ => return None,
                },
                Arg::Value(value) => match program.types.values[value] {
                    Value::Param { index, .. } => index,
                    _ => return None,
                },
            };
            given.push(&env[index::to_usize(param)]);
        }
        let target: Vec<Arg> = given.iter().map(|given| given.arg).collect();
        let (block, bindings) = program.match_impl(trait_def, &target)?;
        let name = program.defs[self.item].name;
        let item = program.impl_items.get(&(block, name))?;
        let Lazy::Done(Ok(value)) = *program.assoc_values.get(item)? else {
            return None;
        };
        let mut args: Vec<ArgRegions<R>> = bindings
            .into_iter()
            .map(|arg| ArgRegions::new(arg, Vec::new()))
            .collect();
        let mut written = Vec::new();
        let header = program.impls[block].header()?;
        for (&declared, given) in program.types.args[header.args].iter().zip(given) {
            let (Arg::Ty(declared), Arg::Ty(ty)) = (declared, given.arg) else {
                continue;
            };
            let mut next = 0;
            program.declared_regions(declared, ty, &mut |region, count| {
                let end = next + index::to_usize(count);
                let run = &given.regions[next..end];
                match region {
                    DeclaredRegion::Param(param) => {
                        let slot = &mut args[index::to_usize(param)].regions;
                        slot.clear();
                        slot.extend_from_slice(run);
                    }
                    DeclaredRegion::Written { .. } => written.extend_from_slice(run),
                    DeclaredRegion::Assoc { .. } | DeclaredRegion::Inferred => {
                        unreachable!("an impl's header holds no associated type")
                    }
                }
                next = end;
            });
        }
        Some((value, args, written))
    }
}
