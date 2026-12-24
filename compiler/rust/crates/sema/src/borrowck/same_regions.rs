//! Which references of a call's generic arguments are one: those an impl it goes by has one
//! parameter for. `v.put(&x)` by an `impl[X] Put[X] for V[X]` holds `x` to what `v` refers to, as
//! [Rust](https://rustc-dev-guide.rust-lang.org/variance.html) does, where a trait's arguments are
//! invariant. Refused: an error at such an impl, as `impl[K] KeyOf[K] for K` is one.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use collections::{IndexMap, index};

use crate::borrowck::regions::RegionId;
use crate::mir::{Callee, Mir, Operand, Rvalue, Statement, Terminator};
use crate::program::Program;
use crate::program::adt_region::DeclaredRegion;
use crate::program::assoc_regions::ArgRegions;
use crate::program::def::DefId;
use crate::program::instance::Instance;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, ArgsId, TyId, TyKind};

/// What the impls that the bounds of a call are met by say of the regions of its generic
/// arguments, which are counted from 0, one argument's after another's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Same {
    /// Each region that is one with a region before it, and the first of those.
    pub(super) joined: Vec<Joined>,
    /// A bound that writes a reference, which stands for any, and is met for one alone.
    pub(super) narrow: Option<TraitRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Joined {
    pub(super) region: RegionId,
    pub(super) first: RegionId,
}

/// What each call and each `dyn` of the bodies read so far goes by.
#[derive(Debug, Default)]
pub(crate) struct SameRegions {
    /// By the function and its generic arguments.
    calls: IndexMap<Instance, Same>,
    /// By the type of the value and the `dyn` it is made.
    erased: IndexMap<Erased, Same>,
}

/// A value of the type `from` hidden behind `to`, a `dyn` or a `fn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Erased {
    pub(super) from: TyId,
    pub(super) to: TyId,
}

/// A trait asked of types, each with its regions.
struct Goal {
    trait_ref: TraitRef,
    args: Vec<ArgRegions<RegionId>>,
}

/// The regions that one call's goals speak of, in classes of those that are one.
#[derive(Default)]
struct Classes {
    /// One before each region that it is one with, or itself.
    before: Vec<RegionId>,
    /// Each region of a reference that a bound writes, with that bound.
    any: Vec<(RegionId, TraitRef)>,
}

impl Same {
    /// The region that one at a position is one with, itself where none before it is.
    pub(super) fn first(&self, region: RegionId) -> RegionId {
        let joined = self.joined.iter().find(|joined| joined.region == region);
        joined.map_or(region, |joined| joined.first)
    }
}

impl SameRegions {
    /// Finds what the calls and the `dyn`s of a body of the function `def` go by, and what a
    /// caller of `declared`, by which it knows that function, does.
    pub(crate) fn read(&mut self, program: &mut Program, mir: &Mir, declared: Option<Instance>) {
        if let Some(declared) = declared {
            self.read_call(program, declared);
        }
        for block in mir.blocks.ids() {
            if let Terminator::Call {
                callee: Callee::Item { def, args },
                ..
            } = mir.blocks[block].terminator
            {
                self.read_call(program, Instance { def, args });
            }
            for &statement in mir.statements(block) {
                if let Some(erased) = Erased::by(program, mir, statement)
                    && let TyKind::Dyn(dyn_ty) = program.types[erased.to]
                    && self.erased.get(&erased).is_none()
                {
                    let trait_ref = program.dyn_trait_ref(erased.from, dyn_ty);
                    let mut classes = Classes::default();
                    let args = classes.args(program, trait_ref.args);
                    let own = classes.before.len();
                    let same = classes.solve(program, own, vec![Goal { trait_ref, args }]);
                    self.erased.insert(erased, same);
                }
            }
        }
    }

    fn read_call(&mut self, program: &mut Program, callee: Instance) {
        if program.types.args[callee.args].is_empty() || self.calls.get(&callee).is_some() {
            return;
        }
        let mut classes = Classes::default();
        let args = classes.args(program, callee.args);
        let own = classes.before.len();
        let mut goals = Vec::new();
        let bounds = program.bounds[callee.def].clone();
        classes.goals(program, bounds, callee.args, &args, &mut goals);
        // An operation states no bound of its implementation, its one argument.
        if let Some(def) = program.operation_of(callee.def) {
            let trait_ref = TraitRef {
                def,
                args: callee.args,
            };
            goals.push(Goal { trait_ref, args });
        }
        let same = classes.solve(program, own, goals);
        self.calls.insert(callee, same);
    }

    /// What a call of `def` with the generic arguments `args` goes by.
    pub(super) fn of_call(&self, def: DefId, args: ArgsId) -> &Same {
        let same = self.calls.get(&Instance { def, args });
        same.expect("each call of a body is read before its borrows are checked")
    }

    /// What a value hidden behind a `dyn` goes by: `None` of a `fn`.
    pub(super) fn of_erased(&self, erased: Erased) -> Option<&Same> {
        self.erased.get(&erased)
    }
}

impl Erased {
    /// What a statement hides behind a `dyn` or a `fn`.
    pub(super) fn by(program: &Program, mir: &Mir, statement: Statement) -> Option<Self> {
        match statement {
            Statement::Assign(
                _,
                Rvalue::Erase {
                    operand: Operand::Copy(place) | Operand::Move(place),
                    ty,
                },
            ) => Some(Self {
                from: program.pointee(mir.place_ty(program, place)),
                to: ty,
            }),
            _ => None,
        }
    }
}

impl Classes {
    /// How many goals one call may come to: past it, every region is one, which holds a call to
    /// more than it needs and never to less.
    const GOALS_MAX: u32 = 1024;

    fn add(&mut self) -> RegionId {
        let region = RegionId::new(index::from_usize(self.before.len()));
        self.before.push(region);
        region
    }

    fn first(&self, mut region: RegionId) -> RegionId {
        while self.before[index::to_usize(region.index())] != region {
            region = self.before[index::to_usize(region.index())];
        }
        region
    }

    fn join(&mut self, a: RegionId, b: RegionId) {
        let (a, b) = (self.first(a), self.first(b));
        self.before[index::to_usize(a.max(b).index())] = a.min(b);
    }

    /// Generic arguments, each region of theirs one of its own.
    fn args(&mut self, program: &Program, args: ArgsId) -> Vec<ArgRegions<RegionId>> {
        let args = program.types.args[args].iter();
        args.map(|&arg| {
            let count = match arg {
                Arg::Ty(ty) => program.region_count(ty),
                Arg::Value(_) => 0,
            };
            let regions = (0..count).map(|_| self.add()).collect();
            ArgRegions::new(arg, regions)
        })
        .collect()
    }

    /// Adds each of `bounds`, with `args` put in for the parameters, whose regions `env` has.
    fn goals(
        &mut self,
        program: &mut Program,
        bounds: Range<u32>,
        args: ArgsId,
        env: &[ArgRegions<RegionId>],
        goals: &mut Vec<Goal>,
    ) {
        for nth in bounds {
            let declared = program.predicates[index::to_usize(nth)].trait_ref;
            let trait_ref = TraitRef {
                def: declared.def,
                args: program.subst_args(declared.args, args),
            };
            let pairs = program.types.args[declared.args]
                .iter()
                .zip(&program.types.args[trait_ref.args]);
            let args = pairs.map(|(&declared, &arg)| {
                let regions = match (declared, arg) {
                    (Arg::Ty(declared), Arg::Ty(ty)) => {
                        self.of_bound(program, declared, ty, env, trait_ref)
                    }
                    _ => Vec::new(),
                };
                ArgRegions::new(arg, regions)
            });
            let args = args.collect();
            goals.push(Goal { trait_ref, args });
        }
    }

    /// The regions of `ty`, which a bound writes as `declared`: those of the arguments `env`, and
    /// one of its own for each reference written.
    fn of_bound(
        &mut self,
        program: &Program,
        declared: TyId,
        ty: TyId,
        env: &[ArgRegions<RegionId>],
        bound: TraitRef,
    ) -> Vec<RegionId> {
        let mut regions = Vec::new();
        program.declared_regions(declared, ty, &mut |region, count| match region {
            DeclaredRegion::Param(param) => {
                regions.extend_from_slice(&env[index::to_usize(param)].regions);
            }
            DeclaredRegion::Written { .. } => {
                for _ in 0..count {
                    let any = self.add();
                    self.any.push((any, bound));
                    regions.push(any);
                }
            }
            // One that may be of several is taken for each.
            DeclaredRegion::Assoc { declared, ty } => {
                let first = index::from_usize(regions.len());
                regions.extend((0..count).map(|_| self.add()));
                let mut found = Vec::new();
                declared.regions(program, ty, env, first, &mut found);
                for of in found {
                    self.join(regions[index::to_usize(of.position)], of.region);
                }
            }
            DeclaredRegion::Inferred => unreachable!("a bound is declared"),
        });
        regions
    }

    /// Joins what the impl that meets each goal has one parameter for, and what the impl's own
    /// bounds come to, and says so of the first `own` regions.
    fn solve(mut self, program: &mut Program, own: usize, mut goals: Vec<Goal>) -> Same {
        let mut left = Self::GOALS_MAX;
        while let Some(Goal { trait_ref, args }) = goals.pop() {
            if left == 0 {
                for region in 1..self.before.len() {
                    let region = RegionId::new(index::from_usize(region));
                    self.join(RegionId::new(0), region);
                }
                break;
            }
            left -= 1;
            if args.iter().all(|arg| arg.regions.is_empty()) {
                continue;
            }
            let target: Vec<Arg> = args.iter().map(|given| given.arg).collect();
            // A bound of the body's own function has no impl, and a body is told of no region of
            // its parameters.
            let Some((block, bindings)) = program.match_impl(trait_ref.def, &target) else {
                continue;
            };
            let header = program.impls[block].header();
            let header = header.expect("an impl that is found has its header read");
            let mut env: Vec<Option<Vec<RegionId>>> = vec![None; bindings.len()];
            for (&declared, given) in program.types.args[header.args].iter().zip(&args) {
                let (Arg::Ty(declared), Arg::Ty(ty)) = (declared, given.arg) else {
                    continue;
                };
                let mut next = 0;
                program.declared_regions(declared, ty, &mut |region, count| {
                    let end = next + index::to_usize(count);
                    if let DeclaredRegion::Param(param) = region {
                        let here = &given.regions[next..end];
                        match &mut env[index::to_usize(param)] {
                            Some(first) => {
                                for (&first, &here) in first.iter().zip(here) {
                                    self.join(first, here);
                                }
                            }
                            none => *none = Some(here.to_vec()),
                        }
                    }
                    next = end;
                });
            }
            let env = bindings.iter().zip(env);
            let env: Vec<ArgRegions<RegionId>> = env
                .map(|(&arg, regions)| ArgRegions::new(arg, regions.unwrap_or_default()))
                .collect();
            let bindings = program.types.args.intern(&bindings);
            let bounds = program.impl_bounds[block].clone();
            self.goals(program, bounds, bindings, &env, &mut goals);
        }
        let mut sizes = vec![0_u32; self.before.len()];
        let mut joined = Vec::new();
        for region in 0..self.before.len() {
            let id = RegionId::new(index::from_usize(region));
            let first = self.first(id);
            sizes[index::to_usize(first.index())] += 1;
            if region < own && first != id {
                joined.push(Joined { region: id, first });
            }
        }
        let is_held = |region| sizes[index::to_usize(self.first(region).index())] > 1;
        let narrow = self.any.iter().find(|&&(region, _)| is_held(region));
        Same {
            joined,
            narrow: narrow.map(|&(_, bound)| bound),
        }
    }
}
