//! Values built from their parts: arrays, tuples, structs and variants.

use core::mem;

use collections::{IdList, index};
use syntax::{IntType, Node, NodeId, NodeList, TokenId};

use crate::check::comptime_value::Picked;
use crate::check::{Checker, Expect, FieldName, FieldsOf, StatedArgs};
use crate::hir::{Expr, ExprId};
use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::check_error::CheckError;
use crate::program::error::pattern_error::PatternError;
use crate::program::error::resolve_error::{ArgOf, ResolveError};
use crate::program::error::{FieldsOwner, SemaError};
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::ty::{ArgsId, Marks, TupleField, TyId, TyKind, VarKind};
use crate::resolve::MarkedArg;
use crate::value::Value;

impl Checker<'_> {
    /// `Shape.Empty`: a value of the variant of `def` named at `name`, which has no fields,
    /// with the generic arguments `written`.
    pub(super) fn variant_without_fields(
        &mut self,
        def: DefId,
        written: StatedArgs,
        name: TokenId,
        node: NodeId,
    ) -> ExprId {
        let Ok(variant) = self.variant_named(def, name) else {
            return self.error_expr(node);
        };
        self.unit_variant(def, written, variant, node)
    }

    /// A value of the variant at `variant` of `def`, which has no fields, with the generic
    /// arguments `written`.
    pub(super) fn unit_variant(
        &mut self,
        def: DefId,
        written: StatedArgs,
        variant: u32,
        node: NodeId,
    ) -> ExprId {
        if self.has_fields(def, variant) {
            let at = self.names.at(node);
            let of = FieldsOwner::Variant { def, variant };
            self.names
                .error(SemaError::Pattern(PatternError::VariantForm { of, at }));
            return self.error_expr(node);
        }
        let Ok(args) = self.item_args(def, written, node) else {
            return self.error_expr(node);
        };
        self.oblige(def, args, node);
        let ty = self.names.intern(TyKind::Adt { def, args });
        let inits = IdList::default();
        self.push(Expr::Variant { variant, inits }, ty, node)
    }

    /// Whether the variant at `variant` of the enum `def`, whose variants are read, has
    /// fields.
    pub(super) fn has_fields(&self, def: DefId, variant: u32) -> bool {
        !self.names.program.variants(def)[index::to_usize(variant)]
            .fields
            .is_empty()
    }

    /// An array value, `[a, b, c]`: its values evaluated as written, each of the type of the
    /// first or of what the place states, an array or a slice it is referred to as. The type
    /// of its values may not be must-close, which the statement's end finds where it is
    /// inferred.
    pub(super) fn array_value(&mut self, items: NodeList, node: NodeId, expect: Expect) -> ExprId {
        let stated = match expect.ty().map(|ty| self.resolved(ty)) {
            Some(ty) => match self.kind(ty) {
                TyKind::Array { elem, .. } | TyKind::Slice(elem) => Some(elem),
                // What is reported states nothing of its values.
                TyKind::Error => Some(ty),
                _ => None,
            },
            None => None,
        };
        let elem = match (stated, items.len()) {
            (Some(elem), _) => elem,
            (None, 0) => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Check(CheckError::EmptyArray { at }));
                return self.error_expr(node);
            }
            (None, _) => {
                let types = &mut self.names.program.types;
                self.body.infer.fresh(VarKind::Any, types)
            }
        };
        let mark = self.walk.stack.len();
        for nth in 0..items.len() {
            let item = self.names.nth(items, nth);
            let item = self.expr(item, Expect::Type(elem));
            self.walk.stack.push(item);
        }
        let items_list = self.take_list(mark);
        let at = self.names.at(node);
        self.body.held.push(MarkedArg {
            ty: elem,
            of: ArgOf::Element,
            marks: Marks::NONE,
            at,
        });
        let len = Value::Int {
            ty: IntType::Usize,
            bits: u64::from(items.len()),
        };
        let len = self.names.program.types.values.intern(len);
        let ty = self.names.intern(TyKind::Array { elem, len });
        self.push(Expr::Array { items: items_list }, ty, node)
    }

    /// A tuple value, `(w: 800, h: 600)`: its fields evaluated as written, its type their
    /// names and types in any order.
    pub(super) fn tuple_value(&mut self, fields: NodeList, node: NodeId, expect: Expect) -> ExprId {
        let stated = match expect.ty().map(|ty| self.resolved(ty)) {
            Some(ty) if matches!(self.kind(ty), TyKind::Tuple(_)) => Some(ty),
            _ => None,
        };
        let mark = self.walk.stack.len();
        let tuple_mark = self.walk.tuple_fields.len();
        let mut is_whole = true;
        for nth in 0..fields.len() {
            let field = self.names.nth(fields, nth);
            let Node::Labeled { name, value } = self.names.node(field) else {
                self.unlabeled(field);
                is_whole = false;
                continue;
            };
            let symbol = self.names.symbol(name);
            let hint = stated.and_then(|stated| {
                let TyKind::Tuple(fields) = self.kind(stated) else {
                    unreachable!("matched above");
                };
                let fields = &self.names.program.types.tuples[fields];
                fields
                    .iter()
                    .find(|field| field.name == symbol)
                    .map(|field| field.ty)
            });
            let value = self.expr(value, hint.map_or(Expect::None, Expect::Type));
            if self.walk.tuple_fields[tuple_mark..]
                .iter()
                .any(|field| field.name == symbol)
            {
                let at = self.names.at_token(name);
                self.names
                    .error(SemaError::Check(CheckError::SetTwice { name: symbol, at }));
                is_whole = false;
                continue;
            }
            let ty = self.ty(value);
            self.walk.tuple_fields.push(TupleField { name: symbol, ty });
            self.walk.stack.push(value);
        }
        if !is_whole {
            self.walk.tuple_fields.truncate(tuple_mark);
            self.walk.stack.truncate(mark);
            return self.error_expr(node);
        }
        // Each value's position in the type, which orders its fields by their names.
        let written = self.walk.tuple_fields[tuple_mark..].to_vec();
        let mut sorted = self.walk.tuple_fields.split_off(tuple_mark);
        let ty = self.names.program.tuple(&mut sorted);
        for (nth, field) in written.iter().enumerate() {
            let position = sorted
                .iter()
                .position(|sorted| sorted.name == field.name)
                .expect("the sorted fields are the written ones");
            let value = self.walk.stack[mark + nth];
            let init = Expr::Init {
                field: index::from_usize(position),
                value,
            };
            self.walk.stack[mark + nth] = self.push(init, field.ty, self.node(value));
        }
        let inits = self.take_list(mark);
        self.push(Expr::Struct { inits }, ty, node)
    }

    /// Reports a field of a value written with no name, `field`, and what is wrong inside it.
    fn unlabeled(&mut self, field: NodeId) {
        // `..` says itself what is wrong with it.
        if self.names.node(field) != Node::Rest {
            let at = self.names.at(field);
            self.names
                .error(SemaError::Check(CheckError::UnlabeledField { at }));
        }
        self.expr(field, Expect::Type(self.error));
    }

    /// The fields of the struct `def` with the arguments `args`, as asked at `node`: a derived
    /// one's are those of the one type, which every argument has to be known for.
    pub(super) fn struct_fields(
        &mut self,
        def: DefId,
        args: ArgsId,
        node: NodeId,
    ) -> Result<FieldsOf, Reported> {
        if !self.names.program.is_derived(def) {
            return Ok(FieldsOf::Struct { def, args });
        }
        // One whose members are wrong is reported.
        self.names.struct_fields(def)?;
        let ty = self.names.intern(TyKind::Adt { def, args });
        let ty = self.resolved(ty);
        if !self.names.program.is_concrete(ty) {
            let at = self.names.at(node);
            return Err(self
                .names
                .error(SemaError::Check(CheckError::FieldsUnknown { ty, at })));
        }
        let def = self.names.program.shape(ty)?;
        let args = Program::NO_ARGS;
        Ok(FieldsOf::Struct { def, args })
    }

    /// How many fields a struct, a variant or a tuple has: none where they are reported.
    pub(super) fn fields_len(&mut self, of: FieldsOf) -> Option<u32> {
        match of {
            FieldsOf::Struct { def, .. } => self
                .names
                .struct_fields(def)
                .ok()
                .map(|fields| fields.end - fields.start),
            FieldsOf::Variant { ty, variant } => Some(index::from_usize(
                self.names.program.variant_fields(ty, variant).len(),
            )),
            FieldsOf::Tuple(ty) => Some(self.names.program.field_count(ty)),
        }
    }

    /// The type of the one field of `of`, where it is a variant of one, whose value and pattern
    /// have no name for it: `Circle(r)`. `None` for any other.
    pub(super) fn positional_field(&mut self, of: FieldsOf) -> Option<TyId> {
        let FieldsOf::Variant { ty, variant } = of else {
            return None;
        };
        let TyKind::Adt { args, .. } = self.kind(ty) else {
            unreachable!("a variant is an enum's");
        };
        let [field] = self.names.program.variant_fields(ty, variant) else {
            return None;
        };
        let declared = field.ty;
        Some(self.declared(declared, args))
    }

    /// The one value written of a variant whose value has no name, of `args` at `node`, as
    /// `x` of `Some(x)`; `None` where it is not one value with no name, which is reported.
    pub(super) fn positional_arg(&mut self, args: NodeList, node: NodeId) -> Option<NodeId> {
        if args.len() != 1 {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Check(CheckError::ArgumentCount {
                    expected: 1,
                    found: args.len(),
                    at,
                }));
            return None;
        }
        let arg = self.names.nth(args, 0);
        if let Node::Labeled { name, .. } = self.names.node(arg) {
            let at = self.names.at_token(name);
            self.names
                .error(SemaError::Check(CheckError::LabeledVariant { at }));
            return None;
        }
        Some(arg)
    }

    /// The name of the field at a position of a struct, a variant or a tuple.
    pub(super) fn field_symbol(&self, of: FieldsOf, field: u32) -> Symbol {
        let program = &*self.names.program;
        match of {
            FieldsOf::Struct { def, .. } => {
                let fields = program.adt_fields(def).expect("a struct with fields read");
                program.fields(fields)[index::to_usize(field)].name
            }
            FieldsOf::Variant { ty, variant } => {
                program.variant_fields(ty, variant)[index::to_usize(field)].name
            }
            FieldsOf::Tuple(ty) => program.field_symbol(ty, field),
        }
    }

    /// The position of the field named at `name` in a struct, a variant or a tuple, which is
    /// used there.
    pub(super) fn field_position(
        &mut self,
        of: FieldsOf,
        name: FieldName,
    ) -> Result<u32, Reported> {
        let position = self.field_found(of, name)?;
        if !name.is_written {
            return Ok(position);
        }
        let nth = index::to_usize(position);
        let program = &mut *self.names.program;
        let (owner, node) = match of {
            FieldsOf::Struct { def, .. } => {
                let fields = program.adt_fields(def).expect("a struct with fields read");
                (def, program.fields(fields)[nth].node)
            }
            FieldsOf::Variant { ty, variant } => {
                let TyKind::Adt { def, .. } = program.types[ty] else {
                    unreachable!("a variant is an enum's");
                };
                (def, program.variant_fields(ty, variant)[nth].node)
            }
            FieldsOf::Tuple(_) => return Ok(position),
        };
        program.note_use(owner, node, name.symbol, name.at);
        Ok(position)
    }

    fn field_found(&mut self, of: FieldsOf, name: FieldName) -> Result<u32, Reported> {
        let FieldName { symbol, at, .. } = name;
        let (found, owner) = match of {
            FieldsOf::Struct { def, .. } => return self.field_index(def, name),
            FieldsOf::Variant { ty, variant } => {
                let TyKind::Adt { def, .. } = self.kind(ty) else {
                    unreachable!("a variant is an enum's");
                };
                (
                    self.names
                        .program
                        .variant_fields(ty, variant)
                        .iter()
                        .position(|field| field.name == symbol),
                    FieldsOwner::Variant { def, variant },
                )
            }
            FieldsOf::Tuple(ty) => {
                let TyKind::Tuple(fields) = self.kind(ty) else {
                    unreachable!("a tuple's fields are a tuple's");
                };
                let fields = &self.names.program.types.tuples[fields];
                let found = fields.iter().position(|field| field.name == symbol);
                (found, FieldsOwner::Ty(ty))
            }
        };
        if let Some(found) = found {
            return Ok(index::from_usize(found));
        }
        Err(self.names.error(SemaError::Check(CheckError::NoField {
            of: owner,
            name: symbol,
            at,
        })))
    }

    /// The type of the field at a position of a struct, a variant or a tuple, which the
    /// module being checked may name, at `name`: a variant's and a tuple's fields are seen
    /// wherever they are.
    pub(super) fn field_visible_ty(
        &mut self,
        of: FieldsOf,
        field: u32,
        name: FieldName,
    ) -> Result<TyId, Reported> {
        match of {
            FieldsOf::Struct { def, args } => self.field_ty(def, args, field, name),
            FieldsOf::Variant { ty, variant } => {
                let TyKind::Adt { args, .. } = self.kind(ty) else {
                    unreachable!("a variant is an enum's");
                };
                let declared =
                    self.names.program.variant_fields(ty, variant)[index::to_usize(field)].ty;
                Ok(self.declared(declared, args))
            }
            FieldsOf::Tuple(ty) => Ok(self.names.program.field_ty(ty, field)),
        }
    }

    /// The position in a struct of the field named at `name`.
    fn field_index(&mut self, owner: DefId, name: FieldName) -> Result<u32, Reported> {
        self.names.struct_fields(owner)?;
        let FieldName { symbol, at, .. } = name;
        if let Some(&field) = self.names.program.field_indices.get(&(owner, symbol)) {
            return Ok(field);
        }
        let of = FieldsOwner::Def(owner);
        Err(self.names.error(SemaError::Check(CheckError::NoField {
            of,
            name: symbol,
            at,
        })))
    }

    /// The type of a field of the struct `owner` with the arguments `args`, which the module
    /// being checked may name, at `name`.
    pub(super) fn field_ty(
        &mut self,
        owner: DefId,
        args: ArgsId,
        field: u32,
        name: FieldName,
    ) -> Result<TyId, Reported> {
        let fields = self.names.struct_fields(owner)?;
        let of = self.names.intern(TyKind::Adt { def: owner, args });
        let of = self.resolved(of);
        let program = &*self.names.program;
        let field = program.fields(fields)[index::to_usize(field)];
        let from = self.seeing_module(|ty| ty == of || program.is_shape_of(owner, ty));
        let module = program.defs[owner].module;
        if !program.sees(from, module, field.visibility) {
            let seen = program.audience(module, field.visibility);
            let declared = program.field_location(owner, &field);
            let FieldName {
                symbol: name,
                at,
                is_written,
            } = name;
            return Err(self.names.error(if is_written {
                SemaError::Resolve(ResolveError::Unseen { at, declared, seen })
            } else {
                SemaError::Resolve(ResolveError::UnseenField {
                    name,
                    at,
                    declared,
                    seen,
                })
            }));
        }
        Ok(self.declared(field.ty, args))
    }

    /// `Point(x: 1, y: 2)`: a value of the struct `def`, with the generic arguments
    /// `written`.
    pub(super) fn struct_value(
        &mut self,
        def: DefId,
        written: StatedArgs,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        let Ok(adt_args) = self.item_args(def, written, node) else {
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        self.oblige(def, adt_args, node);
        let Ok(of) = self.struct_fields(def, adt_args, node) else {
            self.forget_args(adt_args);
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        let (inits, is_known) = self.inits(of, args, node);
        let ty = if is_known {
            self.names.intern(TyKind::Adt {
                def,
                args: adt_args,
            })
        } else {
            self.forget_args(adt_args);
            self.error
        };
        self.push(Expr::Struct { inits }, ty, node)
    }

    /// `Shape.Circle(1.0)`: a value of the variant at `variant` of the enum `def`, with
    /// the generic arguments `written`, which sets its every field as a struct's value does.
    pub(super) fn variant_value(
        &mut self,
        def: DefId,
        written: StatedArgs,
        variant: u32,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        if !self.has_fields(def, variant) {
            let at = self.names.at(node);
            let of = FieldsOwner::Variant { def, variant };
            self.names
                .error(SemaError::Pattern(PatternError::VariantForm { of, at }));
            self.arguments_alone(args);
            return self.error_expr(node);
        }
        let Ok(adt_args) = self.item_args(def, written, node) else {
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        self.oblige(def, adt_args, node);
        let ty = self.names.intern(TyKind::Adt {
            def,
            args: adt_args,
        });
        let (inits, is_known) = self.inits(FieldsOf::Variant { ty, variant }, args, node);
        if !is_known {
            self.forget_args(adt_args);
            return self.push(Expr::Variant { variant, inits }, self.error, node);
        }
        self.push(Expr::Variant { variant, inits }, ty, node)
    }

    /// `v(...)`, where `v` stands for the variant at `variant` of the enum `ty`: a value of it,
    /// which sets every field by name, one that stands alone too, and has empty parentheses where
    /// there is none.
    pub(super) fn reflected_variant_value(
        &mut self,
        ty: TyId,
        variant: u32,
        args: NodeList,
        node: NodeId,
    ) -> ExprId {
        let (inits, _) = self.named_inits(FieldsOf::Variant { ty, variant }, args, node);
        self.push(Expr::Variant { variant, inits }, ty, node)
    }

    /// The `Init`s of a value of a struct or a variant, `of`, each field set once, and
    /// whether its fields are known.
    fn inits(&mut self, of: FieldsOf, args: NodeList, node: NodeId) -> (IdList<Expr>, bool) {
        // How many fields a loop writes is not known where it stands, so it names each.
        let is_unrolled = (0..args.len()).any(|nth| {
            let arg = self.names.nth(args, nth);
            matches!(self.names.node(arg), Node::Comptime { inner } if self.holds_fields(inner))
        });
        if !is_unrolled && let Some(ty) = self.positional_field(of) {
            let Some(arg) = self.positional_arg(args, node) else {
                self.arguments_alone(args);
                return (IdList::default(), false);
            };
            let value = self.expr(arg, Expect::Type(ty));
            let init = self.push(Expr::Init { field: 0, value }, ty, arg);
            let mark = self.walk.stack.len();
            self.walk.stack.push(init);
            return (self.take_list(mark), true);
        }
        self.named_inits(of, args, node)
    }

    /// As [`inits`](Self::inits), of fields that are all named.
    fn named_inits(&mut self, of: FieldsOf, args: NodeList, node: NodeId) -> (IdList<Expr>, bool) {
        let field_count = self.fields_len(of);
        let set_mark = self.walk.set_fields.len();
        self.walk
            .set_fields
            .resize(set_mark + index::to_usize(field_count.unwrap_or(0)), false);
        let mark = self.walk.stack.len();
        let is_named = self.init_list(of, set_mark, args).is_ok();
        // A value that does not say which field it is leaves those left out unknown.
        if let Some(field_count) = field_count
            && is_named
        {
            for field in 0..field_count {
                if !self.walk.set_fields[set_mark + index::to_usize(field)] {
                    self.field_left_out(of, field, node);
                }
            }
        }
        self.walk.set_fields.truncate(set_mark);
        (self.take_list(mark), field_count.is_some())
    }

    /// Pushes the `Init` of a field that the value at `node` leaves out, its default, or reports it
    /// where it has none or the module may not name it.
    fn field_left_out(&mut self, of: FieldsOf, field: u32, node: NodeId) {
        let symbol = self.field_symbol(of, field);
        let at = self.names.at(node);
        let default = match of {
            FieldsOf::Struct { def, args } => {
                let default = self.names.program.field_defaults.get(&(def, symbol));
                default.map(|&default| (default, args))
            }
            FieldsOf::Variant { .. } | FieldsOf::Tuple(_) => None,
        };
        let Some((default, args)) = default else {
            let name = symbol;
            self.names
                .error(SemaError::Check(CheckError::MissingField { name, at }));
            return;
        };
        let name = FieldName {
            symbol,
            at,
            is_written: false,
        };
        let Ok(ty) = self.field_visible_ty(of, field, name) else {
            return;
        };
        let value = self.named_constant(default, args, node);
        let init = self.push(Expr::Init { field, value }, ty, node);
        self.walk.stack.push(init);
    }

    /// Pushes the `Init` of each field written in `list`, fields of `of` whose flags start at
    /// `set_mark`, a `comptime` block's as it is unrolled: an error where one does not say which
    /// field it is.
    fn init_list(&mut self, of: FieldsOf, set_mark: usize, list: NodeList) -> Result<(), Reported> {
        let mut result = Ok(());
        for nth in 0..list.len() {
            let node = self.names.nth(list, nth);
            result = self.init_node(of, set_mark, node).and(result);
        }
        result
    }

    fn init_node(&mut self, of: FieldsOf, set_mark: usize, node: NodeId) -> Result<(), Reported> {
        let (name, value) = match self.names.node(node) {
            Node::Labeled { name, value } => (self.field_name(name), value),
            Node::FieldValue { name, value } => {
                let at = self.names.at(name);
                let is_written = self.names.node(name) == Node::Name;
                match self.names.written_name(name) {
                    Ok(symbol) => {
                        let name = FieldName {
                            symbol,
                            at,
                            is_written,
                        };
                        (name, value)
                    }
                    Err(reported) => {
                        self.expr(value, Expect::Type(self.error));
                        return Err(reported);
                    }
                }
            }
            Node::Fields { fields } => return self.init_list(of, set_mark, fields),
            Node::Comptime { inner } if self.holds_fields(inner) => {
                return match self.names.node(inner) {
                    Node::If { .. } => self.init_if(of, set_mark, inner, node),
                    _ => self.init_node(of, set_mark, inner),
                };
            }
            // After an `else`.
            Node::If { .. } if self.holds_fields(node) => {
                return self.init_if(of, set_mark, node, node);
            }
            Node::For {
                pattern,
                iterable,
                body,
            } if self.holds_fields(node) => {
                let mut result = Ok(());
                self.each_turn(pattern, iterable, |checker| {
                    result = checker.init_node(of, set_mark, body).and(result);
                })?;
                return result;
            }
            _ => {
                self.unlabeled(node);
                return Err(Reported(()));
            }
        };
        let Ok(field) = self.field_position(of, name) else {
            self.expr(value, Expect::Type(self.error));
            return Ok(());
        };
        let ty = self.field_visible_ty(of, field, name).unwrap_or(self.error);
        let value = self.expr(value, Expect::Type(ty));
        let is_set = &mut self.walk.set_fields[set_mark + index::to_usize(field)];
        if mem::replace(is_set, true) {
            let FieldName {
                symbol: name, at, ..
            } = name;
            self.names
                .error(SemaError::Check(CheckError::SetTwice { name, at }));
            return Ok(());
        }
        let init = self.push(Expr::Init { field, value }, ty, node);
        self.walk.stack.push(init);
        Ok(())
    }

    /// The fields of the branch that `branches`, an `if`, picks. `node` is what its condition is
    /// declared as: the `comptime` before it, where there is one.
    fn init_if(
        &mut self,
        of: FieldsOf,
        set_mark: usize,
        branches: NodeId,
        node: NodeId,
    ) -> Result<(), Reported> {
        let Picked { taken, left } = self.picked(branches, node)?;
        let around = self.names.known;
        if let Some((fields, known)) = left {
            self.names.known = known;
            // What it sets is not set by it, and a field the value has set is set twice there too.
            let (set, inits) = (
                self.walk.set_fields[set_mark..].to_vec(),
                self.walk.stack.len(),
            );
            // One that does not say which field it is is reported.
            let _is_named = self.init_node(of, set_mark, fields);
            self.walk.stack.truncate(inits);
            self.walk.set_fields.truncate(set_mark);
            self.walk.set_fields.extend(set);
        }
        let set = match taken {
            Some((fields, known)) => {
                self.names.known = known;
                self.init_node(of, set_mark, fields)
            }
            None => Ok(()),
        };
        self.names.known = around;
        set
    }
}
