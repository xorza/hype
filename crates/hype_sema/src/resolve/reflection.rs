//! What a program reads of a type as it is compiled: `T.fields`, and what a name of a
//! `comptime for` stands for.

use alloc::string::ToString;

use hype_syntax::{Node, NodeId, TokenId};

use crate::program::builtin::Builtin;
use crate::program::def::DefKind;
use crate::program::error::{Reflecting, SemaError};
use crate::program::generic_param::GenericKind;
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::resolve::{Local, Resolver};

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
            Node::Field { base, name } => Some(match self.reflected(base)? {
                Ok(of) => self.read_of(of, name),
                Err(reported) => Err(reported),
            }),
            _ => None,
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
                        return Err(self.error(SemaError::FieldsOfEnum { ty, at }));
                    }
                    "fields" => Some(Reflected::Fields(ty)),
                    "variants" => Some(Reflected::Variants(ty)),
                    "is_copy" => Some(Reflected::Bool(self.program.is_copy(ty, self.env()))),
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
                    "name" => Some(Reflected::Text(self.program.field_symbol(of, nth))),
                    "type" => Some(Reflected::Type(self.field_type(of, nth))),
                    _ => None,
                };
                (Reflecting::Field, found)
            }
            Reflected::Variant { of, nth } => {
                let found = (read == "name").then(|| {
                    let name = self.program.variant_symbol(of, nth);
                    Reflected::Text(name)
                });
                (Reflecting::Variant, found)
            }
            Reflected::Fields(_)
            | Reflected::Variants(_)
            | Reflected::Text(_)
            | Reflected::Bool(_) => {
                return Err(self.error(SemaError::Unsupported { at }));
            }
        };
        found.ok_or_else(|| self.error(SemaError::NoReflection { what, at }))
    }

    /// The type of the field at the position `nth` of `of`, a struct or a tuple.
    pub(crate) fn field_type(&mut self, of: TyId, nth: u32) -> TyId {
        self.program.fill(of);
        self.program.field_ty(of, nth)
    }

    /// How many fields a value of `ty`, no enum, has: a struct and a tuple have some.
    pub(crate) fn reflected_field_count(&mut self, ty: TyId) -> Result<u32, Reported> {
        match self.program.types[ty] {
            TyKind::Adt { def, .. } => {
                self.struct_fields(def)?;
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
