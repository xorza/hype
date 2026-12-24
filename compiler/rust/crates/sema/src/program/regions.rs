//! How a struct or an enum holds its parameters, and the regions a type has.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use collections::index;
use syntax::Mutability;

use crate::program::Program;
use crate::program::adt_region::{AdtRegion, DeclaredRegion, Variance};
use crate::program::assoc_regions::{ArgRegions, OfRegion};
use crate::program::error::SemaError;
use crate::program::error::marker_error::MarkerError;
use crate::program::generic_param::{ExactParam, Held};
use crate::program::ty::{
    Arg, ArgsId, AssocTy, ClosureTy, DynTy, FnTy, ParamTy, PositionsId, TyId, TyKind, TysId,
};

/// The `fn` that a type is, refers to or holds in a `Box`, and where the `fn`'s regions start
/// among the type's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FnRegions {
    pub(crate) start: u32,
    pub(crate) fn_ty: FnTy,
}

impl Program {
    /// Finds the own region of each struct and enum whose declaration writes a reference, once
    /// every one's fields are read and none holds itself by value. What one holds of its
    /// fields' only grows, from nothing to a region that holds a `&mut`, hides a type and is
    /// invariant, so each round but the last makes one of the four steps for some struct or
    /// enum.
    pub(crate) fn find_adt_regions(&mut self) {
        let defs = self.defs.len();
        for _ in 0..=4 * defs {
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
    /// every one's fields are read. A parameter that none uses may be used by its `unsafe` code in
    /// any way, so it is invariant, as one in `marked` is.
    pub(crate) fn find_held_params(&mut self, marked: &[ExactParam]) {
        self.hold_all_params();
        let mut is_known = vec![false; self.generic_params.len()];
        for def in self.defs.ids() {
            if self.adt_fields(def).is_none() {
                continue;
            }
            let run = self.generics[def].clone();
            for param in index::to_usize(run.start)..index::to_usize(run.end) {
                is_known[param] = true;
                let held = &mut self.generic_params[param].held;
                held.invariant |= !held.is_used;
            }
        }
        self.hold_all_params();
        for &ExactParam { param, at } in marked {
            let param = index::to_usize(param);
            if is_known[param] && self.generic_params[param].held.invariant {
                self.errors
                    .push(SemaError::Marker(MarkerError::ExactAlready { at }));
            }
        }
        for &ExactParam { param, .. } in marked {
            self.generic_params[index::to_usize(param)].held.invariant = true;
        }
        self.hold_all_params();
    }

    /// Adds to what each generic struct and enum holds of its type parameters what its fields say.
    /// It only grows, four flags a parameter, so each round but the last sets one.
    fn hold_all_params(&mut self) {
        let params = self.generic_params.len();
        for _ in 0..=4 * params {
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
            kind @ (TyKind::Ref {
                mutability,
                pointee,
            }
            | TyKind::Ptr {
                mutability,
                pointee,
            }) => {
                let held = Held {
                    by_value: false,
                    lent: held.lent || matches!(kind, TyKind::Ref { .. }),
                    invariant: held.invariant || mutability == Mutability::Mutable,
                    ..held
                };
                self.hold_params(start, pointee, held)
            }
            TyKind::Tuple(fields) => {
                let mut is_changed = false;
                for nth in 0..self.types.tuples[fields].len() {
                    is_changed |= self.hold_params(start, self.types.tuples[fields][nth].ty, held);
                }
                is_changed
            }
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => self.hold_params(start, elem, held),
            TyKind::Adt { def, args } => {
                let mut is_changed = false;
                for nth in 0..self.types.args[args].len() {
                    let Arg::Ty(arg) = self.types.args[args][nth] else {
                        continue;
                    };
                    let inner =
                        self.generic_params[index::to_usize(self.generics[def].start) + nth].held;
                    let held = Held {
                        by_value: held.by_value && inner.by_value,
                        lent: held.lent || inner.lent,
                        invariant: held.invariant || inner.invariant,
                        is_used: held.is_used && inner.is_used,
                    };
                    is_changed |= self.hold_params(start, arg, held);
                }
                is_changed
            }
            // The regions of what a `fn` gives, and of what it may keep of what it is given, are
            // the type's beside the `fn`'s own.
            TyKind::Fn(FnTy { params, ret, .. }) => {
                let given = Held {
                    by_value: false,
                    ..held
                };
                let kept = Held {
                    invariant: true,
                    ..given
                };
                let mut is_changed = self.hold_params(start, ret, given);
                for nth in 0..self.types.lists[params].len() {
                    is_changed |= self.hold_params(start, self.types.lists[params][nth], kept);
                }
                is_changed
            }
            // What an impl makes of an argument of its trait is not known here.
            TyKind::Assoc(AssocTy { args, .. }) | TyKind::Dyn(DynTy { args, .. }) => {
                let held = Held {
                    by_value: false,
                    invariant: true,
                    ..held
                };
                let mut is_changed = false;
                for nth in 0..self.types.args[args].len() {
                    if let Arg::Ty(arg) = self.types.args[args][nth] {
                        is_changed |= self.hold_params(start, arg, held);
                    }
                }
                is_changed
            }
            _ => false,
        }
    }

    /// What a field of the type gives its struct's own region: every region of the field's
    /// type as declared, which is invariant where any of them is. A parameter has none there:
    /// its argument's are beside the struct's own.
    fn field_region(&self, ty: TyId) -> Option<AdtRegion> {
        let mut variance = None;
        self.region_variances(ty, Variance::Covariant, &mut |each| {
            variance = Some(variance.map_or(each, |found: Variance| found.max(each)));
        });
        variance.map(|variance| AdtRegion {
            hides: self.hides(ty),
            variance,
        })
    }

    /// The type parameters a function of the parameters `params` may be handed a value of: those
    /// one of its parameters holds not behind a `&`. Where it keeps one hidden, in a
    /// `Box[dyn Trait]`, its caller holds the two together; it is refused in the body where it
    /// was lent one alone.
    pub(crate) fn handed_params(&self, params: TysId, handed: &mut Vec<u32>) {
        for &param in &self.types.lists[params] {
            self.params_at(param, false, &mut |param, is_lent| {
                if !is_lent {
                    handed.push(param);
                }
            });
        }
    }

    /// Each generic parameter a type holds, anywhere in it, by its position.
    pub(crate) fn params_in(&self, ty: TyId, each: &mut impl FnMut(u32)) {
        self.params_at(ty, false, &mut |param, _| each(param));
    }

    /// Whether a `fn` that has a generic parameter in its result or in a parameter of its own
    /// stands anywhere in the type.
    pub(crate) fn gives_param(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Fn(FnTy { params, ret, .. }) => {
                let mut is_found = false;
                for &ty in self.types.lists[params].iter().chain([&ret]) {
                    self.params_in(ty, &mut |_| is_found = true);
                }
                is_found
                    || self.gives_param(ret)
                    || self.types.lists[params]
                        .iter()
                        .any(|&ty| self.gives_param(ty))
            }
            TyKind::Ref { pointee: inner, .. }
            | TyKind::Ptr { pointee: inner, .. }
            | TyKind::Array { elem: inner, .. }
            | TyKind::Slice(inner) => self.gives_param(inner),
            TyKind::Adt { args, .. } | TyKind::Dyn(DynTy { args, .. }) => self.types.args[args]
                .iter()
                .any(|&arg| matches!(arg, Arg::Ty(ty) if self.gives_param(ty))),
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.gives_param(field.ty)),
            _ => false,
        }
    }

    /// Each generic parameter a type holds, and whether it stands behind a `&`: in the type, or
    /// as the whole type does, `is_lent`.
    fn params_at(&self, ty: TyId, is_lent: bool, each: &mut impl FnMut(u32, bool)) {
        match self.types[ty] {
            TyKind::Param(param) => each(param.index, is_lent),
            TyKind::Ref {
                mutability: Mutability::Shared,
                pointee,
            } => self.params_at(pointee, true, each),
            TyKind::Ref { pointee: inner, .. }
            | TyKind::Ptr { pointee: inner, .. }
            | TyKind::Array { elem: inner, .. }
            | TyKind::Slice(inner) => self.params_at(inner, is_lent, each),
            TyKind::Adt { args, .. }
            | TyKind::Assoc(AssocTy { args, .. })
            | TyKind::Dyn(DynTy { args, .. })
            | TyKind::Closure(ClosureTy { args, .. }) => {
                for &arg in &self.types.args[args] {
                    if let Arg::Ty(arg) = arg {
                        self.params_at(arg, is_lent, each);
                    }
                }
            }
            TyKind::Tuple(fields) => {
                for field in &self.types.tuples[fields] {
                    self.params_at(field.ty, is_lent, each);
                }
            }
            TyKind::Fn(FnTy { ret, .. }) => self.params_at(ret, is_lent, each),
            _ => {}
        }
    }

    /// Whether a `dyn` or a `fn` stands anywhere in the type, which may hold a value of any
    /// type.
    fn hides(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Fn(_) | TyKind::Dyn(_) => true,
            TyKind::Closure(_) => self.hides(self.captures(ty)),
            TyKind::Adt { def, args } => {
                self.adt_regions
                    .get(&def)
                    .is_some_and(|region| region.hides)
                    || self.types.args[args]
                        .iter()
                        .any(|&arg| matches!(arg, Arg::Ty(arg) if self.hides(arg)))
            }
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.hides(field.ty)),
            TyKind::Array { elem: inner, .. }
            | TyKind::Slice(inner)
            | TyKind::Ptr { pointee: inner, .. }
            | TyKind::Ref { pointee: inner, .. } => self.hides(inner),
            _ => false,
        }
    }

    /// Each region of a type in its order, with how it relates where a value of the type is
    /// given to a place of it, under `outer`: a reference's own, then those of what it refers
    /// to; a struct's or an enum's own, one for every reference its declaration writes, then
    /// those of each type argument, which are invariant where the parameter stands behind a
    /// `&mut`; each field's of a tuple; a `fn`'s own, then those of its result that are the same
    /// at each call, then those of its parameters that are, which are invariant, as those of
    /// Rust's `dyn Fn(T)`; a `dyn`'s own, then those of its trait's arguments, invariant too. A
    /// parameter has none in the body it is declared for: what a call gives it is held to the
    /// call.
    pub(crate) fn region_variances(
        &self,
        ty: TyId,
        outer: Variance,
        each: &mut impl FnMut(Variance),
    ) {
        let behind = |mutability| match mutability {
            Mutability::Mutable => Variance::Invariant,
            Mutability::Shared => outer,
        };
        match self.types[ty] {
            TyKind::Ref {
                mutability,
                pointee,
            } => {
                each(outer);
                // Nothing replaces the value behind a `&mut dyn` or a `&mut fn`, whose size is
                // not known, so what it holds may be taken to live shorter, as Rust's unsized
                // coercion takes a `&mut (dyn Trait + 'a)`.
                let variance = match self.types[pointee] {
                    TyKind::Fn(_) | TyKind::Dyn(_) => outer,
                    _ => behind(mutability),
                };
                self.region_variances(pointee, variance, each);
            }
            // No loan: the regions of what it points to, as Rust's `*const T` is covariant in
            // `T` and `*mut T` invariant.
            TyKind::Ptr {
                mutability,
                pointee,
            } => self.region_variances(pointee, behind(mutability), each),
            // How long what the value holds, or what its closure captured, lives: `dyn Trait + 'a`
            // to Rust.
            TyKind::Dyn(DynTy { args, .. }) => {
                each(outer);
                for &arg in &self.types.args[args] {
                    if let Arg::Ty(arg) = arg {
                        self.region_variances(arg, Variance::Invariant, each);
                    }
                }
            }
            TyKind::Fn(fn_ty) => {
                each(outer);
                let given = self.given_variances(fn_ty);
                for inner in given {
                    each(outer.max(inner));
                }
                for _ in &self.positions[fn_ty.given_params] {
                    each(Variance::Invariant);
                }
            }
            TyKind::Closure(_) => self.region_variances(self.captures(ty), outer, each),
            TyKind::Adt { def, args } => {
                if let Some(region) = self.adt_regions.get(&def) {
                    each(outer.max(region.variance));
                }
                let start = index::to_usize(self.generics[def].start);
                for (nth, &arg) in self.types.args[args].iter().enumerate() {
                    if let Arg::Ty(arg) = arg {
                        let variance = if self.generic_params[start + nth].held.invariant {
                            Variance::Invariant
                        } else {
                            outer
                        };
                        self.region_variances(arg, variance, each);
                    }
                }
            }
            TyKind::Tuple(fields) => {
                for field in &self.types.tuples[fields] {
                    self.region_variances(field.ty, outer, each);
                }
            }
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => {
                self.region_variances(elem, outer, each);
            }
            _ => {}
        }
    }

    /// How each region of a `fn`'s result that is the same at each call relates.
    pub(crate) fn given_variances(&self, fn_ty: FnTy) -> Vec<Variance> {
        let given = &self.positions[fn_ty.given];
        if given.is_empty() {
            return Vec::new();
        }
        let mut variances = Vec::new();
        self.region_variances(fn_ty.ret, Variance::Covariant, &mut |each| {
            variances.push(each);
        });
        let of = |&position| variances[index::to_usize(position)];
        given.iter().map(of).collect()
    }

    /// How many regions a type has, as [`region_variances`](Self::region_variances) orders
    /// them.
    pub(crate) fn region_count(&self, ty: TyId) -> u32 {
        let mut count = 0;
        self.region_variances(ty, Variance::Covariant, &mut |_| count += 1);
        count
    }

    /// What each region of the type `ty` is by the type as a declaration writes it,
    /// `declared`, whose parameters `ty` has arguments for: in the regions' order, each with
    /// how many it is of.
    pub(crate) fn declared_regions(
        &self,
        declared: TyId,
        ty: TyId,
        each: &mut impl FnMut(DeclaredRegion, u32),
    ) {
        match (self.types[declared], self.types[ty]) {
            (TyKind::Param(param), _) => {
                each(DeclaredRegion::Param(param.index), self.region_count(ty));
            }
            (TyKind::Assoc(declared), _) => {
                each(
                    DeclaredRegion::Assoc { declared, ty },
                    self.region_count(ty),
                );
            }
            (TyKind::Infer(_), _) => each(DeclaredRegion::Inferred, self.region_count(ty)),
            (TyKind::Fn(declared), TyKind::Fn(fn_ty)) => {
                each(DeclaredRegion::Written { hides: true }, 1);
                for (region, count) in self.declared_given(declared, fn_ty) {
                    each(region, count);
                }
            }
            (TyKind::Ref { pointee: outer, .. }, TyKind::Ref { pointee, .. }) => {
                each(DeclaredRegion::Written { hides: false }, 1);
                self.declared_regions(outer, pointee, each);
            }
            (TyKind::Ptr { pointee: outer, .. }, TyKind::Ptr { pointee: inner, .. })
            | (TyKind::Array { elem: outer, .. }, TyKind::Array { elem: inner, .. })
            | (TyKind::Slice(outer), TyKind::Slice(inner)) => {
                self.declared_regions(outer, inner, each);
            }
            (TyKind::Adt { def, args: outer }, TyKind::Adt { args, .. }) => {
                if let Some(region) = self.adt_regions.get(&def) {
                    each(
                        DeclaredRegion::Written {
                            hides: region.hides,
                        },
                        1,
                    );
                }
                for (&outer, &arg) in self.types.args[outer].iter().zip(&self.types.args[args]) {
                    if let (Arg::Ty(outer), Arg::Ty(arg)) = (outer, arg) {
                        self.declared_regions(outer, arg, each);
                    }
                }
            }
            (TyKind::Dyn(outer), TyKind::Dyn(dyn_ty)) => {
                each(DeclaredRegion::Written { hides: true }, 1);
                let outer = &self.types.args[outer.args];
                for (&outer, &arg) in outer.iter().zip(&self.types.args[dyn_ty.args]) {
                    if let (Arg::Ty(outer), Arg::Ty(arg)) = (outer, arg) {
                        self.declared_regions(outer, arg, each);
                    }
                }
            }
            (TyKind::Tuple(outer), TyKind::Tuple(fields)) => {
                for (outer, field) in self.types.tuples[outer]
                    .iter()
                    .zip(&self.types.tuples[fields])
                {
                    self.declared_regions(outer.ty, field.ty, each);
                }
            }
            _ => {
                let hides = self.hides(ty);
                each(DeclaredRegion::Written { hides }, self.region_count(ty));
            }
        }
    }

    /// The type that a type is, refers to or is a `Box` of, and where its regions start among the
    /// type's.
    fn lent_regions(&self, ty: TyId) -> (u32, TyId) {
        match self.types[ty] {
            TyKind::Ref { pointee, .. } => (1, pointee),
            TyKind::Ptr { pointee, .. } => (0, pointee),
            TyKind::Adt { args, .. } => match self.types.args[args].first() {
                Some(&Arg::Ty(of)) => (self.arg_regions(ty, 0), of),
                _ => (0, ty),
            },
            _ => (0, ty),
        }
    }

    /// Where a type that is a `fn`, refers to one or is a `Box` of one has the `fn`'s regions
    /// among its own, and the `fn`.
    pub(crate) fn fn_regions(&self, ty: TyId) -> Option<FnRegions> {
        let (start, of) = self.lent_regions(ty);
        match self.types[of] {
            TyKind::Fn(fn_ty) => Some(FnRegions { start, fn_ty }),
            _ => None,
        }
    }

    /// Where a type that is a `fn` or a `dyn`, refers to one or is a `Box` of one has the regions
    /// that say nothing of what is hidden there: those of the `fn`'s parameters that are the same at
    /// each call, and those of the arguments of the `dyn`'s trait.
    pub(crate) fn asked_regions(&self, ty: TyId) -> Range<u32> {
        let (start, of) = self.lent_regions(ty);
        match self.types[of] {
            TyKind::Fn(fn_ty) => {
                let count = |given: PositionsId| index::from_usize(self.positions[given].len());
                let first = start + 1 + count(fn_ty.given);
                first..first + count(fn_ty.given_params)
            }
            TyKind::Dyn(_) => start + 1..start + self.region_count(of),
            _ => 0..0,
        }
    }

    /// What each region of a `fn`'s result and of its parameters that is the same at each call
    /// is, by the `fn` type as a declaration writes it.
    fn declared_given(&self, declared: FnTy, fn_ty: FnTy) -> Vec<(DeclaredRegion, u32)> {
        let mut found = Vec::new();
        let of_result = &self.positions[declared.given];
        self.push_given((declared.ret, fn_ty.ret), of_result, 0, &mut found);
        let of_params = &self.positions[declared.given_params];
        let mut next = 0;
        let params = &self.types.lists[fn_ty.params];
        for (&declared, &param) in self.types.lists[declared.params].iter().zip(params) {
            next = self.push_given((declared, param), of_params, next, &mut found);
        }
        found
    }

    /// Adds the given regions of `ty`, which is `declared`, whose own are given where `before`,
    /// which counts the first as `next`, has them. Returns the position after its last.
    fn push_given(
        &self,
        (declared, ty): (TyId, TyId),
        before: &[u32],
        mut next: u32,
        found: &mut Vec<(DeclaredRegion, u32)>,
    ) -> u32 {
        self.declared_regions(declared, ty, &mut |region, count| {
            if let DeclaredRegion::Written { .. } = region {
                let given = (next..next + count).filter(|position| before.contains(position));
                found.extend(given.map(|_| (region, 1)));
                next += count;
            } else {
                found.push((region, count));
            }
        });
        next
    }

    /// What each region of the field of the type `part` at a position of a tuple, or of the run of
    /// a struct's or an enum's fields, `ty`, is of, to `found`: of those of `ty`, by their
    /// positions. One of an associated type's value may be of several, which are then one.
    pub(crate) fn field_regions(
        &self,
        ty: TyId,
        field: u32,
        part: TyId,
        found: &mut Vec<OfRegion<u32>>,
    ) {
        let run = |start: u32| {
            (0..self.region_count(part)).map(move |position| OfRegion {
                position,
                region: Some(start + position),
            })
        };
        if let TyKind::Tuple(fields) = self.types[ty] {
            let before = &self.types.tuples[fields][..index::to_usize(field)];
            let start: u32 = before.iter().map(|field| self.region_count(field.ty)).sum();
            return found.extend(run(start));
        }
        if let Some(shape) = self.shapes.get(&ty) {
            return found.extend_from_slice(shape.regions.field(field));
        }
        let declared = self.declared_field_ty(ty, field);
        self.member_regions(ty, declared, part, &[], found);
    }

    /// What each region of `part`, the type of a field of the struct or enum `ty` that its
    /// declaration writes as `declared`, is of, to `found`. A parameter past those of `ty` has the
    /// regions of `given`, in their order.
    pub(crate) fn member_regions(
        &self,
        ty: TyId,
        declared: TyId,
        part: TyId,
        given: &[Vec<OfRegion<u32>>],
        found: &mut Vec<OfRegion<u32>>,
    ) {
        let TyKind::Adt { args, .. } = self.types[ty] else {
            unreachable!("a struct or an enum has fields");
        };
        let own = self.types.args[args].len();
        let mut env = Vec::new();
        let mut next = 0;
        self.declared_regions(declared, part, &mut |region, count| {
            match region {
                DeclaredRegion::Written { .. } => {
                    found.extend((next..next + count).map(|position| OfRegion {
                        position,
                        region: Some(0),
                    }));
                }
                DeclaredRegion::Param(param) => {
                    if let Some(nth) = index::to_usize(param).checked_sub(own) {
                        found.extend(given[nth].iter().map(|of| OfRegion {
                            position: next + of.position,
                            ..*of
                        }));
                    } else {
                        let start = self.arg_regions(ty, param);
                        found.extend((0..count).map(|nth| OfRegion {
                            position: next + nth,
                            region: Some(start + nth),
                        }));
                    }
                }
                DeclaredRegion::Assoc {
                    declared,
                    ty: value,
                } => {
                    if env.is_empty() {
                        env = self.arg_env(ty, args);
                    }
                    declared.regions(self, value, &env, next, found);
                }
                DeclaredRegion::Inferred => unreachable!("a field is declared"),
            }
            next += count;
        });
    }

    /// The arguments `args` of `ty`, a struct or an enum, with their regions among its own.
    fn arg_env(&self, ty: TyId, args: ArgsId) -> Vec<ArgRegions<u32>> {
        let each = (0..).zip(&self.types.args[args]);
        each.map(|(nth, &arg)| {
            let start = self.arg_regions(ty, nth);
            let count = match arg {
                Arg::Ty(ty) => self.region_count(ty),
                Arg::Value(_) => 0,
            };
            ArgRegions::new(arg, (start..start + count).collect())
        })
        .collect()
    }

    /// Where the regions of the argument at a position of a struct or an enum, `ty`, start among
    /// its own.
    pub(crate) fn arg_regions(&self, ty: TyId, param: u32) -> u32 {
        let TyKind::Adt { def, args } = self.types[ty] else {
            unreachable!("only a struct or an enum has arguments");
        };
        let before = &self.types.args[args][..index::to_usize(param)];
        let before: u32 = before
            .iter()
            .map(|&arg| match arg {
                Arg::Ty(arg) => self.region_count(arg),
                Arg::Value(_) => 0,
            })
            .sum();
        u32::from(self.adt_regions.contains_key(&def)) + before
    }

    /// Each pair of regions of a type, by their positions from `first` on, of which the second
    /// outlives the first in any value of it: what a reference refers to outlives the
    /// reference, and an argument a struct's own region it stands behind a reference of.
    /// Returns the position after the type's.
    pub(crate) fn nested_regions(
        &self,
        ty: TyId,
        first: u32,
        each: &mut impl FnMut(u32, u32),
    ) -> u32 {
        match self.types[ty] {
            TyKind::Ref { pointee, .. } => {
                let end = self.nested_regions(pointee, first + 1, each);
                (first + 1..end).for_each(|inner| each(first, inner));
                end
            }
            TyKind::Closure(_) => self.nested_regions(self.captures(ty), first, each),
            TyKind::Adt { def, args } => {
                let has_own = self.adt_regions.contains_key(&def);
                let start = index::to_usize(self.generics[def].start);
                let mut next = first + u32::from(has_own);
                for (nth, &arg) in self.types.args[args].iter().enumerate() {
                    let Arg::Ty(arg) = arg else {
                        continue;
                    };
                    let end = self.nested_regions(arg, next, each);
                    if has_own && self.generic_params[start + nth].held.lent {
                        (next..end).for_each(|inner| each(first, inner));
                    }
                    next = end;
                }
                next
            }
            TyKind::Tuple(fields) => {
                let mut next = first;
                for field in &self.types.tuples[fields] {
                    next = self.nested_regions(field.ty, next, each);
                }
                next
            }
            TyKind::Dyn(DynTy { args, .. }) => {
                let mut next = first + 1;
                for &arg in &self.types.args[args] {
                    if let Arg::Ty(arg) = arg {
                        next = self.nested_regions(arg, next, each);
                    }
                }
                next
            }
            TyKind::Ptr { pointee: inner, .. }
            | TyKind::Array { elem: inner, .. }
            | TyKind::Slice(inner) => self.nested_regions(inner, first, each),
            _ => first + self.region_count(ty),
        }
    }
}
