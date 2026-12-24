use alloc::vec;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use crate::program::Program;
use crate::program::def::{DefId, Parent};
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::ImplId;
use crate::program::instance::Instance;
use crate::program::lang::LangItem;
use crate::program::lang_operator::LangOperator;
use crate::program::lazy::Lazy;
use crate::program::ownership::CopyRule;
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{
    Arg, ArgsId, AssocTy, Closing, ClosureTy, DynTy, FnTy, Sizing, ThreadTrait, TyId, TyKind,
};
use crate::program::types::NODES_MAX;
use crate::value::{Value, ValueId};
use collections::{IndexMap, index};
use syntax::{IntType, Mutability};

/// What gives a type a trait: an impl with its arguments, a bound of the body being read,
/// the language, as `Copy` or `Ord` of a number, or a `dyn`, which implements its trait and
/// every trait that trait builds on through its table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Impl { block: ImplId, args: ArgsId },
    Bound,
    Builtin,
    Dyn(DynTy),
}

/// What a call runs, as [`Program::instance_of`] finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Called {
    Instance(Instance),
    /// The function in the slot of the table that the second word of the call's first
    /// argument, a reference to a `dyn`, names.
    Virtual {
        slot: u32,
    },
}

/// A trait a type does not have: `goal`, which the steps of `chain` asked for in turn, the
/// outermost first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unmet {
    pub(crate) goal: TraitRef,
    pub(crate) chain: Vec<Step>,
    pub(crate) why: UnmetWhy,
}

/// What asked for a trait on the way from the goal of a search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// An impl, by its bounds.
    Impl(ImplId),
    /// A field of the struct or the enum `owner`, at `field` of `Program::fields`, which is
    /// `Send` or `Sync` as its fields are.
    Field { owner: DefId, field: u32 },
    /// What the closure `closure` captures as `name`.
    Captured { closure: DefId, name: Symbol },
    /// An effect made for sharing, whose implementation is `Sync`.
    Shared(DefId),
}

/// The impls an associated type has led through, each stating it as one of another type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AssocWalk {
    depth: u32,
    /// Whether it led further than [`Program::SOLVE_DEPTH_MAX`], and is being left.
    is_endless: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnmetWhy {
    /// Nothing gives the type the trait.
    Absent,
    /// The search went past its depth bound.
    TooDeep,
    /// The search came to types of more than [`NODES_MAX`] nodes.
    TooLarge,
    /// The type is a closure that uses the effect, which is not made for sharing.
    Uses(DefId),
    /// A bound writes a reference, which stands for any, and the type's impl holds it to one that the
    /// type has.
    Narrow,
    /// The type is a derived struct whose fields are not known, as an argument is a parameter still.
    Open,
    /// The impl's header is the type, but a parameter of the impl is given a must-close type and is
    /// not marked to take one.
    MustClose,
}

/// One search for what gives a type a trait.
struct Search {
    env: Range<u32>,
    chain: Vec<Step>,
    /// Each goal that holds, found once however many ways lead to it: one that does not ends the
    /// search. One of `Send` or `Sync` is here as soon as it is asked, as a type that holds itself is
    /// so unless something else in it is not, like rustc's
    /// [auto traits](https://rustc-dev-guide.rust-lang.org/traits/resolution.html).
    held: IndexMap<TraitRef, ()>,
}

impl Search {
    /// How many steps of a search past one of its bounds are told: they go round.
    const TOLD_MAX: usize = 8;

    fn unmet(&self, goal: TraitRef, why: UnmetWhy) -> Unmet {
        let mut chain = self.chain.clone();
        if matches!(why, UnmetWhy::TooDeep | UnmetWhy::TooLarge) {
            chain.truncate(Self::TOLD_MAX);
        }
        Unmet { goal, chain, why }
    }
}

/// What a type that is `Send` or `Sync` by what it holds asks: `which` of a type `ty`, by the
/// step `step` where an error tells of one.
struct Part {
    step: Option<Step>,
    which: ThreadTrait,
    ty: TyId,
}

/// Which of two impls' headers a parameter of a unification is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    A,
    B,
}

/// The arguments two impls' headers bind as they are unified, each side's by position.
struct Holes {
    a: Vec<Option<(Arg, Side)>>,
    b: Vec<Option<(Arg, Side)>>,
}

impl Holes {
    const fn of(&mut self, side: Side) -> &mut Vec<Option<(Arg, Side)>> {
        match side {
            Side::A => &mut self.a,
            Side::B => &mut self.b,
        }
    }
}

impl Program {
    /// How deep the search of one trait follows the bounds of the impls it finds, and the
    /// traits a bound's own trait is bounded by.
    pub(crate) const SOLVE_DEPTH_MAX: u32 = 128;

    /// How many traits the bounds of one type lead to.
    pub(crate) const SUPERTRAITS_MAX: usize = 128;

    /// The type `Self` of a trait's arguments.
    pub(crate) fn self_arg(&self, trait_ref: TraitRef) -> TyId {
        match self.types.args[trait_ref.args][0] {
            Arg::Ty(ty) => ty,
            Arg::Value(_) => unreachable!("a trait's first parameter is its type, `Self`"),
        }
    }

    /// What gives the trait `goal` its type, where the bounds `env` of `predicates` hold:
    /// one impl at most fits, as no two overlap. `goal` holds nothing being inferred.
    pub(crate) fn solve(&mut self, goal: TraitRef, env: Range<u32>) -> Result<Source, Unmet> {
        let key = (goal, env.start, env.end);
        if let Some(found) = self.solutions.get(&key) {
            return found.clone();
        }
        let mut search = Search {
            env,
            chain: Vec::new(),
            held: IndexMap::new(),
        };
        let found = self.solve_at(goal, 0, &mut search);
        // What a variable stands for changes as its body is checked.
        if !self.types.args_facts(goal.args).holds_infer {
            self.solutions.insert(key, found.clone());
        }
        found
    }

    /// That `goal`, which another of the search asks, holds.
    fn holds(&mut self, goal: TraitRef, depth: u32, search: &mut Search) -> Result<(), Unmet> {
        if !search.held.contains_key(&goal) {
            self.solve_at(goal, depth, search)?;
            search.held.insert(goal, ());
        }
        Ok(())
    }

    fn solve_at(
        &mut self,
        goal: TraitRef,
        depth: u32,
        search: &mut Search,
    ) -> Result<Source, Unmet> {
        if depth > Self::SOLVE_DEPTH_MAX {
            return Err(search.unmet(goal, UnmetWhy::TooDeep));
        }
        // What a body asks itself is held to the bound where it is written.
        if depth > 0 && self.types.args_facts(goal.args).node_count > NODES_MAX {
            return Err(search.unmet(goal, UnmetWhy::TooLarge));
        }
        let item = self.lang.item_of(goal.def);
        if let Some(which) = item.and_then(LangItem::thread_trait) {
            return self.solve_thread(goal, which, depth, search);
        }
        if item == Some(LangItem::Copy)
            && let Some(found) = self.builtin_copy(goal, depth, search)
        {
            return found;
        }
        if item == Some(LangItem::IntoIterator)
            && let Some(found) = self.solve_iterator(goal, depth, search)
        {
            return found;
        }
        if self.has_builtin(goal) {
            // What the library's trait bounds its `Self` by holds of a number too.
            for nth in self.bounds[goal.def].clone() {
                let bound = self.predicates[index::to_usize(nth)].trait_ref;
                let sub = TraitRef {
                    def: bound.def,
                    args: self.subst_args(bound.args, goal.args),
                };
                self.holds(sub, depth + 1, search)?;
            }
            return Ok(Source::Builtin);
        }
        if let TyKind::Dyn(dyn_ty) = self.types[self.self_arg(goal)]
            && self.dyn_traits(dyn_ty).contains(&goal)
        {
            return Ok(Source::Dyn(dyn_ty));
        }
        if self.env_holds(goal, &search.env) {
            return Ok(Source::Bound);
        }
        self.solve_impl(goal, depth, search)
    }

    /// Whether the type `goal` asks `IntoIterator` of has it as an `Iterator`, which is made one by
    /// itself: `None` where the type is no iterator.
    fn solve_iterator(
        &mut self,
        goal: TraitRef,
        depth: u32,
        search: &mut Search,
    ) -> Option<Result<Source, Unmet>> {
        let def = self.lang.get(LangItem::Iterator)?;
        let ty = self.self_arg(goal);
        let is_open = matches!(self.types[ty], TyKind::Param(_) | TyKind::Assoc(_));
        let args = goal.args;
        let goal = TraitRef { def, args };
        if !is_open {
            return self.is_iterator(ty).then(|| {
                self.holds(goal, depth + 1, search)
                    .map(|()| Source::Builtin)
            });
        }
        // One of its own, as `search` goes on where this one fails.
        let mut own = Search {
            env: search.env.clone(),
            chain: search.chain.clone(),
            held: IndexMap::new(),
        };
        self.solve_at(goal, depth + 1, &mut own)
            .is_ok()
            .then_some(Ok(Source::Builtin))
    }

    /// Whether an impl of `Iterator` is of the type `ty`. What its bounds ask is not looked at.
    pub(crate) fn is_iterator(&self, ty: TyId) -> bool {
        self.lang
            .get(LangItem::Iterator)
            .is_some_and(|def| self.match_impl(def, &[Arg::Ty(ty)]).is_some())
    }

    /// The impl that gives `goal`, whose every bound is met.
    fn solve_impl(
        &mut self,
        goal: TraitRef,
        depth: u32,
        search: &mut Search,
    ) -> Result<Source, Unmet> {
        let Some((block, args)) = self.impl_of(goal) else {
            return Err(search.unmet(goal, UnmetWhy::Absent));
        };
        let bounds = self.impl_bounds[block].clone();
        search.chain.push(Step::Impl(block));
        for (nth, param) in self.impl_generics[block].clone().enumerate() {
            let kind = self.generic_params[index::to_usize(param)].kind;
            if let (GenericKind::Ty { marks, .. }, Arg::Ty(ty)) = (kind, self.types.args[args][nth])
                && marks.closing == Closing::Dropped
                && self.is_must_close(ty)
            {
                return Err(search.unmet(goal, UnmetWhy::MustClose));
            }
        }
        for nth in bounds {
            let bound = self.predicates[index::to_usize(nth)].trait_ref;
            let sub = TraitRef {
                def: bound.def,
                args: self.subst_args(bound.args, args),
            };
            self.holds(sub, depth + 1, search)?;
        }
        search.chain.pop();
        Ok(Source::Impl { block, args })
    }

    /// Whether a type is `Send` or `Sync`, `which` of them `goal` asks: as an impl of its
    /// struct or its enum says where there is one, as its bounds say of a type parameter, as a
    /// type that hides what it holds says of itself, and else as everything it holds is.
    fn solve_thread(
        &mut self,
        goal: TraitRef,
        which: ThreadTrait,
        depth: u32,
        search: &mut Search,
    ) -> Result<Source, Unmet> {
        search.held.insert(goal, ());
        let part = |ty| Part {
            step: None,
            which,
            ty,
        };
        let ty = self.self_arg(goal);
        let kind = self.types[ty];
        let parts = match kind {
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Infer(_)
            | TyKind::Error => Vec::new(),
            TyKind::Ref {
                mutability: Mutability::Shared,
                pointee,
            } => vec![Part {
                which: ThreadTrait::Sync,
                ..part(pointee)
            }],
            TyKind::Ref {
                mutability: Mutability::Mutable,
                pointee: held,
            }
            | TyKind::Array { elem: held, .. }
            | TyKind::Slice(held) => vec![part(held)],
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .map(|field| part(field.ty))
                .collect(),
            TyKind::Adt { def, args } => {
                if self.has_impl_for(goal.def, def) {
                    return self.solve_impl(goal, depth, search);
                }
                // A type may say that it is so where its fields are not, and a struct derived from
                // it has the fields alone.
                if self.is_derived(def)
                    && !self.is_concrete(ty)
                    && !self.types.facts(ty).holds_infer
                {
                    return Err(search.unmet(goal, UnmetWhy::Open));
                }
                // The fields of one with an error are reported.
                let mut parts = Vec::new();
                for field in self.held_fields(ty).unwrap_or(0..0) {
                    let ty = self.fields[index::to_usize(field)].ty;
                    let ty = self.subst(ty, args);
                    let step = Some(Step::Field { owner: def, field });
                    parts.push(Part { step, which, ty });
                }
                parts
            }
            TyKind::Closure(ClosureTy { def: closure, .. }) => {
                self.fill_closure(ty);
                let effects = self.closure_effects.get(&closure);
                let effects = effects.expect("a closure's captures are settled");
                if let Some(&(_, effect)) = effects
                    .iter()
                    .find(|&&(_, effect)| !self.is_shared_effect(effect))
                {
                    return Err(search.unmet(goal, UnmetWhy::Uses(effect)));
                }
                // What is passed for an effect made for sharing is so, whatever its type.
                match self.types[self.captures(ty)] {
                    TyKind::Tuple(fields) => self.types.tuples[fields]
                        .iter()
                        .filter(|field| effects.iter().all(|&(name, _)| name != field.name))
                        .map(|field| Part {
                            step: Some(Step::Captured {
                                closure,
                                name: field.name,
                            }),
                            ..part(field.ty)
                        })
                        .collect(),
                    _ => Vec::new(),
                }
            }
            TyKind::Fn(fn_ty) if fn_ty.head.threads.has(which) => Vec::new(),
            TyKind::Dyn(dyn_ty)
                if dyn_ty.threads.has(which) || self.dyn_traits(dyn_ty).contains(&goal) =>
            {
                return Ok(Source::Dyn(dyn_ty));
            }
            TyKind::Param(_) | TyKind::Assoc(_) if self.env_holds(goal, &search.env) => {
                return Ok(Source::Bound);
            }
            TyKind::Ptr { .. }
            | TyKind::Fn(_)
            | TyKind::Dyn(_)
            | TyKind::Param(_)
            | TyKind::Assoc(_) => return Err(search.unmet(goal, UnmetWhy::Absent)),
        };
        for Part { step, which, ty } in parts {
            // A library that has one of the two traits alone says nothing of the other.
            let Some(sub) = self.thread_goal(which, ty) else {
                continue;
            };
            search.chain.extend(step);
            self.holds(sub, depth + 1, search)?;
            if step.is_some() {
                search.chain.pop();
            }
        }
        Ok(Source::Builtin)
    }

    /// That `ty` is `Send` or `Sync`, where the library declares the trait.
    pub(crate) fn thread_goal(&mut self, which: ThreadTrait, ty: TyId) -> Option<TraitRef> {
        let def = self.lang.get(match which {
            ThreadTrait::Send => LangItem::Send,
            ThreadTrait::Sync => LangItem::Sync,
        })?;
        let args = self.types.args.intern(&[Arg::Ty(ty)]);
        Some(TraitRef { def, args })
    }

    /// Whether an impl of the trait `trait_def` is of the struct or the enum `def`, with any
    /// arguments.
    fn has_impl_for(&self, trait_def: DefId, def: DefId) -> bool {
        self.impls_of(trait_def).any(|(_, header)| {
            matches!(self.types[self.self_arg(header)], TyKind::Adt { def: of, .. } if of == def)
        })
    }

    /// Whether an impl gives the type `ty` the trait `trait_def`, or the compiler does: a number
    /// has those of its operators, and an iterator `IntoIterator`.
    pub(crate) fn is_given(&self, trait_def: DefId, ty: TyId) -> bool {
        self.impls_of(trait_def)
            .any(|(block, _)| self.fits_impl_self(block, ty))
            || self
                .lang
                .item_of(trait_def)
                .is_some_and(|item| self.is_builtin(item, ty))
    }

    /// The impls of the trait `trait_def`, each with its header.
    pub(crate) fn impls_of(
        &self,
        trait_def: DefId,
    ) -> impl Iterator<Item = (ImplId, TraitRef)> + '_ {
        let first = self
            .trait_impls
            .partition_point(|&(def, _)| def < trait_def);
        self.trait_impls[first..]
            .iter()
            .take_while(move |&&(def, _)| def == trait_def)
            .filter_map(|&(_, block)| Some((block, self.impls[block].header()?)))
    }

    /// The impl whose header is `goal`, with the arguments of its parameters: one or none,
    /// as no two impls overlap. Whether its bounds hold is not asked.
    fn impl_of(&mut self, goal: TraitRef) -> Option<(ImplId, ArgsId)> {
        let (block, args) = self.match_impl(goal.def, &self.types.args[goal.args])?;
        Some((block, self.types.args.intern(&args)))
    }

    /// The impl of the trait `trait_def` whose header is `target`, as
    /// [`impl_of`](Self::impl_of).
    pub(crate) fn match_impl(
        &self,
        trait_def: DefId,
        target: &[Arg],
    ) -> Option<(ImplId, Vec<Arg>)> {
        for (block, header) in self.impls_of(trait_def) {
            let row = self.impl_generics[block].clone();
            let mut bindings = vec![None; index::to_usize(row.end - row.start)];
            if self.match_args(&self.types.args[header.args], target, &mut bindings) {
                let args = bindings
                    .into_iter()
                    .map(|arg| arg.expect("an impl's every parameter is in its header"))
                    .collect();
                return Some((block, args));
            }
        }
        None
    }

    /// Whether the compiler gives a type the trait `goal`: a number or a `bool` that of an
    /// operator it has, of two operands of the one type, and an iterator `IntoIterator`.
    pub(crate) fn has_builtin(&self, goal: TraitRef) -> bool {
        let Some(item) = self.lang.item_of(goal.def) else {
            return false;
        };
        let args = &self.types.args[goal.args];
        args.iter().all(|&arg| arg == args[0]) && self.is_builtin(item, self.self_arg(goal))
    }

    /// Whether the compiler gives the type `ty` the trait `item`, with every argument the type.
    pub(crate) fn is_builtin(&self, item: LangItem, ty: TyId) -> bool {
        LangOperator::is_builtin(item, self.types[ty])
            || item == LangItem::IntoIterator && self.is_iterator(ty)
    }

    /// The operator that `def`, a function of a trait, is of.
    pub(crate) fn operator_of(&self, def: DefId) -> Option<LangOperator> {
        let Parent::Trait(trait_def) = self.defs[def].parent else {
            return None;
        };
        let item = self.lang.item_of(trait_def)?;
        LangOperator::find(item, &self.symbols[self.defs[def].name])
    }

    /// The operator that a call of `called`, whose arguments hold no parameter, is: where it
    /// is of a trait the compiler gives the type.
    pub(crate) fn builtin_operator(&self, called: Instance) -> Option<LangOperator> {
        let Instance { def, args } = called;
        let operator = self.operator_of(def)?;
        let Parent::Trait(trait_def) = self.defs[def].parent else {
            unreachable!("an operator's function is of a trait");
        };
        let goal = TraitRef {
            def: trait_def,
            args,
        };
        self.has_builtin(goal).then_some(operator)
    }

    /// Whether some type the compiler gives the trait `header` fits the header, of `count`
    /// parameters.
    pub(crate) fn overlaps_builtin(&mut self, header: TraitRef, count: u32) -> bool {
        // Every operand is of one type: the first the header states, or any number.
        let stated = self.types.args[header.args]
            .iter()
            .find_map(|&arg| match arg {
                Arg::Ty(ty) if !matches!(self.types[ty], TyKind::Param(_)) => Some(ty),
                Arg::Ty(_) | Arg::Value(_) => None,
            });
        // `isize` has every operator an integer has.
        let ty = stated.unwrap_or_else(|| self.types.intern(TyKind::Int(IntType::Isize)));
        let args = vec![Arg::Ty(ty); self.types.args[header.args].len()];
        let args = self.types.args.intern(&args);
        let goal = TraitRef {
            def: header.def,
            args,
        };
        self.has_builtin(goal) && self.overlaps(header.args, count, args, 0)
    }

    /// Whether the language copies a value of the type `goal` asks `Copy` of, where it says:
    /// for a struct, an enum, a parameter and an associated type it does not.
    fn builtin_copy(
        &mut self,
        goal: TraitRef,
        depth: u32,
        search: &mut Search,
    ) -> Option<Result<Source, Unmet>> {
        let parts = match self.copy_rule(self.self_arg(goal)) {
            CopyRule::Copied => return Some(Ok(Source::Builtin)),
            CopyRule::Moved => return Some(Err(search.unmet(goal, UnmetWhy::Absent))),
            CopyRule::Parts(parts) => parts,
            CopyRule::Impl => return None,
        };
        for part in parts {
            let args = self.types.args.intern(&[Arg::Ty(part)]);
            let sub = TraitRef {
                def: goal.def,
                args,
            };
            if let Err(unmet) = self.holds(sub, depth + 1, search) {
                return Some(Err(unmet));
            }
        }
        Some(Ok(Source::Builtin))
    }

    /// Whether a bound of `env`, or a trait one of them is bounded by in turn, is `goal`.
    fn env_holds(&mut self, goal: TraitRef, env: &Range<u32>) -> bool {
        let held = self.bounds_for(self.self_arg(goal), env);
        self.bounds_hold(&held, goal)
    }

    /// The bounds `env`, and where `ty` is an associated type what its trait bounds it by.
    fn bounds_for(&mut self, ty: TyId, env: &Range<u32>) -> Vec<TraitRef> {
        let mut held: Vec<TraitRef> = self.predicates
            [index::to_usize(env.start)..index::to_usize(env.end)]
            .iter()
            .map(|bound| bound.trait_ref)
            .collect();
        if let TyKind::Assoc(assoc) = self.types[ty] {
            self.assoc_bounds(assoc, &mut held);
        }
        held
    }

    /// Whether something may give the trait of `goal` to its type, by what the trait's other
    /// arguments, which are not known yet, turn out to be. Where nothing does, none will.
    pub(crate) fn may_hold(&mut self, goal: TraitRef, env: &Range<u32>) -> bool {
        let ty = self.self_arg(goal);
        if self.types.facts(ty).holds_infer || matches!(self.types[ty], TyKind::Dyn(_)) {
            return true;
        }
        // What the language gives a type itself.
        if let Some(item) = self.lang.item_of(goal.def)
            && (item.thread_trait().is_some()
                || matches!(item, LangItem::Copy | LangItem::IntoIterator)
                || self.is_builtin(item, ty))
        {
            return true;
        }
        let held = self.bounds_for(ty, env);
        let held = self.with_supertraits(&held);
        if held
            .iter()
            .any(|&held| held.def == goal.def && self.self_arg(held) == ty)
        {
            return true;
        }
        self.impls_of(goal.def).any(|(block, header)| {
            let mut bindings = vec![None; self.impl_generics[block].len()];
            let own = self.self_arg(header);
            self.match_ty(own, ty, &mut bindings)
        })
    }

    /// Whether one of the bounds `held`, or a trait one of them is bounded by in turn, is `goal`.
    fn bounds_hold(&mut self, held: &[TraitRef], goal: TraitRef) -> bool {
        held.contains(&goal) || self.with_supertraits(held).contains(&goal)
    }

    /// The bounds `held` and the traits they are bounded by in turn, each once, whatever ways lead
    /// to it. As many as `SUPERTRAITS_MAX`: one bounded by itself with an argument that grows has no
    /// end.
    pub(crate) fn with_supertraits(&mut self, held: &[TraitRef]) -> Vec<TraitRef> {
        let mut found: Vec<TraitRef> = Vec::new();
        let mut open = held.to_vec();
        let mut next = 0;
        loop {
            for &bound in &open {
                if !found.contains(&bound) {
                    found.push(bound);
                }
            }
            if next == found.len() || found.len() >= Self::SUPERTRAITS_MAX {
                return found;
            }
            open.clear();
            self.supertraits(found[next], &mut open);
            next += 1;
        }
    }

    /// Pushes to `out` what its trait bounds the associated type `assoc` by, its arguments put in.
    /// Nothing before the trait's bounds are read.
    pub(crate) fn assoc_bounds(&mut self, assoc: AssocTy, out: &mut Vec<TraitRef>) {
        for nth in self.own_assoc_bounds(assoc.item) {
            let bound = self.predicates[index::to_usize(nth)].trait_ref;
            let args = self.subst_args(bound.args, assoc.args);
            out.push(TraitRef {
                def: bound.def,
                args,
            });
        }
    }

    /// What a trait bounds its associated type `item` by, after `Self`'s bound by the trait and the
    /// trait's own.
    pub(crate) fn own_assoc_bounds(&self, item: DefId) -> Range<u32> {
        let Parent::Trait(owner) = self.defs[item].parent else {
            unreachable!("an associated type is a trait's");
        };
        if item.index() >= self.bounds.len() {
            return 0..0;
        }
        let run = self.bounds[item].clone();
        run.start + index::from_usize(self.bounds[owner].len()) + 1..run.end
    }

    /// Pushes to `out` what the trait of `held` bounds its `Self` by, its arguments put in.
    fn supertraits(&mut self, held: TraitRef, out: &mut Vec<TraitRef>) {
        let own = self.bounds[held.def].clone();
        for nth in own {
            let bound = self.predicates[index::to_usize(nth)].trait_ref;
            if !self.is_self(self.self_arg(bound)) {
                continue;
            }
            let args = self.subst_args(bound.args, held.args);
            out.push(TraitRef {
                def: bound.def,
                args,
            });
        }
    }

    /// Whether a type is a trait's `Self`, its first parameter.
    pub(crate) fn is_self(&self, ty: TyId) -> bool {
        matches!(self.types[ty], TyKind::Param(param) if param.index == 0)
    }

    /// Whether the `Self` of the impl `block`'s header is `ty`, with some arguments of its
    /// parameters.
    pub(crate) fn fits_impl_self(&self, block: ImplId, ty: TyId) -> bool {
        let Some(header) = self.impls[block].header() else {
            return false;
        };
        let row = self.impl_generics[block].clone();
        let mut bindings = vec![None; index::to_usize(row.end - row.start)];
        self.match_ty(self.self_arg(header), ty, &mut bindings)
    }

    /// The function a call of `def` with the arguments `args`, which hold no parameter, runs:
    /// for a trait's function, the impl's that the arguments name, or the trait's default
    /// where the impl writes none, and for one of a `dyn`, the slot of its table. An error
    /// where the impl or its function is one reported.
    pub(crate) fn instance_of(&mut self, def: DefId, args: ArgsId) -> Result<Called, Reported> {
        let Parent::Trait(trait_def) = self.defs[def].parent else {
            return Ok(Called::Instance(Instance { def, args }));
        };
        let count = self.generics[trait_def].len();
        let trait_args: Vec<Arg> = self.types.args[args][..count].to_vec();
        let trait_args = self.types.args.intern(&trait_args);
        let goal = TraitRef {
            def: trait_def,
            args: trait_args,
        };
        let found = self.solve(goal, 0..0);
        if let Ok(Source::Dyn(dyn_ty)) = found {
            // One that no table is of is reported where it is written.
            if self.dyn_refusal(dyn_ty).is_some() {
                self.assert_reported();
                return Err(Reported(()));
            }
            let slot = self.dyn_slot(dyn_ty, def, trait_args);
            return Ok(Called::Virtual { slot });
        }
        if found == Ok(Source::Builtin) {
            return Ok(Called::Instance(Instance { def, args }));
        }
        let Ok(Source::Impl {
            block,
            args: impl_args,
        }) = found
        else {
            // A call is checked to have its bounds: only an impl reported, as one whose supertrait is unmet, is not
            // there.
            assert!(
                !self.errors.is_empty(),
                "a checked call's trait has an impl"
            );
            return Err(Reported(()));
        };
        let name = self.defs[def].name;
        Ok(Called::Instance(
            match self.impl_items.get(&(block, name)) {
                Some(written) if self.misfits.contains_key(written) => {
                    return Err(Reported(()));
                }
                Some(&written) => {
                    let mut all = self.types.args[impl_args].to_vec();
                    all.extend_from_slice(&self.types.args[args][count..]);
                    Instance {
                        def: written,
                        args: self.types.args.intern(&all),
                    }
                }
                None => Instance { def, args },
            },
        ))
    }

    /// Whether the arguments `pattern`, of an impl's header, are `target` with an argument
    /// for each of its parameters, which `bindings` gets.
    fn match_args(&self, pattern: &[Arg], target: &[Arg], bindings: &mut [Option<Arg>]) -> bool {
        pattern.len() == target.len()
            && pattern
                .iter()
                .zip(target)
                .all(|(&pattern, &target)| self.match_arg(pattern, target, bindings))
    }

    fn match_arg(&self, pattern: Arg, target: Arg, bindings: &mut [Option<Arg>]) -> bool {
        match (pattern, target) {
            (Arg::Ty(pattern), Arg::Ty(target)) => self.match_ty(pattern, target, bindings),
            (Arg::Value(pattern), Arg::Value(target)) => {
                self.match_value(pattern, target, bindings)
            }
            _ => false,
        }
    }

    fn match_value(&self, pattern: ValueId, target: ValueId, bindings: &mut [Option<Arg>]) -> bool {
        match self.types.values[pattern] {
            Value::Param { index, .. } => {
                let slot = &mut bindings[index::to_usize(index)];
                if let Some(bound) = *slot {
                    bound == Arg::Value(target)
                } else {
                    *slot = Some(Arg::Value(target));
                    true
                }
            }
            _ => pattern == target,
        }
    }

    fn match_ty(&self, pattern: TyId, target: TyId, bindings: &mut [Option<Arg>]) -> bool {
        match (self.types[pattern], self.types[target]) {
            (TyKind::Param(param), _) => {
                let slot = &mut bindings[index::to_usize(param.index)];
                if let Some(bound) = *slot {
                    bound == Arg::Ty(target)
                } else if param.marks.sizing == Sizing::Sized && self.is_unsized(target) {
                    false
                } else {
                    *slot = Some(Arg::Ty(target));
                    true
                }
            }
            (
                TyKind::Adt { def, args },
                TyKind::Adt {
                    def: to,
                    args: to_args,
                },
            )
            | (
                TyKind::Closure(ClosureTy { def, args }),
                TyKind::Closure(ClosureTy {
                    def: to,
                    args: to_args,
                }),
            ) => {
                def == to
                    && self.match_args(&self.types.args[args], &self.types.args[to_args], bindings)
            }
            (TyKind::Dyn(dyn_ty), TyKind::Dyn(to)) => {
                dyn_ty.def == to.def
                    && dyn_ty.threads == to.threads
                    && self.match_args(
                        &self.types.args[dyn_ty.args],
                        &self.types.args[to.args],
                        bindings,
                    )
            }
            (TyKind::Fn(declared), TyKind::Fn(fn_ty)) => {
                let (params, to) = (declared.params, fn_ty.params);
                let count = self.types.lists[params].len();
                declared.head == fn_ty.head
                    && count == self.types.lists[to].len()
                    && (0..count).all(|nth| {
                        let (param, to) =
                            (self.types.lists[params][nth], self.types.lists[to][nth]);
                        self.match_ty(param, to, bindings)
                    })
                    && self.match_ty(declared.ret, fn_ty.ret, bindings)
                    && *self.given_in(declared.ret, declared.given, fn_ty.ret)
                        == self.positions[fn_ty.given]
                    && *self.given_params_in(params, declared.given_params, to)
                        == self.positions[fn_ty.given_params]
            }
            (
                TyKind::Ref {
                    mutability,
                    pointee,
                },
                TyKind::Ref {
                    mutability: to,
                    pointee: to_pointee,
                },
            ) => mutability == to && self.match_ty(pointee, to_pointee, bindings),
            (
                TyKind::Ptr {
                    mutability,
                    pointee,
                },
                TyKind::Ptr {
                    mutability: to,
                    pointee: to_pointee,
                },
            ) => mutability == to && self.match_ty(pointee, to_pointee, bindings),
            (TyKind::Tuple(fields), TyKind::Tuple(to)) => {
                let (fields, to) = (&self.types.tuples[fields], &self.types.tuples[to]);
                fields.len() == to.len()
                    && fields.iter().zip(to).all(|(field, to)| {
                        field.name == to.name && self.match_ty(field.ty, to.ty, bindings)
                    })
            }
            (
                TyKind::Array { elem, len },
                TyKind::Array {
                    elem: to,
                    len: to_len,
                },
            ) => self.match_ty(elem, to, bindings) && self.match_value(len, to_len, bindings),
            (TyKind::Slice(elem), TyKind::Slice(to)) => self.match_ty(elem, to, bindings),
            _ => pattern == target,
        }
    }

    /// Whether some arguments fit both impls' headers `a` and `b`: the parameters of each
    /// may be anything, `a_count` and `b_count` of them.
    pub(crate) fn overlaps(&self, a: ArgsId, a_count: u32, b: ArgsId, b_count: u32) -> bool {
        let mut holes = Holes {
            a: vec![None; index::to_usize(a_count)],
            b: vec![None; index::to_usize(b_count)],
        };
        let (a, b) = (&self.types.args[a], &self.types.args[b]);
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(&a, &b)| self.unify((a, Side::A), (b, Side::B), &mut holes, 0))
    }

    /// Whether `arg` is the name of a value.
    fn names_value(&self, arg: Arg) -> bool {
        matches!(arg, Arg::Value(value) if matches!(self.types.values[value], Value::Named { .. }))
    }

    /// Whether the types `a` and `b`, of one scope of `count` generic parameters, are written
    /// alike: they differ at most in which regions of a `fn` are given, as a type
    /// where an argument is put in for a parameter does from one that writes the argument.
    pub(crate) fn is_written_alike(&self, a: TyId, b: TyId, count: u32) -> bool {
        let holes = || vec![None; index::to_usize(count)];
        let mut holes = Holes {
            a: holes(),
            b: holes(),
        };
        let is_unified = self.unify((Arg::Ty(a), Side::A), (Arg::Ty(b), Side::B), &mut holes, 0);
        // Each parameter stands for itself alone.
        let is_itself = |(nth, bound): (u32, &Option<(Arg, Side)>)| {
            bound.is_none_or(|(arg, side)| side == Side::B && self.hole(arg) == Some(nth))
        };
        is_unified && (0..).zip(&holes.a).all(is_itself) && holes.b.iter().all(Option::is_none)
    }

    /// Unifies two arguments of two sides' headers, binding the parameters of each in
    /// `holes`: `depth` bounds how far a binding is followed.
    fn unify(&self, a: (Arg, Side), b: (Arg, Side), holes: &mut Holes, depth: u32) -> bool {
        if depth > Self::SOLVE_DEPTH_MAX {
            return false;
        }
        let (a, b) = (self.bound_hole(a, holes), self.bound_hole(b, holes));
        if a == b {
            return true;
        }
        if let Some(index) = self.hole(a.0) {
            return self.bind(index, a.1, b, holes);
        }
        if let Some(index) = self.hole(b.0) {
            return self.bind(index, b.1, a, holes);
        }
        let ((Arg::Ty(ta), side_a), (Arg::Ty(tb), side_b)) = (a, b) else {
            // A value that is only named yet may be any.
            return a.0 == b.0 || self.names_value(a.0) || self.names_value(b.0);
        };
        // A type that names a parameter is another type on the other side, whose own it names.
        if ta == tb && !self.types.facts(ta).holds_param {
            return true;
        }
        let pair = |x: Arg, y: Arg| ((x, side_a), (y, side_b));
        match (self.types[ta], self.types[tb]) {
            (
                TyKind::Adt { def, args },
                TyKind::Adt {
                    def: other,
                    args: other_args,
                },
            )
            | (
                TyKind::Closure(ClosureTy { def, args }),
                TyKind::Closure(ClosureTy {
                    def: other,
                    args: other_args,
                }),
            ) => {
                def == other
                    && self.types.args[args]
                        .iter()
                        .zip(&self.types.args[other_args])
                        .all(|(&x, &y)| {
                            let (x, y) = pair(x, y);
                            self.unify(x, y, holes, depth + 1)
                        })
            }
            (TyKind::Dyn(dyn_ty), TyKind::Dyn(other)) => {
                dyn_ty.def == other.def
                    && dyn_ty.threads == other.threads
                    && self.types.args[dyn_ty.args]
                        .iter()
                        .zip(&self.types.args[other.args])
                        .all(|(&x, &y)| {
                            let (x, y) = pair(x, y);
                            self.unify(x, y, holes, depth + 1)
                        })
            }
            (
                TyKind::Ref {
                    mutability,
                    pointee,
                },
                TyKind::Ref {
                    mutability: other,
                    pointee: other_pointee,
                },
            ) => {
                let (x, y) = pair(Arg::Ty(pointee), Arg::Ty(other_pointee));
                mutability == other && self.unify(x, y, holes, depth + 1)
            }
            (
                TyKind::Ptr {
                    mutability,
                    pointee,
                },
                TyKind::Ptr {
                    mutability: other,
                    pointee: other_pointee,
                },
            ) => {
                let (x, y) = pair(Arg::Ty(pointee), Arg::Ty(other_pointee));
                mutability == other && self.unify(x, y, holes, depth + 1)
            }
            (TyKind::Tuple(fields), TyKind::Tuple(other)) => {
                let (fields, other) = (&self.types.tuples[fields], &self.types.tuples[other]);
                fields.len() == other.len()
                    && fields.iter().zip(other).all(|(field, other)| {
                        let (x, y) = pair(Arg::Ty(field.ty), Arg::Ty(other.ty));
                        field.name == other.name && self.unify(x, y, holes, depth + 1)
                    })
            }
            (
                TyKind::Array { elem, len },
                TyKind::Array {
                    elem: other,
                    len: other_len,
                },
            ) => {
                let (x, y) = pair(Arg::Ty(elem), Arg::Ty(other));
                let (v, w) = pair(Arg::Value(len), Arg::Value(other_len));
                self.unify(x, y, holes, depth + 1) && self.unify(v, w, holes, depth + 1)
            }
            (TyKind::Slice(elem), TyKind::Slice(other)) => {
                let (x, y) = pair(Arg::Ty(elem), Arg::Ty(other));
                self.unify(x, y, holes, depth + 1)
            }
            (
                TyKind::Fn(FnTy {
                    head, params, ret, ..
                }),
                TyKind::Fn(FnTy {
                    head: other_head,
                    params: other,
                    ret: other_ret,
                    ..
                }),
            ) => {
                let count = self.types.lists[params].len();
                head == other_head
                    && count == self.types.lists[other].len()
                    && (0..count).all(|nth| {
                        let (param, other) =
                            (self.types.lists[params][nth], self.types.lists[other][nth]);
                        let (x, y) = pair(Arg::Ty(param), Arg::Ty(other));
                        self.unify(x, y, holes, depth + 1)
                    })
                    && {
                        let (x, y) = pair(Arg::Ty(ret), Arg::Ty(other_ret));
                        self.unify(x, y, holes, depth + 1)
                    }
            }
            _ => ta == tb,
        }
    }

    /// The parameter an argument is, as a hole of a unification.
    fn hole(&self, arg: Arg) -> Option<u32> {
        match arg {
            Arg::Ty(ty) => match self.types[ty] {
                TyKind::Param(param) => Some(param.index),
                _ => None,
            },
            Arg::Value(value) => match self.types.values[value] {
                Value::Param { index, .. } => Some(index),
                _ => None,
            },
        }
    }

    /// An argument, or what its hole is bound to, followed to the end.
    fn bound_hole(&self, mut arg: (Arg, Side), holes: &mut Holes) -> (Arg, Side) {
        for _ in 0..=Self::SOLVE_DEPTH_MAX {
            let Some(index) = self.hole(arg.0) else {
                return arg;
            };
            match holes.of(arg.1)[index::to_usize(index)] {
                Some(bound) => arg = bound,
                None => return arg,
            }
        }
        arg
    }

    /// Binds the hole `index` of `side` to `to`, where `to` does not hold it.
    fn bind(&self, index: u32, side: Side, to: (Arg, Side), holes: &mut Holes) -> bool {
        if self.holds_hole(to, (index, side), holes, 0) {
            return false;
        }
        holes.of(side)[index::to_usize(index)] = Some(to);
        true
    }

    fn holds_hole(
        &self,
        arg: (Arg, Side),
        hole: (u32, Side),
        holes: &mut Holes,
        depth: u32,
    ) -> bool {
        if depth > Self::SOLVE_DEPTH_MAX {
            return true;
        }
        let arg = self.bound_hole(arg, holes);
        if let Some(index) = self.hole(arg.0) {
            return (index, arg.1) == hole;
        }
        let Arg::Ty(ty) = arg.0 else {
            return false;
        };
        self.types.any_part(ty, |part| {
            self.holds_hole((part, arg.1), hole, holes, depth + 1)
        })
    }

    /// `IntoIterator` of the type `ty`, which `bounds` make an iterator and so one by itself.
    pub(crate) fn iterator_bound(&mut self, ty: TyId, bounds: &[TraitRef]) -> Option<TraitRef> {
        let def = self.lang.get(LangItem::Iterator)?;
        let into = self.lang.get(LangItem::IntoIterator)?;
        let args = self.types.args.intern(&[Arg::Ty(ty)]);
        self.bounds_hold(bounds, TraitRef { def, args })
            .then_some(TraitRef { def: into, args })
    }

    /// What [`normalize`](Self::normalize) gives where the bounds `env` hold as well. A parameter's
    /// is what its bound leaves it, itself, as every impl gives its own. With no bound by the trait
    /// it is what the impl for every type states, and a type `env` makes an iterator is its own
    /// `IntoIter`, as one with an impl is. Of a type that has not the trait it is the error: what
    /// asks for the trait is told of that.
    pub(crate) fn normalize_in(&mut self, assoc: AssocTy, env: &Range<u32>) -> TyId {
        let ty = self.normalize(assoc);
        let TyKind::Assoc(AssocTy { item, args }) = self.types[ty] else {
            return ty;
        };
        let goal = self.trait_of_assoc(AssocTy { item, args });
        let self_ty = self.self_arg(goal);
        if let TyKind::Infer(_) = self.types[self_ty] {
            return ty;
        }
        match self.solve(goal, env.clone()) {
            Ok(Source::Impl { block, args }) => match self.assoc_value(item, block) {
                Some(Ok(value)) => self.subst_in(value, args, Some(env)),
                Some(Err(Reported(()))) => self.types.intern(TyKind::Error),
                None => ty,
            },
            Ok(Source::Builtin) if self.lang.get(LangItem::IntoIterator) == Some(goal.def) => {
                self_ty
            }
            Err(_) if !self.types.args_facts(args).holds_infer => self.types.intern(TyKind::Error),
            Ok(_) | Err(_) => ty,
        }
    }

    /// The trait an associated type is of, with its arguments.
    fn trait_of_assoc(&self, assoc: AssocTy) -> TraitRef {
        let Parent::Trait(def) = self.defs[assoc.item].parent else {
            unreachable!("an associated type is a trait's");
        };
        TraitRef {
            def,
            args: assoc.args,
        }
    }

    /// What the impl `block` states the associated type `item` of its trait as, in its own
    /// parameters: `None` before it is read, and before its lack is reported.
    fn assoc_value(&mut self, item: DefId, block: ImplId) -> Option<Result<TyId, Reported>> {
        let key = (block, self.defs[item].name);
        let Some(&def) = self.impl_items.get(&key) else {
            let is_reported = self.lacked_assocs.contains_key(&key);
            return is_reported.then_some(Err(Reported(())));
        };
        match self.assoc_values.get(&def).copied()? {
            Lazy::Done(read) => Some(read.map(|ty| self.assoc_with_values(def, ty))),
            Lazy::Pending | Lazy::Running => None,
        }
    }

    /// The type `value`, which an impl states `assoc` as, with the arguments `args` of its parameters
    /// put in. Two impls for every type may each state the other's, which has no end: `assoc` stays
    /// itself then, and the solver, which goes round by the bounds they need for it, says so.
    fn assoc_in(&mut self, assoc: AssocTy, value: TyId, args: ArgsId) -> TyId {
        if !self.types.facts(value).holds_assoc {
            return self.subst(value, args);
        }
        let is_too_far = self.assoc_walk.depth > Self::SOLVE_DEPTH_MAX
            || self.types.args_facts(args).node_count > NODES_MAX;
        // One no end was found of is left at once by all it is in, or each part of a tuple would
        // look for its own.
        self.assoc_walk.is_endless |= is_too_far;
        if self.assoc_walk.is_endless {
            if self.assoc_walk.depth == 0 {
                self.assoc_walk.is_endless = false;
            }
            return self.types.intern(TyKind::Assoc(assoc));
        }
        self.assoc_walk.depth += 1;
        let ty = self.subst(value, args);
        self.assoc_walk.depth -= 1;
        if self.assoc_walk.depth == 0 && mem::take(&mut self.assoc_walk.is_endless) {
            return self.types.intern(TyKind::Assoc(assoc));
        }
        ty
    }

    /// The type an associated type is where its arguments name an impl: the impl's, with its
    /// arguments put in. One whose arguments name none stays itself.
    pub(crate) fn normalize(&mut self, assoc: AssocTy) -> TyId {
        let goal = self.trait_of_assoc(assoc);
        if self.has_builtin(goal) {
            if self.lang.get(LangItem::Parse) == Some(goal.def) {
                let def = self.lang.get(LangItem::ParseError);
                return self
                    .types
                    .intern(def.map_or(TyKind::Error, |def| TyKind::Adt {
                        def,
                        args: Self::NO_ARGS,
                    }));
            }
            // The one associated type of an operator's trait is what it gives, of the type of
            // its operands.
            return self.self_arg(goal);
        }
        // What a parameter's is, its bounds or its argument say.
        let is_open = matches!(
            self.types[self.self_arg(goal)],
            TyKind::Param(_) | TyKind::Assoc(_) | TyKind::Infer(_)
        );
        if !is_open && let Some((block, args)) = self.impl_of(goal) {
            match self.assoc_value(assoc.item, block) {
                Some(Ok(value)) => return self.assoc_in(assoc, value, args),
                Some(Err(Reported(()))) => return self.types.intern(TyKind::Error),
                None => {}
            }
        }
        self.types.intern(TyKind::Assoc(assoc))
    }
}
