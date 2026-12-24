//! Which references of a call's generic arguments are one: those an impl it goes by has one
//! parameter for. `v.put(&x)` by an `impl[X] Put[X] for V[X]` holds `x` to what `v` refers to, as
//! [Rust](https://rustc-dev-guide.rust-lang.org/variance.html) does, where a trait's arguments are
//! invariant. Refused: an error at such an impl, as `impl[K] KeyOf[K] for K` is one.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use collections::{IndexMap, index};
use source::Location;

use crate::borrowck::regions::RegionId;
use crate::mir::{Callee, Mir, Operand, Rvalue, Statement, Terminator};
use crate::program::Program;
use crate::program::adt_region::DeclaredRegion;
use crate::program::assoc_regions::ArgRegions;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::trait_error::TraitError;
use crate::program::instance::Instance;
use crate::program::solve::UnmetWhy;
use crate::program::trait_ref::{BoundedAssoc, TraitRef};
use crate::program::ty::{Arg, ArgsId, DynTy, TyId, TyKind};

/// What the impls that the bounds of a call are met by say of the regions of its generic
/// arguments, which are counted from 0, one argument's after another's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Same {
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

/// A trait asked of types, or held by them, each with its regions.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Goal<R> {
    trait_ref: TraitRef,
    args: Vec<ArgRegions<R>>,
}

/// A region of a bound's that no region of the parameters it is asked with is.
enum Unnamed<'a, R> {
    /// Of a reference that the bound writes.
    Any(TraitRef),
    /// The region at `position` of the type `ty`, which an impl gives for the associated type
    /// `item` in its own words: of every one of `of`, or of constant data where it has none.
    Every {
        item: DefId,
        ty: TyId,
        position: u32,
        of: &'a [R],
    },
}

/// Where a bound that writes a reference, and is met for one alone, is told of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Told {
    /// Where the bound is asked.
    Here,
    /// At what the impl gives for an associated type: whoever goes by the impl is not told again.
    AtImpl,
}

/// A goal to go through.
struct Asked {
    goal: Goal<RegionId>,
    told: Told,
}

impl<R: Copy> Goal<R> {
    /// The bound `declared`, with `args` put in for the parameters, whose regions `env` has, and
    /// `unnamed` for each region that is none of theirs.
    fn of_bound(
        program: &mut Program,
        declared: TraitRef,
        args: ArgsId,
        env: &[ArgRegions<R>],
        mut unnamed: impl FnMut(Unnamed<'_, R>) -> R,
    ) -> Self {
        let trait_ref = TraitRef {
            def: declared.def,
            args: program.subst_args(declared.args, args),
        };
        let pairs = program.types.args[declared.args]
            .iter()
            .zip(&program.types.args[trait_ref.args]);
        let args = pairs.map(|(&declared, &arg)| {
            let mut regions = Vec::new();
            if let (Arg::Ty(declared), Arg::Ty(ty)) = (declared, arg) {
                program.declared_regions(declared, ty, &mut |region, count| match region {
                    DeclaredRegion::Param(param) => {
                        regions.extend_from_slice(&env[index::to_usize(param)].regions);
                    }
                    DeclaredRegion::Written { .. } => {
                        regions.extend((0..count).map(|_| unnamed(Unnamed::Any(trait_ref))));
                    }
                    DeclaredRegion::Assoc { declared, ty } => {
                        let mut found = Vec::new();
                        declared.regions(program, ty, env, 0, &mut found);
                        for position in 0..count {
                            let of = found.iter().filter(|of| of.position == position);
                            let of: Vec<R> = of.filter_map(|of| of.region).collect();
                            regions.push(match *of {
                                [region] => region,
                                _ => unnamed(Unnamed::Every {
                                    item: declared.item,
                                    ty,
                                    position,
                                    of: &of,
                                }),
                            });
                        }
                    }
                    DeclaredRegion::Inferred => unreachable!("a bound is declared"),
                });
            }
            ArgRegions::new(arg, regions)
        });
        let args = args.collect();
        Self { trait_ref, args }
    }
}

/// The regions that one call's goals speak of, in classes of those that are one.
#[derive(Default)]
struct Classes {
    /// One before each region that it is one with, or itself.
    before: Vec<RegionId>,
    /// Each region of a reference that a bound writes.
    any: Vec<AnyRegion>,
    every: Vec<EveryRegion>,
    /// Each bound asked so far, with no region for a reference that it writes: one asked again says
    /// nothing new, and an associated type may be bounded by its own trait.
    asked: Vec<(Goal<Option<RegionId>>, Told)>,
}

struct AnyRegion {
    region: RegionId,
    bound: TraitRef,
    told: Told,
}

/// A region of a type that an impl gives, where the impl's header writes several that it may be, or
/// none: once a bound holds it to another, each of those is that one.
struct EveryRegion {
    region: RegionId,
    item: DefId,
    ty: TyId,
    position: u32,
    /// Sorted, and none of another such region.
    of: Vec<RegionId>,
}

impl Same {
    /// The region that one at a position is one with, itself where none before it is.
    pub(super) fn first(&self, region: RegionId) -> RegionId {
        let joined = self.joined.iter().find(|joined| joined.region == region);
        joined.map_or(region, |joined| joined.first)
    }

    /// What `ty`, which an impl with the header `header` gives for an associated type, goes by where
    /// it is held to `bound`, one of the trait's of that type.
    pub(crate) fn of_assoc(
        program: &mut Program,
        header: TraitRef,
        ty: TyId,
        bound: TraitRef,
    ) -> Self {
        let mut classes = Classes::default();
        let env = classes.args(program, header.args);
        let mut goal = classes.goal(program, bound, Told::Here, header.args, &env);
        // What the impl gives is found by the header's types where they are known, and it may be of
        // the impl's own parameters: the type is put in as it is written.
        let mut args = program.types.args[goal.trait_ref.args].to_vec();
        args[0] = Arg::Ty(ty);
        goal.trait_ref.args = program.types.args.intern(&args);
        goal.args[0] = classes.arg(program, args[0]);
        let told = Told::Here;
        classes.solve(program, 0, vec![Asked { goal, told }])
    }

    /// The error of a bound that writes a reference and is met for one alone, asked at `at`.
    pub(crate) fn error(&self, at: Location, bound_at: Option<Location>) -> Option<SemaError> {
        self.narrow.map(|goal| {
            SemaError::Trait(TraitError::Unmet {
                goal,
                at,
                bound_at,
                chain_start: 0,
                chain_end: 0,
                why: UnmetWhy::Narrow,
            })
        })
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
                    let goal = Goal { trait_ref, args };
                    let told = Told::Here;
                    let same = classes.solve(program, own, vec![Asked { goal, told }]);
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
        classes.goals(program, bounds, Told::Here, callee.args, &args, &mut goals);
        // An operation states no bound of its implementation, its one argument.
        if let Some(def) = program.operation_of(callee.def) {
            let trait_ref = TraitRef {
                def,
                args: callee.args,
            };
            goals.push(Asked {
                goal: Goal { trait_ref, args },
                told: Told::Here,
            });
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
        args.map(|&arg| self.arg(program, arg)).collect()
    }

    fn arg(&mut self, program: &Program, arg: Arg) -> ArgRegions<RegionId> {
        let count = match arg {
            Arg::Ty(ty) => program.region_count(ty),
            Arg::Value(_) => 0,
        };
        ArgRegions::new(arg, (0..count).map(|_| self.add()).collect())
    }

    /// The bound `declared`, with `args` put in for the parameters, whose regions `env` has.
    fn goal(
        &mut self,
        program: &mut Program,
        declared: TraitRef,
        told: Told,
        args: ArgsId,
        env: &[ArgRegions<RegionId>],
    ) -> Goal<RegionId> {
        Goal::of_bound(program, declared, args, env, |unnamed| match unnamed {
            Unnamed::Any(bound) => {
                let region = self.add();
                self.any.push(AnyRegion {
                    region,
                    bound,
                    told,
                });
                region
            }
            Unnamed::Every {
                item,
                ty,
                position,
                of,
            } => self.every(item, ty, position, of),
        })
    }

    /// Adds each of `bounds` that was not asked yet, as [`goal`](Self::goal) has it.
    fn goals(
        &mut self,
        program: &mut Program,
        bounds: Range<u32>,
        told: Told,
        args: ArgsId,
        env: &[ArgRegions<RegionId>],
        goals: &mut Vec<Asked>,
    ) {
        for nth in bounds {
            let declared = program.predicates[index::to_usize(nth)].trait_ref;
            let any_count = self.any.len();
            let goal = self.goal(program, declared, told, args, env);
            let written = &self.any[any_count..];
            let args = goal.args.iter().map(|arg| {
                let regions = arg.regions.iter().map(|&region| {
                    let is_written = written.iter().any(|any| any.region == region);
                    (!is_written).then_some(region)
                });
                ArgRegions::new(arg.arg, regions.collect())
            });
            let args = args.collect();
            let trait_ref = goal.trait_ref;
            let asked = (Goal { trait_ref, args }, told);
            if self.asked.contains(&asked) {
                self.any.truncate(any_count);
                continue;
            }
            self.asked.push(asked);
            goals.push(Asked { goal, told });
        }
    }

    /// The region of an [`Unnamed::Every`]: one for a position of what an impl gives, whichever
    /// bound asks.
    fn every(&mut self, item: DefId, ty: TyId, position: u32, of: &[RegionId]) -> RegionId {
        let mut whole = Vec::new();
        for &region in of {
            match self.every.iter().find(|every| every.region == region) {
                Some(every) => whole.extend_from_slice(&every.of),
                None => whole.push(region),
            }
        }
        whole.sort_unstable();
        whole.dedup();
        if let [region] = *whole {
            return region;
        }
        let known = self.every.iter().find(|every| {
            (every.item, every.ty, every.position) == (item, ty, position) && every.of == whole
        });
        if let Some(known) = known {
            return known.region;
        }
        let region = self.add();
        self.every.push(EveryRegion {
            region,
            item,
            ty,
            position,
            of: whole,
        });
        region
    }

    /// Whether a region is one with another.
    fn is_held(&self, region: RegionId) -> bool {
        let first = self.first(region);
        let mut others = (0..self.before.len()).map(|nth| RegionId::new(index::from_usize(nth)));
        others.any(|other| other != region && self.first(other) == first)
    }

    /// Joins each region that an impl's header writes with one that it may be, where a bound holds
    /// that one to another. One of constant data is held to none but what a bound writes, which is
    /// told at the impl.
    fn join_every(&mut self) {
        loop {
            let mut is_changed = false;
            for nth in 0..self.every.len() {
                let region = self.every[nth].region;
                if !self.is_held(region) {
                    continue;
                }
                for of in 0..self.every[nth].of.len() {
                    let of = self.every[nth].of[of];
                    if self.first(of) != self.first(region) {
                        self.join(of, region);
                        is_changed = true;
                    }
                }
            }
            if !is_changed {
                return;
            }
        }
    }

    /// Joins the regions of `goal`, asked of the `dyn` that is its `Self`, with those that the
    /// `dyn`'s trait, or one it builds on, has there: whether the `dyn` is of the trait asked, and so
    /// needs no impl. A reference that a trait writes of one it builds on stands for any.
    fn join_dyn(&mut self, program: &mut Program, dyn_ty: DynTy, goal: &Goal<RegionId>) -> bool {
        let own = &goal.args[0];
        let Arg::Ty(ty) = own.arg else {
            unreachable!("a trait's `Self` is a type");
        };
        let trait_ref = program.dyn_trait_ref(ty, dyn_ty);
        // After the `dyn`'s own region.
        let mut next = 1;
        let mut args = vec![ArgRegions::new(
            own.arg,
            own.regions.iter().copied().map(Some).collect(),
        )];
        for &arg in &program.types.args[dyn_ty.args] {
            let count = match arg {
                Arg::Ty(ty) => index::to_usize(program.region_count(ty)),
                Arg::Value(_) => 0,
            };
            let regions = &own.regions[next..next + count];
            next += count;
            args.push(ArgRegions::new(
                arg,
                regions.iter().copied().map(Some).collect(),
            ));
        }
        let mut held = vec![Goal { trait_ref, args }];
        let mut is_of = false;
        for nth in 0..Program::SUPERTRAITS_MAX {
            let Some(next) = held.get(nth).cloned() else {
                break;
            };
            if next.trait_ref == goal.trait_ref {
                is_of = true;
                for (held, asked) in next.args.iter().zip(&goal.args) {
                    for (&held, &asked) in held.regions.iter().zip(&asked.regions) {
                        if let Some(held) = held {
                            self.join(held, asked);
                        }
                    }
                }
            }
            for bound in program.bounds[next.trait_ref.def].clone() {
                let declared = program.predicates[index::to_usize(bound)].trait_ref;
                if !program.is_self(program.self_arg(declared)) {
                    continue;
                }
                let args = next.trait_ref.args;
                let built_on = Goal::of_bound(program, declared, args, &next.args, |_| None);
                if !held.contains(&built_on) {
                    held.push(built_on);
                }
            }
        }
        is_of
    }

    /// Joins what the impl that meets each goal has one parameter for, and what the bounds of the
    /// impl, of its trait and of the trait's associated types come to, and says so of the first `own`
    /// regions.
    fn solve(mut self, program: &mut Program, own: usize, mut goals: Vec<Asked>) -> Same {
        let mut left = Self::GOALS_MAX;
        while let Some(Asked { goal, told }) = goals.pop() {
            if left == 0 {
                for region in 1..self.before.len() {
                    let region = RegionId::new(index::from_usize(region));
                    self.join(RegionId::new(0), region);
                }
                break;
            }
            left -= 1;
            if goal.args.iter().all(|arg| arg.regions.is_empty()) {
                continue;
            }
            if let TyKind::Dyn(dyn_ty) = program.types[program.self_arg(goal.trait_ref)]
                && self.join_dyn(program, dyn_ty, &goal)
            {
                continue;
            }
            let Goal { trait_ref, args } = goal;
            let target: Vec<Arg> = args.iter().map(|given| given.arg).collect();
            // A bound of the body's own function has no impl, and a body is told of no region of
            // its parameters.
            let Some((block, bindings)) = program.match_impl(trait_ref.def, &target) else {
                continue;
            };
            // What the trait asks of its `Self` and of its arguments, those it builds on among them.
            let bounds = program.bounds[trait_ref.def].clone();
            self.goals(program, bounds, told, trait_ref.args, &args, &mut goals);
            for nth in 0..program.bounded_assocs.len() {
                let BoundedAssoc { trait_def, item } = program.bounded_assocs[nth];
                if trait_def == trait_ref.def {
                    let (bounds, told) = (program.own_assoc_bounds(item), Told::AtImpl);
                    self.goals(program, bounds, told, trait_ref.args, &args, &mut goals);
                }
            }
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
            self.goals(program, bounds, told, bindings, &env, &mut goals);
        }
        self.join_every();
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
        let mut asked_here = self.any.iter().filter(|any| any.told == Told::Here);
        let narrow = asked_here.find(|any| is_held(any.region));
        Same {
            joined,
            narrow: narrow.map(|any| any.bound),
        }
    }
}
