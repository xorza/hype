//! Which parameters of a struct or an enum are held behind a reference, and the regions a type has.

use hype_collections::index;
use hype_syntax::Mutability;

use crate::program::Program;
use crate::program::adt_region::{AdtRegion, Variance};
use crate::program::def::DefId;
use crate::program::generic_param::Held;
use crate::program::ty::{Arg, ArgsId, ParamTy, TupleId, TyId, TyKind};

impl Program {
    /// Finds the region of each struct and enum that holds a reference, once every one's
    /// fields are read and none holds itself by value. What one holds of its fields' only
    /// grows, from nothing to a region that holds a `&mut` and is invariant, so each round
    /// but the last makes one of the three steps for some struct or enum.
    pub(crate) fn find_adt_regions(&mut self) {
        let defs = self.defs.len();
        for _ in 0..=3 * defs {
            let mut is_changed = false;
            for def in self.defs.ids() {
                // One whose fields are an error holds what is reported.
                let Some(fields) = self.adt_fields(def) else {
                    continue;
                };
                let found = self
                    .fields(fields)
                    .iter()
                    .filter_map(|field| self.field_region(field.ty))
                    .reduce(AdtRegion::join);
                if let Some(found) = found
                    && self.adt_regions.get(&def) != Some(&found)
                {
                    self.adt_regions.insert(def, found);
                    is_changed = true;
                }
            }
            if !is_changed {
                return;
            }
        }
        unreachable!("each round but the last makes a step");
    }

    /// Finds how the fields of each generic struct and enum hold its type parameters, once
    /// every one's fields are read. What is found only grows, two flags a parameter, so
    /// each round but the last sets one.
    pub(crate) fn find_held_params(&mut self) {
        let params = self.generic_params.len();
        for _ in 0..=2 * params {
            let mut is_changed = false;
            for def in self.defs.ids() {
                if self.generics[def].is_empty() {
                    continue;
                }
                let Some(fields) = self.adt_fields(def) else {
                    continue;
                };
                for field in fields {
                    let ty = self.fields[index::to_usize(field)].ty;
                    let start = self.generics[def].start;
                    is_changed |= self.hold_params(start, ty, Held::BY_VALUE);
                }
            }
            if !is_changed {
                return;
            }
        }
        unreachable!("each round but the last sets a flag");
    }

    /// Marks each type parameter of the run at `start` that a field of the type `ty` holds,
    /// as `held` says the field holds the type: whether anything changed.
    fn hold_params(&mut self, start: u32, ty: TyId, held: Held) -> bool {
        match self.types[ty] {
            TyKind::Param(ParamTy { index, .. }) => {
                let param = &mut self.generic_params[index::to_usize(start + index)].held;
                let joined = param.join(held);
                let is_changed = *param != joined;
                *param = joined;
                is_changed
            }
            TyKind::Ref {
                mutability,
                pointee,
            }
            | TyKind::Ptr {
                mutability,
                pointee,
            } => {
                let held = Held {
                    by_value: false,
                    invariant: held.invariant || mutability == Mutability::Mutable,
                };
                self.hold_params(start, pointee, held)
            }
            TyKind::Tuple(fields) => {
                let mut is_changed = false;
                for nth in 0..self.tuples[fields].len() {
                    is_changed |= self.hold_params(start, self.tuples[fields][nth].ty, held);
                }
                is_changed
            }
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => self.hold_params(start, elem, held),
            TyKind::Adt { def, args } => {
                let mut is_changed = false;
                for nth in 0..self.args[args].len() {
                    let Arg::Ty(arg) = self.args[args][nth] else {
                        continue;
                    };
                    let inner =
                        self.generic_params[index::to_usize(self.generics[def].start) + nth].held;
                    let held = Held {
                        by_value: held.by_value && inner.by_value,
                        invariant: held.invariant || inner.invariant,
                    };
                    is_changed |= self.hold_params(start, arg, held);
                }
                is_changed
            }
            _ => false,
        }
    }

    /// What a field of the type gives its struct's region: every region of the field is the
    /// struct's one, which is invariant where any of them is.
    fn field_region(&self, ty: TyId) -> Option<AdtRegion> {
        let mut variance = None;
        self.region_variances(ty, Variance::Covariant, |each| {
            variance = Some(variance.map_or(each, |found: Variance| found.max(each)));
        });
        let holds_mut = match self.types[ty] {
            TyKind::Ref { mutability, .. } => mutability == Mutability::Mutable,
            // It owns what its closure captured, and changes it as it is called.
            TyKind::Fn(_) => true,
            TyKind::Closure(_) => self
                .field_region(self.captures(ty))
                .is_some_and(|region| region.holds_mut),
            TyKind::Adt { def, args } => self
                .adt_region(def, args)
                .is_some_and(|region| region.holds_mut),
            TyKind::Tuple(fields) => self
                .tuple_region(fields)
                .is_some_and(|region| region.holds_mut),
            TyKind::Array { elem, .. }
            | TyKind::Slice(elem)
            | TyKind::Ptr { pointee: elem, .. } => self
                .field_region(elem)
                .is_some_and(|region| region.holds_mut),
            _ => false,
        };
        variance.map(|variance| AdtRegion {
            holds_mut,
            variance,
        })
    }

    /// The one region of a struct or an enum with its arguments: its fields' own, and every
    /// region of a type argument, which is invariant where the parameter stands behind a
    /// `&mut`. A parameter has none in the body it is declared for: what a call gives it is
    /// held to the call.
    pub(super) fn adt_region(&self, def: DefId, args: ArgsId) -> Option<AdtRegion> {
        let mut region = self.adt_regions.get(&def).copied();
        for (nth, &arg) in self.args[args].iter().enumerate() {
            let Arg::Ty(arg) = arg else {
                continue;
            };
            let Some(mut inner) = self.field_region(arg) else {
                continue;
            };
            let param = &self.generic_params[index::to_usize(self.generics[def].start) + nth];
            if param.held.invariant {
                inner.variance = Variance::Invariant;
            }
            region = Some(region.map_or(inner, |region| region.join(inner)));
        }
        region
    }

    /// Each region of a type in its order, with how it relates where a value of the type is
    /// given to a place of it, under `outer`: a reference's own, then those of what it refers
    /// to, then a struct's one.
    pub(crate) fn region_variances(
        &self,
        ty: TyId,
        outer: Variance,
        mut each: impl FnMut(Variance),
    ) {
        let (mut ty, mut variance) = (ty, outer);
        loop {
            match self.types[ty] {
                TyKind::Ref {
                    mutability,
                    pointee,
                } => {
                    each(variance);
                    if mutability == Mutability::Mutable {
                        variance = Variance::Invariant;
                    }
                    ty = pointee;
                }
                // No loan: the regions of what it points to, as Rust's `*const T` is
                // covariant in `T` and `*mut T` invariant.
                TyKind::Ptr {
                    mutability,
                    pointee,
                } => {
                    if mutability == Mutability::Mutable {
                        variance = Variance::Invariant;
                    }
                    ty = pointee;
                }
                // How long what its closure captured lives, which no call of it gives out:
                // `fn` is `dyn Trait + 'a` to Rust.
                TyKind::Fn(_) => {
                    each(variance);
                    return;
                }
                // Its captures, as a tuple of them.
                TyKind::Closure(_) => ty = self.captures(ty),
                TyKind::Adt { def, args } => {
                    if let Some(region) = self.adt_region(def, args) {
                        each(variance.max(region.variance));
                    }
                    return;
                }
                // A struct with no name, which has one region as a struct does.
                TyKind::Tuple(fields) => {
                    if let Some(region) = self.tuple_region(fields) {
                        each(variance.max(region.variance));
                    }
                    return;
                }
                // Its values, which have one region as a struct's fields do.
                TyKind::Array { elem, .. } | TyKind::Slice(elem) => {
                    if let Some(region) = self.field_region(elem) {
                        each(variance.max(region.variance));
                    }
                    return;
                }
                _ => return,
            }
        }
    }

    /// The one region of a tuple whose fields hold a reference.
    fn tuple_region(&self, fields: TupleId) -> Option<AdtRegion> {
        self.tuples[fields]
            .iter()
            .filter_map(|field| self.field_region(field.ty))
            .reduce(AdtRegion::join)
    }

    /// How many regions a type has: one a reference, and a struct's, an enum's or a tuple's
    /// one.
    pub(crate) fn region_count(&self, ty: TyId) -> u32 {
        let mut count = 0;
        self.region_variances(ty, Variance::Covariant, |_| count += 1);
        count
    }
}
