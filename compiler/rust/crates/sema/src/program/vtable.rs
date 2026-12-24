use alloc::vec::Vec;
use core::ops::{Index, Range};

use collections::{Id, Interner, SideTable, index};

use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::error::trait_error::DynWhy;
use crate::program::instance::InstanceId;
use crate::program::intrinsic::Intrinsic;
use crate::program::lazy::Lazy;
use crate::program::signature::Signature;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, ArgsId, DynTy, TyId, TyKind};

pub type VTableId = Id<VTable>;

/// The functions a `dyn` or a `fn`, `of`, calls for one type it is made of: what the second
/// word of a reference to the `dyn`, or of the `fn`, names. The first ends a value of the type,
/// where the library declares `drop_in_place`, whose instance it is: no other code ends one so
/// hidden. After it a `dyn`'s slots are the functions of its trait, and of those it builds on,
/// that take `self` by reference, each filled with the type's instance; a `fn`'s one is its
/// closure's function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VTable {
    /// The type the value has, which holds no parameter: one that implements the trait, or
    /// a closure.
    pub(crate) ty: TyId,
    pub(crate) of: TyId,
}

/// The tables of a program, each with every instance it calls: one of which some instance could
/// not be made is none.
#[derive(Debug, Default)]
pub(crate) struct Tables {
    ids: Interner<VTable>,
    /// Each table's run of `slots`.
    runs: SideTable<VTable, Range<u32>>,
    slots: Vec<InstanceId>,
}

impl Tables {
    /// Where `table` is, if it is made.
    pub(crate) fn get(&self, table: VTable) -> Option<VTableId> {
        self.ids.get(&table)
    }

    /// Adds `table`, which is not made yet, whose slots call `slots` in their order.
    pub(crate) fn push(&mut self, table: VTable, slots: &[InstanceId]) {
        let id = self.ids.intern(table);
        let start = index::from_usize(self.slots.len());
        self.slots.extend(slots);
        let row = self.runs.push(start..index::from_usize(self.slots.len()));
        assert_eq!(row, id, "a table is made once");
    }

    /// The instances a table calls, in the order of its slots.
    pub(crate) fn slots(&self, table: VTableId) -> &[InstanceId] {
        let run = &self.runs[table];
        &self.slots[index::to_usize(run.start)..index::to_usize(run.end)]
    }
}

impl Index<VTableId> for Tables {
    type Output = VTable;

    fn index(&self, table: VTableId) -> &VTable {
        &self.ids[table]
    }
}

impl Program {
    /// The slot of the function that ends a value.
    pub(crate) const DROP_SLOT: u32 = 0;

    /// The library's `drop_in_place`, where it declares one.
    pub(crate) fn drop_in_place(&self) -> Option<DefId> {
        let mut declared = self.intrinsics.iter();
        declared.find_map(|(&def, &found)| (found == Ok(Intrinsic::DropInPlace)).then_some(def))
    }

    /// The slot of the first function a table holds for its trait, or of a closure's.
    pub(crate) fn first_slot(&self) -> u32 {
        match self.drop_in_place() {
            Some(_) => Self::DROP_SLOT + 1,
            None => Self::DROP_SLOT,
        }
    }

    /// The trait of `dyn_ty` with `self_ty` for its `Self`.
    pub(crate) fn dyn_trait_ref(&mut self, self_ty: TyId, dyn_ty: DynTy) -> TraitRef {
        let mut args = Vec::with_capacity(self.types.args[dyn_ty.args].len() + 1);
        args.push(Arg::Ty(self_ty));
        args.extend_from_slice(&self.types.args[dyn_ty.args]);
        TraitRef {
            def: dyn_ty.def,
            args: self.types.args.intern(&args),
        }
    }

    /// The trait of `dyn_ty` and every trait it builds on, in turn, each once, the `dyn`
    /// itself their `Self`: the traits a `dyn` implements. Traits that bound each other in a
    /// circle are reported, and this stops where they are.
    pub(crate) fn dyn_traits(&mut self, dyn_ty: DynTy) -> Vec<TraitRef> {
        let ty = self.types.intern(TyKind::Dyn(dyn_ty));
        let held = self.dyn_trait_ref(ty, dyn_ty);
        self.with_supertraits(&[held])
    }

    /// The functions a table of `dyn_ty` holds, in its order, each with the arguments of its
    /// trait, the `dyn` its `Self`: every function of [`dyn_traits`](Self::dyn_traits) that
    /// takes `self` by reference, in the order each trait declares them. One that takes
    /// `self` by value is not called through a `dyn`.
    pub(crate) fn dyn_slots(&mut self, dyn_ty: DynTy) -> Vec<(DefId, ArgsId)> {
        let traits = self.dyn_traits(dyn_ty);
        let mut slots = Vec::new();
        for held in traits {
            for (&(owner, _), &item) in &self.trait_items {
                if owner != held.def || self.defs[item].kind != DefKind::Fn {
                    continue;
                }
                let Lazy::Done(Ok(signature)) = self.signatures[item] else {
                    continue;
                };
                let is_own_generic = self.generics[item].len() != self.generics[held.def].len();
                let takes_reference = signature.has_receiver
                    && !is_own_generic
                    && matches!(
                        self.types[self.types.lists[signature.params][0]],
                        TyKind::Ref { .. }
                    );
                if takes_reference {
                    slots.push((item, held.args));
                }
            }
        }
        slots
    }

    /// The first function of the trait of `dyn_ty`, or of a trait it builds on, that a table
    /// cannot hold, and why, as Rust's dyn compatibility rules say: one that takes `self` by
    /// value is not called through a `dyn`, and is no obstacle.
    pub(crate) fn dyn_refusal(&mut self, dyn_ty: DynTy) -> Option<(DefId, DynWhy)> {
        if let Some(&found) = self.dyn_refusals.get(&dyn_ty.def) {
            return found;
        }
        let mut found = None;
        'traits: for held in self.dyn_traits(dyn_ty) {
            for (&(owner, _), &item) in &self.trait_items {
                if owner != held.def || self.defs[item].kind != DefKind::Fn {
                    continue;
                }
                // One whose signature has an error is reported.
                let Lazy::Done(Ok(signature)) = self.signatures[item] else {
                    continue;
                };
                if let Some(why) = self.dyn_why(owner, item, signature) {
                    found = Some((item, why));
                    break 'traits;
                }
            }
        }
        self.dyn_refusals.insert(dyn_ty.def, found);
        found
    }

    /// Why a table cannot hold the function `item`, of `signature`, of the trait or the effect
    /// `owner`, where it cannot.
    pub(crate) fn dyn_why(
        &self,
        owner: DefId,
        item: DefId,
        signature: Signature,
    ) -> Option<DynWhy> {
        let params = &self.types.lists[signature.params];
        let written = index::to_usize(self.written_generic_count(item));
        if written != self.generics[owner].len() {
            Some(DynWhy::Generic)
        } else if written != self.generics[item].len() {
            Some(DynWhy::Effect)
        } else if !signature.has_receiver {
            Some(DynWhy::NoSelf)
        } else if self.is_self(params[0]) {
            None
        } else {
            let names_self = params[1..]
                .iter()
                .chain([&signature.ret])
                .any(|&ty| self.names_self(ty));
            names_self.then_some(DynWhy::SelfType)
        }
    }

    /// Whether a type of a trait's declaration names its `Self`, the first parameter.
    fn names_self(&self, ty: TyId) -> bool {
        self.types.holds_param(Arg::Ty(ty), 0)
    }

    /// The position in a table of `dyn_ty` of the function `def` of the trait of `args`.
    pub(crate) fn dyn_slot(&mut self, dyn_ty: DynTy, def: DefId, args: ArgsId) -> u32 {
        let slots = self.dyn_slots(dyn_ty);
        let slot = slots.iter().position(|&slot| slot == (def, args));
        let slot = slot.expect("a function called through a `dyn` is in its table");
        self.first_slot() + index::from_usize(slot)
    }

    /// The type a table is of.
    pub fn vtable_ty(&self, table: VTableId) -> TyId {
        self.tables[table].ty
    }

    /// The instances a table calls, in the order of its slots.
    pub fn vtable_instances(&self, table: VTableId) -> &[InstanceId] {
        self.tables.slots(table)
    }

    /// The table of `ty` for `of`, a `dyn` of a trait `ty` implements or a `fn` of a closure
    /// `ty` is: one reached by a body that runs.
    pub fn vtable(&self, ty: TyId, of: TyId) -> VTableId {
        let table = self.tables.get(VTable { ty, of });
        table.expect("a table a body that runs makes is reached with it")
    }
}
