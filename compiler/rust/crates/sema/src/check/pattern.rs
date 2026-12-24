//! The patterns of `let` and of `match`, checked against the type of the value they match.

use alloc::vec::Vec;

use collections::{IdList, index};
use source::Location;
use syntax::{BinaryOp, Mutability, Node, NodeId, NodeList, TokenId, UnaryOp};

use crate::check::{Checker, Expect, FieldName, FieldsOf, Reach, StatedArgs, Use};
use crate::hir::{BindingId, Expr, ExprId, Pat, PatId};
use crate::program::def::{DefId, DefKind};
use crate::program::error::check_error::CheckError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::lang_error::LangUse;
use crate::program::error::pattern_error::{OrDiffers, PatternError};
use crate::program::error::place_error::PlaceError;
use crate::program::error::resolve_error::{Expected, ResolveError};
use crate::program::error::{FieldsOwner, SemaError};
use crate::program::lang::LangItem;
use crate::program::package::Symbol;
use crate::program::reflected::FieldsIn;
use crate::program::reported::Reported;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::resolve::{Local, Named};
use crate::value::Value;

/// What a pattern matches: a value, or a part of one.
#[derive(Debug, Clone, Copy)]
pub(super) struct Part {
    pub(super) ty: TyId,
    /// How a name binds it where a reference leads to it: as such a reference.
    pub(super) lent: Option<Mutability>,
}

impl Part {
    /// A whole value of the type `ty`.
    pub(super) const fn given(ty: TyId) -> Self {
        Self { ty, lent: None }
    }
}

/// A name a pattern bound, and how a reference to it is what it binds, where one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bound {
    pub(super) binding: BindingId,
    pub(super) lent: Option<Mutability>,
}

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
        let id = self.body.pats.push(pat);
        let ty_row = self.body.pat_tys.push(ty);
        debug_assert_eq!(ty_row, id);
        let node_row = self.body.pat_nodes.push(node);
        debug_assert_eq!(node_row, id);
        id
    }

    /// Checks a whole pattern against `part`, the value it matches. What it binds is
    /// visible from here on, until the block it is in ends.
    pub(super) fn pattern_top(&mut self, node: NodeId, part: Part) -> PatId {
        let mark = self.walk.pat_names.len();
        let pat = self.pattern_beside(node, part);
        self.walk.pat_names.truncate(mark);
        pat
    }

    /// Checks a pattern of an arm, which binds no name the ones before it do.
    pub(super) fn pattern_beside(&mut self, node: NodeId, part: Part) -> PatId {
        debug_assert!(self.walk.or_frames.is_empty());
        let part = Part {
            ty: self.resolved(part.ty),
            ..part
        };
        let pat = self.pattern(node, part);
        debug_assert!(self.walk.or_frames.is_empty());
        debug_assert!(self.walk.or_names.is_empty());
        pat
    }

    fn pattern(&mut self, node: NodeId, part: Part) -> PatId {
        let Part { ty, .. } = part;
        match self.names.node(node) {
            Node::Paren { inner } => self.pattern(inner, part),
            Node::Wildcard => self.push_pat(Pat::Wild, ty, node),
            Node::Name if !self.names.is_lang_variant(self.names.first_token(node)) => {
                let name = self.names.first_token(node);
                self.bind(name, Mutability::Shared, part, node)
            }
            Node::MutBind { name } => self.bind(name, Mutability::Mutable, part, node),
            Node::Binary {
                op: BinaryOp::BitOr,
                ..
            } => self.or_pattern(node, part),
            _ => {
                let (part, layers) = self.behind_references(part);
                let pat = self.pattern_of_value(node, part);
                self.through_layers(pat, &layers, node)
            }
        }
    }

    /// What the references that `part` is behind lead to, and the types of those passed, the
    /// first one first.
    pub(super) fn behind_references(&mut self, mut part: Part) -> (Part, Vec<TyId>) {
        let mut layers = Vec::new();
        loop {
            part.ty = self.resolved(part.ty);
            let TyKind::Ref {
                mutability,
                pointee,
            } = self.kind(part.ty)
            else {
                return (part, layers);
            };
            layers.push(part.ty);
            part = Part {
                ty: pointee,
                // Past a `&` nothing is changed, whatever is on the way.
                lent: Some(match part.lent {
                    Some(Mutability::Shared) => Mutability::Shared,
                    Some(Mutability::Mutable) | None => mutability,
                }),
            };
        }
    }

    /// `pat`, of what stands behind references of the types `layers`, as a pattern of the
    /// first of them.
    pub(super) fn through_layers(
        &mut self,
        mut pat: PatId,
        layers: &[TyId],
        node: NodeId,
    ) -> PatId {
        for &layer in layers.iter().rev() {
            // What is wrong inside is so of the whole.
            let is_known = self.body.pat_tys[pat] != self.error;
            let ty = if is_known { layer } else { self.error };
            pat = self.push_pat(Pat::Deref(pat), ty, node);
        }
        pat
    }

    /// Checks a pattern that says what it matches is, against a value behind no reference: a
    /// literal, or the fields of a type.
    fn pattern_of_value(&mut self, node: NodeId, part: Part) -> PatId {
        let Part { ty, lent } = part;
        match self.names.node(node) {
            Node::Name => match self.names.name(self.names.first_token(node)) {
                Ok(Named::Variant { def, variant }) => {
                    self.unit_variant_pattern(def, StatedArgs::None, variant, ty, node)
                }
                Ok(_) => unreachable!("`Some` names a variant"),
                Err(Reported(())) => self.push_pat(Pat::Wild, self.error, node),
            },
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
            Node::Str { pieces } => self.text_pattern(pieces, ty, node),
            Node::Unit => {
                let ty = self.pattern_ty(self.unit, ty, node);
                self.push_pat(Pat::Fields(IdList::default()), ty, node)
            }
            Node::Tuple { fields } => self.tuple_pattern(fields, part, node),
            Node::Call { callee, args }
                if let Some((of, variant)) = self.variant_of_name(callee) =>
            {
                self.payload_pattern(of, variant, args, part, node)
            }
            Node::Call { callee, args } => match self.pattern_constructor(callee, ty) {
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
                    self.fields_pattern(of, args, Part { ty, lent }, node)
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
                        self.names
                            .error(SemaError::Pattern(PatternError::VariantForm { of, at }));
                        self.patterns_alone(args);
                        return self.push_pat(Pat::Wild, self.error, node);
                    }
                    let of = FieldsOf::Variant { ty: named, variant };
                    self.fields_pattern(of, args, Part { ty, lent }, node)
                }
                Err(Reported(())) => {
                    self.patterns_alone(args);
                    self.push_pat(Pat::Wild, self.error, node)
                }
            },
            Node::Field { base, name }
                if let Some(constant) = self.constant_after_dot(base, name) =>
            {
                let at = self.names.at(node);
                let declared = self.names.program.def_location(constant);
                self.names
                    .error(SemaError::Pattern(PatternError::ConstantInPattern {
                        at,
                        declared,
                    }));
                self.push_pat(Pat::Wild, self.error, node)
            }
            Node::Field { .. } | Node::VariantName { .. } => {
                match self.pattern_constructor(node, ty) {
                    Ok(Constructor::Variant {
                        def,
                        variant,
                        written,
                    }) => self.unit_variant_pattern(def, written, variant, ty, node),
                    // A struct's value names its fields.
                    Ok(Constructor::Struct { def, .. }) => {
                        let at = self.names.at(node);
                        let of = FieldsOwner::Def(def);
                        self.names
                            .error(SemaError::Pattern(PatternError::VariantForm { of, at }));
                        self.push_pat(Pat::Wild, self.error, node)
                    }
                    Err(Reported(())) => self.push_pat(Pat::Wild, self.error, node),
                }
            }
            _ => {
                self.expected(Expected::Pattern, node);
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
            self.names
                .error(SemaError::Pattern(PatternError::VariantForm { of, at }));
            return self.push_pat(Pat::Wild, self.error, node);
        }
        let pat = self.variant_or_parts(variant, IdList::default(), ty);
        self.push_pat(pat, ty, node)
    }

    /// The pattern of the variant at `variant` where a value of `ty` is matched: its parts alone where
    /// that is `Never`, which has no variant.
    fn variant_or_parts(&self, variant: u32, fields: IdList<Pat>, ty: TyId) -> Pat {
        if ty == self.never {
            Pat::Fields(fields)
        } else {
            Pat::Variant { variant, fields }
        }
    }

    /// The type a pattern that names its own, `named`, matches where a value of `ty` is
    /// matched: `named`, or the error type where the two differ or `ty` is the error. No value of
    /// `Never` is made, so a pattern of one is held to no type, and it and each part of it are of
    /// `Never` too.
    fn pattern_ty(&mut self, named: TyId, ty: TyId, node: NodeId) -> TyId {
        if let TyKind::Error | TyKind::Never = self.kind(ty) {
            return ty;
        }
        let at = self.names.at(node);
        if self.is_same(named, ty, at) {
            return named;
        }
        self.names.error(SemaError::Check(CheckError::Mismatch {
            expected: ty,
            found: named,
            at,
        }));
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
        if matched == self.error || matched == self.never {
            self.forget_args(args);
        }
        Ok((named, matched))
    }

    /// Checks the patterns of fields whose types are not known, each against nothing.
    fn patterns_alone(&mut self, args: NodeList) {
        self.patterns_of(args, Part::given(self.error));
    }

    /// The patterns of fields, each checked against `part`, whichever it is of.
    fn patterns_of(&mut self, args: NodeList, part: Part) -> IdList<Pat> {
        let mark = self.walk.pat_stack.len();
        for nth in 0..args.len() {
            let arg = self.names.nth(args, nth);
            let arg = match self.names.node(arg) {
                Node::Labeled { value, .. } => value,
                Node::Rest => continue,
                _ => arg,
            };
            let pat = self.pattern(arg, part);
            self.walk.pat_stack.push(pat);
        }
        let list = self.body.pat_lists.push(&self.walk.pat_stack[mark..]);
        self.walk.pat_stack.truncate(mark);
        list
    }

    /// Whether the pattern at `node` names a variant, whatever it matches.
    pub(super) fn names_variant(&mut self, node: NodeId) -> bool {
        match self.names.node(node) {
            Node::VariantName { .. } => true,
            Node::Name => self.names.is_lang_variant(self.names.first_token(node)),
            Node::Call { callee, .. } => self.names_variant(callee),
            Node::Field { base, .. } => self.module_before_dot(base).is_none(),
            Node::Binary {
                op: BinaryOp::BitOr,
                lhs,
                ..
            } => self.names_variant(lhs),
            _ => false,
        }
    }

    /// What the callee of a pattern of a value of `ty` names: `.Circle`, a variant of `ty`, or a
    /// path.
    fn pattern_constructor(&mut self, callee: NodeId, ty: TyId) -> Result<Constructor, Reported> {
        let Node::VariantName { name } = self.names.node(callee) else {
            return self.constructor(callee);
        };
        let ty = self.known(ty, callee);
        match self.kind(ty) {
            TyKind::Error => Err(Reported(())),
            TyKind::Adt { def, .. } if self.names.program.defs[def].kind == DefKind::Enum => {
                let variant = self.variant_named(def, name)?;
                Ok(Constructor::Variant {
                    def,
                    variant,
                    written: StatedArgs::None,
                })
            }
            _ => {
                let at = self.names.at(callee);
                Err(self
                    .names
                    .error(SemaError::Pattern(PatternError::VariantOfNoEnum { ty, at })))
            }
        }
    }

    /// The `comptime` binding `name` of the module, the type or the effect at `base`, if it is one's.
    fn constant_after_dot(&mut self, base: NodeId, name: TokenId) -> Option<DefId> {
        let symbol = self.names.symbol(name);
        if let Some(module) = self.module_before_dot(base) {
            let &def = self.names.program.modules[module].items.get(&symbol)?;
            return (self.names.program.defs[def].kind == DefKind::Comptime).then_some(def);
        }
        let (Ok(named), _) = self.named_before_dot(base)? else {
            return None;
        };
        let owner = self.owner_named(named)?;
        let constants = &self.names.program.constants;
        constants.get(&(owner, symbol)).copied()
    }

    /// What the callee of a struct or a variant pattern names: `Point`, `geometry.Point`,
    /// `Shape.Circle` or `geometry.Shape.Circle`, with the generic arguments written after
    /// the type: `Point[i32]`, `Shape[f64].Circle`.
    pub(super) fn constructor(&mut self, callee: NodeId) -> Result<Constructor, Reported> {
        let (callee, written) = match self.names.node(callee) {
            Node::Bracket { base, args } => (base, Some(args)),
            _ => (callee, None),
        };
        let (named, own) = match self.names.node(callee) {
            Node::Name => {
                let token = self.names.first_token(callee);
                self.names.name_with_args(token, callee)?
            }
            Node::Field { base, name } => {
                if let Some(module) = self.module_before_dot(base) {
                    self.names.member_with_args(module, name, callee)?
                } else {
                    let Some((owner, owner_written)) = self.named_before_dot(base) else {
                        self.expected(Expected::Type, base);
                        return Err(Reported(()));
                    };
                    // A variant takes no arguments of its own.
                    if written.is_some() {
                        let at = self.names.at(callee);
                        return Err(self
                            .names
                            .error(SemaError::Resolve(ResolveError::NotGeneric { at })));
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
            _ => return Err(self.names.expected(Expected::Type, callee)),
        };
        match named {
            Named::Def(def) if self.names.program.defs[def].kind == DefKind::Struct => {
                let written = match (written, own) {
                    (None, own) => StatedArgs::own(own),
                    (Some(args), None) => StatedArgs::First(args),
                    (Some(_), Some(_)) => {
                        let at = self.names.at(callee);
                        return Err(self
                            .names
                            .error(SemaError::Resolve(ResolveError::NotGeneric { at })));
                    }
                };
                Ok(Constructor::Struct { def, written })
            }
            // A variant takes no arguments of its own.
            Named::Variant { .. } if written.is_some() => {
                let at = self.names.at(callee);
                Err(self
                    .names
                    .error(SemaError::Resolve(ResolveError::NotGeneric { at })))
            }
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
        let at = self.names.at_token(name);
        if let Some(&variant) = self.names.program.variant_indices.get(&(def, symbol)) {
            self.names.used_variant(def, variant, at);
            return Ok(variant);
        }
        Err(self
            .names
            .error(SemaError::Pattern(PatternError::NoVariant { def, at })))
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
        // One with no type stated has none here.
        if ty == self.never {
            return self.push_pat(Pat::Wild, ty, node);
        }
        let literal = self.literal(node, literal, is_negative, Expect::Type(ty));
        self.literal_against(literal, ty, node)
    }

    /// A string literal pattern, matched against a value of the type `ty`: a `Str` behind the
    /// references passed, or a value nothing is known of, which it makes a `&Str`.
    fn text_pattern(&mut self, pieces: NodeList, ty: TyId, node: NodeId) -> PatId {
        let literal = self.string(pieces, node, Expect::None);
        let found = self.ty(literal);
        let layers = match self.kind(ty) {
            _ if found == self.error => return self.push_pat(Pat::Wild, self.error, node),
            TyKind::Error | TyKind::Never => return self.push_pat(Pat::Wild, ty, node),
            TyKind::Str if found == self.text_ref => Vec::new(),
            TyKind::Infer(_) if self.is_same(found, ty, self.names.at(node)) => Vec::from([ty]),
            TyKind::Assoc(_) if self.is_open_assoc(ty) => {
                self.not_known(ty, node);
                return self.push_pat(Pat::Wild, self.error, node);
            }
            _ => {
                let at = self.names.at(node);
                self.names.error(SemaError::Check(CheckError::Mismatch {
                    expected: ty,
                    found,
                    at,
                }));
                return self.push_pat(Pat::Wild, self.error, node);
            }
        };
        let Ok(callee) = self.lang_method(LangItem::Eq, "eq", LangUse::Pattern, node) else {
            return self.push_pat(Pat::Wild, self.error, node);
        };
        // A literal with a substitution is a `Fmt`, which is no type a value is matched as.
        let Expr::Literal(text) = self.body.exprs[literal] else {
            unreachable!("a `&Str` is a literal's here");
        };
        let str_ty = self.names.intern(TyKind::Str);
        let generics = self.names.program.types.args.intern(&[Arg::Ty(str_ty)]);
        self.oblige(callee, generics, node);
        let pat = Pat::Text {
            text,
            callee,
            generics,
        };
        let pat = self.push_pat(pat, str_ty, node);
        self.through_layers(pat, &layers, node)
    }

    /// A literal pattern, matched against a value of the type `ty`. Where nothing is known
    /// of the value, or the literal is of another type, a literal with no type stated is
    /// taken as one already reported.
    fn literal_against(&mut self, literal: ExprId, ty: TyId, node: NodeId) -> PatId {
        let found = self.ty(literal);
        let ty = match self.kind(ty) {
            TyKind::Error => {
                self.fits(found, self.error, self.names.at(node));
                self.error
            }
            TyKind::Never => return self.push_pat(Pat::Wild, ty, node),
            _ if self.is_same(found, ty, self.names.at(node)) => ty,
            _ => {
                let at = self.names.at(node);
                self.names.error(SemaError::Check(CheckError::Mismatch {
                    expected: ty,
                    found,
                    at,
                }));
                self.fits(found, self.error, self.names.at(node));
                self.body.tys[literal] = self.error;
                self.error
            }
        };
        self.push_pat(Pat::Literal(literal), ty, node)
    }

    /// `(min:, max: hi)`: a tuple's fields, each by its name, in any order.
    fn tuple_pattern(&mut self, fields: NodeList, part: Part, node: NodeId) -> PatId {
        let ty = self.known(part.ty, node);
        match self.kind(ty) {
            TyKind::Tuple(_) => {
                return self.fields_pattern(FieldsOf::Tuple(ty), fields, Part { ty, ..part }, node);
            }
            TyKind::Never => {
                let fields = self.patterns_of(fields, part);
                return self.push_pat(Pat::Fields(fields), ty, node);
            }
            // What the fields are is not known: each is matched as the value is.
            TyKind::Error => {}
            _ => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Pattern(PatternError::TuplePattern { ty, at }));
            }
        }
        self.patterns_alone(fields);
        self.push_pat(Pat::Wild, self.error, node)
    }

    /// A pattern of the fields of a struct, a variant or a tuple, `of`, each named once, and those
    /// left out where `..` stands for them: `fields` as written, `part` what is matched.
    fn fields_pattern(
        &mut self,
        of: FieldsOf,
        fields: NodeList,
        part: Part,
        node: NodeId,
    ) -> PatId {
        let Part { ty, lent } = part;
        let is_never = ty == self.never;
        if let Some(field_ty) = self.positional_field(of) {
            let FieldsOf::Variant { variant, .. } = of else {
                unreachable!("a value with no name is a variant's");
            };
            let Some(field) = self.positional_arg(fields, node) else {
                self.patterns_alone(fields);
                return self.push_pat(Pat::Wild, self.error, node);
            };
            let field_ty = if is_never { ty } else { field_ty };
            let field_part = Part { ty: field_ty, lent };
            let pat = if self.names.node(field) == Node::Rest {
                self.push_pat(Pat::Wild, field_ty, field)
            } else {
                self.pattern(field, field_part)
            };
            let fields = self.body.pat_lists.push(&[pat]);
            let pat = self.variant_or_parts(variant, fields, ty);
            return self.push_pat(pat, ty, node);
        }
        let count = self.fields_len(of);
        let slots = self.walk.pat_slots.len();
        self.walk
            .pat_slots
            .resize(slots + index::to_usize(count.unwrap_or(0)), None);
        let mut is_whole = count.is_some();
        // Whether every pattern says which field it is, so the fields left out are known.
        let mut is_labeled = true;
        let mut rest = None;
        for nth in 0..fields.len() {
            let field = self.names.nth(fields, nth);
            let (name, pattern) = match self.names.node(field) {
                Node::Labeled { name, value } => (name, value),
                Node::Rest => {
                    rest = Some(field);
                    if nth + 1 < fields.len() {
                        let at = self.names.at(field);
                        self.names
                            .error(SemaError::Pattern(PatternError::RestNotLast { at }));
                        is_whole = false;
                    }
                    continue;
                }
                _ => {
                    let at = self.names.at(field);
                    self.names
                        .error(SemaError::Check(CheckError::UnlabeledField { at }));
                    self.pattern(field, Part::given(self.error));
                    is_labeled = false;
                    continue;
                }
            };
            let name = self.field_name(name);
            let Ok(position) = self.field_position(of, name) else {
                self.pattern(pattern, Part::given(self.error));
                is_whole = false;
                continue;
            };
            // A field the module may not name is written, and reported.
            let field_ty = self.field_visible_ty(of, position, name);
            if field_ty.is_err() {
                is_whole = false;
            }
            let ty = match field_ty {
                Ok(_) if is_never => self.never,
                Ok(ty) => ty,
                Err(Reported(())) => self.error,
            };
            let pat = self.pattern(pattern, Part { ty, lent });
            let slot = &mut self.walk.pat_slots[slots + index::to_usize(position)];
            if slot.replace(pat).is_some() {
                let (name, at) = (name.symbol, name.at);
                self.names
                    .error(SemaError::Check(CheckError::SetTwice { name, at }));
                is_whole = false;
            }
        }
        is_whole &= is_labeled;
        if let FieldsOf::Struct { def, .. } = of
            && rest.is_none()
            && self.is_foreign(def)
        {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Pattern(PatternError::NoRest { def, at }));
            is_whole = false;
        } else if let Some(count) = count
            && is_labeled
        {
            for position in 0..count {
                let slot = slots + index::to_usize(position);
                if self.walk.pat_slots[slot].is_some() {
                    continue;
                }
                let symbol = self.field_symbol(of, position);
                let at = self.names.at(rest.unwrap_or(node));
                let Some(rest) = rest else {
                    self.names.error(SemaError::Check(CheckError::MissingField {
                        name: symbol,
                        at,
                    }));
                    is_whole = false;
                    continue;
                };
                // A must-close value is taken apart in its module alone, so `..` stands for no
                // field that the module may not name.
                let name = FieldName {
                    symbol,
                    at,
                    is_written: false,
                };
                let Ok(ty) = self.field_visible_ty(of, position, name) else {
                    is_whole = false;
                    break;
                };
                let ty = if is_never { self.never } else { ty };
                self.walk.pat_slots[slot] = Some(self.push_pat(Pat::Wild, ty, rest));
            }
        }
        let mark = self.walk.pat_stack.len();
        for slot in self.walk.pat_slots.drain(slots..) {
            self.walk.pat_stack.extend(slot);
        }
        let list = self.body.pat_lists.push(&self.walk.pat_stack[mark..]);
        self.walk.pat_stack.truncate(mark);
        if !is_whole {
            return self.push_pat(Pat::Wild, self.error, node);
        }
        let pat = match of {
            FieldsOf::Variant { variant, .. } => self.variant_or_parts(variant, list, ty),
            FieldsOf::Struct { .. } | FieldsOf::Tuple(_) => Pat::Fields(list),
        };
        self.push_pat(pat, ty, node)
    }

    /// Whether `def` is of another package than the body.
    fn is_foreign(&self, def: DefId) -> bool {
        let modules = &self.names.program.modules;
        let declared = self.names.program.defs[def].module;
        modules[declared].package != modules[self.names.module()].package
    }

    /// `v(a)`, where `v` stands for the variant at `variant` of the enum `of`: binds each of
    /// its fields as the pattern written out does, under no name but `a`, which stands for them
    /// all.
    fn payload_pattern(
        &mut self,
        of: TyId,
        variant: u32,
        args: NodeList,
        part: Part,
        node: NodeId,
    ) -> PatId {
        self.body.loop_variants += 1;
        let arg = (args.len() == 1).then(|| self.names.nth(args, 0));
        let bound = match arg.map(|arg| (arg, self.names.node(arg))) {
            Some((_, Node::Wildcard)) => None,
            Some((arg, Node::Name)) if !self.names.is_lang_variant(self.names.first_token(arg)) => {
                Some((self.names.first_token(arg), Mutability::Shared))
            }
            Some((_, Node::MutBind { name })) => Some((name, Mutability::Mutable)),
            _ => {
                let at = self.names.at(node);
                self.names
                    .error(SemaError::Comptime(ComptimeError::PayloadForm { at }));
                self.patterns_alone(args);
                return self.push_pat(Pat::Wild, self.error, node);
            }
        };
        if let Some((token, _)) = bound {
            let at = self.names.at_token(token);
            if !self.walk.or_frames.is_empty() {
                self.names
                    .error(SemaError::Comptime(ComptimeError::PayloadInOr { at }));
                return self.push_pat(Pat::Wild, self.error, node);
            }
            if self.names.is_constant_refused(token) || self.bound_beside(token).is_err() {
                return self.push_pat(Pat::Wild, self.error, node);
            }
        }
        let ty = self.pattern_ty(of, part.ty, node);
        let fields = FieldsIn::Variant { of, nth: variant };
        let first = BindingId::new(self.body.bindings.len());
        let mark = self.walk.pat_stack.len();
        let count = self.names.program.variant_fields(of, variant).len();
        for nth in 0..index::from_usize(count) {
            let field = Part {
                ty: self.names.field_type(fields, nth),
                lent: part.lent,
            };
            let pat = if let Some((token, mutability)) = bound {
                let (lent, ty) = self.bound_ty(token, mutability, field);
                let binding = self.push_binding(token, ty, mutability);
                self.push_bound(Bound { binding, lent }, field, node)
            } else {
                self.push_pat(Pat::Wild, field.ty, node)
            };
            self.walk.pat_stack.push(pat);
        }
        if let Some((token, _)) = bound
            && self.names.declarable(token).is_ok()
        {
            let name = self.names.symbol(token);
            let of = fields;
            self.names.declare_local(name, Local::Payload { of, first });
        }
        let fields = self.body.pat_lists.push(&self.walk.pat_stack[mark..]);
        self.walk.pat_stack.truncate(mark);
        self.push_pat(Pat::Variant { variant, fields }, ty, node)
    }

    /// How a name at `token` binds `part`, and the type it has: a reference to what is behind
    /// one.
    fn bound_ty(
        &mut self,
        token: TokenId,
        mutability: Mutability,
        part: Part,
    ) -> (Option<Mutability>, TyId) {
        let lent = part.lent.filter(|_| self.kind(part.ty) != TyKind::Error);
        let ty = match lent {
            Some(lent) => self.names.reference(lent, part.ty),
            None => part.ty,
        };
        if let (Some(_), Mutability::Mutable) = (lent, mutability) {
            let at = self.names.at_token(token);
            self.names
                .error(SemaError::Pattern(PatternError::MutOfReference { ty, at }));
        }
        (lent, ty)
    }

    /// Keeps that the pattern being checked, or the parameters it is one of, bind the name at
    /// `token`, which none of what they bound before has.
    pub(super) fn bound_beside(&mut self, token: TokenId) -> Result<(), Reported> {
        let name = self.names.symbol(token);
        let first = self.walk.pat_names.iter().find(|bound| bound.name == name);
        if let Some(&PatName { token: other, .. }) = first {
            // The parameters of a closure bind their names before the patterns among them do.
            let (at, first) = (token.max(other), token.min(other));
            let (at, first) = (self.names.at_token(at), self.names.at_token(first));
            return Err(self
                .names
                .error(SemaError::Resolve(ResolveError::Redeclared { at, first })));
        }
        self.walk.pat_names.push(PatName { name, token });
        Ok(())
    }

    /// The pattern that binds `part` as `bound` says.
    fn push_bound(&mut self, bound: Bound, part: Part, node: NodeId) -> PatId {
        let Bound { binding, lent } = bound;
        let pat = match lent {
            Some(mutability) => Pat::Lent {
                binding,
                mutability,
            },
            None => Pat::Binding(binding),
        };
        self.push_pat(pat, part.ty, node)
    }

    /// `A | B | C`: each side matches `part`, and binds what the first binds.
    fn or_pattern(&mut self, node: NodeId, part: Part) -> PatId {
        let mark = self.walk.pat_stack.len();
        let mut side = node;
        // The sides, last first: `|` groups to the left.
        let mut sides = 0_usize;
        while let Node::Binary {
            op: BinaryOp::BitOr,
            lhs,
            rhs,
        } = self.names.node(side)
        {
            self.walk.side_nodes.push(rhs);
            sides += 1;
            side = lhs;
        }
        self.walk.side_nodes.push(side);
        sides += 1;
        let nodes_start = self.walk.side_nodes.len() - sides;
        self.walk.side_nodes[nodes_start..].reverse();
        let first = self.walk.or_names.len();
        self.walk.or_frames.push(OrFrame {
            first,
            first_end: None,
        });
        for nth in 0..sides {
            let side = self.walk.side_nodes[nodes_start + nth];
            if nth > 0 {
                for name in &mut self.walk.or_names[first..] {
                    name.seen = None;
                }
            }
            let pat = self.pattern(side, part);
            self.walk.pat_stack.push(pat);
            if nth == 0 {
                let frame = self.walk.or_frames.last_mut().expect("pushed above");
                frame.first_end = Some(self.walk.or_names.len());
                continue;
            }
            let end = self.walk.or_frames.last().and_then(|frame| frame.first_end);
            let end = end.expect("set after the first side");
            for at in first..end {
                let OrName { name, seen, .. } = self.walk.or_names[at];
                if seen.is_none() {
                    let at = self.names.at(side);
                    self.names
                        .error(SemaError::Pattern(PatternError::OrBinding {
                            name,
                            differs: OrDiffers::Missing,
                            at,
                        }));
                }
            }
        }
        self.walk.side_nodes.truncate(nodes_start);
        self.walk.or_frames.pop();
        // The names stay for a side being bound that is the first of an `|` around this.
        let is_kept = self
            .walk
            .or_frames
            .last()
            .is_some_and(|frame| frame.first_end.is_none());
        if !is_kept {
            self.walk.or_names.truncate(first);
        }
        let list = self.body.pat_lists.push(&self.walk.pat_stack[mark..]);
        let is_whole = self.walk.pat_stack[mark..]
            .iter()
            .all(|&side| self.kind(self.body.pat_tys[side]) != TyKind::Error);
        self.walk.pat_stack.truncate(mark);
        let ty = if is_whole { part.ty } else { self.error };
        self.push_pat(Pat::Or(list), ty, node)
    }

    /// A name a pattern binds, at `token`: a new binding, or in a side of `|` after the first
    /// the binding the first side gave the name.
    /// What is behind a reference is bound as a reference to it.
    fn bind(&mut self, token: TokenId, mutability: Mutability, part: Part, node: NodeId) -> PatId {
        if self.names.is_constant_refused(token) {
            return self.push_pat(Pat::Wild, self.error, node);
        }
        let text = self.names.token_text(token);
        if text.starts_with(|c: char| c.is_ascii_uppercase()) {
            let at = self.names.at_token(token);
            self.names
                .error(SemaError::Check(CheckError::BoundAsType { at }));
        }
        let name = self.names.symbol(token);
        let (lent, ty) = self.bound_ty(token, mutability, part);
        // The innermost `|` past its first side decides what the name is.
        let mut binding = None;
        for frame in self.walk.or_frames.iter().rev() {
            let Some(end) = frame.first_end else {
                continue;
            };
            let at = self.names.at_token(token);
            let found = (frame.first..end).find(|&at| self.walk.or_names[at].name == name);
            let Some(slot) = found else {
                self.names
                    .error(SemaError::Pattern(PatternError::OrBinding {
                        name,
                        differs: OrDiffers::Extra,
                        at,
                    }));
                return self.push_pat(Pat::Wild, self.error, node);
            };
            let OrName {
                binding: first,
                seen,
                ..
            } = self.walk.or_names[slot];
            if let Some(seen) = seen {
                let first = self.names.at_token(seen);
                self.names
                    .error(SemaError::Resolve(ResolveError::Redeclared { at, first }));
                return self.push_pat(Pat::Wild, self.error, node);
            }
            self.walk.or_names[slot].seen = Some(token);
            if self.body.bindings[first].mutability != mutability {
                self.names
                    .error(SemaError::Pattern(PatternError::OrBinding {
                        name,
                        differs: OrDiffers::Mutability,
                        at,
                    }));
            }
            let expected = self.resolved(self.body.bindings[first].ty);
            if !self.fits(ty, expected, at) {
                self.names.error(SemaError::Check(CheckError::Mismatch {
                    expected,
                    found: ty,
                    at,
                }));
            }
            binding = Some(first);
            break;
        }
        let binding = if let Some(binding) = binding {
            binding
        } else {
            if self.bound_beside(token).is_err() {
                return self.push_pat(Pat::Wild, self.error, node);
            }
            self.declare(token, ty, mutability)
        };
        // The first side of each `|` it is in binds it for the sides after.
        if self
            .walk
            .or_frames
            .last()
            .is_some_and(|frame| frame.first_end.is_none())
        {
            self.walk.or_names.push(OrName {
                name,
                binding,
                seen: None,
            });
        }
        self.push_bound(Bound { binding, lent }, part, node)
    }

    /// Whether a pattern takes its value apart: names a struct, a tuple or a variant, on
    /// every side of an `|` or some.
    pub(super) fn destructures(&self, pat: PatId) -> bool {
        match self.body.pats[pat] {
            Pat::Fields(_) | Pat::Variant { .. } => true,
            Pat::Or(sides) => self.body.pat_lists[sides]
                .iter()
                .any(|&side| self.destructures(side)),
            Pat::Wild
            | Pat::Binding(_)
            | Pat::Lent { .. }
            | Pat::Deref(_)
            | Pat::Literal(_)
            | Pat::Text { .. } => false,
        }
    }

    /// A pattern, at `node`, of the values `pat` does not match: of the variants it leaves out,
    /// where it matches others whole and the type is must-close, as one that holds nothing to
    /// close may end. Of any value else.
    pub(super) fn rest_of(&mut self, pat: PatId, node: NodeId) -> PatId {
        let ty = self.body.pat_tys[pat];
        let mut named = Vec::new();
        let is_split = self.names.program.is_must_close(ty) && self.names_whole(pat, &mut named);
        let TyKind::Adt { def, args } = self.kind(ty) else {
            return self.push_pat(Pat::Wild, ty, node);
        };
        if !is_split {
            return self.push_pat(Pat::Wild, ty, node);
        }
        let count = index::from_usize(self.names.program.variants(def).len());
        let sides = self.walk.pat_stack.len();
        for variant in (0..count).filter(|variant| !named.contains(variant)) {
            let fields = self.walk.pat_stack.len();
            for nth in 0..self.names.program.variant_fields(ty, variant).len() {
                let field = self.names.program.variant_fields(ty, variant)[nth].ty;
                let field = self.declared(field, args);
                let field = self.push_pat(Pat::Wild, field, node);
                self.walk.pat_stack.push(field);
            }
            let list = self.body.pat_lists.push(&self.walk.pat_stack[fields..]);
            self.walk.pat_stack.truncate(fields);
            let side = Pat::Variant {
                variant,
                fields: list,
            };
            let side = self.push_pat(side, ty, node);
            self.walk.pat_stack.push(side);
        }
        let rest = match self.walk.pat_stack[sides..] {
            [] => self.push_pat(Pat::Wild, ty, node),
            [side] => side,
            _ => {
                let list = self.body.pat_lists.push(&self.walk.pat_stack[sides..]);
                self.push_pat(Pat::Or(list), ty, node)
            }
        };
        self.walk.pat_stack.truncate(sides);
        rest
    }

    /// Whether a pattern matches some variants and every value of each, which `named` gets.
    fn names_whole(&self, pat: PatId, named: &mut Vec<u32>) -> bool {
        match self.body.pats[pat] {
            Pat::Variant { variant, fields } => {
                named.push(variant);
                let mut fields = self.body.pat_lists[fields].iter();
                fields.all(|&field| self.is_total(field))
            }
            Pat::Or(sides) => {
                let mut sides = self.body.pat_lists[sides].iter();
                sides.all(|&side| self.names_whole(side, named))
            }
            _ => false,
        }
    }

    /// Whether a pattern matches every value by its form: no literal, variant or `|` is in it.
    fn is_total(&self, pat: PatId) -> bool {
        match self.body.pats[pat] {
            Pat::Wild | Pat::Binding(_) | Pat::Lent { .. } => true,
            Pat::Deref(inner) => self.is_total(inner),
            Pat::Fields(fields) => {
                let mut fields = self.body.pat_lists[fields].iter();
                fields.all(|&field| self.is_total(field))
            }
            Pat::Variant { .. } | Pat::Or(_) | Pat::Literal(_) | Pat::Text { .. } => false,
        }
    }

    /// The names a pattern binds, after those in `bound`. The sides of an `|` may bind a name each
    /// in its own way.
    pub(super) fn bound_by(&self, pat: PatId, bound: &mut Vec<Bound>) {
        let found = match self.body.pats[pat] {
            Pat::Wild | Pat::Literal(_) | Pat::Text { .. } => return,
            Pat::Deref(pat) => return self.bound_by(pat, bound),
            Pat::Fields(parts) | Pat::Variant { fields: parts, .. } | Pat::Or(parts) => {
                for &part in &self.body.pat_lists[parts] {
                    self.bound_by(part, bound);
                }
                return;
            }
            Pat::Binding(binding) => Bound {
                binding,
                lent: None,
            },
            Pat::Lent {
                binding,
                mutability,
            } => Bound {
                binding,
                lent: Some(mutability),
            },
        };
        if !bound.contains(&found) {
            bound.push(found);
        }
    }

    /// What a scrutinee of a `let` or a `match`, `scrutinee`, is to its patterns: a place the body
    /// owns of a must-close type that a pattern takes apart ends with it, as written `.move()`;
    /// any other place is read, so what a pattern binds of it is copied, or lent where a reference
    /// leads to it.
    pub(super) fn scrutinee(&mut self, scrutinee: ExprId, pats: &[PatId]) -> ExprId {
        let mut bound = Vec::new();
        for &pat in pats {
            self.bound_by(pat, &mut bound);
        }
        let lent_mut = bound
            .iter()
            .find(|bound| bound.lent == Some(Mutability::Mutable));
        if let Some(&Bound { binding, .. }) = lent_mut {
            let token = self.body.binding_tokens[index::to_usize(binding.index())];
            self.changeable_through(scrutinee, self.names.at_token(token));
        }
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
        for Bound { binding, lent } in bound {
            if lent.is_some() {
                continue;
            }
            let ty = self.resolved(self.body.bindings[binding].ty);
            let token = self.body.binding_tokens[index::to_usize(binding.index())];
            let at = self.names.at_token(token);
            let _is_allowed = self.allowed(ty, at, Use::Bound(reach));
        }
        scrutinee
    }

    /// The error of a part of the type `ty`, which is not copied, that a pattern binds at
    /// `at` out of the place reached as `reach` says.
    pub(super) fn not_bound(&self, ty: TyId, reach: Reach, at: Location) -> SemaError {
        match reach {
            Reach::Owned => SemaError::Pattern(PatternError::MoveInPattern { ty, at }),
            Reach::Borrowed(through) => {
                SemaError::Place(PlaceError::MoveOutOfReference { through, at })
            }
            Reach::Indexed => SemaError::Place(PlaceError::MoveOutOfIndex { at }),
            Reach::Captured(binding, why) => self.out_of_capture(binding, why, at),
            Reach::Guarded(binding) => self.taken_in_guard(binding, at),
        }
    }
}
