//! What a program reads of a type as it is compiled: `T.fields`, and what a name of a
//! `comptime for` stands for.

use alloc::string::ToString;

use collections::index;
use syntax::{Node, NodeId, TokenId};

use crate::program::builtin::Builtin;
use crate::program::comptime_value::ComptimeValue;
use crate::program::def::{DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::error::comptime_error::{ComptimeError, Reflecting};
use crate::program::error::resolve_error::Expected;
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::OwnerRef;
use crate::program::package::Symbol;
use crate::program::reflected::{FieldsIn, Reflected};
use crate::program::reported::Reported;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::resolve::{Local, Resolver, SelfOf};
use crate::value::Value;

/// The turns of a `comptime for`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turns {
    pub(crate) name: Symbol,
    /// What the name stands for at the first: at another, that at its position.
    pub(crate) first: Reflected,
    pub(crate) count: u32,
}

impl Resolver<'_> {
    /// What the name or the names with dots between them at `node` read of a type, where they
    /// do: a type parameter, `Self`, or a name a `comptime for` or a `comptime` binding gives one
    /// of these.
    pub(crate) fn reflected(&mut self, node: NodeId) -> Option<Result<Reflected, Reported>> {
        match self.node(node) {
            Node::Paren { inner } => self.reflected(inner),
            Node::Name => {
                let token = self.first_token(node);
                let symbol = self.symbol(token);
                match self.local(symbol) {
                    Some(Local::Reflected(reflected)) => return Some(Ok(reflected)),
                    Some(_) => return None,
                    None => {}
                }
                let ty = if let Some((nth, param)) = self.generic_named(symbol) {
                    let GenericKind::Ty { .. } = param.kind else {
                        return None;
                    };
                    let Ok(Arg::Ty(ty)) = self.param_arg(nth) else {
                        unreachable!("a type parameter's argument is a type");
                    };
                    ty
                } else if let Some(Ok(of)) = self.self_of
                    && Builtin::from_name(self.token_text(token)) == Some(Builtin::SelfType)
                {
                    self.self_of_ty(of)
                } else {
                    return None;
                };
                Some(Ok(Reflected::Type(self.in_instance(ty))))
            }
            // What a block of the type declares, or a variant.
            Node::Field { base, name }
                if self.is_known_self(base)
                    && !Reflected::OF_TYPE.contains(&self.token_text(name)) =>
            {
                None
            }
            Node::Field { base, name } => Some(match self.reflected(base)? {
                Ok(of) => self.read_of(of, name),
                Err(reported) => Err(reported),
            }),
            _ => None,
        }
    }

    /// Whether `node` is the `Self` of an `impl` block for a type that has blocks of its own.
    fn is_known_self(&mut self, node: NodeId) -> bool {
        if self.node(node) != Node::Name
            || Builtin::from_name(self.token_text(self.first_token(node)))
                != Some(Builtin::SelfType)
        {
            return false;
        }
        match self.self_of {
            Some(Ok(SelfOf::Type(_))) => true,
            Some(Ok(SelfOf::Impl(ty))) => OwnerRef::of(ty, &mut self.program.types).is_some(),
            Some(Ok(SelfOf::Trait) | Err(Reported(()))) | None => false,
        }
    }

    /// The type a name of a `comptime for` or a `comptime` binding, or its `type`, stands for at
    /// `node`, where a type is written.
    pub(super) fn reflected_ty(&mut self, node: NodeId) -> Option<Result<TyId, Reported>> {
        let mut root = node;
        while let Node::Field { base, .. } = self.node(root) {
            root = base;
        }
        let symbol = self.symbol(self.first_token(root));
        if self.node(root) != Node::Name || !matches!(self.local(symbol), Some(Local::Reflected(_)))
        {
            return None;
        }
        Some(match self.reflected(node)? {
            Ok(Reflected::Type(ty)) => Ok(ty),
            Ok(_) => {
                self.not_a_type(node);
                Err(Reported(()))
            }
            Err(reported) => Err(reported),
        })
    }

    /// What is read at `name` of `of`.
    fn read_of(&mut self, of: Reflected, name: TokenId) -> Result<Reflected, Reported> {
        let at = self.at_token(name);
        let read = self.token_text(name);
        let (what, found) = match of {
            Reflected::Type(ty) => {
                if self.program.types[ty] == TyKind::Error {
                    return Err(Reported(()));
                }
                let kind = self.program.types[ty];
                let found = match read {
                    "name" => {
                        let text = self.program.ty_name(ty).to_string();
                        Some(Reflected::Text(self.program.symbols.intern(&text)))
                    }
                    "fields" if self.program.is_enum(ty) => {
                        return Err(
                            self.error(SemaError::Comptime(ComptimeError::FieldsOfEnum { ty, at }))
                        );
                    }
                    "fields" => Some(Reflected::Fields(FieldsIn::Type(ty))),
                    "variants" => Some(Reflected::Variants(ty)),
                    "is_copy" => Some(Reflected::Bool(self.program.is_copy(ty, self.env()))),
                    "is_enum" => Some(Reflected::Bool(self.program.is_enum(ty))),
                    "is_number" => Some(Reflected::Bool(matches!(
                        kind,
                        TyKind::Int(_) | TyKind::Float(_)
                    ))),
                    _ => None,
                };
                (Reflecting::Type, found)
            }
            Reflected::Field { of, nth } => {
                let found = match read {
                    "name" => Some(Reflected::Text(self.field_symbol(of, nth))),
                    "type" => Some(Reflected::Type(self.field_type(of, nth))),
                    _ => None,
                };
                (Reflecting::Field, found)
            }
            Reflected::Variant { of, nth } => {
                let found = match read {
                    "name" => Some(Reflected::Text(match self.program.types[of] {
                        TyKind::Param(param) => param.name,
                        _ => self.program.variant_symbol(of, nth),
                    })),
                    "fields" => Some(Reflected::Fields(FieldsIn::Variant { of, nth })),
                    "index" => Some(Reflected::Index(nth)),
                    _ => None,
                };
                (Reflecting::Variant, found)
            }
            Reflected::Fields(_) | Reflected::Variants(_) => (Reflecting::List, None),
            Reflected::Text(_) | Reflected::Bool(_) | Reflected::Index(_) => {
                (Reflecting::Value, None)
            }
        };
        found.ok_or_else(|| {
            self.error(SemaError::Comptime(ComptimeError::NoReflection {
                what,
                at,
            }))
        })
    }

    /// The name of the field at the position `nth` of `of`, whose fields are read. A parameter's,
    /// in the members of a derived struct as they are declared, stands as the parameter's own.
    fn field_symbol(&self, of: FieldsIn, nth: u32) -> Symbol {
        match self.program.types[of.ty()] {
            TyKind::Param(param) => param.name,
            _ => self.program.reflected_symbol(of, nth),
        }
    }

    /// The type of the field at the position `nth` of `of`. A parameter's, in the members of a
    /// derived struct as they are declared, stands as the parameter: a field holds nothing that a
    /// value of the type does not.
    pub(crate) fn field_type(&mut self, of: FieldsIn, nth: u32) -> TyId {
        let ty = of.ty();
        if let TyKind::Param(_) = self.program.types[ty] {
            return ty;
        }
        self.program.fill(ty);
        match of {
            FieldsIn::Type(ty) => self.program.field_ty(ty, nth),
            FieldsIn::Variant { of, nth: variant } => {
                self.program.variant_field_ty(of, variant, nth)
            }
        }
    }

    /// What the name at `pattern` stands for at the first turn of a `comptime for` over
    /// `iterable`, and how many turns it takes, which are added to `turn_count`, those of the
    /// loops of the body so far.
    pub(crate) fn turns(
        &mut self,
        pattern: NodeId,
        iterable: NodeId,
        turn_count: &mut u32,
    ) -> Result<Turns, Reported> {
        let (first, count) = match self.reflected(iterable) {
            Some(Ok(Reflected::Fields(of))) => {
                let count = self.reflected_field_count(of)?;
                (Reflected::Field { of, nth: 0 }, count)
            }
            Some(Ok(Reflected::Variants(of))) => {
                let count = self.reflected_variant_count(of)?;
                (Reflected::Variant { of, nth: 0 }, count)
            }
            Some(Err(reported)) => return Err(reported),
            Some(Ok(_)) | None => {
                let at = self.at(iterable);
                return Err(self.error(SemaError::Comptime(ComptimeError::ComptimeFor { at })));
            }
        };
        if self.node(pattern) != Node::Name {
            return Err(self.expected(Expected::Name, pattern));
        }
        let name = self.first_token(pattern);
        self.declarable(name)?;
        let max = self.program.limits.turn_count_max;
        *turn_count = turn_count.saturating_add(count);
        if *turn_count > max {
            let at = self.at(iterable);
            return Err(self.error(SemaError::Comptime(ComptimeError::TooManyTurns { max, at })));
        }
        let name = self.symbol(name);
        Ok(Turns { name, first, count })
    }

    /// How many the list `of` holds, the fields or the variants of a type.
    pub(crate) fn reflected_len(&mut self, of: Reflected) -> Option<Result<u32, Reported>> {
        match of {
            Reflected::Fields(of) => Some(self.reflected_field_count(of)),
            Reflected::Variants(of) => Some(self.reflected_variant_count(of)),
            _ => None,
        }
    }

    /// Whether the condition of a `comptime if`, declared as `def`, holds: computed where the
    /// names of `scope` are declared.
    pub(crate) fn holds(
        &mut self,
        def: DefId,
        condition: NodeId,
        scope: &[(Symbol, Local)],
    ) -> Result<bool, Reported> {
        let at = self.at(condition);
        let ComptimeValue::Value(value) = self.program.comptime(def, at, scope)?.value else {
            unreachable!("a `bool` is a value");
        };
        match self.program.types.values[value] {
            Value::Bool(holds) => Ok(holds),
            value => unreachable!("a condition is a `bool`, not {value:?}"),
        }
    }

    /// How many fields `of` has: a variant, a struct and a tuple have some.
    fn reflected_field_count(&mut self, of: FieldsIn) -> Result<u32, Reported> {
        let ty = of.ty();
        match self.program.types[ty] {
            TyKind::Adt { .. } if let FieldsIn::Variant { nth, .. } = of => {
                let fields = self.program.variant_fields(ty, nth);
                Ok(index::from_usize(fields.len()))
            }
            TyKind::Adt { def, .. } => {
                if self.program.is_derived(def) {
                    self.program.shape(ty)?;
                } else {
                    self.struct_fields(def)?;
                }
                Ok(self.program.field_count(ty))
            }
            TyKind::Tuple(_) => Ok(self.program.field_count(ty)),
            _ => Ok(0),
        }
    }

    /// How many variants `ty` has: an enum has some.
    pub(crate) fn reflected_variant_count(&mut self, ty: TyId) -> Result<u32, Reported> {
        match self.program.types[ty] {
            TyKind::Adt { def, .. } if self.program.defs[def].kind == DefKind::Enum => {
                let variants = self.enum_variants(def)?;
                Ok(variants.end - variants.start)
            }
            _ => Ok(0),
        }
    }
}
