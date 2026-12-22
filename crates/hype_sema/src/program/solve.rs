use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use crate::program::Program;
use crate::program::def::{DefId, Parent};
use crate::program::impl_block::ImplId;
use crate::program::instance::Instance;
use crate::program::lang::LangItem;
use crate::program::lang_operator::LangOperator;
use crate::program::ownership::CopyRule;
use crate::program::reported::Reported;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, ArgsId, AssocTy, ClosureTy, DynTy, FnTy, Sizing, TyId, TyKind};
use crate::value::{Value, ValueId};
use hype_collections::index;
use hype_syntax::IntType;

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

/// A trait a type does not have: `goal`, which the impls of `chain` asked for in turn, the
/// outermost first; or a search past the depth bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unmet {
    pub(crate) goal: TraitRef,
    pub(crate) chain: Vec<ImplId>,
    pub(crate) is_too_deep: bool,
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

    /// The type `Self` of a trait's arguments.
    pub(crate) fn self_arg(&self, trait_ref: TraitRef) -> TyId {
        match self.args[trait_ref.args][0] {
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
        let mut chain = Vec::new();
        let found = self.solve_at(goal, &env, 0, &mut chain);
        // What a variable stands for changes as its body is checked.
        if !self.args_hold_infer(goal.args) {
            self.solutions.insert(key, found.clone());
        }
        found
    }

    /// Whether arguments hold a type or a value being inferred, anywhere in them.
    fn args_hold_infer(&self, args: ArgsId) -> bool {
        self.args[args].iter().any(|&arg| match arg {
            Arg::Ty(ty) => self.holds_infer(ty),
            Arg::Value(value) => matches!(self.values[value], Value::Infer { .. }),
        })
    }

    fn holds_infer(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Infer(_) => true,
            TyKind::Adt { args, .. }
            | TyKind::Assoc(AssocTy { args, .. })
            | TyKind::Dyn(DynTy { args, .. })
            | TyKind::Closure(ClosureTy { args, .. }) => self.args_hold_infer(args),
            TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } | TyKind::Slice(pointee) => {
                self.holds_infer(pointee)
            }
            TyKind::Fn(FnTy { params, ret, .. }) => {
                self.ty_lists[params]
                    .iter()
                    .any(|&param| self.holds_infer(param))
                    || self.holds_infer(ret)
            }
            TyKind::Array { elem, len } => {
                self.holds_infer(elem) || matches!(self.values[len], Value::Infer { .. })
            }
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .any(|field| self.holds_infer(field.ty)),
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Param(_)
            | TyKind::Error => false,
        }
    }

    fn solve_at(
        &mut self,
        goal: TraitRef,
        env: &Range<u32>,
        depth: u32,
        chain: &mut Vec<ImplId>,
    ) -> Result<Source, Unmet> {
        let unmet = |chain: &Vec<ImplId>, is_too_deep| Unmet {
            goal,
            chain: chain.clone(),
            is_too_deep,
        };
        if depth > Self::SOLVE_DEPTH_MAX {
            return Err(unmet(chain, true));
        }
        if self.lang.get(LangItem::Copy) == Some(goal.def)
            && let Some(found) = self.builtin_copy(goal, env, depth, chain)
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
                self.solve_at(sub, env, depth + 1, chain)?;
            }
            return Ok(Source::Builtin);
        }
        if let TyKind::Dyn(dyn_ty) = self.types[self.self_arg(goal)]
            && self.dyn_traits(dyn_ty).contains(&goal)
        {
            return Ok(Source::Dyn(dyn_ty));
        }
        if self.env_holds(goal, env) {
            return Ok(Source::Bound);
        }
        let Some((block, args)) = self.impl_of(goal) else {
            return Err(unmet(chain, false));
        };
        let bounds = self.impl_bounds[block].clone();
        chain.push(block);
        for nth in bounds {
            let bound = self.predicates[index::to_usize(nth)].trait_ref;
            let sub = TraitRef {
                def: bound.def,
                args: self.subst_args(bound.args, args),
            };
            if let Err(unmet) = self.solve_at(sub, env, depth + 1, chain) {
                chain.pop();
                return Err(unmet);
            }
        }
        chain.pop();
        Ok(Source::Impl { block, args })
    }

    /// The impl whose header is `goal`, with the arguments of its parameters: one or none,
    /// as no two impls overlap. Whether its bounds hold is not asked.
    fn impl_of(&mut self, goal: TraitRef) -> Option<(ImplId, ArgsId)> {
        let (block, args) = self.match_impl(goal.def, &self.args[goal.args])?;
        Some((block, self.args.intern(&args)))
    }

    /// The impl of the trait `trait_def` whose header is `target`, as
    /// [`impl_of`](Self::impl_of).
    pub(crate) fn match_impl(
        &self,
        trait_def: DefId,
        target: &[Arg],
    ) -> Option<(ImplId, Vec<Arg>)> {
        let first = self
            .trait_impls
            .partition_point(|&(def, _)| def < trait_def);
        for &(def, block) in &self.trait_impls[first..] {
            if def != trait_def {
                break;
            }
            let Some(header) = self.impls[block].header() else {
                continue;
            };
            let row = self.impl_generics[block].clone();
            let mut bindings = vec![None; index::to_usize(row.end - row.start)];
            if self.match_args(&self.args[header.args], target, &mut bindings) {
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
    /// operator it has, of two operands of the one type.
    pub(crate) fn has_builtin(&self, goal: TraitRef) -> bool {
        let Some(item) = self.lang.item_of(goal.def) else {
            return false;
        };
        let args = &self.args[goal.args];
        args.iter().all(|&arg| arg == args[0])
            && LangOperator::is_builtin(item, self.types[self.self_arg(goal)])
    }

    /// The operator that a call of `called`, whose arguments hold no parameter, is: where it
    /// is of a trait the compiler gives the type.
    pub(crate) fn builtin_operator(&self, called: Instance) -> Option<LangOperator> {
        let Instance { def, args } = called;
        let Parent::Trait(trait_def) = self.defs[def].parent else {
            return None;
        };
        let item = self.lang.item_of(trait_def)?;
        let operator = LangOperator::find(item, &self.symbols[self.defs[def].name])?;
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
        let stated = self.args[header.args].iter().find_map(|&arg| match arg {
            Arg::Ty(ty) if !matches!(self.types[ty], TyKind::Param(_)) => Some(ty),
            Arg::Ty(_) | Arg::Value(_) => None,
        });
        // `isize` has every operator an integer has.
        let ty = stated.unwrap_or_else(|| self.types.intern(TyKind::Int(IntType::Isize)));
        let args = vec![Arg::Ty(ty); self.args[header.args].len()];
        let args = self.args.intern(&args);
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
        env: &Range<u32>,
        depth: u32,
        chain: &mut Vec<ImplId>,
    ) -> Option<Result<Source, Unmet>> {
        let unmet = |chain: &Vec<ImplId>| Unmet {
            goal,
            chain: chain.clone(),
            is_too_deep: false,
        };
        let parts = match self.copy_rule(self.self_arg(goal)) {
            CopyRule::Copied => return Some(Ok(Source::Builtin)),
            CopyRule::Moved => return Some(Err(unmet(chain))),
            CopyRule::Parts(parts) => parts,
            CopyRule::Impl => return None,
        };
        for part in parts {
            let args = self.args.intern(&[Arg::Ty(part)]);
            let sub = TraitRef {
                def: goal.def,
                args,
            };
            if let Err(unmet) = self.solve_at(sub, env, depth + 1, chain) {
                return Some(Err(unmet));
            }
        }
        Some(Ok(Source::Builtin))
    }

    /// Whether a bound of `env`, or a trait one of them is bounded by in turn, is `goal`.
    fn env_holds(&mut self, goal: TraitRef, env: &Range<u32>) -> bool {
        let mut open: Vec<TraitRef> = self.predicates
            [index::to_usize(env.start)..index::to_usize(env.end)]
            .iter()
            .map(|bound| bound.trait_ref)
            .collect();
        let mut seen = 0;
        while let Some(held) = open.pop() {
            if held == goal {
                return true;
            }
            // Traits that bound each other are reported, and this stops where they are.
            seen += 1;
            if seen > Self::SOLVE_DEPTH_MAX {
                return false;
            }
            self.supertraits(held, &mut open);
        }
        false
    }

    /// Pushes to `out` what the trait of `held` bounds its `Self` by, its arguments put in.
    pub(crate) fn supertraits(&mut self, held: TraitRef, out: &mut Vec<TraitRef>) {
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
    /// where the impl is one reported.
    pub(crate) fn instance_of(&mut self, def: DefId, args: ArgsId) -> Result<Called, Reported> {
        let Parent::Trait(trait_def) = self.defs[def].parent else {
            return Ok(Called::Instance(Instance { def, args }));
        };
        let count = self.generics[trait_def].len();
        let trait_args: Vec<Arg> = self.args[args][..count].to_vec();
        let trait_args = self.args.intern(&trait_args);
        let goal = TraitRef {
            def: trait_def,
            args: trait_args,
        };
        let found = self.solve(goal, 0..0);
        if let Ok(Source::Dyn(dyn_ty)) = found {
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
                Some(&written) => {
                    let mut all = self.args[impl_args].to_vec();
                    all.extend_from_slice(&self.args[args][count..]);
                    Instance {
                        def: written,
                        args: self.args.intern(&all),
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
        match self.values[pattern] {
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
                TyKind::Dyn(DynTy { def, args }),
                TyKind::Dyn(DynTy {
                    def: to,
                    args: to_args,
                }),
            )
            | (
                TyKind::Closure(ClosureTy { def, args }),
                TyKind::Closure(ClosureTy {
                    def: to,
                    args: to_args,
                }),
            ) => def == to && self.match_args(&self.args[args], &self.args[to_args], bindings),
            (
                TyKind::Fn(FnTy {
                    params,
                    ret,
                    given: declared,
                }),
                TyKind::Fn(FnTy {
                    params: to,
                    ret: to_ret,
                    given,
                }),
            ) => {
                let count = self.ty_lists[params].len();
                count == self.ty_lists[to].len()
                    && (0..count).all(|nth| {
                        let (param, to) = (self.ty_lists[params][nth], self.ty_lists[to][nth]);
                        self.match_ty(param, to, bindings)
                    })
                    && self.match_ty(ret, to_ret, bindings)
                    && *self.given_in(ret, declared, to_ret) == self.given_regions[given]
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
                let (fields, to) = (&self.tuples[fields], &self.tuples[to]);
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
        let (a, b) = (&self.args[a], &self.args[b]);
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(&a, &b)| self.unify((a, Side::A), (b, Side::B), &mut holes, 0))
    }

    /// Whether the types `a` and `b`, of one scope of `count` generic parameters, are written
    /// alike: they differ at most in which regions of a `fn`'s result are given, as a type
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
        // Neither is a parameter: what is one interned value on both sides is equal.
        if a.0 == b.0 {
            return true;
        }
        let ((Arg::Ty(ta), side_a), (Arg::Ty(tb), side_b)) = (a, b) else {
            return false;
        };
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
                TyKind::Dyn(DynTy { def, args }),
                TyKind::Dyn(DynTy {
                    def: other,
                    args: other_args,
                }),
            )
            | (
                TyKind::Closure(ClosureTy { def, args }),
                TyKind::Closure(ClosureTy {
                    def: other,
                    args: other_args,
                }),
            ) => {
                def == other
                    && self.args[args]
                        .iter()
                        .zip(&self.args[other_args])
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
                let (fields, other) = (&self.tuples[fields], &self.tuples[other]);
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
                TyKind::Fn(FnTy { params, ret, .. }),
                TyKind::Fn(FnTy {
                    params: other,
                    ret: other_ret,
                    ..
                }),
            ) => {
                let count = self.ty_lists[params].len();
                count == self.ty_lists[other].len()
                    && (0..count).all(|nth| {
                        let (param, other) =
                            (self.ty_lists[params][nth], self.ty_lists[other][nth]);
                        let (x, y) = pair(Arg::Ty(param), Arg::Ty(other));
                        self.unify(x, y, holes, depth + 1)
                    })
                    && {
                        let (x, y) = pair(Arg::Ty(ret), Arg::Ty(other_ret));
                        self.unify(x, y, holes, depth + 1)
                    }
            }
            _ => false,
        }
    }

    /// The parameter an argument is, as a hole of a unification.
    fn hole(&self, arg: Arg) -> Option<u32> {
        match arg {
            Arg::Ty(ty) => match self.types[ty] {
                TyKind::Param(param) => Some(param.index),
                _ => None,
            },
            Arg::Value(value) => match self.values[value] {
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
        let parts: Vec<Arg> = match self.types[ty] {
            TyKind::Adt { args, .. }
            | TyKind::Dyn(DynTy { args, .. })
            | TyKind::Closure(ClosureTy { args, .. }) => self.args[args].to_vec(),
            TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } | TyKind::Slice(pointee) => {
                vec![Arg::Ty(pointee)]
            }
            TyKind::Fn(FnTy { params, ret, .. }) => self.ty_lists[params]
                .iter()
                .chain([&ret])
                .map(|&ty| Arg::Ty(ty))
                .collect(),
            TyKind::Tuple(fields) => self.tuples[fields]
                .iter()
                .map(|field| Arg::Ty(field.ty))
                .collect(),
            TyKind::Array { elem, len } => vec![Arg::Ty(elem), Arg::Value(len)],
            _ => Vec::new(),
        };
        parts
            .into_iter()
            .any(|part| self.holds_hole((part, arg.1), hole, holes, depth + 1))
    }

    /// The type an associated type is where its arguments name an impl: the impl's, with its
    /// arguments put in. One whose arguments name none stays itself.
    pub(crate) fn normalize(&mut self, assoc: AssocTy) -> TyId {
        let Parent::Trait(trait_def) = self.defs[assoc.item].parent else {
            unreachable!("an associated type is a trait's");
        };
        let goal = TraitRef {
            def: trait_def,
            args: assoc.args,
        };
        if self.has_builtin(goal) {
            if self.lang.get(LangItem::Parse) == Some(trait_def) {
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
            let name = self.defs[assoc.item].name;
            if let Some(&value) = self.impl_items.get(&(block, name)) {
                match self.assoc_values.get(&value) {
                    Some(&Ok(ty)) => return self.subst(ty, args),
                    // An impl that states none is reported.
                    Some(&Err(Reported(()))) => return self.types.intern(TyKind::Error),
                    None => {}
                }
            }
        }
        self.types.intern(TyKind::Assoc(assoc))
    }
}
