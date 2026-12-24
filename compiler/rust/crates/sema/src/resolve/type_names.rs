//! The names for types a module declares: `comptime TyId = Id[TyKind]`.

use alloc::vec;
use alloc::vec::Vec;

use collections::index;
use syntax::{Node, NodeId, NumberType, TokenId, UnaryOp};

use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::SemaError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::generic_param::GenericKind;
use crate::program::lazy::Lazy;
use crate::program::module::{Entity, ModuleId};
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::ty::{Arg, ArgsId, TyId, TyKind};
use crate::resolve::{Behind, Local, Named, Resolver};

/// What the first name in an expression says the expression is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Head {
    Type,
    Value,
    /// What this binding of a module is, which is not told yet or is a value.
    Binding(DefId),
}

impl Resolver<'_> {
    /// Tells which `comptime` bindings of the modules name a type, by names alone, so before
    /// anything is computed: one that states no type and starts with a type's name.
    pub(crate) fn find_type_names(&mut self) {
        let mut is_seen = vec![false; index::to_usize(self.program.defs.len())];
        for def in self.program.defs.ids() {
            let mut on_path = Vec::new();
            let mut at = def;
            let is_type = loop {
                match self.program.defs[at].kind {
                    DefKind::TypeName => break true,
                    // One seen is a value, or on the path: names in a circle name no type.
                    DefKind::Comptime if !is_seen[index::to_usize(at.index())] => {}
                    _ => break false,
                }
                is_seen[index::to_usize(at.index())] = true;
                on_path.push(at);
                match self.binding_head(at) {
                    Head::Type => break true,
                    Head::Value => break false,
                    Head::Binding(next) => at = next,
                }
            };
            if !is_type {
                continue;
            }
            for named in on_path {
                self.program.defs[named].kind = DefKind::TypeName;
                if self.program.defs[named].parent != Parent::Module {
                    let at = self.program.def_location(named);
                    self.error(SemaError::Resolve(ResolveError::TypeNamePlace { at }));
                    self.program.type_names[named] = Lazy::Done(Err(Reported(())));
                }
            }
        }
    }

    fn binding_head(&mut self, def: DefId) -> Head {
        let Def { module, node, .. } = self.program.defs[def];
        self.enter(module);
        match self.node(node) {
            Node::ComptimeLet {
                ty: None, value, ..
            } => self.head(value),
            _ => Head::Value,
        }
    }

    /// Whether what is written at `node` is a type, by the first name in it. What is wrong with
    /// the name is not told here, and one that stands for nothing is a type's: what uses the
    /// binding is then the error's, and is not reported again.
    pub(crate) fn head(&mut self, node: NodeId) -> Head {
        let mut node = node;
        loop {
            node = match self.node(node) {
                Node::Dyn { .. } | Node::FnType { .. } => return Head::Type,
                Node::Paren { inner } => inner,
                Node::Unary {
                    op: UnaryOp::Ref | UnaryOp::RefMut | UnaryOp::Deref | UnaryOp::DerefMut,
                    operand,
                } => operand,
                Node::Bracket { base, .. } => base,
                Node::Array { items } if items.len() == 1 => self.nth(items, 0),
                Node::Tuple { fields } => match self.node(self.nth(fields, 0)) {
                    Node::Labeled { value, .. } => value,
                    _ => return Head::Value,
                },
                Node::Name => return self.name_head(self.first_token(node)),
                Node::Field { base, name } => return self.member_head(base, name),
                _ => return Head::Value,
            }
        }
    }

    fn name_head(&mut self, token: TokenId) -> Head {
        let name = self.symbol(token);
        match self.local(name) {
            Some(Local::Reflected(Reflected::Type(_))) => return Head::Type,
            Some(_) => return Head::Value,
            None => {}
        }
        if let Some((_, param)) = self.generic_named(name) {
            return match param.kind {
                GenericKind::Ty { .. } => Head::Type,
                GenericKind::Value(_) => Head::Value,
            };
        }
        let module = &self.program.modules[self.module];
        if let Some(&def) = module.items.get(&name) {
            return self.item_head(def);
        }
        if let Some(import) = module.imports.get(&name) {
            return match import.target {
                Ok(Entity::Def(def)) => self.item_head(def),
                Ok(Entity::Module(_)) => Head::Value,
                Err(Reported(())) => Head::Type,
            };
        }
        match Builtin::from_name(self.token_text(token)) {
            Some(
                Builtin::Number(_)
                | Builtin::Bool
                | Builtin::Char
                | Builtin::Never
                | Builtin::Str
                | Builtin::Array
                | Builtin::SelfType
                | Builtin::Lang(_),
            ) => Head::Type,
            Some(Builtin::LangVariant(_)) => Head::Value,
            None => Head::Type,
        }
    }

    /// Of `base.name`, a type where `base` is a module's name and the module's `name` is one.
    fn member_head(&mut self, base: NodeId, name: TokenId) -> Head {
        if self.node(base) != Node::Name {
            return Head::Value;
        }
        let before = self.symbol(self.first_token(base));
        if self.local(before).is_some() {
            return Head::Value;
        }
        let Some(module) = self.imported_module(before) else {
            return Head::Value;
        };
        let name = self.symbol(name);
        match self.program.modules[module].items.get(&name) {
            Some(&def) => self.item_head(def),
            None => Head::Type,
        }
    }

    fn item_head(&self, def: DefId) -> Head {
        match self.program.defs[def].kind {
            // A trait and an effect too, so one is told to be no type.
            DefKind::Struct
            | DefKind::Enum
            | DefKind::Trait
            | DefKind::Effect
            | DefKind::TypeName => Head::Type,
            DefKind::Comptime => Head::Binding(def),
            DefKind::Fn | DefKind::ExternFn | DefKind::AssocType | DefKind::Closure => Head::Value,
        }
    }

    /// Reads each name for a type that nothing asked for.
    pub(crate) fn type_names(&mut self) {
        for def in self.program.defs.ids() {
            if self.program.defs[def].kind == DefKind::TypeName {
                self.named_ty(def);
            }
        }
    }

    /// The type that `def` names, read once: one that needs itself is reported, and is the
    /// error.
    pub(crate) fn named_ty(&mut self, def: DefId) -> TyId {
        match self.program.type_names[def] {
            Lazy::Done(Ok(ty)) => {
                let ty = self.program.with_values(ty, self.program.def_text(def));
                self.program.type_names[def] = Lazy::Done(Ok(ty));
                return ty;
            }
            Lazy::Done(Err(Reported(()))) => return self.intern(TyKind::Error),
            Lazy::Running => {
                let at = self.program.def_location(def);
                self.error(SemaError::Resolve(ResolveError::TypeNameCycle { def, at }));
                return self.intern(TyKind::Error);
            }
            Lazy::Pending => {}
        }
        self.program.type_names[def] = Lazy::Running;
        let node = self.program.defs[def].node;
        let audience = self.program.audience_of(def);
        let ty = self.away(|resolver| {
            resolver.enter_item(def);
            let Node::ComptimeLet { value, .. } = resolver.node(node) else {
                unreachable!("a name for a type is a `comptime` binding");
            };
            // One of no size its type states is held to where the name is written.
            resolver.ty_behind(value, audience, Behind::Mark)
        });
        self.program.type_names[def] = Lazy::Done(Ok(ty));
        ty
    }

    /// Whether `def` is a name for a type that something is wrong with, which is reported.
    pub(crate) fn is_wrong_type_name(&mut self, def: DefId) -> bool {
        if self.program.defs[def].kind != DefKind::TypeName {
            return false;
        }
        let ty = self.named_ty(def);
        self.program.types[ty] == TyKind::Error
    }

    /// What the name at `token`, a whole node, stands for, and the generic arguments the name has by
    /// itself: `Self` has, and a name for a type.
    pub(crate) fn name_with_args(
        &mut self,
        token: TokenId,
        node: NodeId,
    ) -> Result<(Named, Option<ArgsId>), Reported> {
        let named = self.name(token)?;
        let own = self.args_of_self(token);
        let (named, args) = self.through_type_name(named, node)?;
        Ok((named, own.or(args)))
    }

    /// What the item of `module` named at `token`, of the path at `node`, stands for, as
    /// [`name_with_args`](Self::name_with_args).
    pub(crate) fn member_with_args(
        &mut self,
        module: ModuleId,
        token: TokenId,
        node: NodeId,
    ) -> Result<(Named, Option<ArgsId>), Reported> {
        let def = self.member(module, token)?;
        self.through_type_name(Named::Def(def), node)
    }

    /// What `named`, written at `node`, stands for with a name for a type gone through: the
    /// struct, the enum or the language's own type it names, with the arguments it has there.
    fn through_type_name(
        &mut self,
        named: Named,
        node: NodeId,
    ) -> Result<(Named, Option<ArgsId>), Reported> {
        let Named::Def(def) = named else {
            return Ok((named, None));
        };
        if self.program.defs[def].kind != DefKind::TypeName {
            return Ok((named, None));
        }
        let ty = self.named_ty(def);
        let builtin = match self.program.types[ty] {
            TyKind::Error => return Err(Reported(())),
            TyKind::Adt { def, args } => return Ok((Named::Def(def), Some(args))),
            TyKind::Array { elem, len } => {
                let args = self
                    .program
                    .types
                    .args
                    .intern(&[Arg::Ty(elem), Arg::Value(len)]);
                return Ok((Named::Builtin(Builtin::Array), Some(args)));
            }
            TyKind::Int(ty) => Builtin::Number(NumberType::Int(ty)),
            TyKind::Float(ty) => Builtin::Number(NumberType::Float(ty)),
            TyKind::Bool => Builtin::Bool,
            TyKind::Char => Builtin::Char,
            TyKind::Str => Builtin::Str,
            _ => {
                let at = self.at(node);
                return Err(self.error(SemaError::Resolve(ResolveError::NamelessType { ty, at })));
            }
        };
        Ok((Named::Builtin(builtin), None))
    }
}
