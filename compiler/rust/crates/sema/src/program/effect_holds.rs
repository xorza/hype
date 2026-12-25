//! Where a type has what may ask an implementation of an effect.

use alloc::vec::Vec;

use collections::index;

use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::ty::{Arg, ArgsId, DynTy, FnTy, TyId, TyKind};

/// What a value may ask an effect through, and a region of its type that leads to it: its own, or
/// that of a reference or a struct around it, which what is taken out of the value has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EffectHold {
    /// The position among the type's regions: `None` for a value of a type parameter's type, which
    /// has none.
    pub(crate) region: Option<u32>,
    /// The position of the region of what asks: `None` where that is of a type parameter's type,
    /// which may be any.
    pub(crate) of: Option<u32>,
}

/// The holds of one effect in types of one body, whose first `written` generic parameters are types a
/// value has: those after them stand for implementations.
#[derive(Debug)]
pub(crate) struct EffectHolds<'a> {
    program: &'a Program,
    effect: DefId,
    written: u32,
}

impl<'a> EffectHolds<'a> {
    pub(crate) fn new(program: &'a Program, effect: DefId, body: DefId) -> Self {
        Self {
            program,
            effect,
            written: program.written_generic_count(body),
        }
    }

    /// Those of a value of the type `ty`. What a body passes for an effect has none, as it is what is
    /// in force there.
    pub(crate) fn of(&self, ty: TyId) -> Vec<EffectHold> {
        let mut found = Vec::new();
        let count = self.walk(ty, 0, &mut found);
        debug_assert_eq!(count, self.program.region_count(ty));
        found
    }

    /// Adds those of `ty`, whose regions start at `first`, and gives the position after its last.
    fn walk(&self, ty: TyId, first: u32, found: &mut Vec<EffectHold>) -> u32 {
        let program = self.program;
        if program.effect_of_pair(ty).is_some() {
            return first + program.region_count(ty);
        }
        let start = found.len();
        match program.types[ty] {
            TyKind::Param(param) => {
                if param.index < self.written {
                    found.push(EffectHold::PARAM);
                }
                first
            }
            TyKind::Assoc(_) => {
                found.push(EffectHold::PARAM);
                first
            }
            TyKind::Ref { pointee, .. } => {
                let next = self.walk(pointee, first + 1, found);
                Self::enclose(first, start, found);
                next
            }
            TyKind::Ptr { pointee: inner, .. }
            | TyKind::Array { elem: inner, .. }
            | TyKind::Slice(inner) => self.walk(inner, first, found),
            TyKind::Tuple(fields) => program.types.tuples[fields]
                .iter()
                .fold(first, |next, field| self.walk(field.ty, next, found)),
            TyKind::Closure(_) => self.walk(program.captures(ty), first, found),
            TyKind::Adt { def, args } => {
                if !program.adt_regions.contains_key(&def) {
                    return self.walk_args(&program.types.args[args], first, found);
                }
                if program.fields_may_ask(def, self.effect, &mut Vec::new()) {
                    found.push(EffectHold::own(first));
                }
                let next = self.walk_args(&program.types.args[args], first + 1, found);
                Self::enclose(first, start, found);
                next
            }
            TyKind::Dyn(DynTy { def, args, .. }) => {
                if program.trait_may_ask(def, self.effect, &mut Vec::new()) {
                    found.push(EffectHold::own(first));
                }
                let next = self.walk_args(&program.types.args[args], first + 1, found);
                Self::enclose(first, start, found);
                next
            }
            TyKind::Fn(fn_ty) => {
                self.walk_fn(fn_ty, first, found);
                Self::enclose(first, start, found);
                first + program.region_count(ty)
            }
            _ => first,
        }
    }

    fn walk_args(&self, args: &[Arg], first: u32, found: &mut Vec<EffectHold>) -> u32 {
        args.iter().fold(first, |next, &arg| match arg {
            Arg::Ty(arg) => self.walk(arg, next, found),
            Arg::Value(_) => next,
        })
    }

    /// A `fn` whose own region is at `first` gives what its closure holds: a region of its result is one
    /// of the type's where it is given, and else the `fn`'s own. What the closure asks of what it holds,
    /// whoever wrote it declares.
    fn walk_fn(&self, fn_ty: FnTy, first: u32, found: &mut Vec<EffectHold>) {
        let program = self.program;
        let given = &program.positions[fn_ty.given];
        let of_type = |position: u32| {
            let nth = given.iter().position(|&given| given == position);
            nth.map_or(first, |nth| first + 1 + index::from_usize(nth))
        };
        let mut of_result = Vec::new();
        self.walk(fn_ty.ret, 0, &mut of_result);
        found.extend(of_result.iter().map(|hold| EffectHold {
            region: hold.region.map(of_type),
            of: hold.of.map(of_type),
        }));
    }

    /// Adds that the region at `outer` leads to what each hold from `start` on is of.
    fn enclose(outer: u32, start: usize, found: &mut Vec<EffectHold>) {
        for nth in start..found.len() {
            let hold = EffectHold {
                region: Some(outer),
                of: found[nth].of,
            };
            if !found[start..].contains(&hold) {
                found.push(hold);
            }
        }
    }
}

impl EffectHold {
    /// A value of a type parameter's type.
    const PARAM: Self = Self {
        region: None,
        of: None,
    };

    const fn own(region: u32) -> Self {
        Self {
            region: Some(region),
            of: Some(region),
        }
    }

    /// Whether it is what asks, and no region that leads to it.
    pub(crate) fn is_own(self) -> bool {
        self.region == self.of
    }
}

impl Program {
    /// Whether a function of the trait `def`, or of one it builds on, asks an implementation of
    /// `effect`, or gives what may: `def` is the effect itself, or a trait a `dyn` hides a value
    /// behind. An implementation of another effect holds none.
    fn trait_may_ask(&self, def: DefId, effect: DefId, seen: &mut Vec<DefId>) -> bool {
        if self.is_effect(def) {
            return def == effect;
        }
        if seen.contains(&def) {
            return false;
        }
        seen.push(def);
        for (&(of, _), &item) in &self.trait_items {
            if of != def || self.defs[item].kind != DefKind::Fn {
                continue;
            }
            let signature = self.signature(item);
            let mut effects = self.effects[signature.effects].iter();
            if effects.any(|used| used.def == effect) || self.may_ask(signature.ret, effect, seen) {
                return true;
            }
        }
        self.bounds_of(def).iter().any(|bound| {
            let bound = bound.trait_ref;
            self.args_may_ask(bound.args, effect, seen)
                || self.trait_may_ask(bound.def, effect, seen)
        })
    }

    fn args_may_ask(&self, args: ArgsId, effect: DefId, seen: &mut Vec<DefId>) -> bool {
        let mut args = self.types.args[args].iter();
        args.any(|&arg| matches!(arg, Arg::Ty(ty) if self.may_ask(ty, effect, seen)))
    }

    /// Whether what the fields of a struct or an enum hold as declared, a parameter's argument
    /// aside, may ask an implementation of `effect`.
    fn fields_may_ask(&self, def: DefId, effect: DefId, seen: &mut Vec<DefId>) -> bool {
        self.any_field_held(def, seen, &|kind, seen| {
            self.kind_may_ask(kind, effect, seen)
        })
    }

    /// Whether a value of a type as a declaration writes it, a parameter's argument aside, may ask an
    /// implementation of `effect`.
    fn may_ask(&self, ty: TyId, effect: DefId, seen: &mut Vec<DefId>) -> bool {
        self.any_held(ty, false, seen, &|kind, seen| {
            self.kind_may_ask(kind, effect, seen)
        })
    }

    fn kind_may_ask(&self, kind: TyKind, effect: DefId, seen: &mut Vec<DefId>) -> bool {
        match kind {
            TyKind::Assoc(_) => true,
            TyKind::Dyn(DynTy { def, args, .. }) => {
                self.trait_may_ask(def, effect, seen) || self.args_may_ask(args, effect, seen)
            }
            TyKind::Fn(fn_ty) => self.may_ask(fn_ty.ret, effect, seen),
            _ => false,
        }
    }

    /// Whether `ty`, or the type of any value one of it holds or refers to, `is_one`. A struct's
    /// parameter is asked of its argument alone: `is_arg` says that `ty` is no field as its
    /// struct declares it. `seen` holds the structs being read.
    pub(crate) fn any_held(
        &self,
        ty: TyId,
        is_arg: bool,
        seen: &mut Vec<DefId>,
        is_one: &impl Fn(TyKind, &mut Vec<DefId>) -> bool,
    ) -> bool {
        let kind = self.types[ty];
        if matches!(kind, TyKind::Param(_)) && !is_arg {
            return false;
        }
        if is_one(kind, seen) {
            return true;
        }
        match kind {
            TyKind::Ref { pointee: inner, .. }
            | TyKind::Ptr { pointee: inner, .. }
            | TyKind::Array { elem: inner, .. }
            | TyKind::Slice(inner) => self.any_held(inner, is_arg, seen, is_one),
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.any_held(field.ty, is_arg, seen, is_one)),
            // In the types of its function's parameters, as the closure has them.
            TyKind::Closure(closure) => {
                let captures = self.closure_captures.get(&closure.def);
                let captures = *captures.expect("a closure's captures are settled");
                self.any_held(captures, is_arg, seen, is_one)
            }
            TyKind::Adt { def, args } => {
                self.types.args[args].iter().any(|&arg| match arg {
                    Arg::Ty(arg) => self.any_held(arg, is_arg, seen, is_one),
                    Arg::Value(_) => false,
                }) || self.any_field_held(def, seen, is_one)
            }
            _ => false,
        }
    }

    /// [`any_held`](Self::any_held) of the fields of a struct or an enum, as it declares them.
    fn any_field_held(
        &self,
        def: DefId,
        seen: &mut Vec<DefId>,
        is_one: &impl Fn(TyKind, &mut Vec<DefId>) -> bool,
    ) -> bool {
        if seen.contains(&def) {
            return false;
        }
        seen.push(def);
        self.adt_fields(def).is_some_and(|fields| {
            self.fields(fields)
                .iter()
                .any(|field| self.any_held(field.ty, false, seen, is_one))
        })
    }
}
