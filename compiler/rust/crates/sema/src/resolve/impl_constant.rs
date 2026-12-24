//! The constants of an `impl` block, as a type names one, `Array[u8, Packet.SIZE]`, and the type that one,
//! or the default of a field, states.

use collections::index;
use syntax::{Node, NodeId, TokenId};

use crate::program::Program;
use crate::program::audience::Audience;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefId, Parent};
use crate::program::error::check_error::CheckError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::error::{FieldsOwner, SemaError};
use crate::program::impl_block::{Owner, OwnerRef};
use crate::program::lazy::Lazy;
use crate::program::reported::Reported;
use crate::program::ty::{TyId, TyKind};
use crate::resolve::type_names::Head;
use crate::resolve::{Resolver, SelfOf};

impl Resolver<'_> {
    /// Reads the type that `def`, a constant of a block with parameters or a field's default, states, as
    /// what a function of none returns, where it states one.
    pub(crate) fn stated_constant(&mut self, def: DefId) {
        let signature = self.away(|resolver| {
            resolver.enter_function(def);
            if let Some(Err(reported)) = resolver.self_of {
                return Some(Err(reported));
            }
            let Def { node, parent, .. } = resolver.program.defs[def];
            if let Parent::Struct(owner) = parent {
                let ty = resolver.defaulted_ty(owner, def);
                return Some(ty.map(|ty| resolver.program.signature_of_constant(ty)));
            }
            let Node::ComptimeLet { ty, value, .. } = resolver.node(node) else {
                unreachable!("a constant is a `comptime` binding");
            };
            let written = match resolver.node(value) {
                Node::ComptimeFn { signature, .. } => match resolver.node(signature) {
                    Node::FnType { ret, .. } if ty.is_none() => ret,
                    _ => None,
                },
                _ => ty,
            }?;
            let audience = resolver.program.audience_of_member(def);
            let ty = resolver.ty(written, audience);
            if resolver.program.types[ty] == TyKind::Error {
                return Some(Err(Reported(())));
            }
            Some(Ok(resolver.program.signature_of_constant(ty)))
        });
        if let Some(signature) = signature {
            self.program.signatures[def] = Lazy::Done(signature);
        }
    }

    /// The type of the field of the struct `owner` whose default is `def`.
    pub(crate) fn defaulted_ty(&mut self, owner: DefId, def: DefId) -> Result<TyId, Reported> {
        let fields = self.struct_fields(owner)?;
        let name = self.program.defs[def].name;
        let &field = self
            .program
            .field_indices
            .get(&(owner, name))
            .expect("a field's default has its name");
        Ok(self.program.fields(fields)[index::to_usize(field)].ty)
    }

    /// The constant `name` of the type or the effect that stands at `base`, before the dot: `None` where
    /// neither does.
    pub(super) fn constant_before_dot(
        &mut self,
        base: NodeId,
        name: TokenId,
    ) -> Option<Result<DefId, Reported>> {
        let is_effect = self.is_effect_named(base);
        if !is_effect && !self.is_type_with_members(base) {
            return None;
        }
        let at = self.at_token(name);
        if !self.program.are_members_found {
            return Some(Err(
                self.error(SemaError::Resolve(ResolveError::ValueInHeader { at }))
            ));
        }
        Some(self.constant_after(base, is_effect, name))
    }

    /// The constant `name` of what stands at `base`, an effect or else a type.
    fn constant_after(
        &mut self,
        base: NodeId,
        is_effect: bool,
        name: TokenId,
    ) -> Result<DefId, Reported> {
        let at = self.at_token(name);
        let (of, target) = if is_effect {
            let effect = self.effect_named(base, Audience::Module)?;
            let (owner, args) = (Owner::Effect(effect), Program::NO_ARGS);
            (FieldsOwner::Def(effect), OwnerRef { owner, args })
        } else {
            let ty = self.ty(base, Audience::Module);
            if self.program.types[ty] == TyKind::Error {
                return Err(Reported(()));
            }
            let of = FieldsOwner::Ty(ty);
            let Some(target) = OwnerRef::of(ty, &mut self.program.types) else {
                return Err(self.error(SemaError::Check(CheckError::NoConstant { of, at })));
            };
            (of, target)
        };
        let symbol = self.symbol(name);
        let Some(&def) = self.program.constants.get(&(target.owner, symbol)) else {
            return Err(self.error(SemaError::Check(CheckError::NoConstant { of, at })));
        };
        let Def {
            module, visibility, ..
        } = self.program.defs[def];
        if !self.program.sees(self.module(), module, visibility) {
            return Err(self.unseen(def, at));
        }
        self.used(def, at);
        let declared = self.program.def_location(def);
        if !self.program.generics[def].is_empty() {
            let error = ResolveError::ConstantOfParams { at, declared };
            return Err(self.error(SemaError::Resolve(error)));
        }
        let header = self.program.owner_ref(def).expect("a block declares it");
        if header.args != target.args {
            let error = CheckError::MethodOfOther {
                header: header.ty(&mut self.program.types),
                ty: target.ty(&mut self.program.types),
                at,
                declared,
            };
            return Err(self.error(SemaError::Check(error)));
        }
        Ok(def)
    }

    /// Whether a type that may have an `impl` block stands at `node`: a name for one, or `Self` in a
    /// block of one, and no type parameter.
    fn is_type_with_members(&mut self, node: NodeId) -> bool {
        let named = match self.node(node) {
            Node::Bracket { base, .. } => base,
            _ => node,
        };
        if self.node(named) == Node::Name {
            let name = self.symbol(self.first_token(named));
            let is_self = Builtin::from_name(self.token_text(self.first_token(named)))
                == Some(Builtin::SelfType);
            if is_self {
                return matches!(self.self_of, Some(Ok(SelfOf::Type(_))));
            }
            let is_builtin = Builtin::from_name(self.token_text(self.first_token(named))).is_some();
            if self.generic_named(name).is_some() || !is_builtin && self.item_known(name).is_none()
            {
                return false;
            }
        }
        self.head(named) == Head::Type
    }
}
