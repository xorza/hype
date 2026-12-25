//! That a `with` answers only for what is made under it. A value keeps the implementation that made
//! it, so a call under a `with` may ask one from outside: a function that does so declares the
//! effect. The regions say where a value comes from. A closure is judged with its writer, who
//! answers for what the closure captures and for what its `fn` type says it is given of the writer's.
//! What whoever calls the closure chooses, the type of the closure declares.

use alloc::vec::Vec;

use collections::{BitSet, IndexMap, index};
use syntax::NodeId;

use crate::borrowck::Borrowck;
use crate::borrowck::regions::RegionId;
use crate::mir::lower::Root;
use crate::mir::{Callee, Local, Mir, Operand, Place, Point, Rvalue, Statement, Terminator};
use crate::program::Program;
use crate::program::def::DefId;
use crate::program::effect_holds::EffectHolds;
use crate::program::error::SemaError;
use crate::program::error::effect_error::EffectError;
use crate::program::package::Symbol;
use crate::program::ty::{FnTy, TyId, TyKind};

/// What each closure of a body asks of what it did not make, by the closure.
pub(crate) type ClosureAsks = IndexMap<DefId, Vec<Asked>>;

/// A call of a closure's that may ask an implementation of `effect` which the closure did not make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Asked {
    effect: DefId,
    of: AskedOf,
    /// The call.
    node: NodeId,
}

/// Where a value that a body did not make comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AskedOf {
    /// A closure captured it: the position of its region among those of the closure's type.
    Captured(u32),
    /// A parameter of this name: the position among the regions of all of them, of a closure those a
    /// call writes.
    Given { position: u32, name: Symbol },
    /// It is of a type parameter's type, so it is a caller's, wherever the body found it.
    Param,
}

/// A call of the body that asks an implementation, through what is of `regions`, or of a type
/// parameter's type.
#[derive(Debug)]
struct Ask {
    effect: DefId,
    node: NodeId,
    regions: Vec<RegionId>,
    of_param: bool,
}

/// What a body did not make that may ask one effect.
struct Outside {
    effect: DefId,
    /// Each region such a value has where the body is given it.
    origins: Vec<(RegionId, AskedOf)>,
    /// The locals of a type that holds what may ask it: a value goes through no other.
    holders: BitSet<Local>,
}

/// A closure where it is made, or taken as a `fn`.
#[derive(Debug, Clone, Copy)]
enum ClosureAt {
    Made(Place),
    Taken(Place),
}

impl Borrowck<'_> {
    /// Holds each call the body makes under a `with` to ask no implementation from outside of it,
    /// where the body does not declare the effect. What a closure asks is kept in `closures`, for the
    /// body it is written in, which is checked after it.
    pub(super) fn check_withs(&mut self, closures: &mut ClosureAsks, errors: &mut Vec<SemaError>) {
        let mut asks = self.calls_asking();
        self.closures_asking(closures, &mut asks, errors);
        let mut outside: Vec<Outside> = Vec::new();
        let mut found: Vec<Asked> = Vec::new();
        for ask in asks {
            let nth = outside.iter().position(|of| of.effect == ask.effect);
            let nth = nth.unwrap_or_else(|| {
                outside.push(self.outside(ask.effect));
                outside.len() - 1
            });
            let declares = self.declares(ask.effect);
            for of in self.askers(&ask, &outside[nth]) {
                if declares && matches!(of, AskedOf::Given { .. }) {
                    continue;
                }
                let Ask { effect, node, .. } = ask;
                let asked = Asked { effect, of, node };
                if !found.contains(&asked) {
                    found.push(asked);
                }
            }
        }
        match self.body.root {
            Root::Closure(_) => {
                let program = self.program;
                let TyKind::Closure(closure) = program.types[self.closure_ty()] else {
                    unreachable!("a closure is given one of its type");
                };
                if !found.is_empty() {
                    closures.insert(closure.def, found);
                }
            }
            Root::Function { .. } => {
                // One call is told once, by the first of what it asks that has a name.
                let mut told: Vec<(DefId, NodeId)> = Vec::new();
                for Asked { effect, of, node } in found {
                    if told.contains(&(effect, node)) {
                        continue;
                    }
                    told.push((effect, node));
                    let name = match of {
                        AskedOf::Given { name, .. } => Some(name),
                        AskedOf::Param => None,
                        AskedOf::Captured(_) => unreachable!("a function captures nothing"),
                    };
                    errors.push(SemaError::Effect(EffectError::AskedOutside {
                        effect,
                        name,
                        user: self.body.def,
                        at: self.location(node),
                    }));
                }
            }
        }
    }

    /// The type of the closure the body is of.
    fn closure_ty(&self) -> TyId {
        let ty = self.mir.locals[Mir::param(0)].ty;
        match self.program.types[ty] {
            TyKind::Ref { pointee, .. } => pointee,
            _ => ty,
        }
    }

    /// Whether the body declares the effect: a function by its `uses`, a closure by that of its `fn`
    /// type.
    fn declares(&self, effect: DefId) -> bool {
        let mut effects = self.program.effects[self.body.signature.effects].iter();
        effects.any(|used| used.def == effect)
    }

    /// Whether the body may ask any implementation of the effect. The type of a closure says so of
    /// what the closure is given alone: for what it captured its writer answers.
    fn is_free(&self, effect: DefId) -> bool {
        matches!(self.body.root, Root::Function { .. }) && self.declares(effect)
    }

    /// The calls of the body itself that may ask an effect it does not declare.
    fn calls_asking(&mut self) -> Vec<Ask> {
        let (program, mir) = (self.program, self.mir);
        let mut asks = Vec::new();
        for block in mir.blocks.ids() {
            let Terminator::Call { callee, args, .. } = mir.blocks[block].terminator else {
                continue;
            };
            let args = mir.operands(args);
            let mut asked = Vec::new();
            // What a function is passed for its effects, after the arguments written, is in force.
            let given = match callee {
                Callee::Item { def, .. } => {
                    if let Some(effect) = program.operation_of(def) {
                        // An implementation declares no effect, so it asks nothing it is given.
                        asked.push(effect);
                        0..1
                    } else {
                        let signature = program.signature(def);
                        let effects = program.effects[signature.effects].iter();
                        asked.extend(effects.map(|used| used.def));
                        0..program.written_count(signature)
                    }
                }
                Callee::Fn(fn_ty) => {
                    let params = program.types.lists[fn_ty.params].iter();
                    asked.extend(params.filter_map(|&ty| program.effect_of_pair(ty)));
                    1..1 + program.fn_written_count(fn_ty.params)
                }
                Callee::Instance(_) | Callee::Virtual { .. } => {
                    unreachable!("a body is checked as it is lowered")
                }
            };
            asked.retain(|&effect| !self.is_free(effect) && program.is_shared_effect(effect));
            let at = mir.end_of(block);
            for effect in asked {
                let holds = EffectHolds::new(program, effect, self.body.def);
                let mut ask = Ask {
                    effect,
                    node: mir.blocks[block].node,
                    regions: Vec::new(),
                    of_param: false,
                };
                for &arg in &args[index::to_usize(given.start)..index::to_usize(given.end)] {
                    let Some((ty, regions)) = self.operand(arg, at) else {
                        continue;
                    };
                    for hold in holds.of(ty) {
                        match hold.region {
                            None => ask.of_param = true,
                            Some(region) if hold.is_own() => {
                                ask.regions.push(self.regions.nth(regions, region));
                            }
                            Some(_) => {}
                        }
                    }
                }
                if ask.of_param || !ask.regions.is_empty() {
                    asks.push(ask);
                }
            }
        }
        asks
    }

    /// Adds what the closures written in the body ask of it, each where it is made and where it is
    /// taken as a `fn`. What whoever calls one gives it is reported here.
    fn closures_asking(
        &mut self,
        closures: &ClosureAsks,
        asks: &mut Vec<Ask>,
        errors: &mut Vec<SemaError>,
    ) {
        if closures.is_empty() {
            return;
        }
        let (program, mir) = (self.program, self.mir);
        for block in mir.blocks.ids() {
            for (statement, &each) in (0..).zip(mir.statements(block)) {
                let (ty, closure) = match each {
                    Statement::Assign(place, Rvalue::Aggregate { ty, .. }) => {
                        (ty, ClosureAt::Made(place))
                    }
                    Statement::Assign(
                        place,
                        Rvalue::Erase {
                            operand: Operand::Copy(from) | Operand::Move(from),
                            ..
                        },
                    ) => (
                        program.pointee(mir.place_ty(program, from)),
                        ClosureAt::Taken(place),
                    ),
                    Statement::Assign(place, Rvalue::Own { place: from, .. }) => {
                        (mir.place_ty(program, from), ClosureAt::Taken(place))
                    }
                    _ => continue,
                };
                let TyKind::Closure(closure_ty) = program.types[ty] else {
                    continue;
                };
                let Some(asked) = closures.get(&closure_ty.def) else {
                    continue;
                };
                let at = Point { block, statement };
                for &asked in asked {
                    self.closure_asking(asked, closure, at, asks, errors);
                }
            }
        }
    }

    /// Adds what a closure at `at` has the body answer for of what it `asked`.
    fn closure_asking(
        &mut self,
        Asked { effect, of, node }: Asked,
        closure: ClosureAt,
        at: Point,
        asks: &mut Vec<Ask>,
        errors: &mut Vec<SemaError>,
    ) {
        let mut ask = Ask {
            effect,
            node,
            regions: Vec::new(),
            of_param: false,
        };
        match (of, closure) {
            (AskedOf::Param, _) => ask.of_param = true,
            (AskedOf::Captured(position), ClosureAt::Made(place)) => {
                let (_, regions) = self.place(place, at);
                ask.regions.push(self.regions.nth(regions, position));
            }
            (AskedOf::Given { position, name }, ClosureAt::Taken(place)) => {
                if let Some(given) = self.given_to_closure(place, position, at) {
                    ask.regions = given;
                } else {
                    let error = SemaError::Effect(EffectError::AskedOfCaller {
                        effect,
                        name,
                        at: self.location(node),
                    });
                    // One closure may be taken as a `fn` twice.
                    if !errors.contains(&error) {
                        errors.push(error);
                    }
                }
            }
            (AskedOf::Captured(_), ClosureAt::Taken(_))
            | (AskedOf::Given { .. }, ClosureAt::Made(_)) => {}
        }
        if !self.is_free(effect) {
            asks.push(ask);
        }
    }

    /// The regions of the body that what a closure is given at `position` among the regions of its
    /// parameters has, where the closure is taken as the `fn` in `place`: of each argument, where the
    /// body calls it itself, and else of the type an argument put in for a parameter of the `fn`'s
    /// receiver brought. `None` where whoever calls it chooses.
    fn given_to_closure(
        &mut self,
        place: Place,
        position: u32,
        at: Point,
    ) -> Option<Vec<RegionId>> {
        let (program, mir) = (self.program, self.mir);
        let mut given = Vec::new();
        let mut is_called = false;
        for block in mir.blocks.ids() {
            let Terminator::Call {
                callee: Callee::Fn(fn_ty),
                args,
                ..
            } = mir.blocks[block].terminator
            else {
                continue;
            };
            let args = mir.operands(args);
            if args[0] != Operand::Copy(place) && args[0] != Operand::Move(place) {
                continue;
            }
            is_called = true;
            let at = mir.end_of(block);
            let (nth, position) = Self::param_of(program, fn_ty, position);
            if let Some((_, regions)) = self.operand(args[1 + nth], at) {
                given.push(self.regions.nth(regions, position));
            }
        }
        if is_called {
            return Some(given);
        }
        let taken = program.fn_regions(mir.place_ty(program, place));
        let taken = taken.expect("a closure is taken as a `fn`");
        let mut params = program.positions[taken.fn_ty.given_params].iter();
        let nth = params.position(|&given| given == position)?;
        let before = program.positions[taken.fn_ty.given].len() + nth;
        let (_, regions) = self.place(place, at);
        given.push(
            self.regions
                .nth(regions, taken.start + 1 + index::from_usize(before)),
        );
        Some(given)
    }

    /// The parameter of a `fn` that the region at `position` among those of all of them is of, and
    /// the region's position among the parameter's.
    fn param_of(program: &Program, fn_ty: FnTy, mut position: u32) -> (usize, u32) {
        for (nth, &param) in program.types.lists[fn_ty.params].iter().enumerate() {
            let count = program.region_count(param);
            if position < count {
                return (nth, position);
            }
            position -= count;
        }
        unreachable!("a region of a parameter")
    }

    /// Each value of `outside` that `ask` may ask: those with a name first.
    fn askers(&self, ask: &Ask, outside: &Outside) -> Vec<AskedOf> {
        let mut found = Vec::new();
        if !ask.regions.is_empty() {
            let is_passed = |local| outside.holders.contains(local);
            let sources = self.regions.sources(ask.regions.iter().copied(), is_passed);
            let origins = outside.origins.iter();
            let reached = origins.filter(|&&(region, _)| sources.contains(region));
            found.extend(reached.map(|&(_, of)| of));
        }
        if ask.of_param {
            found.push(AskedOf::Param);
        }
        found
    }

    /// What of the body's parameters, of what it captured and of its values of a type parameter's
    /// type may ask `effect`.
    fn outside(&mut self, effect: DefId) -> Outside {
        let (program, mir) = (self.program, self.mir);
        let holds = EffectHolds::new(program, effect, self.body.def);
        let mut origins = Vec::new();
        let is_closure = matches!(self.body.root, Root::Closure(_));
        // The regions of a closure's parameters are counted without what it captured.
        let mut before = 0;
        for param in (0..mir.param_count).map(Mir::param) {
            let regions = self.regions.of_local(param);
            if is_closure && param == Mir::param(0) {
                let own = regions.len() - program.region_count(self.closure_ty());
                for hold in holds.of(self.closure_ty()) {
                    if let Some(region) = hold.region {
                        let of = hold.of.map_or(AskedOf::Param, AskedOf::Captured);
                        origins.push((self.regions.nth(regions, own + region), of));
                    }
                }
                continue;
            }
            for hold in holds.of(mir.locals[param].ty) {
                if let Some(region) = hold.region {
                    let of = hold.of.map_or(AskedOf::Param, |of| {
                        let name = mir.locals[param].name;
                        let name = name.expect("a parameter is a binding the source declares");
                        AskedOf::Given {
                            position: before + of,
                            name: name.text(),
                        }
                    });
                    origins.push((self.regions.nth(regions, region), of));
                }
            }
            before += regions.len();
        }
        // What a value of a type parameter's type is lent as, gives or is hidden behind.
        let mut of_param: Vec<RegionId> = Vec::new();
        let is_param = |ty| holds.of(ty).iter().any(|hold| hold.region.is_none());
        for loan in &self.loans {
            if is_param(mir.place_ty(program, loan.place)) {
                of_param.push(loan.region);
            }
        }
        let params = self.lent.iter().chain(&self.taken);
        of_param.extend(params.map(|&(_, region)| region));
        for regions in self.hidden_params() {
            of_param.extend(self.regions.iter(regions));
        }
        origins.extend(of_param.into_iter().map(|region| (region, AskedOf::Param)));

        let mut holders = BitSet::new(mir.locals.len());
        for local in mir.locals.ids() {
            if !holds.of(mir.locals[local].ty).is_empty() {
                holders.insert(local);
            }
        }
        Outside {
            effect,
            origins,
            holders,
        }
    }
}
