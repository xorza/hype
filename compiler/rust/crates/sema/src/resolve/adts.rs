//! The fields and the variants of every struct and enum.

use alloc::vec;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use collections::{BitSet, index};
use syntax::{Node, NodeId, NodeList, Visibility};

use crate::program::audience::Audience;
use crate::program::def::{Def, DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::error::marker_error::MarkerError;
use crate::program::error::resolve_error::{Expected, Holder, ResolveError};
use crate::program::error::trait_error::TraitError;
use crate::program::field::Field;
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::Owner;
use crate::program::lang::LangItem;
use crate::program::layout_marker::LayoutMarker;
use crate::program::lazy::Lazy;
use crate::program::must_close::MustClose;
use crate::program::reported::Reported;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::program::variant::Variant;
use crate::resolve::{Resolver, Visit};

impl Resolver<'_> {
    /// Reads the fields of every struct and the variants of every enum, reports each that
    /// holds itself; then finds which are must-close and which hold a reference. Gives the
    /// structs and the enums of no parameters whose fields are read, each after those it holds.
    pub(crate) fn structs(&mut self) -> Vec<DefId> {
        self.program.derived = BitSet::new(self.program.defs.len());
        self.program.non_exhaustive = BitSet::new(self.program.defs.len());
        for def in self.program.defs.ids() {
            match self.program.defs[def].kind {
                DefKind::Struct => {
                    let _fields = self.struct_fields(def);
                }
                DefKind::Enum => {
                    let _variants = self.enum_variants(def);
                }
                _ => {}
            }
        }
        let exact = mem::take(&mut self.exact_params);
        self.program.find_held_params(&exact);
        let nested = self.nest();
        self.program.find_must_close();
        self.program.find_adt_regions();
        // A default no type takes is read all the same, for what is wrong with it.
        for def in self.program.defs.ids() {
            let start = self.program.generics[def].start;
            for nth in 0..index::from_usize(self.program.generics[def].len()) {
                let param = self.program.generic_params[index::to_usize(start + nth)];
                if let GenericKind::Ty {
                    default: Some(_), ..
                } = param.kind
                {
                    self.default_ty(def, nth);
                }
            }
        }
        let pending = self
            .marked_args
            .take()
            .expect("the arguments wait until here, once");
        for arg in pending {
            self.marked_arg(arg);
        }
        nested
    }

    /// The fields of a struct, as a run of the program's, read once.
    pub(crate) fn struct_fields(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        if let Lazy::Done(fields) = &self.program.struct_fields[def] {
            let fields = fields.clone();
            self.program.settle_fields(def);
            return fields;
        }
        let fields = self.away(|resolver| {
            resolver.enter_adt(def);
            resolver.read_fields(def)
        });
        self.program.struct_fields[def] = Lazy::Done(fields.clone());
        self.note_value_fields(def);
        fields
    }

    /// The variants of an enum, as a run of the program's, read once.
    pub(crate) fn enum_variants(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        if let Lazy::Done(variants) = &self.program.enum_variants[def] {
            let variants = variants.clone();
            self.program.settle_fields(def);
            return variants;
        }
        let variants = self.away(|resolver| {
            resolver.enter_adt(def);
            resolver.read_variants(def)
        });
        self.program.enum_variants[def] = Lazy::Done(variants.clone());
        self.note_value_fields(def);
        variants
    }

    /// Keeps that a field of `def`, a struct or an enum just read, names a value, where one does.
    fn note_value_fields(&mut self, def: DefId) {
        let program = &mut *self.program;
        let Some(fields) = program.adt_fields(def) else {
            return;
        };
        let names_value = |field: &Field| program.types.facts(field.ty).names_value;
        if program.fields(fields).iter().any(names_value) {
            program.value_fields.insert(def, ());
        }
    }

    /// Reads the markers of a struct or an enum: `@must_close`, those the collector reads, as
    /// `@lang`, and the program's own.
    fn markers(&mut self, def: DefId, attributes: NodeList) -> Result<(), Reported> {
        let mut result = Ok(());
        for nth in 0..attributes.len() {
            let attribute = self.nth(attributes, nth);
            // Read where items are declared.
            if self.is_lang(attribute) || self.is_derive(attribute) || self.is_deprecated(attribute)
            {
                continue;
            }
            let file = self.program.modules[self.module].file;
            let (ast, text) = (&self.program.asts[file], self.program.files[file].text());
            let error = match LayoutMarker::read(ast, text, attribute) {
                LayoutMarker::C if self.program.defs[def].kind == DefKind::Struct => continue,
                LayoutMarker::C => Some(SemaError::Marker(MarkerError::LayoutOfEnum {
                    at: self.at(attribute),
                })),
                LayoutMarker::Malformed => Some(SemaError::Marker(MarkerError::LayoutMarker {
                    at: self.at(attribute),
                })),
                LayoutMarker::Other => None,
            };
            if let Some(error) = error {
                result = Err(self.error(error));
            } else if self.is_marker(attribute, "must_close") {
                self.program.must_close.insert(def, MustClose::Marked);
            } else if self.is_marker(attribute, "non_exhaustive") {
                let Def {
                    kind, visibility, ..
                } = self.program.defs[def];
                if kind == DefKind::Enum && visibility == Visibility::Exported {
                    self.program.non_exhaustive.insert(def);
                } else {
                    let at = self.at(attribute);
                    result =
                        Err(self.error(SemaError::Marker(MarkerError::NonExhaustiveMarker { at })));
                }
            } else {
                let of = self.program.defs[def].node;
                result = self.own_marker(def, of, attribute).and(result);
            }
        }
        result
    }

    fn read_fields(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        let Node::Struct {
            attributes,
            members,
            ..
        } = self.node(self.program.defs[def].node)
        else {
            unreachable!("a struct's node is its declaration");
        };
        // What the fields mean is not known under another marker.
        self.markers(def, attributes)?;
        self.fields.clear();
        let is_derived = (0..members.len()).find_map(|nth| {
            let member = self.nth(members, nth);
            matches!(self.node(member), Node::Comptime { .. }).then_some(member)
        });
        let result = if let Some(member) = is_derived {
            if self.program.generics[def].is_empty() {
                let at = self.at(member);
                return Err(self.error(SemaError::Trait(TraitError::DerivedOfNothing { at })));
            }
            self.program.derived.insert(def);
            self.declared_members(def, members)
        } else {
            self.each_member(members, |resolver, member| {
                let field = resolver.field(def, member)?;
                resolver.fields.push(field);
                Ok(())
            })
        };
        // A struct with a field in doubt has no fields, so nothing is said of a value of it.
        result?;
        if self.program.has_c_layout(def) {
            for nth in 0..self.fields.len() {
                let field = self.fields[nth];
                if !self.is_c_field(field.ty) {
                    let Node::FieldDecl { ty, .. } = self.node(field.node) else {
                        unreachable!("a field's node is its declaration");
                    };
                    let at = self.at(ty);
                    self.error(SemaError::Resolve(ResolveError::LayoutField { at }));
                }
            }
        }
        let start = index::from_usize(self.program.fields.len());
        self.program.fields.extend(&self.fields);
        Ok(start..index::from_usize(self.program.fields.len()))
    }

    /// Reads each of a list of members, or of the markers of one, by `read`, whatever is wrong with another.
    pub(super) fn each_member(
        &mut self,
        members: NodeList,
        mut read: impl FnMut(&mut Self, NodeId) -> Result<(), Reported>,
    ) -> Result<(), Reported> {
        let mut result = Ok(());
        for nth in 0..members.len() {
            let member = self.nth(members, nth);
            result = read(self, member).and(result);
        }
        result
    }

    /// Whether a field of the type `ty` lies as C lays it out: a number, `bool`, a raw
    /// pointer or an `Option` of one, an array of them or a struct marked `@layout(c)`.
    fn is_c_field(&self, ty: TyId) -> bool {
        match self.program.types[ty] {
            TyKind::Bool | TyKind::Int(_) | TyKind::Float(_) | TyKind::Error => true,
            TyKind::Array { elem, .. } => self.is_c_field(elem),
            TyKind::Adt { def, .. } if self.program.has_c_layout(def) => true,
            TyKind::Ptr { .. } | TyKind::Adt { .. } => self.program.is_c_pointer(ty),
            _ => false,
        }
    }

    /// Reads an enum's variants and their fields, which are seen wherever the enum is.
    fn read_variants(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        let Node::Enum {
            attributes,
            variants,
            ..
        } = self.node(self.program.defs[def].node)
        else {
            unreachable!("an enum's node is its declaration");
        };
        let markers = self.markers(def, attributes);
        if variants.is_empty() {
            let at = self.program.def_location(def);
            return Err(self.error(SemaError::Resolve(ResolveError::EmptyEnum { at })));
        }
        markers?;
        let mut result = Ok(());
        let audience = self.program.audience_of(def);
        self.fields.clear();
        self.variants.clear();
        for nth in 0..variants.len() {
            let node = self.nth(variants, nth);
            match self.variant(def, node, audience) {
                Ok(variant) => self.variants.push(variant),
                Err(reported) => result = Err(reported),
            }
        }
        result?;
        // The fields' runs are of `self.fields` so far, and move with them.
        let fields_start = index::from_usize(self.program.fields.len());
        self.program.fields.extend(&self.fields);
        let start = index::from_usize(self.program.variants.len());
        for variant in &mut self.variants {
            variant.fields = variant.fields.start + fields_start..variant.fields.end + fields_start;
        }
        self.program.variants.append(&mut self.variants);
        Ok(start..index::from_usize(self.program.variants.len()))
    }

    /// Reads one variant of an enum that `audience` sees, its fields the next of
    /// `self.fields`.
    pub(super) fn variant(
        &mut self,
        owner: DefId,
        node: NodeId,
        audience: Audience,
    ) -> Result<Variant, Reported> {
        let Node::Variant {
            attributes,
            name,
            fields,
            ..
        } = self.node(node)
        else {
            unreachable!("an enum's variants are variants");
        };
        self.member_markers(owner, node, attributes)?;
        // A lang item declares the names of its variants, as `Some`.
        let text = self.token_text(name);
        let is_lang = self
            .program
            .lang
            .item_of(owner)
            .is_some_and(|item| item.variants().iter().any(|variant| variant.name == text));
        if !is_lang {
            self.declarable(name)?;
        }
        let symbol = self.symbol(name);
        let position = index::from_usize(self.variants.len());
        if let Some(&first) = self.program.variant_indices.get(&(owner, symbol)) {
            let first = self.variants[index::to_usize(first)].node;
            let Node::Variant { name: first, .. } = self.node(first) else {
                unreachable!("a variant's node is its declaration");
            };
            let (at, first) = (self.at_token(name), self.at_token(first));
            return Err(self.error(SemaError::Resolve(ResolveError::Redeclared { at, first })));
        }
        // A function and a constant of the enum's are named as a variant is: `Shape.Circle`.
        let member = (Owner::Adt(owner), symbol);
        let named_so = self.program.methods.get(&member);
        if let Some(&member) = named_so.or_else(|| self.program.constants.get(&member)) {
            let (at, first) = (self.program.def_location(member), self.at_token(name));
            self.error(SemaError::Resolve(ResolveError::Redeclared { at, first }));
        }
        let start = index::from_usize(self.fields.len());
        let mut result = Ok(());
        for nth in 0..fields.len() {
            let member = self.nth(fields, nth);
            let Node::FieldDecl {
                attributes,
                visibility: written,
                name: field_name,
                ty,
                default,
                ..
            } = self.node(member)
            else {
                let (holder, at) = (Holder::Variant, self.at(member));
                result =
                    Err(self.error(SemaError::Resolve(ResolveError::ItemPlace { holder, at })));
                continue;
            };
            if let Err(reported) = self.member_markers(owner, member, attributes) {
                result = Err(reported);
                continue;
            }
            if written != Visibility::Private {
                let at = self.at(member);
                result = Err(self.error(SemaError::Resolve(ResolveError::PubInVariant { at })));
                continue;
            }
            if let Some(default) = default {
                let at = self.at(default);
                result = Err(self.error(SemaError::Resolve(ResolveError::DefaultInVariant { at })));
                continue;
            }
            let Node::Name = self.node(field_name) else {
                result = Err(self.expected(Expected::Name, field_name));
                continue;
            };
            let token = self.first_token(field_name);
            if let Err(reported) = self.declarable(token) {
                result = Err(reported);
                continue;
            }
            let field_symbol = self.symbol(token);
            let first = self.fields[index::to_usize(start)..]
                .iter()
                .find(|field| field.name == field_symbol)
                .map(|field| field.node);
            if let Some(first) = first {
                let Node::FieldDecl { name: first, .. } = self.node(first) else {
                    unreachable!("a field's node is its declaration");
                };
                let (at, first) = (self.at_token(token), self.at(first));
                result =
                    Err(self.error(SemaError::Resolve(ResolveError::Redeclared { at, first })));
                continue;
            }
            let ty = match self.stored_ty(ty, audience) {
                Ok(ty) => ty,
                Err(reported) => {
                    result = Err(reported);
                    continue;
                }
            };
            self.fields.push(Field {
                name: field_symbol,
                ty,
                visibility: self.program.defs[owner].visibility,
                node: member,
            });
        }
        result?;
        self.program
            .variant_indices
            .insert((owner, symbol), position);
        Ok(Variant {
            name: symbol,
            fields: start..index::from_usize(self.fields.len()),
            node,
        })
    }

    /// Reads one member of a struct, the next of `self.fields`.
    pub(super) fn field(&mut self, owner: DefId, member: NodeId) -> Result<Field, Reported> {
        let Node::FieldDecl {
            attributes,
            visibility,
            name,
            ty,
            ..
        } = self.node(member)
        else {
            unreachable!("a struct with a member that is no field is derived");
        };
        self.member_markers(owner, member, attributes)?;
        let Node::Name = self.node(name) else {
            return Err(self.expected(Expected::Name, name));
        };
        let token = self.first_token(name);
        self.declarable(token)?;
        let symbol = self.symbol(token);
        let position = index::from_usize(self.fields.len());
        // An entry stays where the struct turns out to have no fields, and is never read: a
        // field is looked up in a struct whose fields were read.
        if let Some(&first) = self.program.field_indices.get(&(owner, symbol)) {
            let Node::FieldDecl { name: first, .. } =
                self.node(self.fields[index::to_usize(first)].node)
            else {
                unreachable!("a field's node is its declaration");
            };
            let (at, first) = (self.at_token(token), self.at(first));
            return Err(self.error(SemaError::Resolve(ResolveError::Redeclared { at, first })));
        }
        let seen = self.member_audience(owner, visibility);
        let ty = self.stored_ty(ty, seen)?;
        self.program.field_indices.insert((owner, symbol), position);
        Ok(Field {
            name: symbol,
            ty,
            visibility,
            node: member,
        })
    }

    /// Keeps the markers of the field or the variant `member` of `owner`: `@deprecated`, and the
    /// program's own.
    pub(super) fn member_markers(
        &mut self,
        owner: DefId,
        member: NodeId,
        attributes: NodeList,
    ) -> Result<(), Reported> {
        self.program.read_deprecated(self.file, member, attributes);
        self.each_member(attributes, |resolver, attribute| {
            if resolver.is_deprecated(attribute) {
                return Ok(());
            }
            resolver.own_marker(owner, member, attribute)
        })
    }

    /// The type a field states at `node`, where a value may be held in one.
    pub(super) fn stored_ty(&mut self, node: NodeId, audience: Audience) -> Result<TyId, Reported> {
        let ty = self.ty(node, audience);
        if self.names_fmt(ty) {
            let at = self.at(node);
            return Err(self.error(SemaError::Resolve(ResolveError::FmtField { at })));
        }
        Ok(ty)
    }

    /// Whether a value of the type `ty`, as a field states it, holds a `Fmt` or refers to one:
    /// a `fn` that takes one holds none.
    fn names_fmt(&self, ty: TyId) -> bool {
        let program = &*self.program;
        match program.types[ty] {
            TyKind::Adt { def, args } => {
                program.lang.get(LangItem::Fmt) == Some(def)
                    || program.types.args[args]
                        .iter()
                        .any(|&arg| matches!(arg, Arg::Ty(ty) if self.names_fmt(ty)))
            }
            TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } => self.names_fmt(pointee),
            TyKind::Slice(elem) | TyKind::Array { elem, .. } => self.names_fmt(elem),
            TyKind::Tuple(fields) => program.types.tuples[fields]
                .iter()
                .any(|field| self.names_fmt(field.ty)),
            _ => false,
        }
    }

    /// Walks every struct and enum after those it holds by value, in a field or in a tuple
    /// a field is. One that holds itself is reported at the field that closes the circle,
    /// whose type becomes an error. Gives those of no parameters, which are laid out in this
    /// order. Each one's fields are walked once, on a stack of the walk's own, as types nest
    /// without a bound.
    fn nest(&mut self) -> Vec<DefId> {
        let mut nested = Vec::new();
        let mut visits = vec![Visit::Unseen; index::to_usize(self.program.defs.len())];
        // The structs and enums from the first to the one being read, each with its edges
        // still to walk: a run of `edges`, which holds those of every one open, each one's
        // after those of the one below it.
        let mut open: Vec<(DefId, Range<usize>)> = Vec::new();
        // A field, and a struct or an enum it holds by value.
        let mut edges: Vec<(u32, DefId)> = Vec::new();
        for root in self.program.defs.ids() {
            if visits[index::to_usize(root.index())] != Visit::Unseen {
                continue;
            }
            self.open(root, &mut visits, &mut open, &mut edges);
            while let Some((def, rest)) = open.last_mut() {
                let def = *def;
                let Some(edge) = rest.next() else {
                    visits[index::to_usize(def.index())] = Visit::Done;
                    // Its edges are the last of `edges`, as every one it opened is done.
                    let (_, run) = open.pop().expect("it has a last");
                    edges.truncate(run.end);
                    if self.program.generics[def].is_empty() {
                        nested.push(def);
                    }
                    continue;
                };
                let (field, inner) = edges[edge];
                let field = index::to_usize(field);
                match visits[index::to_usize(inner.index())] {
                    Visit::Unseen => self.open(inner, &mut visits, &mut open, &mut edges),
                    // A field whose type already closed a circle holds nothing more.
                    Visit::Open
                        if self.program.types[self.program.fields[field].ty] != TyKind::Error =>
                    {
                        self.enter(self.program.defs[def].module);
                        let Node::FieldDecl { ty, .. } = self.node(self.program.fields[field].node)
                        else {
                            unreachable!("a field's node is its declaration");
                        };
                        let at = self.at(ty);
                        self.error(SemaError::Resolve(ResolveError::Cycle { def: inner, at }));
                        self.program.fields[field].ty = self.intern(TyKind::Error);
                    }
                    Visit::Open | Visit::Done => {}
                }
            }
        }
        nested
    }

    /// Starts the walk of one definition: a struct or an enum with fields goes on the stack,
    /// with an edge for each struct or enum a field holds by value.
    fn open(
        &self,
        def: DefId,
        visits: &mut [Visit],
        open: &mut Vec<(DefId, Range<usize>)>,
        edges: &mut Vec<(u32, DefId)>,
    ) {
        let slot = index::to_usize(def.index());
        let Some(fields) = self.program.adt_fields(def) else {
            visits[slot] = Visit::Done;
            return;
        };
        visits[slot] = Visit::Open;
        let start = edges.len();
        for field in fields {
            self.held(field, self.program.fields[index::to_usize(field)].ty, edges);
        }
        open.push((def, start..edges.len()));
    }

    /// Adds an edge from `field` for each struct or enum a value of `ty` holds by value:
    /// one with arguments, and each of its arguments it holds so.
    fn held(&self, field: u32, ty: TyId, edges: &mut Vec<(u32, DefId)>) {
        match self.program.types[ty] {
            TyKind::Adt { def, args } => {
                edges.push((field, def));
                let start = index::to_usize(self.program.generics[def].start);
                for (nth, &arg) in self.program.types.args[args].iter().enumerate() {
                    if let Arg::Ty(arg) = arg
                        && self.program.generic_params[start + nth].held.by_value
                    {
                        self.held(field, arg, edges);
                    }
                }
            }
            TyKind::Tuple(fields) => {
                for inner in &self.program.types.tuples[fields] {
                    self.held(field, inner.ty, edges);
                }
            }
            TyKind::Array { elem, .. } => self.held(field, elem, edges),
            _ => {}
        }
    }
}
