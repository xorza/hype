//! The patterns of `let` and of `match`, checked against the type of the value they match.

use hype_collections::{IdList, index};
use hype_source::Location;
use hype_syntax::{BinaryOp, Mutability, Node, NodeId, NodeList, TokenId, UnaryOp};

use crate::check::{Checker, Expect, FieldsOf, Question, Reach, StatedArgs};
use crate::hir::{BindingId, Expr, ExprId, Pat, PatId};
use crate::program::def::{DefId, DefKind};
use crate::program::error::{Expected, FieldsOwner, OrDiffers, SemaError};
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::ty::{TyId, TyKind};
use crate::resolve::Named;
use crate::value::Value;

/// A binding of the pattern being checked, which a second binding of its name is reported
/// against.
#[derive(Debug, Clone, Copy)]
pub(super) struct PatName {
    name: Symbol,
    token: TokenId,
}

/// A name the first side of an `A | B` being checked binds, which every side after it binds
/// too.
#[derive(Debug, Clone, Copy)]
pub(super) struct OrName {
    name: Symbol,
    binding: BindingId,
    /// Where the side being checked binds it, once it does.
    seen: Option<TokenId>,
}

/// An `A | B` being checked.
#[derive(Debug, Clone, Copy)]
pub(super) struct OrFrame {
    /// Where the names its first side binds start in `or_names`.
    first: usize,
    /// Where they end, once the first side is checked: each side after it binds them.
    first_end: Option<usize>,
}

/// What a struct or a variant pattern names, with the generic arguments written after the
/// type.
#[derive(Debug, Clone, Copy)]
pub(super) enum Constructor {
    Struct {
        def: DefId,
        written: StatedArgs,
    },
    Variant {
        def: DefId,
        variant: u32,
        written: StatedArgs,
    },
}

impl Checker<'_> {
    pub(super) fn push_pat(&mut self, pat: Pat, ty: TyId, node: NodeId) -> PatId {
        let id = self.pats.push(pat);
        let ty_row = self.pat_tys.push(ty);
        debug_assert_eq!(ty_row, id);
        let node_row = self.pat_nodes.push(node);
        debug_assert_eq!(node_row, id);
        id
    }

    /// Checks the whole pattern of a `let` or of an arm against `ty`, the type of the value
    /// it matches. What it binds is visible from here on, until the block it is in ends.
    pub(super) fn pattern_top(&mut self, node: NodeId, ty: TyId) -> PatId {
        let mark = self.pat_names.len();
        debug_assert!(self.or_frames.is_empty());
        let ty = self.resolved(ty);
        let pat = self.pattern(node, ty);
        self.pat_names.truncate(mark);
        debug_assert!(self.or_frames.is_empty());
        debug_assert!(self.or_names.is_empty());
        pat
    }

    fn pattern(&mut self, node: NodeId, ty: TyId) -> PatId {
        match self.names.node(node) {
            Node::Paren { inner } => self.pattern(inner, ty),
            Node::Wildcard => self.push_pat(Pat::Wild, ty, node),
            Node::Name if self.names.is_lang_variant(self.names.first_token(node)) => {
                match self.names.name(self.names.first_token(node)) {
                    Ok(Named::Variant { def, variant }) => {
                        self.unit_variant_pattern(def, StatedArgs::None, variant, ty, node)
                    }
                    Ok(_) => unreachable!("`Some` names a variant"),
                    Err(Reported(())) => self.push_pat(Pat::Wild, self.error, node),
                }
            }
            Node::Name => self.bind(self.names.first_token(node), Mutability::Shared, ty, node),
            Node::MutBind { name } => self.bind(name, Mutability::Mutable, ty, node),
            Node::Int | Node::Float => self.literal_pattern(node, node, false, ty),
            Node::Unary {
                op: UnaryOp::Neg,
                operand,
            } if matches!(self.names.node(operand), Node::Int | Node::Float) => {
                self.literal_pattern(node, operand, true, ty)
            }
            Node::True | Node::False => {
                let value = Value::Bool(self.names.node(node) == Node::True);
                let literal = self.constant(value, self.bool, node);
                self.literal_against(literal, ty, node)
            }
            Node::Char => {
                let literal = self.char(node);
                self.literal_against(literal, ty, node)
            }
            Node::Unit => {
                let ty = self.pattern_ty(self.unit, ty, node);
                self.push_pat(Pat::Fields(IdList::default()), ty, node)
            }
            Node::Tuple { fields } => self.tuple_pattern(fields, ty, node),
            Node::Call { callee, args } => match self.constructor(callee) {
                Ok(Constructor::Struct { def, written }) => {
                    let Ok((named, ty)) = self.pattern_adt(def, written, ty, node) else {
                        self.patterns_alone(args);
                        return self.push_pat(Pat::Wild, self.error, node);
                    };
                    let TyKind::Adt { args: adt_args, .. } = self.kind(named) else {
                        unreachable!("a struct pattern names a struct");
                    };
                    let Ok(of) = self.struct_fields(def, adt_args, node) else {
                        self.patterns_alone(args);
                        return self.push_pat(Pat::Wild, self.error, node);
                    };
                    self.fields_pattern(of, args, ty, node)
                }
                Ok(Constructor::Variant {
                    def,
                    variant,
                    written,
                }) => {
                    let Ok((named, ty)) = self.pattern_adt(def, written, ty, node) else {
                        self.patterns_alone(args);
                        return self.push_pat(Pat::Wild, self.error, node);
                    };
                    if !self.has_fields(def, variant) {
                        let at = self.names.at(node);
                        let of = FieldsOwner::Variant { def, variant };
                        self.names.error(SemaError::VariantForm { of, at });
                        self.patterns_alone(args);
                        return self.push_pat(Pat::Wild, self.error, node);
                    }
                    let of = FieldsOf::Variant { ty: named, variant };
                    self.fields_pattern(of, args, ty, node)
                }
                Err(Reported(())) => {
                    self.patterns_alone(args);
                    self.push_pat(Pat::Wild, self.error, node)
                }
            },
            Node::Field { .. } => match self.constructor(node) {
                Ok(Constructor::Variant {
                    def,
                    variant,
                    written,
                }) => self.unit_variant_pattern(def, written, variant, ty, node),
                // A struct's value names its fields.
                Ok(Constructor::Struct { def, .. }) => {
                    let at = self.names.at(node);
                    let of = FieldsOwner::Def(def);
                    self.names.error(SemaError::VariantForm { of, at });
                    self.push_pat(Pat::Wild, self.error, node)
                }
                Err(Reported(())) => self.push_pat(Pat::Wild, self.error, node),
            },
            Node::Binary {
                op: BinaryOp::BitOr,
                ..
            } => self.or_pattern(node, ty),
            _ => {
                self.names.unsupported(node);
                self.push_pat(Pat::Wild, self.error, node)
            }
        }
    }

    /// `Shape.Empty` or `None`: the variant at `variant` of `def`, which has no fields, with
    /// the generic arguments `written`, matched against a value of `ty`.
    fn unit_variant_pattern(
        &mut self,
        def: DefId,
        written: StatedArgs,
        variant: u32,
        ty: TyId,
        node: NodeId,
    ) -> PatId {
        let Ok((_, ty)) = self.pattern_adt(def, written, ty, node) else {
            return self.push_pat(Pat::Wild, self.error, node);
        };
        if self.has_fields(def, variant) {
            let at = self.names.at(node);
            let of = FieldsOwner::Variant { def, variant };
            self.names.error(SemaError::VariantForm { of, at });
            return self.push_pat(Pat::Wild, self.error, node);
        }
        let fields = IdList::default();
        self.push_pat(Pat::Variant { variant, fields }, ty, node)
    }

    /// The type a pattern that names its own, `named`, matches where a value of `ty` is
    /// matched: `named`, or the error type where the two differ. A pattern under one that is
    /// reported, or under a value that is never made, is held to nothing.
    fn pattern_ty(&mut self, named: TyId, ty: TyId, node: NodeId) -> TyId {
        match self.kind(ty) {
            TyKind::Error | TyKind::Never => return named,
            // What a reference refers to is matched through it in no batch yet.
            TyKind::Ref { .. } => {
                self.names.unsupported(node);
                return self.error;
            }
            _ => {}
        }
        if self.is_same(named, ty) {
            return named;
        }
        let at = self.names.at(node);
        self.names.error(SemaError::Mismatch {
            expected: ty,
            found: named,
            at,
        });
        self.error
    }

    /// The type a pattern that names the struct or enum `def`, with the generic arguments
    /// `written`, matches where a value of `ty` is matched, as [`pattern_ty`](Self::pattern_ty)
    /// says, after the type it names, whose arguments are known by the end of the body:
    /// those not written are `ty`'s where that is of `def`.
    fn pattern_adt(
        &mut self,
        def: DefId,
        written: StatedArgs,
        ty: TyId,
        node: NodeId,
    ) -> Result<(TyId, TyId), Reported> {
        if matches!(written, StatedArgs::None)
            && let TyKind::Adt { def: of, .. } = self.kind(ty)
            && of == def
        {
            return Ok((ty, ty));
        }
        let args = self.item_args(def, written, node)?;
        let named = self.names.intern(TyKind::Adt { def, args });
        let matched = self.pattern_ty(named, ty, node);
        // A value of no type known, or of another, states none of the arguments.
        if matched == self.error || matches!(self.kind(ty), TyKind::Error | TyKind::Never) {
            self.forget_args(args);
        }
        Ok((named, matched))
    }

    /// Checks the patterns of fields whose types are not known, each against nothing.
    fn patterns_alone(&mut self, args: NodeList) {
        for nth in 0..args.len() {
            let arg = self.names.nth(args, nth);
            let arg = match self.names.node(arg) {
                Node::Labeled { value, .. } => value,
                _ => arg,
            };
            self.pattern(arg, self.error);
        }
    }

    /// What the callee of a struct or a variant pattern names: `Point`, `geometry.Point`,
    /// `Shape.Circle` or `geometry.Shape.Circle`, with the generic arguments written after
    /// the type: `Point[i32]`, `Shape[f64].Circle`.
    pub(super) fn constructor(&mut self, callee: NodeId) -> Result<Constructor, Reported> {
        let (callee, written) = match self.names.node(callee) {
            Node::Bracket { base, args } => (base, Some(args)),
            _ => (callee, None),
        };
        let mut own = StatedArgs::None;
        let named = match self.names.node(callee) {
            Node::Name => {
                let token = self.names.first_token(callee);
                own = self.args_of_self(token);
                self.names.name(token)?
            }
            Node::Field { base, name } => {
                if let Some(module) = self.module_before_dot(base) {
                    Named::Def(self.names.member(module, name)?)
                } else {
                    let Some((owner, owner_written)) = self.named_before_dot(base) else {
                        self.expected(Expected::Type, base);
                        return Err(Reported(()));
                    };
                    // A variant takes no arguments of its own.
                    if written.is_some() {
                        return Err(self.names.unsupported(callee));
                    }
                    return match owner? {
                        Named::Def(def) if self.names.program.defs[def].kind == DefKind::Enum => {
                            let variant = self.variant_named(def, name)?;
                            Ok(Constructor::Variant {
                                def,
                                variant,
                                written: owner_written,
                            })
                        }
                        _ => {
                            self.expected(Expected::Type, base);
                            Err(Reported(()))
                        }
                    };
                }
            }
            _ => return Err(self.names.unsupported(callee)),
        };
        match named {
            Named::Def(def) if self.names.program.defs[def].kind == DefKind::Struct => {
                let written = match (written, own) {
                    (None, own) => own,
                    (Some(args), StatedArgs::None) => StatedArgs::First(args),
                    (Some(_), _) => {
                        let at = self.names.at(callee);
                        return Err(self.names.error(SemaError::NotGeneric { at }));
                    }
                };
                Ok(Constructor::Struct { def, written })
            }
            // A variant takes no arguments of its own.
            Named::Variant { .. } if written.is_some() => Err(self.names.unsupported(callee)),
            Named::Variant { def, variant } => Ok(Constructor::Variant {
                def,
                variant,
                written: StatedArgs::None,
            }),
            _ => {
                self.expected(Expected::Type, callee);
                Err(Reported(()))
            }
        }
    }

    /// The position of the variant of the enum `def` that is named at `name`.
    pub(super) fn variant_named(&mut self, def: DefId, name: TokenId) -> Result<u32, Reported> {
        self.names.enum_variants(def)?;
        let symbol = self.names.symbol(name);
        if let Some(&variant) = self.names.program.variant_indices.get(&(def, symbol)) {
            return Ok(variant);
        }
        let at = self.names.at_token(name);
        Err(self.names.error(SemaError::NoVariant { def, at }))
    }

    /// A number literal pattern, written at `literal` with `-` before it where
    /// `is_negative`: its value is read when the statement ends, as an expression's is.
    fn literal_pattern(
        &mut self,
        node: NodeId,
        literal: NodeId,
        is_negative: bool,
        ty: TyId,
    ) -> PatId {
        let literal = self.literal(node, literal, is_negative, Expect::Type(ty));
        self.literal_against(literal, ty, node)
    }

    /// A literal pattern, matched against a value of the type `ty`. Where nothing is known
    /// of the value, or the literal is of another type, a literal with no type stated is
    /// taken as one already reported.
    fn literal_against(&mut self, literal: ExprId, ty: TyId, node: NodeId) -> PatId {
        let found = self.ty(literal);
        let ty = match self.kind(ty) {
            TyKind::Error | TyKind::Never => {
                self.fits(found, self.error);
                self.error
            }
            _ if self.is_same(found, ty) => ty,
            _ => {
                let at = self.names.at(node);
                self.names.error(SemaError::Mismatch {
                    expected: ty,
                    found,
                    at,
                });
                self.fits(found, self.error);
                self.tys[literal] = self.error;
                self.error
            }
        };
        self.push_pat(Pat::Literal(literal), ty, node)
    }

    /// `(min, max: hi)`: a tuple's every field, each by its name, in any order.
    fn tuple_pattern(&mut self, fields: NodeList, ty: TyId, node: NodeId) -> PatId {
        let ty = self.known(ty, node);
        match self.kind(ty) {
            TyKind::Tuple(_) => return self.fields_pattern(FieldsOf::Tuple(ty), fields, ty, node),
            // What the fields are is not known: each is matched as the value is.
            TyKind::Error | TyKind::Never => {}
            TyKind::Ref { .. } => {
                self.names.unsupported(node);
            }
            _ => {
                let at = self.names.at(node);
                self.names.error(SemaError::TuplePattern { ty, at });
            }
        }
        self.patterns_alone(fields);
        self.push_pat(Pat::Wild, self.error, node)
    }

    /// The pattern a field of a struct, a variant or a tuple pattern holds, and the name of
    /// the field: `r` binds the field `r`, and `r: pattern` matches it. `None` for anything
    /// else.
    fn field_pattern_node(&self, field: NodeId) -> (Option<NodeId>, Option<TokenId>) {
        match self.names.node(field) {
            Node::Labeled { name, value } => (Some(value), Some(name)),
            Node::Name => (Some(field), Some(self.names.first_token(field))),
            Node::MutBind { name } => (Some(field), Some(name)),
            _ => (None, None),
        }
    }

    /// A pattern of every field of a struct, a variant or a tuple, `of`, each named once:
    /// `fields` as written, `ty` the type matched.
    fn fields_pattern(&mut self, of: FieldsOf, fields: NodeList, ty: TyId, node: NodeId) -> PatId {
        if let Some(field_ty) = self.positional_field(of) {
            let FieldsOf::Variant { variant, .. } = of else {
                unreachable!("a value with no name is a variant's");
            };
            let Some(field) = self.positional_arg(fields, node) else {
                self.patterns_alone(fields);
                return self.push_pat(Pat::Wild, self.error, node);
            };
            let pat = self.pattern(field, field_ty);
            let fields = self.pat_lists.push(&[pat]);
            return self.push_pat(Pat::Variant { variant, fields }, ty, node);
        }
        let count = self.fields_len(of);
        let slots = self.pat_slots.len();
        self.pat_slots
            .resize(slots + index::to_usize(count.unwrap_or(0)), None);
        let mut is_whole = count.is_some();
        // Whether every pattern says which field it is, so the fields left out are known.
        let mut is_labeled = true;
        for nth in 0..fields.len() {
            let field = self.names.nth(fields, nth);
            let (Some(pattern), Some(name)) = self.field_pattern_node(field) else {
                let at = self.names.at(field);
                self.names.error(SemaError::UnlabeledField { at });
                self.pattern(field, self.error);
                is_labeled = false;
                continue;
            };
            let name = self.field_name(name);
            let Ok(position) = self.field_position(of, name) else {
                self.pattern(pattern, self.error);
                is_whole = false;
                continue;
            };
            // A field the module may not name is written, and reported.
            let field_ty = self.field_visible_ty(of, position, name);
            if field_ty.is_err() {
                is_whole = false;
            }
            let pat = self.pattern(pattern, field_ty.unwrap_or(self.error));
            let slot = &mut self.pat_slots[slots + index::to_usize(position)];
            if slot.replace(pat).is_some() {
                let (name, at) = (name.symbol, name.at);
                self.names.error(SemaError::SetTwice { name, at });
                is_whole = false;
            }
        }
        is_whole &= is_labeled;
        if let Some(count) = count
            && is_labeled
        {
            for position in 0..count {
                if self.pat_slots[slots + index::to_usize(position)].is_none() {
                    let name = self.field_symbol(of, position);
                    let at = self.names.at(node);
                    self.names.error(SemaError::MissingField { name, at });
                    is_whole = false;
                }
            }
        }
        let mark = self.pat_stack.len();
        for slot in self.pat_slots.drain(slots..) {
            self.pat_stack.extend(slot);
        }
        let list = self.pat_lists.push(&self.pat_stack[mark..]);
        self.pat_stack.truncate(mark);
        if !is_whole {
            return self.push_pat(Pat::Wild, self.error, node);
        }
        let pat = match of {
            FieldsOf::Variant { variant, .. } => Pat::Variant {
                variant,
                fields: list,
            },
            FieldsOf::Struct { .. } | FieldsOf::Tuple(_) => Pat::Fields(list),
        };
        self.push_pat(pat, ty, node)
    }

    /// `A | B | C`: each side matches what `ty` is, and binds what the first binds.
    fn or_pattern(&mut self, node: NodeId, ty: TyId) -> PatId {
        let mark = self.pat_stack.len();
        let mut side = node;
        // The sides, last first: `|` groups to the left.
        let mut sides = 0_usize;
        while let Node::Binary {
            op: BinaryOp::BitOr,
            lhs,
            rhs,
        } = self.names.node(side)
        {
            self.side_nodes.push(rhs);
            sides += 1;
            side = lhs;
        }
        self.side_nodes.push(side);
        sides += 1;
        let nodes_start = self.side_nodes.len() - sides;
        self.side_nodes[nodes_start..].reverse();
        let first = self.or_names.len();
        self.or_frames.push(OrFrame {
            first,
            first_end: None,
        });
        for nth in 0..sides {
            let side = self.side_nodes[nodes_start + nth];
            if nth > 0 {
                for name in &mut self.or_names[first..] {
                    name.seen = None;
                }
            }
            let pat = self.pattern(side, ty);
            self.pat_stack.push(pat);
            if nth == 0 {
                let frame = self.or_frames.last_mut().expect("pushed above");
                frame.first_end = Some(self.or_names.len());
                continue;
            }
            let end = self.or_frames.last().and_then(|frame| frame.first_end);
            let end = end.expect("set after the first side");
            for at in first..end {
                let OrName { name, seen, .. } = self.or_names[at];
                if seen.is_none() {
                    let at = self.names.at(side);
                    self.names.error(SemaError::OrBinding {
                        name,
                        differs: OrDiffers::Missing,
                        at,
                    });
                }
            }
        }
        self.side_nodes.truncate(nodes_start);
        self.or_frames.pop();
        // The names stay for a side being bound that is the first of an `|` around this.
        let is_kept = self
            .or_frames
            .last()
            .is_some_and(|frame| frame.first_end.is_none());
        if !is_kept {
            self.or_names.truncate(first);
        }
        let list = self.pat_lists.push(&self.pat_stack[mark..]);
        let is_whole = self.pat_stack[mark..]
            .iter()
            .all(|&side| self.kind(self.pat_tys[side]) != TyKind::Error);
        self.pat_stack.truncate(mark);
        let ty = if is_whole { ty } else { self.error };
        self.push_pat(Pat::Or(list), ty, node)
    }

    /// A name a pattern binds, at `token`: a new binding, or in a side of `|` after the first
    /// the binding the first side gave the name.
    fn bind(&mut self, token: TokenId, mutability: Mutability, ty: TyId, node: NodeId) -> PatId {
        let name = self.names.symbol(token);
        // The innermost `|` past its first side decides what the name is.
        let mut binding = None;
        for frame in self.or_frames.iter().rev() {
            let Some(end) = frame.first_end else {
                continue;
            };
            let at = self.names.at_token(token);
            let found = (frame.first..end).find(|&at| self.or_names[at].name == name);
            let Some(slot) = found else {
                self.names.error(SemaError::OrBinding {
                    name,
                    differs: OrDiffers::Extra,
                    at,
                });
                return self.push_pat(Pat::Wild, self.error, node);
            };
            let OrName {
                binding: first,
                seen,
                ..
            } = self.or_names[slot];
            if let Some(seen) = seen {
                let first = self.names.at_token(seen);
                self.names.error(SemaError::Redeclared { at, first });
                return self.push_pat(Pat::Wild, self.error, node);
            }
            self.or_names[slot].seen = Some(token);
            if self.bindings[first].mutability != mutability {
                self.names.error(SemaError::OrBinding {
                    name,
                    differs: OrDiffers::Mutability,
                    at,
                });
            }
            let expected = self.resolved(self.bindings[first].ty);
            if !self.fits(ty, expected) {
                self.names.error(SemaError::Mismatch {
                    expected,
                    found: ty,
                    at,
                });
            }
            binding = Some(first);
            break;
        }
        let binding = if let Some(binding) = binding {
            binding
        } else {
            let first = self.pat_names.iter().find(|bound| bound.name == name);
            if let Some(first) = first {
                let (at, first) = (self.names.at_token(token), self.names.at_token(first.token));
                self.names.error(SemaError::Redeclared { at, first });
                return self.push_pat(Pat::Wild, self.error, node);
            }
            self.pat_names.push(PatName { name, token });
            let binding = self.declare(token, ty, mutability);
            self.pat_bound.push(binding);
            binding
        };
        // The first side of each `|` it is in binds it for the sides after.
        if self
            .or_frames
            .last()
            .is_some_and(|frame| frame.first_end.is_none())
        {
            self.or_names.push(OrName {
                name,
                binding,
                seen: None,
            });
        }
        self.push_pat(Pat::Binding(binding), ty, node)
    }

    /// Whether a pattern takes its value apart: names a struct, a tuple or a variant, on
    /// every side of an `|` or some.
    pub(super) fn destructures(&self, pat: PatId) -> bool {
        match self.pats[pat] {
            Pat::Fields(_) | Pat::Variant { .. } => true,
            Pat::Or(sides) => self.pat_lists[sides]
                .iter()
                .any(|&side| self.destructures(side)),
            Pat::Wild | Pat::Binding(_) | Pat::Literal(_) => false,
        }
    }

    /// What the scrutinee of a `let` or a `match`, `scrutinee`, is to its patterns, which bound
    /// `pat_bound[bound..]`: a place the body owns of a must-close type that a pattern takes
    /// apart ends with it, as written `.move()`; any other place is read, so what a pattern
    /// binds of it is copied.
    pub(super) fn scrutinee(&mut self, scrutinee: ExprId, pats: &[PatId], bound: usize) -> ExprId {
        let Some(reach) = self.reach(scrutinee) else {
            return scrutinee;
        };
        let ty = self.ty(scrutinee);
        if reach == Reach::Owned
            && self.names.program.is_must_close(ty)
            && pats.iter().any(|&pat| self.destructures(pat))
        {
            return self.push(Expr::Move(scrutinee), ty, self.node(scrutinee));
        }
        for nth in bound..self.pat_bound.len() {
            let binding = self.pat_bound[nth];
            let ty = self.resolved(self.bindings[binding].ty);
            let token = self.binding_tokens[index::to_usize(binding.index())];
            let at = self.names.at_token(token);
            if self.names.program.is_copy(ty, self.names.env()) {
                self.ask(ty, at, Question::Bound(reach));
                continue;
            }
            let error = self.not_bound(ty, reach, at);
            self.names.error(error);
        }
        scrutinee
    }

    /// The error of a part of the type `ty`, which is not copied, that a pattern binds at
    /// `at` out of the place reached as `reach` says.
    pub(super) fn not_bound(&self, ty: TyId, reach: Reach, at: Location) -> SemaError {
        match reach {
            Reach::Owned => SemaError::MoveInPattern { ty, at },
            Reach::Borrowed(through) => SemaError::MoveOutOfReference { through, at },
            Reach::Indexed => SemaError::MoveOutOfIndex { at },
            Reach::Captured(binding, why) => self.out_of_capture(binding, why, at),
        }
    }
}
