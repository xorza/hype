//! The values that the types a declaration writes name: `WIDE` of a field's `Array[u8, WIDE]`.
//! What a value's body computes may name any type and call any impl, so declarations are read before
//! any is computed, and a type read by then holds the name. Each reader of what a declaration states
//! puts the value in the name's place, once one may be computed.

use alloc::vec::Vec;
use core::mem;

use collections::index;
use source::Location;
use syntax::{IntType, Node};

use crate::program::Program;
use crate::program::comptime_value::ComptimeValue;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::error::trait_error::TraitError;
use crate::program::lazy::Lazy;
use crate::program::reported::Reported;
use crate::program::signature::{FnTypes, Signature};
use crate::program::ty::{Arg, TyId, TyKind};
use crate::resolve::Resolver;
use crate::value::{Value, ValueId};

/// A function of an impl whose types and its trait's name values, so whether they are the same is
/// asked again of the values.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UnsureFn {
    /// The function, and the trait's.
    pub(crate) def: DefId,
    pub(crate) declared: DefId,
    /// What it writes, and what the trait states for the impl's arguments.
    pub(crate) written: FnTypes,
    pub(crate) stated: FnTypes,
}

/// A place that names a value read before one could be computed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NamedAt {
    at: Location,
    /// Whether it is reported that the value is of another type than the argument.
    is_refused: bool,
}

impl Program {
    /// The value of the `comptime` binding `def`, named at `at` as an argument of the type `ty`.
    pub(crate) fn named_value(&mut self, def: DefId, ty: IntType, at: Location) -> ValueId {
        let name = self.defs[def].name;
        let def = def.index();
        let value = self.types.values.intern(Value::Named { def, name, ty });
        let at = NamedAt {
            at,
            is_refused: false,
        };
        match self.named_at.get_mut(&value) {
            Some(places) => places.push(at),
            None => {
                self.named_at.insert(value, Vec::from([at]));
            }
        }
        value
    }

    /// What the `comptime` binding `def`, named at `at`, computes, where it is an argument of the
    /// type `ty`: `None` where it is of another.
    pub(crate) fn computed_arg(
        &mut self,
        def: DefId,
        ty: IntType,
        at: Location,
    ) -> Result<Option<ValueId>, Reported> {
        let comptime = self.comptime(def, at, &[])?;
        Ok(match comptime.value {
            ComptimeValue::Value(value) if self.types[comptime.ty] == TyKind::Int(ty) => {
                Some(value)
            }
            ComptimeValue::Value(_) | ComptimeValue::Global(_) => None,
        })
    }

    /// Computes the value `named` for the place `nth` that names it. What is wrong is reported there.
    fn compute_named(&mut self, named: ValueId, nth: usize) -> Result<(), Reported> {
        let Value::Named { def, ty, .. } = self.types.values[named] else {
            unreachable!("a value that is named is kept as its name");
        };
        let at = self.location_named(named, nth);
        if self.computed_arg(DefId::new(def), ty, at)?.is_some() {
            return Ok(());
        }
        let place = &mut self.named_at.get_mut(&named).expect("found above")[nth];
        if !mem::replace(&mut place.is_refused, true) {
            let ty = self.types.intern(TyKind::Int(ty));
            self.report(SemaError::Resolve(ResolveError::ValueArg { ty, at }));
        }
        Err(Reported(()))
    }

    /// The place `nth` of those that name `value`.
    pub(crate) fn location_named(&self, value: ValueId, nth: usize) -> Location {
        self.named_at.get(&value).expect("a name has its places")[nth].at
    }

    /// Which of the places that name `value` is in `within`, if one is.
    pub(crate) fn place_named(&self, value: ValueId, within: Location) -> Option<usize> {
        let places = self.named_at.get(&value).expect("a name has its places");
        places.iter().position(|place| within.holds(place.at))
    }

    /// `ty`, which is written in `within`, with each value it names in the name's place once values
    /// may be computed: the error where one cannot be, which is reported.
    pub(crate) fn with_values(&mut self, ty: TyId, within: Location) -> TyId {
        if !self.are_structs_read || !self.types.facts(ty).names_value {
            return ty;
        }
        let mut named = Vec::new();
        self.types.values_named(Arg::Ty(ty), &mut named);
        for &value in &named {
            // One that a name for a type brings is written where that is declared.
            let place = self.place_named(value, within).unwrap_or(0);
            if self.compute_named(value, place).is_err() {
                return self.types.intern(TyKind::Error);
            }
        }
        self.hold_named(&named);
        self.subst(ty, Self::NO_ARGS)
    }

    /// Puts the values that the fields of `def`, a struct or an enum, name into their types.
    pub(crate) fn settle_fields(&mut self, def: DefId) {
        if !self.are_structs_read || !self.value_fields.contains_key(&def) {
            return;
        }
        let fields = self.adt_fields(def).expect("its fields are read");
        for nth in fields {
            let nth = index::to_usize(nth);
            let field = self.fields[nth];
            if !self.types.facts(field.ty).names_value {
                continue;
            }
            let file = self.def_file(def);
            let Node::FieldDecl { ty, .. } = self.asts[file].node(field.node) else {
                unreachable!("a field's node is its declaration");
            };
            let within = self.node_location(file, ty);
            self.fields[nth].ty = self.with_values(field.ty, within);
        }
    }

    /// Whether one of `types` names a value, so what they are the same as is not known.
    pub(crate) fn is_unsure(&self, types: FnTypes) -> bool {
        let names_value = |ty: TyId| self.types.facts(ty).names_value;
        let mut params = self.types.lists[types.params].iter();
        names_value(types.ret) || params.any(|&ty| names_value(ty))
    }

    fn holds_error(&self, types: FnTypes) -> bool {
        let mut params = self.types.lists[types.params].iter();
        let is_error = |ty: TyId| self.types[ty] == TyKind::Error;
        is_error(types.ret) || params.any(|&ty| is_error(ty))
    }

    /// `signature`, of the function `def`, with the values its types name.
    pub(crate) fn signature_with_values(&mut self, def: DefId, signature: Signature) -> Signature {
        let types = signature.types();
        if !self.are_structs_read || !self.is_unsure(types) {
            return signature;
        }
        let FnTypes { params, ret } = self.fn_with_values(types, self.def_text(def));
        Signature {
            params,
            ret,
            ..signature
        }
    }

    fn fn_with_values(&mut self, types: FnTypes, within: Location) -> FnTypes {
        let mut params = Vec::with_capacity(self.types.lists[types.params].len());
        for nth in 0..self.types.lists[types.params].len() {
            params.push(self.with_values(self.types.lists[types.params][nth], within));
        }
        let ret = self.with_values(types.ret, within);
        FnTypes {
            params: self.types.lists.intern(&params),
            ret,
        }
    }

    /// `ty`, which the associated type `def` of an impl states, with the values it names, kept.
    pub(crate) fn assoc_with_values(&mut self, def: DefId, ty: TyId) -> TyId {
        let settled = self.with_values(ty, self.def_text(def));
        if settled != ty {
            self.assoc_values.insert(def, Lazy::Done(Ok(settled)));
        }
        settled
    }

    /// The whole declaration of `def`.
    pub(crate) fn def_text(&self, def: DefId) -> Location {
        self.node_location(self.def_file(def), self.defs[def].node)
    }

    /// Holds each function of an impl that was not known to be of its trait to the trait's.
    fn hold_unsure_fns(&mut self) {
        for UnsureFn {
            def,
            declared,
            written,
            stated,
        } in mem::take(&mut self.unsure_fns)
        {
            let written = self.fn_with_values(written, self.def_text(def));
            let stated = self.fn_with_values(stated, self.def_text(declared));
            // What is wrong with a value either names is reported.
            if [written, stated]
                .iter()
                .any(|&types| self.holds_error(types))
            {
                continue;
            }
            let count = index::from_usize(self.generics[def].len());
            let params = self.types.lists[written.params]
                .iter()
                .zip(&self.types.lists[stated.params]);
            let is_same = self.is_written_alike(written.ret, stated.ret, count)
                && params.fold(true, |is_same, (&written, &stated)| {
                    is_same & self.is_written_alike(written, stated, count)
                });
            if !is_same {
                // What its body and its callers are held to is what it writes.
                if let Lazy::Done(Ok(signature)) = &mut self.signatures[def] {
                    signature.params = written.params;
                    signature.ret = written.ret;
                }
                self.misfits.insert(def, ());
                let at = self.def_location(def);
                self.report(SemaError::Trait(TraitError::ImplSignature { at, declared }));
            }
        }
    }
}

impl Resolver<'_> {
    /// Computes each value that a declaration read by now names, for what is wrong with it, and
    /// holds the impls to what their traits then state.
    pub(crate) fn settle_values(&mut self) {
        let of_fields: Vec<DefId> = self.program.value_fields.keys().copied().collect();
        for def in of_fields {
            self.program.settle_fields(def);
        }
        self.program.hold_unsure_fns();
        for def in self.program.defs.ids() {
            if let Lazy::Done(_) = self.program.signatures[def] {
                // What is wrong with it is reported.
                let _signature = self.signature(def);
            }
        }
        let named: Vec<ValueId> = self.program.named_at.keys().copied().collect();
        for &value in &named {
            for nth in 0..self.program.named_at.get(&value).map_or(0, Vec::len) {
                // What is wrong with it is reported.
                let _computed = self.program.compute_named(value, nth);
            }
        }
        self.program.hold_named(&named);
        self.impl_types();
    }
}
