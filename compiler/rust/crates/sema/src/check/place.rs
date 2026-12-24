//! Expressions that name a place, and what is done with one: read, lent, changed.

use collections::index;
use source::Location;
use syntax::{IntType, Mutability, Node, NodeId, NodeList, TokenId};

use crate::check::body_tables::Lending;
use crate::check::overload::Lent;
use crate::check::{Change, Checker, Expect, FieldName, FieldsOf, Reach};
use crate::hir::{Binding, BindingId, Borrow, Expr, ExprId};
use crate::program::def::DefKind;
use crate::program::error::check_error::CheckError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::pattern_error::PatternError;
use crate::program::error::place_error::{PlaceError, Through};
use crate::program::error::resolve_error::{Expected, ResolveError};
use crate::program::error::{FieldsOwner, SemaError};
use crate::program::lang::LangItem;
use crate::program::reported::Reported;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::resolve::Named;

impl Checker<'_> {
    /// Checks an expression that stays where it is, for what is written around it to read,
    /// change, lend or take: an operand, what stands before a dot, what is assigned to.
    pub(super) fn place(&mut self, node: NodeId, expect: Expect) -> ExprId {
        let expr = self.infer_expr(node, expect);
        self.held_to(expr, expect)
    }

    /// How an expression names a place, where it does: a value of its own is in none, and a
    /// field of one is a place of the body's own, as the value is a temporary.
    pub(super) fn reach(&mut self, mut expr: ExprId) -> Option<Reach> {
        let mut is_field = false;
        loop {
            match self.body.exprs[expr] {
                Expr::Binding(binding) => {
                    let reach = self.captured_reach(binding);
                    let is_guarded = self.is_guarded(binding);
                    return Some(reach.unwrap_or(if is_guarded {
                        Reach::Guarded(binding)
                    } else {
                        Reach::Owned
                    }));
                }
                Expr::Deref(through) => {
                    let ty = self.ty(through);
                    return Some(Reach::Borrowed(match self.kind(ty) {
                        TyKind::Ptr { .. } => Through::Pointer,
                        _ => Through::Reference,
                    }));
                }
                Expr::Index { .. } | Expr::Slice { .. } => return Some(Reach::Indexed),
                Expr::Field { base, .. } => (expr, is_field) = (base, true),
                _ => return is_field.then_some(Reach::Owned),
            }
        }
    }

    /// Whether the guard being checked, or one around it, is of the arm that binds `binding`.
    fn is_guarded(&self, binding: BindingId) -> bool {
        let mut guards = self.walk.guards.iter();
        guards.any(|guard| guard.contains(&binding.index()))
    }

    /// The error of a binding of an arm that its guard takes, at `at`.
    pub(super) fn taken_in_guard(&self, binding: BindingId, at: Location) -> SemaError {
        let name = self.body.bindings[binding].name;
        SemaError::Pattern(PatternError::GuardTakes { name, at })
    }

    /// `&operand` or `&mut operand`
    pub(super) fn reference(
        &mut self,
        mutability: Mutability,
        operand: NodeId,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        // The place a reference goes to states what it refers to.
        let hint = match expect.ty() {
            Some(ty) => {
                let ty = self.resolved(ty);
                match self.kind(ty) {
                    // A value of any type that implements the trait is taken where a `dyn` is
                    // stated, and the reference is held to it.
                    TyKind::Ref { pointee, .. } if matches!(self.kind(pointee), TyKind::Dyn(_)) => {
                        Expect::None
                    }
                    // A closure is written with no `&` where a `&fn` is taken.
                    TyKind::Ref { pointee, .. } if matches!(self.kind(pointee), TyKind::Fn(_)) => {
                        Expect::None
                    }
                    TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } => {
                        Expect::Type(pointee)
                    }
                    // What is reported states nothing, and takes everything.
                    TyKind::Error => Expect::Type(ty),
                    _ => Expect::None,
                }
            }
            None => Expect::None,
        };
        let place = match hint {
            // What an array refers to is taken where a slice is stated: the values' type
            // goes to the array, and the reference is held to the slice.
            Expect::Type(pointee) if matches!(self.kind(pointee), TyKind::Slice(_)) => {
                self.infer_expr(operand, hint)
            }
            _ => self.place(operand, hint),
        };
        if mutability == Mutability::Mutable {
            self.changeable(place, Change::Borrow);
        }
        let pointee = self.ty(place);
        if let (TyKind::Fn(_), Some(Reach::Owned) | None) = (self.kind(pointee), self.reach(place))
        {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Place(PlaceError::LendsOwnedFn { at }));
            return self.error_expr(node);
        }
        let ty = self.names.reference(mutability, pointee);
        let borrow = Borrow::from(mutability);
        self.push(Expr::Ref { borrow, place }, ty, node)
    }

    /// `*operand`
    pub(super) fn deref(&mut self, operand: NodeId, node: NodeId) -> ExprId {
        let mut reference = self.place(operand, Expect::None);
        let ty = self.ty(reference);
        if self.boxed(ty).is_some()
            && let Some(value) = self.box_get(reference)
        {
            reference = value;
        }
        let ty = self.known(self.body.tys[reference], operand);
        match self.kind(ty) {
            TyKind::Ref { pointee, .. } if self.kind(pointee) == TyKind::Str => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Place(PlaceError::StrValue { at }));
                self.error_expr(node)
            }
            TyKind::Ref { pointee, .. } => self.push(Expr::Deref(reference), pointee, node),
            TyKind::Ptr { pointee, .. } => {
                if self.walk.unsafe_depth == 0 {
                    let at = self.names.at_token(self.names.first_token(node));
                    self.names
                        .error(SemaError::Check(CheckError::UnsafeDeref { at }));
                }
                self.push(Expr::Deref(reference), pointee, node)
            }
            TyKind::Error => self.error_expr(node),
            _ => {
                let at = self.names.at(operand);
                self.names
                    .error(SemaError::Check(CheckError::Operand { ty, at }));
                self.error_expr(node)
            }
        }
    }

    /// What an expression refers to through every reference, and itself where it is none.
    pub(super) fn through_references(&mut self, mut expr: ExprId) -> ExprId {
        loop {
            let ty = self.ty(expr);
            let TyKind::Ref { pointee, .. } = self.kind(ty) else {
                return expr;
            };
            expr = self.push(Expr::Deref(expr), pointee, self.node(expr));
        }
    }

    /// The type of the value the library's `Box` `ty` holds, where it is one.
    pub(super) fn boxed(&self, ty: TyId) -> Option<TyId> {
        let TyKind::Adt { def, args } = self.kind(ty) else {
            return None;
        };
        match self.names.program.types.args[args] {
            [Arg::Ty(value), _] if self.names.program.lang.get(LangItem::Box) == Some(def) => {
                Some(value)
            }
            _ => None,
        }
    }

    /// Where `expr` is a `Box`, or refers to one: a `&` to its value, the call of the
    /// library's `box_get`, which [`changeable`](Self::changeable) turns into `box_get_mut`'s
    /// where the value is changed.
    pub(super) fn box_get(&mut self, expr: ExprId) -> Option<ExprId> {
        let def = self.names.program.lang.get(LangItem::BoxGet)?;
        let mut ty = self.ty(expr);
        while let TyKind::Ref { pointee, .. } = self.kind(ty) {
            ty = pointee;
        }
        self.boxed(ty)?;
        let TyKind::Adt { args, .. } = self.kind(ty) else {
            unreachable!("a `Box` is a struct");
        };
        let args = self.names.program.types.args[args].to_vec();
        let place = self.through_references(expr);
        let lent = self.borrowed(place);
        let call = self.lang_call(def, &args, &[lent], self.node(expr));
        self.body.lendings.insert(call, Lending::Box);
        Some(call)
    }

    /// [`box_get`](Self::box_get), but in the module of `Box`, whose code names its fields.
    fn value_of_box(&mut self, expr: ExprId) -> Option<ExprId> {
        let def = self.names.program.lang.get(LangItem::Box)?;
        if self.names.program.defs[def].module == self.names.module() {
            return None;
        }
        self.box_get(expr)
    }

    /// The field `name` of `base`, where it is a struct with one that holds a `fn`, or refers
    /// to one: `button.on_click()` calls it.
    pub(super) fn fn_field(&mut self, base: ExprId, name: TokenId) -> Option<ExprId> {
        let mut ty = self.ty(base);
        while let TyKind::Ref { pointee, .. } = self.kind(ty) {
            ty = pointee;
        }
        let TyKind::Adt { def, args } = self.kind(ty) else {
            return None;
        };
        let is_struct = self.names.program.defs[def].kind == DefKind::Struct;
        if !is_struct || self.names.program.is_derived(def) && !self.names.program.is_concrete(ty) {
            return None;
        }
        let of = self.struct_fields(def, args, self.node(base)).ok()?;
        let FieldsOf::Struct { def, args } = of else {
            unreachable!("a struct's fields are a struct's");
        };
        let name = self.field_name(name);
        let field = *self.names.program.field_indices.get(&(def, name.symbol))?;
        let fields = self.names.program.adt_fields(def)?;
        let declared = self.names.program.fields(fields)[index::to_usize(field)].ty;
        let mut ty = self.declared(declared, args);
        ty = self.resolved(ty);
        loop {
            ty = match self.kind(ty) {
                TyKind::Fn(_) | TyKind::Closure(_) => {
                    return Some(self.field_of(base, name, self.node(base)));
                }
                TyKind::Ref { pointee, .. } => pointee,
                _ => self.boxed(ty)?,
            };
        }
    }

    /// Reports what is changed where it cannot be: a binding that is not `mut` or a field
    /// of one, what a `&` leads to, and, assigned to, what is no place. What `Index.index`
    /// gives is changed through `IndexMut.index_mut`, which lends what it indexes as `&mut`,
    /// and the value of a `Box` likewise.
    pub(super) fn changeable(&mut self, place: ExprId, change: Change) {
        let at = self.names.at(self.node(place));
        self.changeable_from(place, change, false, at);
    }

    /// Reports, at `at`, what `holder` or a part of it, a `&mut`, leads to and is lent as
    /// `&mut`, where a `&` stands on the way.
    pub(super) fn changeable_through(&mut self, holder: ExprId, at: Location) {
        self.changeable_from(holder, Change::Borrow, true, at);
    }

    /// [`changeable`](Self::changeable) from `expr` on. Past a `&mut`, `is_through_mut`, only
    /// that reference is read, so what holds it needs no `mut` and is no place: no `&` may
    /// stand on the way to it still.
    fn changeable_from(
        &mut self,
        mut expr: ExprId,
        mut change: Change,
        mut is_through_mut: bool,
        at: Location,
    ) {
        let binding = loop {
            match self.body.exprs[expr] {
                Expr::Field { base, .. } | Expr::Index { base, .. } | Expr::Slice { base, .. } => {
                    expr = base;
                }
                Expr::Deref(reference) => {
                    if let Some(Lent { place, of }) = self.lent_mut(reference) {
                        // What is indexed, or the `Box`, is lent, and needs to be no place of its own.
                        (change, expr) = (Change::Borrow, place);
                        // An `index_mut` may change what it is lent, where `box_get_mut` reads it.
                        if of == Lending::Index {
                            is_through_mut = false;
                        }
                        continue;
                    }
                    let ty = self.ty(reference);
                    let (through, mutability) = match self.kind(ty) {
                        TyKind::Ref { mutability, .. } => (Through::Reference, mutability),
                        TyKind::Ptr { mutability, .. } => (Through::Pointer, mutability),
                        // Its type was not known yet where it was read, and what asked for it
                        // since is reported.
                        TyKind::Error => return,
                        other => unreachable!("a {other:?} is read through"),
                    };
                    if mutability == Mutability::Shared {
                        self.names
                            .error(SemaError::Place(PlaceError::BehindShared { through, at }));
                        return;
                    }
                    // A `*mut` is copied out of whatever holds it, a `&` too.
                    if through == Through::Pointer {
                        return;
                    }
                    (is_through_mut, expr) = (true, reference);
                }
                Expr::Binding(binding) if self.is_guarded(binding) => {
                    let name = self.body.bindings[binding].name;
                    self.names
                        .error(SemaError::Pattern(PatternError::GuardChanges { name, at }));
                    return;
                }
                Expr::Binding(binding) if !is_through_mut => break binding,
                // What a `&mut` a closure captures refers to is changed through it.
                Expr::Binding(binding) => return self.capture_changed(binding, at),
                Expr::Error => return,
                // A number a name stands for is written as one, but where its name is.
                Expr::Global(_) | Expr::Constant { .. } | Expr::Literal(_)
                    if !is_through_mut && self.is_name(expr) =>
                {
                    let at = self.names.at(self.node(expr));
                    self.names
                        .error(SemaError::Comptime(ComptimeError::ComptimeChanged { at }));
                    return;
                }
                _ => {
                    if change == Change::Assign && !is_through_mut {
                        self.names
                            .error(SemaError::Place(PlaceError::NotAPlace { at }));
                    }
                    return;
                }
            }
        };
        self.capture_changed(binding, at);
        let Binding {
            name, mutability, ..
        } = self.body.bindings[binding];
        if mutability == Mutability::Shared {
            let declared = self.body.binding_tokens[index::to_usize(binding.index())];
            let declared = self.names.at_token(declared);
            self.names.error(SemaError::Place(PlaceError::NotMutable {
                name,
                at,
                declared,
            }));
        }
    }

    /// Whether `expr` is written as a name, one of a module's among them.
    fn is_name(&self, expr: ExprId) -> bool {
        let node = self.names.node(self.node(expr));
        matches!(node, Node::Name | Node::Field { .. })
    }

    pub(super) fn field(
        &mut self,
        base: NodeId,
        name: TokenId,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        match self.names.reflected(node) {
            Some(Ok(reflected)) => return self.reflected_value(reflected, node),
            Some(Err(Reported(()))) => return self.error_expr(node),
            None => {}
        }
        if let Some(module) = self.module_before_dot(base) {
            return match self.names.member(module, name) {
                Ok(def) => self.named_value(Named::Def(def), node, expect),
                Err(Reported(())) => self.error_expr(node),
            };
        }
        if self.names.token_text(name) == "move" {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Place(PlaceError::MoveUncalled { at }));
            return self.error_expr(node);
        }
        // `Shape.Empty`, a variant with no fields.
        if let Some((named, written)) = self.named_before_dot(base) {
            if let Ok(named) = named
                && let Some(constant) = self.constant_of(named, written, base, name, node)
            {
                return constant;
            }
            return match named {
                Ok(Named::Def(def)) if self.names.program.defs[def].kind == DefKind::Enum => {
                    self.variant_without_fields(def, written, name, node)
                }
                Ok(Named::Def(def)) if self.names.program.defs[def].kind == DefKind::Struct => {
                    let (of, at) = (FieldsOwner::Def(def), self.names.at_token(name));
                    self.names
                        .error(SemaError::Check(CheckError::NoConstant { of, at }));
                    self.error_expr(node)
                }
                // An operation is called, and is no value, where the effect alone is one.
                Ok(Named::Def(def)) if self.names.program.defs[def].kind == DefKind::Effect => {
                    self.expected(Expected::Value, base);
                    self.error_expr(node)
                }
                // A function's name is a closure, which has no fields.
                Ok(named) => {
                    let base = self.named_value(named, base, Expect::None);
                    let name = self.field_name(name);
                    self.field_of(base, name, node)
                }
                Err(Reported(())) => self.error_expr(node),
            };
        }
        let base = self.place(base, Expect::None);
        let name = self.field_name(name);
        self.field_of(base, name, node)
    }

    /// The field `name` of `base`, through every reference and every `Box` whose module this
    /// is not, as a place.
    pub(super) fn field_of(&mut self, mut base: ExprId, name: FieldName, node: NodeId) -> ExprId {
        while let Some(value) = self.value_of_box(base) {
            base = value;
        }
        let base = self.through_references(base);
        let ty = self.known(self.body.tys[base], self.node(base));
        let fields = match self.kind(ty) {
            TyKind::Adt { def, args } if self.names.program.defs[def].kind == DefKind::Struct => {
                self.struct_fields(def, args, node).ok()
            }
            TyKind::Tuple(_) => Some(FieldsOf::Tuple(ty)),
            TyKind::Error => None,
            _ => {
                let (of, FieldName { symbol, at, .. }) = (FieldsOwner::Ty(ty), name);
                self.names.error(SemaError::Check(CheckError::NoField {
                    of,
                    name: symbol,
                    at,
                }));
                None
            }
        };
        let field = fields.ok_or(Reported(())).and_then(|of| {
            let field = self.field_position(of, name)?;
            Ok((field, self.field_visible_ty(of, field, name)?))
        });
        match field {
            Ok((field, ty)) => self.push(Expr::Field { base, field }, ty, node),
            Err(Reported(())) => self.error_expr(node),
        }
    }

    /// `base[index]` or `base[start..end]`, where `base` is a value: a value of an array or
    /// a slice, through every reference, or a slice of it, a part of a `Str`, and on a type of the program what
    /// its `Index` gives. Where `base` names an item, the brackets are its generic
    /// arguments, which only a call or a dot takes.
    pub(super) fn index(&mut self, base: NodeId, args: NodeList, node: NodeId) -> ExprId {
        if let Some((named, _)) = self.named_before_dot(base) {
            match named {
                Ok(Named::Def(def)) if self.names.program.defs[def].kind == DefKind::Fn => {
                    let at = self.names.at(node);
                    self.names
                        .error(SemaError::Resolve(ResolveError::ArgsOfValue { at }));
                }
                Ok(_) => self.expected(Expected::Value, node),
                Err(Reported(())) => {}
            }
            return self.error_expr(node);
        }
        let mut base = self.place(base, Expect::None);
        while let Some(value) = self.box_get(base) {
            base = value;
        }
        let base = self.through_references(base);
        let node_of_base = self.node(base);
        let ty = self.known_for(self.body.tys[base], Some(LangItem::Index), node_of_base);
        let usize = self.names.intern(TyKind::Int(IntType::Usize));
        let at = self.names.at(node);
        if args.len() != 1 {
            self.names
                .error(SemaError::Check(CheckError::IndexArgs { at }));
            return self.error_expr(node);
        }
        let arg = self.names.nth(args, 0);
        let is_range = matches!(self.names.node(arg), Node::Range { .. });
        let elem = match self.kind(ty) {
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => elem,
            // A part of a text is one.
            TyKind::Str if is_range => ty,
            TyKind::Error => return self.error_expr(node),
            TyKind::Str => {
                self.names
                    .error(SemaError::Check(CheckError::NotIndexable { ty, at }));
                return self.error_expr(node);
            }
            _ if !self.is_builtin_operand(ty) => return self.index_trait(base, arg, node),
            _ => {
                self.names
                    .error(SemaError::Check(CheckError::NotIndexable { ty, at }));
                return self.error_expr(node);
            }
        };
        if let Node::Range { start, end, limits } = self.names.node(arg) {
            let [start, end] =
                [start, end].map(|end| end.map(|end| self.expr(end, Expect::Type(usize))));
            let slice = if elem == ty {
                ty
            } else {
                self.names.intern(TyKind::Slice(elem))
            };
            let expr = Expr::Slice {
                base,
                start,
                end,
                limits,
            };
            return self.push(expr, slice, node);
        }
        let index = self.expr(arg, Expect::Type(usize));
        self.push(Expr::Index { base, index }, elem, node)
    }
}
