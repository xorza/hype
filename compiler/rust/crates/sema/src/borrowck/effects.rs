//! That an effect's implementation is reached by one operation at a time. What is passed for
//! an effect is copied and lends nothing, so no loan says that one operation runs inside
//! another: this holds that nothing an operation, or an implementation, is given can call one.
//! An effect made for sharing between threads changes nothing through its operations, so there
//! one may run inside another.

use alloc::vec::Vec;

use collections::{BitSet, index};

use crate::borrowck::Borrowck;
use crate::borrowck::regions::{PlaceRegions, Region, RegionId};
use crate::mir::lower::{Given, GivenAs, Implementation};
use crate::mir::{Callee, Mir, Operand, Point, Rvalue, Statement, Terminator};
use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::effect_error::{EffectError, EffectHeld};
use crate::program::ty::{Arg, DynTy, TyId, TyKind};

/// Where a closure a value holds may come from.
#[derive(Debug, Clone, Copy)]
struct Origin {
    regions: PlaceRegions,
    held: OriginOf,
}

#[derive(Debug, Clone, Copy)]
enum OriginOf {
    /// What the body passes for the effect: only a closure that uses it holds it.
    Effect(DefId),
    /// A value of the caller's, which may hold any closure of its.
    Unknown(EffectHeld),
}

/// Which effects a closure is not to use.
#[derive(Debug, Clone, Copy)]
enum Refused {
    One(DefId),
    Any,
}

impl Borrowck<'_> {
    /// Holds each operation the body calls to be given no closure that may use its effect, and
    /// the value of each `with` to hold none that uses any: an operation of one effect could
    /// call it while another's runs. Both go by the regions, which each value a closure is
    /// put in shares with what the closure holds.
    pub(super) fn check_effects(&mut self, errors: &mut Vec<SemaError>) {
        let (program, mir) = (self.program, self.mir);
        let mut operations = Vec::new();
        for block in mir.blocks.ids() {
            if let Terminator::Call {
                callee: Callee::Item { def, .. },
                args,
                ..
            } = mir.blocks[block].terminator
                && let Some(effect) = program.operation_of(def)
            {
                let run = &mir.blocks[block].statements;
                let at = Point {
                    block,
                    statement: run.end - run.start,
                };
                for &arg in &mir.operands(args)[1..] {
                    if let Operand::Copy(place) | Operand::Move(place) = arg
                        && program.may_reach(mir.place_ty(program, place))
                        && !program.is_shared_effect(effect)
                    {
                        operations.push((effect, place, at));
                    }
                }
            }
        }
        let implementations: Vec<Implementation> = self
            .lowered
            .implementations
            .iter()
            .copied()
            .filter(|made| program.may_hold_effect(mir.locals[made.local].ty))
            .collect();
        if operations.is_empty() && implementations.is_empty() {
            return;
        }
        let origins = self.origins();
        for (effect, place, at) in operations {
            let (_, regions) = self.place(place, at);
            if let Some(held) = self.held(&origins, regions, Refused::One(effect)) {
                let at = self.location(self.node(at));
                errors.push(SemaError::Effect(EffectError::OperationReached {
                    effect,
                    held,
                    at,
                }));
            }
        }
        for Implementation {
            effect,
            local,
            node,
        } in implementations
        {
            let regions = self.regions.of_local(local);
            let held = self
                .held(&origins, regions, Refused::Any)
                // One held by value has no region here.
                .or_else(|| {
                    let ty = mir.locals[local].ty;
                    program
                        .holds_param(ty, self.body.def)
                        .then_some(EffectHeld::Param)
                });
            if let Some(held) = held {
                let at = self.location(node);
                errors.push(SemaError::Effect(EffectError::ImplementationReaches {
                    effect,
                    held,
                    at,
                }));
            }
        }
    }

    /// Everything in the body a closure that uses an effect may come from: what is passed for
    /// one, what the caller gives, and each value of a type parameter's type where a `dyn` or a
    /// `fn` hides it.
    fn origins(&mut self) -> Vec<Origin> {
        let (program, mir) = (self.program, self.mir);
        let mut origins = Vec::new();
        let start = Point {
            block: Mir::ENTRY,
            statement: 0,
        };
        for &Given { place, given } in &self.lowered.given {
            let (ty, regions) = self.place(place, start);
            let held = match given {
                GivenAs::Effect(effect) => OriginOf::Effect(effect),
                GivenAs::Value(_) if !program.may_hold_effect(ty) => continue,
                GivenAs::Value(name) => OriginOf::Unknown(EffectHeld::Unknown(name)),
            };
            origins.push(Origin { regions, held });
        }
        for block in mir.blocks.ids() {
            for (statement, &each) in (0..).zip(mir.statements(block)) {
                let (place, erased) = match each {
                    Statement::Assign(
                        place,
                        Rvalue::Erase {
                            operand: Operand::Copy(from) | Operand::Move(from),
                            ..
                        },
                    ) => (place, program.pointee(mir.place_ty(program, from))),
                    Statement::Assign(place, Rvalue::Own { place: from, .. }) => {
                        (place, mir.place_ty(program, from))
                    }
                    _ => continue,
                };
                // An implementation made a pair is of a parameter that stands for one alone.
                if !program.holds_param(erased, self.body.def) {
                    continue;
                }
                let (_, regions) = self.place(place, Point { block, statement });
                let held = OriginOf::Unknown(EffectHeld::Param);
                origins.push(Origin { regions, held });
            }
        }
        origins
    }

    /// What of `origins` a value whose regions are `regions` may hold that is `refused`.
    fn held(
        &self,
        origins: &[Origin],
        regions: PlaceRegions,
        refused: Refused,
    ) -> Option<EffectHeld> {
        let mut found = None;
        for origin in origins {
            let held = match (origin.held, refused) {
                (OriginOf::Effect(effect), Refused::One(one)) if effect != one => continue,
                (OriginOf::Effect(_), _) => EffectHeld::Used,
                (OriginOf::Unknown(held), _) => held,
            };
            // The one that is known says the most.
            if found.is_some() && held != EffectHeld::Used {
                continue;
            }
            if self.reaches(origin.regions, regions) {
                found = Some(held);
                if held == EffectHeld::Used {
                    break;
                }
            }
        }
        found
    }

    /// Whether a value of any region of `from` may have gone to a place of any of `to`.
    fn reaches(&self, from: PlaceRegions, to: PlaceRegions) -> bool {
        let mut is_seen: BitSet<Region> = BitSet::new(index::from_usize(self.regions.values.len()));
        let mut open: Vec<RegionId> = Vec::new();
        for region in self.regions.iter(from) {
            is_seen.insert(region);
            open.push(region);
        }
        while let Some(long) = open.pop() {
            for constraint in &self.regions.constraints {
                if constraint.long == long && !is_seen.contains(constraint.short) {
                    is_seen.insert(constraint.short);
                    open.push(constraint.short);
                }
            }
        }
        self.regions.iter(to).any(|region| is_seen.contains(region))
    }
}

impl Program {
    /// Whether a value of the type may use an effect: it holds a reference to an implementation, or
    /// may hold a closure.
    fn may_hold_effect(&self, ty: TyId) -> bool {
        self.any_held(ty, true, &mut Vec::new(), &|kind| {
            matches!(kind, TyKind::Dyn(_)) || Self::may_be_closure(kind)
        })
    }

    /// Whether a value of the type may reach an effect whose operations change its
    /// implementation: it may hold a closure. An effect made for sharing reaches no other.
    fn may_reach(&self, ty: TyId) -> bool {
        self.any_held(ty, true, &mut Vec::new(), &|kind| match kind {
            TyKind::Dyn(DynTy { def, .. }) => !self.is_effect(def),
            _ => Self::may_be_closure(kind),
        })
    }

    /// Whether a type, no `dyn`, may be a closure's: a `fn` and a type parameter hide what they
    /// are.
    const fn may_be_closure(kind: TyKind) -> bool {
        matches!(
            kind,
            TyKind::Fn(_) | TyKind::Closure(_) | TyKind::Param(_) | TyKind::Assoc(_)
        )
    }

    /// Whether a value of the type, in the body of `def`, holds one of a type parameter's
    /// type, what a closure captures with it. A parameter that stands for an implementation
    /// is no type a value has.
    fn holds_param(&self, ty: TyId, def: DefId) -> bool {
        let written = self.written_generic_count(def);
        self.any_held(ty, true, &mut Vec::new(), &|kind| match kind {
            TyKind::Param(param) => param.index < written,
            TyKind::Assoc(_) => true,
            _ => false,
        })
    }

    /// Whether `ty`, or the type of any value one of it holds or refers to, `is_one`. A struct's
    /// parameter is asked of its argument alone: `is_arg` says that `ty` is no field as its
    /// struct declares it. `seen` holds the structs being read.
    fn any_held(
        &self,
        ty: TyId,
        is_arg: bool,
        seen: &mut Vec<DefId>,
        is_one: &impl Fn(TyKind) -> bool,
    ) -> bool {
        let kind = self.types[ty];
        if matches!(kind, TyKind::Param(_)) && !is_arg {
            return false;
        }
        if is_one(kind) {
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
                if self.types.args[args].iter().any(|&arg| match arg {
                    Arg::Ty(arg) => self.any_held(arg, is_arg, seen, is_one),
                    Arg::Value(_) => false,
                }) {
                    return true;
                }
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
            _ => false,
        }
    }
}
