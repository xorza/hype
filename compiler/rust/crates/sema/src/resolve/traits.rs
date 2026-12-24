//! What the resolver reads of traits: the header of each impl, its associated types, the
//! bounds of every definition and block, and the rules impls are held to.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use collections::{BitSet, IndexMap, index};
use source::Location;
use syntax::{BinaryOp, Node, NodeId, NodeList, Safety, TokenId};

use crate::program::audience::Audience;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::destroys::Destroys;
use crate::program::error::SemaError;
use crate::program::error::resolve_error::{Expected, ResolveError};
use crate::program::error::trait_error::TraitError;
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::{ImplBlock, ImplId, ImplOf};
use crate::program::instance::{DefaultTaken, Instance};
use crate::program::lang::LangItem;
use crate::program::lazy::Lazy;
use crate::program::named_values::UnsureFn;
use crate::program::reported::Reported;
use crate::program::signature::{FnTypes, Signature};
use crate::program::solve::{Step, Unmet};
use crate::program::trait_ref::{Bound, BoundedAssoc, BoundsOf, TraitRef, UnreadBound};
use crate::program::ty::{Arg, ArgsId, AssocTy, Closing, Marks, Sizing, ThreadTrait, TyId, TyKind};
use crate::resolve::borrowed_from::Returned;
use crate::resolve::{Behind, Named, Resolver, Wanted};

impl Resolver<'_> {
    /// The trait written at `node`, `Eq`, `cmp.Ord` or `Mul[Vec2]`, with `self_ty` for its
    /// `Self`: a name of what is `wanted`, which an item that `audience` sees names only where it is
    /// seen as far.
    pub(crate) fn trait_ref(
        &mut self,
        node: NodeId,
        self_ty: TyId,
        audience: Audience,
        wanted: Wanted,
    ) -> Result<TraitRef, Reported> {
        let mut args = vec![Arg::Ty(self_ty)];
        let def = self.trait_written(node, audience, wanted, &mut args)?;
        for &arg in &args[1..] {
            self.header_arg(arg, node)?;
        }
        let args = self.program.types.args.intern(&args);
        Ok(TraitRef { def, args })
    }

    /// Holds `arg`, written in `node` of the header of an impl or of a bound, to name no value that is
    /// yet to be computed, and to take no default that is an associated type: what finds the impl of a
    /// type reads it.
    pub(super) fn header_arg(&mut self, arg: Arg, node: NodeId) -> Result<(), Reported> {
        if self.program.types.arg_facts(arg).holds_assoc {
            let at = self.at(node);
            return Err(self.error(SemaError::Resolve(ResolveError::DefaultInHeader { at })));
        }
        let mut named = Vec::new();
        self.program.types.values_named(arg, &mut named);
        let Some(&value) = named.first() else {
            return Ok(());
        };
        let within = self.at(node);
        let place = self.program.place_named(value, within);
        let at = place.map_or(within, |nth| self.program.location_named(value, nth));
        Err(self.error(SemaError::Resolve(ResolveError::ValueInHeader { at })))
    }

    /// The trait written at `node`, as [`trait_ref`](Self::trait_ref) reads it, with the
    /// arguments of its parameters after `Self` pushed to `args`.
    pub(crate) fn trait_written(
        &mut self,
        node: NodeId,
        audience: Audience,
        wanted: Wanted,
        args: &mut Vec<Arg>,
    ) -> Result<DefId, Reported> {
        let (path, written) = match self.node(node) {
            Node::Bracket { base, args } => (base, Some(args)),
            _ => (node, None),
        };
        let named = match self.node(path) {
            Node::Name => Some(self.name_of_item(self.first_token(path))?),
            Node::Field { base, name } => {
                let module = self.module_at(base)?;
                Some(Named::Def(self.member(module, name)?))
            }
            _ => None,
        };
        let kind = |def: DefId| {
            matches!(
                (self.program.defs[def].kind, wanted),
                (DefKind::Trait, Wanted::Trait | Wanted::Either)
                    | (DefKind::Effect, Wanted::Effect | Wanted::Either)
            )
        };
        let def = match named {
            Some(Named::Def(def)) if kind(def) => def,
            _ => {
                let what = match wanted {
                    Wanted::Trait => Expected::Trait,
                    Wanted::Effect => Expected::Effect,
                    Wanted::Either => Expected::TraitOrEffect,
                };
                return Err(self.expected(what, path));
            }
        };
        self.held_to(audience, def, path);
        let params = self.program.generics[def].clone();
        let count = params.end - params.start - 1;
        let found = written.map_or(0, NodeList::len);
        if found != count {
            let at = self.at(node);
            return Err(
                self.error(SemaError::Resolve(ResolveError::GenericArgCount {
                    def,
                    found,
                    at,
                })),
            );
        }
        args.reserve(index::to_usize(count));
        let mut result = Ok(());
        for nth in 0..found {
            let written = written.expect("a list with an argument is written");
            let arg = self.nth(written, nth);
            let param = self.program.generic_params[index::to_usize(params.start + 1 + nth)];
            match param.kind {
                GenericKind::Ty { .. } => args.push(Arg::Ty(self.ty(arg, audience))),
                GenericKind::Value(Ok(ty)) => match self.value_arg(arg, ty) {
                    Ok(value) => args.push(Arg::Value(value)),
                    Err(reported) => result = Err(reported),
                },
                GenericKind::Value(Err(reported)) => result = Err(reported),
            }
        }
        result?;
        if args
            .iter()
            .any(|&arg| arg == Arg::Ty(self.intern(TyKind::Error)))
        {
            return Err(Reported(()));
        }
        Ok(def)
    }

    /// The traits a bound written at `node` joins by `+`, each pushed to `out`, in order.
    fn bound_list(&self, node: NodeId, out: &mut Vec<NodeId>) {
        match self.node(node) {
            Node::Binary {
                op: BinaryOp::Add,
                lhs,
                rhs,
            } => {
                self.bound_list(lhs, out);
                self.bound_list(rhs, out);
            }
            _ => out.push(node),
        }
    }

    /// Reads the header of the impl of a trait `block`: written, or what `@derive` stands
    /// for, `Eq[Pair[T]]` for `@derive(Eq) struct Pair[T]`.
    pub(super) fn trait_header(&mut self, block: ImplId) {
        let ImplBlock { module, node, of } = self.program.impls[block];
        let ImplOf::Trait {
            derived, safety, ..
        } = of
        else {
            unreachable!("the block is an impl of a trait");
        };
        self.enter(module);
        self.generic_scope = self.program.impl_generics[block].clone();
        self.known = self.program.condition_of_impl(block);
        // A derived impl's parameters are its type's, in their order.
        let header = if let Some(def) = derived {
            let self_ty = self.self_ty(def);
            self.trait_ref(node, self_ty, Audience::Module, Wanted::Trait)
        } else {
            let Node::Impl {
                implemented, ty, ..
            } = self.node(node)
            else {
                unreachable!("a written block's node is its `impl`");
            };
            let implemented = implemented.expect("an impl of a trait names it");
            self.gathering(block, |resolver| {
                let self_ty = resolver.ty_behind(ty, Audience::Module, Behind::Mark);
                if resolver.program.types[self_ty] == TyKind::Error {
                    Err(Reported(()))
                } else if let TyKind::Tuple(_) = resolver.behind_references(self_ty) {
                    let at = resolver.at(ty);
                    Err(resolver.error(SemaError::Trait(TraitError::ImplOfTuple { at })))
                } else {
                    resolver.header_arg(Arg::Ty(self_ty), ty)?;
                    resolver.trait_ref(implemented, self_ty, Audience::Module, Wanted::Either)
                }
            })
        };
        self.program.impls[block].of = ImplOf::Trait {
            derived,
            safety,
            header: Lazy::Done(header),
        };
    }

    /// Reads the type each associated type of an impl of a trait states.
    pub(crate) fn assoc_values(&mut self) {
        for def in self.program.defs.ids() {
            let Def {
                kind: DefKind::AssocType,
                parent: Parent::Impl(block),
                ..
            } = self.program.defs[def]
            else {
                continue;
            };
            if let Some(header) = self.program.impls[block].header() {
                self.assoc_value(def, block, header);
            }
        }
    }

    /// The type that the associated type `def` of the impl `block` of `header` states, read once:
    /// one that needs itself is reported, and is the error.
    fn assoc_value(&mut self, def: DefId, block: ImplId, header: TraitRef) -> TyId {
        let read = match self.program.assoc_values.get(&def).copied() {
            Some(Lazy::Done(value)) => value,
            Some(Lazy::Running) => {
                let at = self.program.def_location(def);
                Err(self.error(SemaError::Resolve(ResolveError::TypeNameCycle { def, at })))
            }
            Some(Lazy::Pending) | None => {
                self.program.assoc_values.insert(def, Lazy::Running);
                let audience = self.audience_of_impl(block, header);
                let value = self.away(|resolver| {
                    resolver.enter_function(def);
                    let Node::AssocType {
                        attributes,
                        bounds,
                        ty,
                        ..
                    } = resolver.node(resolver.program.defs[def].node)
                    else {
                        unreachable!("an associated type's node is its declaration");
                    };
                    let at = resolver.program.def_location(def);
                    // What it may be, the trait says.
                    if !attributes.is_empty() || bounds.is_some() {
                        resolver.error(SemaError::Trait(TraitError::AssocBoundInImpl { at }));
                    }
                    if let Some(ty) = ty {
                        Ok(resolver.ty_behind(ty, audience, Behind::Mark))
                    } else {
                        Err(resolver.error(SemaError::Trait(TraitError::AssocTypeUnset { at })))
                    }
                });
                self.program.assoc_values.insert(def, Lazy::Done(value));
                value
            }
        };
        read.unwrap_or_else(|Reported(())| self.intern(TyKind::Error))
    }

    /// Who sees what the impl `block` of `header` states: whoever sees its trait and every type of
    /// it.
    fn audience_of_impl(&self, block: ImplId, header: TraitRef) -> Audience {
        let program = &*self.program;
        let package = program.modules[program.impls[block].module].package;
        let audience = program.with_def(Audience::Everyone, header.def, package);
        program.with_args(audience, header.args, package)
    }

    /// Reads the bounds of every trait and of its associated types, then of every struct and enum:
    /// the header of an `impl` may name a type that takes a default, which may be an associated type
    /// of a parameter before it.
    pub(crate) fn type_bounds(&mut self) {
        self.unread_types = BitSet::new(self.program.defs.len());
        let mut types = Vec::new();
        for def in self.program.defs.ids() {
            let row = self.program.bounds.push(0..0);
            debug_assert_eq!(row, def);
            let Def { kind, .. } = self.program.defs[def];
            if matches!(kind, DefKind::Struct | DefKind::Enum) {
                self.unread_types.insert(def);
                types.push(def);
            }
        }
        for of in [DefKind::Trait, DefKind::AssocType] {
            for def in self.program.defs.ids() {
                let Def { kind, parent, .. } = self.program.defs[def];
                if kind == of && !matches!(parent, Parent::Impl(_)) {
                    self.def_bounds(def);
                }
                if kind == of
                    && kind == DefKind::AssocType
                    && let Parent::Trait(trait_def) = parent
                    && !self.program.own_assoc_bounds(def).is_empty()
                {
                    let bounded = BoundedAssoc {
                        trait_def,
                        item: def,
                    };
                    self.program.bounded_assocs.push(bounded);
                }
            }
        }
        for def in types {
            self.type_bounds_of(def);
        }
    }

    /// Reads the bounds of `def`, a struct or an enum, where they are still to be read.
    pub(super) fn type_bounds_of(&mut self, def: DefId) {
        if self.unread_types.contains(def) {
            self.unread_types.remove(def);
            self.away(|resolver| resolver.def_bounds(def));
        }
    }

    /// Reads the bounds of every `impl` block and every definition left, in their order: an item of
    /// a block or a trait has the block's or the trait's first, and a trait's item `Self`'s
    /// bound by the trait before them. Then reports each trait that bounds itself, through
    /// others or not.
    pub(crate) fn bounds(&mut self) {
        for block in self.program.impls.ids() {
            let mut bounds = Vec::new();
            self.block_bounds(block, &mut bounds);
            let run = self.program.keep_bounds(&bounds);
            let row = self.program.impl_bounds.push(run);
            debug_assert_eq!(row, block);
        }
        for def in self.program.defs.ids() {
            let Def { kind, parent, .. } = self.program.defs[def];
            let is_read = match kind {
                DefKind::Trait | DefKind::Struct | DefKind::Enum => true,
                DefKind::AssocType => !matches!(parent, Parent::Impl(_)),
                _ => false,
            };
            if !is_read {
                self.def_bounds(def);
            }
        }
        self.effect_bounds();
        self.trait_cycles();
    }

    fn block_bounds(&mut self, block: ImplId, bounds: &mut Vec<Bound>) {
        let ImplBlock { module, node, of } = self.program.impls[block];
        self.enter(module);
        self.reading = Some(BoundsOf::Impl(block));
        self.known = self.program.condition_of_impl(block);
        self.generic_scope = self.program.impl_generics[block].clone();
        match of {
            // A derived impl has the bounds of its type, whose parameters it has, and bounds each
            // type parameter by its trait.
            ImplOf::Trait {
                derived: Some(def),
                header,
                ..
            } => {
                let Lazy::Done(Ok(header)) = header else {
                    return;
                };
                bounds.extend_from_slice(self.program.bounds_of(def));
                for nth in 0..self.generic_scope.len() {
                    let nth = index::from_usize(nth);
                    if let Ok(Arg::Ty(ty)) = self.param_arg(nth) {
                        let args = self.program.types.args.intern(&[Arg::Ty(ty)]);
                        bounds.push(Bound {
                            trait_ref: TraitRef {
                                def: header.def,
                                args,
                            },
                            node,
                        });
                    }
                }
            }
            ImplOf::Trait { derived: None, .. } | ImplOf::Type { .. } => {
                let Node::Impl { generics, .. } = self.node(node) else {
                    unreachable!("a written block's node is its `impl`");
                };
                self.param_bounds(generics, 0, Audience::Module, bounds);
            }
        }
    }

    /// The parameters of the trait `owner`, whose item's scope is entered, each as an argument for
    /// itself: `None` where one has an error, which is reported.
    pub(super) fn own_args(&mut self, owner: DefId) -> Option<ArgsId> {
        let row = index::from_usize(self.program.generics[owner].len());
        let args: Result<Vec<Arg>, Reported> = (0..row).map(|nth| self.param_arg(nth)).collect();
        Some(self.program.types.args.intern(&args.ok()?))
    }

    /// `Self` of the trait whose scope, or whose item's, is entered.
    fn trait_self(&mut self) -> TyId {
        let Ok(Arg::Ty(ty)) = self.param_arg(0) else {
            unreachable!("a trait's first parameter is its type, `Self`");
        };
        ty
    }

    /// Reads the bounds of `def`, and keeps them.
    fn def_bounds(&mut self, def: DefId) {
        let mut bounds = Vec::new();
        self.read_bounds(def, &mut bounds);
        self.program.bounds[def] = self.program.keep_bounds(&bounds);
    }

    fn read_bounds(&mut self, def: DefId, bounds: &mut Vec<Bound>) {
        let Def { node, parent, .. } = self.program.defs[def];
        let audience = self.program.audience_of(def);
        self.enter_function_scope(def);
        self.reading = Some(BoundsOf::Def(def));
        let inherited = match parent {
            Parent::Module => 0..0,
            Parent::Impl(block) => self.program.impl_bounds[block].clone(),
            Parent::Struct(owner) => self.program.bounds[owner].clone(),
            Parent::Body(_) => unreachable!("a closure has the bounds of its body"),
            Parent::Trait(owner) => {
                if let Some(args) = self.own_args(owner) {
                    let owner_node = self.program.defs[owner].node;
                    bounds.push(Bound {
                        trait_ref: TraitRef { def: owner, args },
                        node: owner_node,
                    });
                } else {
                    let ty = self.trait_self();
                    let of = BoundsOf::Def(def);
                    self.program.unread_bounds.push(UnreadBound { of, ty });
                }
                self.program.bounds[owner].clone()
            }
        };
        let inherited = index::to_usize(inherited.start)..index::to_usize(inherited.end);
        bounds.extend_from_slice(&self.program.predicates[inherited]);
        let before = match parent {
            Parent::Module => 0,
            Parent::Impl(block) => self.program.impl_generics[block].len(),
            Parent::Trait(owner) | Parent::Struct(owner) => self.program.generics[owner].len(),
            Parent::Body(_) => unreachable!("a closure has the bounds of its body"),
        };
        let before = index::from_usize(before);
        match self.node(node) {
            Node::Test { uses, .. } => self.read_uses(def, uses, before, audience, bounds),
            Node::Fn { generics, uses, .. } => {
                self.param_bounds(generics, before, audience, bounds);
                self.read_uses(def, uses, before + generics.len(), audience, bounds);
            }
            Node::Trait {
                generics,
                bounds: written,
                ..
            } => {
                if let Some(written) = written {
                    let self_ty = self.trait_self();
                    self.bounds_of(written, self_ty, audience, bounds);
                }
                self.param_bounds(generics, 1, audience, bounds);
            }
            Node::AssocType {
                bounds: written,
                ty,
                ..
            } if let Parent::Trait(owner) = parent => {
                if ty.is_some() {
                    let at = self.program.def_location(def);
                    self.error(SemaError::Trait(TraitError::AssocTypeSet { at }));
                }
                if let Some(written) = written
                    && let Some(args) = self.own_args(owner)
                {
                    let ty = self.intern(TyKind::Assoc(AssocTy { item: def, args }));
                    let audience = self.program.audience_of(owner);
                    self.bounds_of(written, ty, audience, bounds);
                }
            }
            Node::Struct { generics, .. } | Node::Enum { generics, .. } => {
                self.param_bounds(generics, 0, audience, bounds);
            }
            _ => {}
        }
    }

    /// Moves to a definition's module and its generic parameters, outside any block.
    pub(super) fn enter_function_scope(&mut self, def: DefId) {
        self.enter_item(def);
        self.generic_scope = self.program.generics[def].clone();
    }

    /// Reads the bounds of the parameters `list`, the first of which is at `first` of the
    /// scope's run, as what is being read, which `audience` sees, states them.
    fn param_bounds(
        &mut self,
        list: NodeList,
        first: u32,
        audience: Audience,
        bounds: &mut Vec<Bound>,
    ) {
        for nth in 0..list.len() {
            let Node::TypeParam {
                bound: Some(bound), ..
            } = self.node(self.nth(list, nth))
            else {
                continue;
            };
            let Ok(Arg::Ty(ty)) = self.param_arg(first + nth) else {
                continue;
            };
            self.bounds_of(bound, ty, audience, bounds);
        }
    }

    /// Reads the bound written at `node`, traits joined by `+`, which what is being read states of
    /// the type `ty`.
    fn bounds_of(&mut self, node: NodeId, ty: TyId, audience: Audience, bounds: &mut Vec<Bound>) {
        let of = self
            .reading
            .expect("a bound is stated by an item or a block");
        let mut traits = Vec::new();
        self.bound_list(node, &mut traits);
        for written in traits {
            match self.trait_ref(written, ty, audience, Wanted::Trait) {
                Ok(trait_ref) => bounds.push(Bound {
                    trait_ref,
                    node: written,
                }),
                Err(Reported(())) => self.program.unread_bounds.push(UnreadBound { of, ty }),
            }
        }
    }

    /// Reports each trait that its own bounds lead back to.
    fn trait_cycles(&mut self) {
        let mut open = Vec::new();
        for def in self.program.defs.ids() {
            if self.program.defs[def].kind != DefKind::Trait {
                continue;
            }
            open.clear();
            open.push(def);
            let mut seen = Vec::new();
            let mut is_cycle = false;
            while let Some(next) = open.pop() {
                for nth in self.program.bounds[next].clone() {
                    let bound = self.program.predicates[index::to_usize(nth)].trait_ref;
                    if !self.program.is_self(self.program.self_arg(bound)) {
                        continue;
                    }
                    if bound.def == def {
                        is_cycle = true;
                    } else if !seen.contains(&bound.def) {
                        seen.push(bound.def);
                        open.push(bound.def);
                    }
                }
            }
            if is_cycle {
                let at = self.program.def_location(def);
                self.error(SemaError::Trait(TraitError::TraitCycle { at }));
            }
        }
    }

    /// Holds every impl of a trait to where it is written and to the others: each parameter
    /// in its header, written in the module of its trait or of a type it names first, and
    /// none that overlaps another. Then lists them by their trait for the search.
    pub(crate) fn coherence(&mut self) {
        let mut found = Vec::new();
        for block in self.program.impls.ids() {
            let Some(header) = self.program.impls[block].header() else {
                continue;
            };
            let ImplBlock { module, .. } = self.program.impls[block];
            self.enter(module);
            if !self.is_placed(header, block) {
                let at = self.program.header_location(block);
                let trait_at = self.program.def_location(header.def);
                self.error(SemaError::Trait(TraitError::ImplOrphan { at, trait_at }));
                continue;
            }
            let row = self.program.impl_generics[block].clone();
            let is_whole = self.names_each_param(header.args, &row);
            if is_whole
                && self
                    .program
                    .overlaps_builtin(header, index::from_usize(row.len()))
            {
                let at = self.program.header_location(block);
                self.error(SemaError::Trait(TraitError::ImplOfBuiltin { at }));
                continue;
            }
            if is_whole {
                found.push((header.def, block));
            }
        }
        found.sort_by_key(|&(def, _)| def);
        let mut first = 0;
        while first < found.len() {
            let trait_def = found[first].0;
            let end = first + found[first..].partition_point(|&(def, _)| def == trait_def);
            for later in first + 1..end {
                for earlier in first..later {
                    let (a, b) = (found[earlier].1, found[later].1);
                    let (header_a, header_b) = (
                        self.program.impls[a]
                            .header()
                            .expect("listed with its header"),
                        self.program.impls[b]
                            .header()
                            .expect("listed with its header"),
                    );
                    let count = |block: ImplId| {
                        let row = self.program.impl_generics[block].clone();
                        row.end - row.start
                    };
                    if self
                        .program
                        .overlaps(header_a.args, count(a), header_b.args, count(b))
                    {
                        let (at, first_at) = (
                            self.program.header_location(b),
                            self.program.header_location(a),
                        );
                        self.error(SemaError::Trait(TraitError::ImplOverlap {
                            at,
                            first: first_at,
                        }));
                        break;
                    }
                }
            }
            first = end;
        }
        self.program.trait_impls = found;
        self.converted_iterators();
        // A search before this one saw no impl.
        self.program.solutions = IndexMap::default();
    }

    /// Reports each impl of `IntoIterator` that fits a type with an impl of `Iterator`, which the
    /// language makes an iterator by itself.
    fn converted_iterators(&mut self) {
        let lang = &self.program.lang;
        let (Some(iterator), Some(into_iterator)) = (
            lang.get(LangItem::Iterator),
            lang.get(LangItem::IntoIterator),
        ) else {
            return;
        };
        let of = |def: DefId| -> Vec<(ImplId, TraitRef, u32)> {
            let impls = self.program.impls_of(def);
            impls
                .map(|(block, header)| {
                    let count = index::from_usize(self.program.impl_generics[block].len());
                    (block, header, count)
                })
                .collect()
        };
        let (iterators, conversions) = (of(iterator), of(into_iterator));
        let mut refused = Vec::new();
        for (block, header, count) in conversions {
            let other = iterators.iter().find(|&&(_, other, other_count)| {
                self.program
                    .overlaps(header.args, count, other.args, other_count)
            });
            if let Some(&(other, ..)) = other {
                let at = self.program.header_location(block);
                let iterator_at = self.program.header_location(other);
                self.error(SemaError::Trait(TraitError::IteratorConverted {
                    at,
                    iterator_at,
                }));
                refused.push(block);
            }
        }
        let impls = &mut self.program.trait_impls;
        impls.retain(|(_, block)| !refused.contains(block));
    }

    /// What `ty` is, a `&T` standing for its `T`.
    fn behind_references(&self, mut ty: TyId) -> TyKind {
        while let TyKind::Ref { pointee, .. } = self.program.types[ty] {
            ty = pointee;
        }
        self.program.types[ty]
    }

    /// Whether an impl of a trait is written where `DESIGN.md` places it: in the module of
    /// its trait, or of a struct or an enum among its arguments before which no bare type
    /// parameter stands, `&T` standing for its `T`.
    fn is_placed(&self, header: TraitRef, block: ImplId) -> bool {
        let module = self.program.impls[block].module;
        if self.program.defs[header.def].module == module {
            return true;
        }
        for &arg in &self.program.types.args[header.args] {
            let Arg::Ty(mut ty) = arg else {
                continue;
            };
            while let TyKind::Ref { pointee, .. } = self.program.types[ty] {
                ty = pointee;
            }
            match self.program.types[ty] {
                TyKind::Adt { def, .. } if self.program.defs[def].module == module => {
                    return true;
                }
                TyKind::Param(_) => return false,
                _ => {}
            }
        }
        false
    }

    /// Holds every impl of a trait to its trait, once every struct's fields are read: each
    /// item of the impl is one of the trait's, of the trait's shape, and each item of the
    /// trait with no default is the impl's; what the trait bounds its `Self` and its
    /// parameters by holds of the impl's arguments; and an impl of `Copy` is of a struct or an
    /// enum whose every field is copied.
    pub(crate) fn trait_impls(&mut self) {
        for block in self.program.impls.ids() {
            let Some(header) = self.program.impls[block].header() else {
                continue;
            };
            // One coherence refused says nothing more.
            if self
                .program
                .trait_impls
                .binary_search(&(header.def, block))
                .is_err()
            {
                continue;
            }
            self.enter(self.program.impls[block].module);
            self.effect_default(block, header);
            self.impl_items(block, header);
            let env = self.program.impl_bounds[block].clone();
            for nth in self.program.bounds[header.def].clone() {
                let bound = self.program.predicates[index::to_usize(nth)];
                let goal = TraitRef {
                    def: bound.trait_ref.def,
                    args: self.program.subst_args(bound.trait_ref.args, header.args),
                };
                if let Err(unmet) = self.program.solve(goal, env.clone()) {
                    let at = self.program.header_location(block);
                    let bound_at = self.program.location(header.def, bound.node);
                    self.unmet(unmet, at, Some(bound_at));
                }
            }
            self.unsized_impl(block, header);
            self.shared_effect_impl(block, header);
            // `Copy` refuses a must-close type itself, and `Destroy` one with no destructor.
            let lang = self.program.lang.item_of(header.def);
            self.impl_safety(
                block,
                header,
                lang.and_then(LangItem::thread_trait).is_some(),
            );
            match lang {
                // Its fields are held to it once their types are whole.
                Some(LangItem::Copy) => {}
                Some(LangItem::Destroy) => self.destroy_impl(block, header),
                _ => self.must_close_impl(block, header),
            }
        }
        self.program.find_destroys();
        // A type with a destructor is not copied, by any impl of either.
        let Some(copy) = self.program.lang.get(LangItem::Copy) else {
            return;
        };
        for block in self.program.impls.ids() {
            let Some(header) = self.program.impls[block].header() else {
                continue;
            };
            let self_ty = self.program.self_arg(header);
            if header.def == copy
                && let TyKind::Adt { def, .. } = self.program.types[self_ty]
                && self.program.has_destructor(def)
            {
                let at = self.program.header_location(block);
                self.error(SemaError::Trait(TraitError::CopyOfDestroyed {
                    ty: self_ty,
                    at,
                }));
            }
        }
    }

    /// Holds the types that an impl of a trait states, and those of the fields that one of `Copy`
    /// copies, to their traits, once each value they name is computed.
    pub(crate) fn impl_types(&mut self) {
        for (def, block) in self.program.trait_impls.clone() {
            let header = self.program.impls[block].header();
            let header = header.expect("a block found by its trait has its header");
            let env = self.program.impl_bounds[block].clone();
            self.enter(self.program.impls[block].module);
            self.assoc_impl(block, header, &env);
            if self.program.lang.get(LangItem::Copy) == Some(def) {
                self.copy_impl(block, header, env);
            }
        }
    }

    /// Holds an impl of `Destroy` to a struct or an enum that is not must-close, which then
    /// has a destructor: for each value its arguments give it, where the impl's header and
    /// bounds fit them.
    fn destroy_impl(&mut self, block: ImplId, header: TraitRef) {
        let self_ty = self.program.self_arg(header);
        let at = self.program.header_location(block);
        let TyKind::Adt { def, .. } = self.program.types[self_ty] else {
            self.error(SemaError::Trait(TraitError::DestroyOfBuiltin {
                ty: self_ty,
                at,
            }));
            return;
        };
        if self.program.is_must_close(self_ty) {
            self.error(SemaError::Trait(TraitError::DestroyOfMustClose {
                ty: self_ty,
                at,
            }));
            return;
        }
        self.program.destroys.insert(def, Destroys::Own);
    }

    /// Reports a trait not met, at `at`, with the chain of what asked for it and the bound
    /// that did first, `bound_at`, where one did. Not of a type a bound of which is unread: that
    /// one may lead to the trait.
    pub(crate) fn unmet(
        &mut self,
        unmet: Unmet,
        at: Location,
        bound_at: Option<Location>,
    ) -> Reported {
        if self.has_unread_bound(self.program.self_arg(unmet.goal)) {
            return Reported(());
        }
        let start = index::from_usize(self.program.unmet_chains.len());
        self.program.unmet_chains.extend(unmet.chain);
        self.error(SemaError::Trait(TraitError::Unmet {
            goal: unmet.goal,
            at,
            bound_at,
            chain_start: start,
            chain_end: index::from_usize(self.program.unmet_chains.len()),
            why: unmet.why,
        }))
    }

    /// Holds the items of the impl `block` to its trait's.
    fn impl_items(&mut self, block: ImplId, header: TraitRef) {
        // What it lacks first, as the shape of a function may name it.
        let declared: Vec<DefId> = self
            .program
            .trait_items
            .iter()
            .filter(|&(&(owner, _), _)| owner == header.def)
            .map(|(_, &def)| def)
            .collect();
        for item in declared {
            let name = self.program.defs[item].name;
            if self.program.impl_items.contains_key(&(block, name)) {
                continue;
            }
            if !self.program.has_default(item) {
                let at = self.program.header_location(block);
                let declared = item;
                self.error(SemaError::Trait(TraitError::ImplItemMissing {
                    at,
                    declared,
                }));
                if self.program.defs[item].kind == DefKind::AssocType {
                    self.program.lacked_assocs.insert((block, name), ());
                }
            } else if self.program.impl_generics[block].is_empty() {
                let at = self.program.header_location(block);
                let args = header.args;
                self.program
                    .defaults_taken
                    .push(DefaultTaken { item, args, at });
            }
        }
        let items: Vec<(DefId, DefId)> = self
            .program
            .impl_items
            .iter()
            .filter(|&(&(owner, _), _)| owner == block)
            .map(|(&(_, name), &def)| {
                let declared = self.program.trait_items.get(&(header.def, name)).copied();
                (def, declared.unwrap_or(def))
            })
            .collect();
        for (def, declared) in items {
            let at = self.program.def_location(def);
            let kind = self.program.defs[def].kind;
            if declared == def || self.program.defs[declared].kind != kind {
                let trait_def = header.def;
                self.error(SemaError::Trait(TraitError::ImplItemNotInTrait {
                    at,
                    trait_def,
                }));
                self.program.misfits.insert(def, ());
            } else if kind == DefKind::Fn && !self.is_fn_of_trait(def, declared, block, header) {
                self.program.misfits.insert(def, ());
            }
        }
    }

    /// Holds the function `def` of an impl of a trait to the trait's `declared`: their
    /// parameters, their own generic parameters and bounds, and their result, the impl's
    /// arguments put in for the trait's. Gives whether it is one that a call of the trait's may run.
    fn is_fn_of_trait(
        &mut self,
        def: DefId,
        declared: DefId,
        block: ImplId,
        header: TraitRef,
    ) -> bool {
        let (Ok(signature), Ok(expected)) = (self.signature(def), self.signature(declared)) else {
            return false;
        };
        // An operation that uses an effect is reported as one.
        if self.program.is_effect(header.def) && signature.effects != expected.effects {
            return false;
        }
        let block_row = self.program.impl_generics[block].len();
        let trait_row = self.program.generics[self.trait_of(declared)].len();
        let own = self.program.generics[def].len() - block_row;
        let at = self.program.def_location(def);
        let declared_at = self.program.def_location(declared);
        if signature.safety != expected.safety {
            self.error(SemaError::Trait(TraitError::ImplSafety {
                declared: expected.safety,
                at,
                declared_at,
            }));
        }
        if self.program.generics[declared].len() - trait_row != own {
            self.error(SemaError::Trait(TraitError::ImplSignature { at, declared }));
            return false;
        }
        for nth in 0..own {
            let kind = |of: DefId, row: usize| {
                let params = &self.program.generics[of];
                self.program.generic_params[index::to_usize(params.start) + row + nth].kind
            };
            if !kind(def, block_row).takes_all_of(kind(declared, trait_row)) {
                self.error(SemaError::Trait(TraitError::ImplSignature { at, declared }));
                return false;
            }
        }
        let mut args = self.program.types.args[header.args].to_vec();
        self.generic_scope = self.program.generics[def].clone();
        for nth in 0..own {
            match self.param_arg(index::from_usize(block_row + nth)) {
                Ok(arg) => args.push(arg),
                Err(Reported(())) => return false,
            }
        }
        let args = self.program.types.args.intern(&args);
        let env = self.program.bounds[def].clone();
        let params = self.program.types.lists[expected.params].to_vec();
        let mut is_same = params.len() == self.program.types.lists[signature.params].len()
            && expected.has_receiver == signature.has_receiver;
        let count = index::from_usize(self.program.generics[def].len());
        let mut stated = Vec::with_capacity(params.len());
        for (nth, param) in params.into_iter().enumerate() {
            let param = self.program.subst_in(param, args, Some(&env));
            let written = self.program.types.lists[signature.params].get(nth);
            is_same &= written.is_some_and(|&ty| self.program.is_written_alike(ty, param, count));
            stated.push(param);
        }
        let ret = self.program.subst_in(expected.ret, args, Some(&env));
        is_same &= self.program.is_written_alike(signature.ret, ret, count);
        let facts = |ty: TyId| self.program.types.facts(ty);
        if facts(ret).holds_error || stated.iter().any(|&ty| facts(ty).holds_error) {
            return false;
        }
        // What a `fn` gives of a parameter of the trait is so by the trait's own signature, which
        // is what a caller knows: the impl can only write the argument there.
        let params = self.program.types.lists.intern(&stated);
        if is_same {
            let written = signature.types();
            let stated = FnTypes { params, ret };
            if self.program.is_unsure(written) || self.program.is_unsure(stated) {
                self.program.unsure_fns.push(UnsureFn {
                    def,
                    declared,
                    written,
                    stated,
                });
            }
            self.program.signatures[def] = Lazy::Done(Ok(Signature {
                params,
                ret,
                ..signature
            }));
            let given = Instance {
                def: declared,
                args,
            };
            self.program.trait_fns.insert(def, given);
        }
        let (own_bounds, expected_bounds) = (
            self.own_bounds(def, self.program.impl_bounds[block].len()),
            self.own_bounds(
                declared,
                self.program.bounds[self.trait_of(declared)].len() + 1,
            ),
        );
        is_same &= own_bounds.len() == expected_bounds.len();
        for (bound, expected) in own_bounds.into_iter().zip(expected_bounds) {
            let expected = TraitRef {
                def: expected.def,
                args: self.program.subst_args_in(expected.args, args, Some(&env)),
            };
            is_same &= bound == expected;
        }
        is_same &= signature.effects == expected.effects;
        let Node::Fn {
            params: written,
            ret,
            from,
            ..
        } = self.node(self.program.defs[def].node)
        else {
            unreachable!("a function's node is its declaration");
        };
        // Where the trait's result writes no reference, the impl's needs no word for its own.
        if self.program.region_count(expected.ret) == 0 {
            is_same &= from.is_empty();
        } else {
            let returned = Returned { ret, from };
            is_same &= self.reports_several(written, returned, signature.result_from)
                || signature.result_from == expected.result_from;
        }
        if !is_same {
            self.error(SemaError::Trait(TraitError::ImplSignature { at, declared }));
        }
        is_same
    }

    /// The trait an item is declared in.
    fn trait_of(&self, item: DefId) -> DefId {
        let Parent::Trait(owner) = self.program.defs[item].parent else {
            unreachable!("the item is a trait's");
        };
        owner
    }

    /// The bounds a function states itself, after the `inherited` it has first.
    fn own_bounds(&self, def: DefId, inherited: usize) -> Vec<TraitRef> {
        let run = self.program.bounds[def].clone();
        self.program.predicates[index::to_usize(run.start) + inherited..index::to_usize(run.end)]
            .iter()
            .map(|bound| bound.trait_ref)
            .collect()
    }

    /// What a trait's markers say of its `Self`.
    fn self_marks(&self, def: DefId) -> Marks {
        let first = self.program.generics[def].start;
        let GenericKind::Ty { marks, .. } =
            self.program.generic_params[index::to_usize(first)].kind
        else {
            unreachable!("a trait's first parameter is its type, `Self`");
        };
        marks
    }

    /// Holds an impl for a type of no size of its own to be of a trait marked `@unsized`, as
    /// a default body of another may hold a `Self`.
    fn unsized_impl(&mut self, block: ImplId, header: TraitRef) {
        let ty = self.program.self_arg(header);
        if self.self_marks(header.def).sizing == Sizing::Sized && self.program.is_unsized(ty) {
            let at = self.program.header_location(block);
            let trait_at = self.program.def_location(header.def);
            self.error(SemaError::Trait(TraitError::ImplUnsized {
                ty,
                at,
                trait_at,
            }));
        }
    }

    /// Holds each type an impl gives for an associated type to what the trait says of it: its bounds,
    /// where the impl's own, `env`, hold, and that it has a size where the trait does not mark it
    /// `@unsized`.
    fn assoc_impl(&mut self, block: ImplId, header: TraitRef, env: &Range<u32>) {
        for (def, ty) in self.assoc_types(block) {
            let ty = self.program.assoc_with_values(def, ty);
            let name = self.program.defs[def].name;
            let item = self.program.trait_items.get(&(header.def, name)).copied();
            let Some(item) = item
                .filter(|&item| self.program.defs[item].kind == DefKind::AssocType)
                .filter(|_| self.program.types[ty] != TyKind::Error)
            else {
                continue;
            };
            let at = self.program.def_location(def);
            if self.program.is_unsized(ty) && !self.program.unsized_assocs.contains_key(&item) {
                let declared = self.program.def_location(item);
                self.error(SemaError::Trait(TraitError::AssocUnsized {
                    ty,
                    at,
                    declared,
                }));
            }
            for nth in self.program.own_assoc_bounds(item) {
                let bound = self.program.predicates[index::to_usize(nth)];
                let args = self.program.subst_args(bound.trait_ref.args, header.args);
                // The first is the associated type, which is `ty` here.
                let mut args = self.program.types.args[args].to_vec();
                args[0] = Arg::Ty(ty);
                let goal = TraitRef {
                    def: bound.trait_ref.def,
                    args: self.program.types.args.intern(&args),
                };
                if let Err(unmet) = self.program.solve(goal, env.clone()) {
                    let bound_at = self.program.location(header.def, bound.node);
                    self.unmet(unmet, at, Some(bound_at));
                }
            }
        }
    }

    /// The associated types the impl `block` gives, each with its type.
    fn assoc_types(&self, block: ImplId) -> Vec<(DefId, TyId)> {
        self.program
            .impl_items
            .iter()
            .filter(|&(&(owner, _), _)| owner == block)
            .filter_map(|(_, &def)| match self.program.assoc_values.get(&def) {
                Some(&Lazy::Done(Ok(ty))) => Some((def, ty)),
                _ => None,
            })
            .collect()
    }

    /// Holds an impl of an `unsafe trait` to be an `unsafe impl` in a package that allows unsafe
    /// code, as it promises what no check finds, and any other to be none. One of `Send` or `Sync`,
    /// `is_thread`, is of a struct or an enum.
    fn impl_safety(&mut self, block: ImplId, header: TraitRef, is_thread: bool) {
        let ImplBlock { module, of, .. } = self.program.impls[block];
        let ImplOf::Trait { safety, .. } = of else {
            unreachable!("the block is an impl of a trait");
        };
        let at = self.program.header_location(block);
        let ty = self.program.self_arg(header);
        let error = match (self.program.trait_safety(header.def), safety) {
            (Safety::Safe, Safety::Safe) => return,
            (Safety::Safe, Safety::Unsafe) => SemaError::Trait(TraitError::ImplUnsafe { at }),
            (Safety::Unsafe, Safety::Safe) => SemaError::Trait(TraitError::ImplSafe {
                trait_def: header.def,
                at,
            }),
            (Safety::Unsafe, Safety::Unsafe) => {
                if is_thread && !matches!(self.program.types[ty], TyKind::Adt { .. }) {
                    SemaError::Trait(TraitError::ThreadImplOfBuiltin { ty, at })
                } else if self.program.is_unsafe_refused(module) {
                    SemaError::Resolve(ResolveError::UnsafeRefused { at })
                } else {
                    return;
                }
            }
        };
        self.error(error);
    }

    /// Holds an impl of an effect made for sharing between threads to be of a type that is
    /// `Sync`.
    fn shared_effect_impl(&mut self, block: ImplId, header: TraitRef) {
        let effect = header.def;
        if !self.program.is_effect(effect) {
            return;
        }
        let ty = self.program.self_arg(header);
        let env = self.program.impl_bounds[block].clone();
        if self.program.is_shared_effect(effect)
            && let Some(goal) = self.program.thread_goal(ThreadTrait::Sync, ty)
            && let Err(mut unmet) = self.program.solve(goal, env)
        {
            unmet.chain.insert(0, Step::Shared(effect));
            let at = self.program.header_location(block);
            self.unmet(unmet, at, None);
        }
    }

    /// Holds an impl to what a must-close type is: one for a must-close type is of a trait
    /// marked `@must_close`, and no associated type it states is one, as a body generic over
    /// the trait could drop it.
    fn must_close_impl(&mut self, block: ImplId, header: TraitRef) {
        let self_ty = self.program.self_arg(header);
        if self.self_marks(header.def).closing == Closing::Dropped
            && self.program.is_must_close(self_ty)
        {
            let at = self.program.header_location(block);
            let trait_at = self.program.def_location(header.def);
            self.error(SemaError::Trait(TraitError::ImplMustClose {
                ty: self_ty,
                at,
                trait_at,
            }));
        }
        for (def, ty) in self.assoc_types(block) {
            if self.program.is_must_close(ty) {
                let at = self.program.def_location(def);
                self.error(SemaError::Trait(TraitError::AssocMustClose { ty, at }));
            }
        }
    }

    /// Holds an impl of `Copy` to a struct or an enum whose every field is copied where the
    /// impl's bounds `env` hold.
    fn copy_impl(&mut self, block: ImplId, header: TraitRef, env: Range<u32>) {
        let self_ty = self.program.self_arg(header);
        let at = self.program.header_location(block);
        let TyKind::Adt { def, .. } = self.program.types[self_ty] else {
            self.error(SemaError::Trait(TraitError::CopyOfBuiltin {
                ty: self_ty,
                at,
            }));
            return;
        };
        if self.program.is_must_close(self_ty) {
            self.error(SemaError::Trait(TraitError::CopyOfMustClose {
                ty: self_ty,
                at,
            }));
            return;
        }
        let TyKind::Adt { args, .. } = self.program.types[self_ty] else {
            unreachable!("matched above");
        };
        let Some(fields) = self.program.adt_fields(def) else {
            return;
        };
        for nth in fields {
            let field = self.program.fields[index::to_usize(nth)];
            let field_ty = self.program.subst(field.ty, args);
            if !self.program.is_copy(field_ty, env.clone()) {
                let field_at = self.program.field_location(def, &field);
                self.error(SemaError::Trait(TraitError::CopyField {
                    ty: field_ty,
                    at,
                    field_at,
                }));
            }
        }
    }

    /// Whether `args`, those of the header of a block, hold each parameter of the block, the run
    /// `row`: one they do not is reported.
    pub(crate) fn names_each_param(&mut self, args: ArgsId, row: &Range<u32>) -> bool {
        let mut is_whole = true;
        for nth in 0..row.end - row.start {
            let types = &self.program.types;
            if !types.args[args]
                .iter()
                .any(|&arg| types.holds_param(arg, nth))
            {
                let param = self.program.generic_params[index::to_usize(row.start + nth)];
                let at = self.at(param.node);
                self.error(SemaError::Trait(TraitError::ImplParamUnused { at }));
                is_whole = false;
            }
        }
        is_whole
    }

    /// Whether a marker is `@derive(…)`, whose traits the collector reads as impls.
    pub(super) fn is_derive(&self, attribute: NodeId) -> bool {
        let file = self.program.modules[self.module].file;
        let (ast, text) = (&self.program.asts[file], self.program.files[file].text());
        ast.derive_list(text, attribute).is_some()
    }

    /// The associated type `name` that the impl being read states: `Self.Item`, in one for
    /// `self_ty`.
    pub(crate) fn own_assoc_ty(&mut self, self_ty: TyId, name: TokenId) -> TyId {
        let Some(Parent::Impl(block)) = self.current_parent() else {
            unreachable!("`Self` of an impl is read in an item of one");
        };
        let symbol = self.symbol(name);
        let def = self.program.impl_items.get(&(block, symbol)).copied();
        let Some(def) = def.filter(|&def| self.program.defs[def].kind == DefKind::AssocType) else {
            return self.no_assoc_ty(self_ty, name);
        };
        match self.program.impls[block].header() {
            Some(header) => self.assoc_value(def, block, header),
            // What is wrong with the header is reported.
            None => self.intern(TyKind::Error),
        }
    }

    /// The associated type `name` of the type `base`, written at `node`: a parameter's, or an
    /// associated type's, of the trait that one of its bounds leads to.
    pub(crate) fn assoc_ty(&mut self, base: TyId, name: TokenId, node: NodeId) -> TyId {
        let bounds = match self.program.types[base] {
            TyKind::Param(_) | TyKind::Assoc(_) if self.is_in_header() => {
                let at = self.at(node);
                self.error(SemaError::Resolve(ResolveError::AssocInHeader { at }));
                return self.intern(TyKind::Error);
            }
            TyKind::Param(_) | TyKind::Assoc(_) => self.stated_bounds(base),
            TyKind::Error => return base,
            _ => {
                let at = self.at(node);
                self.error(SemaError::Resolve(ResolveError::AssocOfKnown { at }));
                return self.intern(TyKind::Error);
            }
        };
        let symbol = self.symbol(name);
        let mut found: Option<(AssocTy, TraitRef)> = None;
        for of in self.program.with_supertraits(&bounds) {
            let Some(&item) = self.program.trait_items.get(&(of.def, symbol)) else {
                continue;
            };
            if self.program.defs[item].kind != DefKind::AssocType {
                continue;
            }
            if let Some((_, first)) = found {
                let at = self.at_token(name);
                self.error(SemaError::Trait(TraitError::AssocOfTwo {
                    ty: base,
                    first,
                    second: of,
                    at,
                }));
                return self.intern(TyKind::Error);
            }
            found = Some((
                AssocTy {
                    item,
                    args: of.args,
                },
                of,
            ));
        }
        match found {
            Some((assoc, _)) => self.program.normalize(assoc),
            None => self.no_assoc_ty(base, name),
        }
    }

    /// What the item being read bounds `ty`, a parameter or an associated type, by.
    fn stated_bounds(&mut self, ty: TyId) -> Vec<TraitRef> {
        let env = index::to_usize(self.env.start)..index::to_usize(self.env.end);
        let mut bounds: Vec<TraitRef> = self.program.predicates[env]
            .iter()
            .map(|bound| bound.trait_ref)
            .filter(|trait_ref| self.program.self_arg(*trait_ref) == ty)
            .collect();
        if let TyKind::Assoc(assoc) = self.program.types[ty] {
            self.program.assoc_bounds(assoc, &mut bounds);
        }
        bounds
    }

    /// Whether a bound of `ty` is unread, so that what `ty` lacks may be what that one gives: a
    /// bound of the item being read, of its block or of its trait, or one of a trait that a bound of
    /// `ty` leads to.
    pub(crate) fn has_unread_bound(&mut self, ty: TyId) -> bool {
        if self.program.unread_bounds.is_empty() {
            return false;
        }
        if let Some(reading) = self.reading {
            let (own, around) = match reading {
                BoundsOf::Def(item) => {
                    let instance = self.program.specialized(item);
                    let item = instance.map_or(item, |instance| instance.def);
                    let around = match self.program.defs[item].parent {
                        Parent::Impl(block) => Some(BoundsOf::Impl(block)),
                        Parent::Trait(owner) | Parent::Struct(owner) => Some(BoundsOf::Def(owner)),
                        Parent::Module | Parent::Body(_) => None,
                    };
                    (BoundsOf::Def(item), around)
                }
                BoundsOf::Impl(_) => (reading, None),
            };
            for nth in 0..self.program.unread_bounds.len() {
                let UnreadBound { of, ty: bounded } = self.program.unread_bounds[nth];
                let is_around = of == own || Some(of) == around;
                if is_around && self.in_instance(bounded) == ty {
                    return true;
                }
            }
        }
        if let TyKind::Assoc(assoc) = self.program.types[ty] {
            let of = BoundsOf::Def(assoc.item);
            if self
                .program
                .unread_bounds
                .iter()
                .any(|unread| unread.of == of)
            {
                return true;
            }
        }
        let bounds = self.stated_bounds(ty);
        let held = self.program.with_supertraits(&bounds);
        self.program.unread_bounds.iter().any(|unread| {
            self.program.is_self(unread.ty)
                && held.iter().any(|held| unread.of == BoundsOf::Def(held.def))
        })
    }

    /// Reports that `ty` has no associated type `name`.
    fn no_assoc_ty(&mut self, ty: TyId, name: TokenId) -> TyId {
        if !self.has_unread_bound(ty) {
            let at = self.at_token(name);
            self.error(SemaError::Trait(TraitError::NoAssocType { ty, at }));
        }
        self.intern(TyKind::Error)
    }
}
