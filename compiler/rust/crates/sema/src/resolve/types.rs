//! The type a type expression names.

use alloc::vec::Vec;

use collections::index;
use source::Location;
use syntax::{IntType, Mutability, Node, NodeId, NodeList, NumberLiteral, NumberType, UnaryOp};

use crate::program::Program;
use crate::program::audience::Audience;
use crate::program::builtin::Builtin;
use crate::program::def::{DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::error::check_error::CheckError;
use crate::program::error::comptime_error::ComptimeError;
use crate::program::error::effect_error::{EffectDynWhy, EffectError};
use crate::program::error::resolve_error::{ArgOf, Expected, ResolveError};
use crate::program::error::trait_error::TraitError;
use crate::program::generic_param::{GenericKind, GenericParam, TyDefault};
use crate::program::impl_block::Owner;
use crate::program::lang::LangItem;
use crate::program::lazy::Lazy;
use crate::program::named_type::NamedType;
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;
use crate::program::trait_ref::{Bound, BoundsOf, TraitRef};
use crate::program::ty::{
    Arg, ArgsId, DynTy, FnHead, FnTy, Marks, ParamTy, ThreadMarks, ThreadTrait, TupleField, TyId,
    TyKind,
};
use crate::resolve::borrowed_from::Returned;
use crate::resolve::dyn_types::DynWritten;
use crate::resolve::effect_uses::UsesOf;
use crate::resolve::{Behind, Local, MarkedArg, Named, Resolver, SelfOf, Wanted};
use crate::value::{Value, ValueId};

impl Resolver<'_> {
    /// The type written at `node`, in what something that `audience` sees declares: a `pub`
    /// item's parameter, result or `pub` field, which names only `pub` types, or anything
    /// else, as a body, which names any. A private type named for a `pub` item is reported
    /// and is the type all the same.
    pub(crate) fn ty(&mut self, node: NodeId, audience: Audience) -> TyId {
        let ty = self.ty_behind(node, audience, Behind::Nothing);
        self.in_instance(ty)
    }

    /// The type written at `node`, whose value stands as `behind` says.
    pub(super) fn ty_behind(&mut self, node: NodeId, audience: Audience, behind: Behind) -> TyId {
        let (base, written) = match self.node(node) {
            Node::Unit => return self.intern(TyKind::Unit),
            Node::Paren { inner } => return self.ty_behind(inner, audience, behind),
            Node::Tuple { fields } => return self.tuple_ty(fields, audience),
            Node::Unary {
                op: op @ (UnaryOp::Ref | UnaryOp::RefMut),
                operand,
            } => {
                let (mutability, behind) = match op {
                    UnaryOp::Ref => (Mutability::Shared, Behind::Shared),
                    _ => (Mutability::Mutable, Behind::Address),
                };
                let pointee = self.ty_behind(operand, audience, behind);
                return self.reference(mutability, pointee);
            }
            Node::Unary {
                op: op @ (UnaryOp::Deref | UnaryOp::DerefMut),
                operand,
            } => {
                let mutability = match op {
                    UnaryOp::Deref => Mutability::Shared,
                    _ => Mutability::Mutable,
                };
                let pointee = self.ty_behind(operand, audience, Behind::Address);
                if self.program.types[pointee] == TyKind::Error {
                    return pointee;
                }
                return self.intern(TyKind::Ptr {
                    mutability,
                    pointee,
                });
            }
            Node::Dyn { ty, marks } => return self.dyn_ty(ty, marks, audience, behind, node),
            Node::FnType {
                params,
                ret,
                from,
                uses,
                marks,
                ..
            } => {
                let returned = Returned { ret, from };
                return self.fn_ty(params, returned, uses, marks, audience);
            }
            Node::Bracket { base, args } => (base, Some(args)),
            // `[u8]`: a slice.
            Node::Array { items } if items.len() == 1 => {
                let elem = self.ty(self.nth(items, 0), audience);
                if self.program.types[elem] == TyKind::Error {
                    return elem;
                }
                let at = self.at(node);
                self.marked_arg(MarkedArg {
                    ty: elem,
                    of: ArgOf::Element,
                    marks: Marks::NONE,
                    at,
                });
                let ty = self.intern(TyKind::Slice(elem));
                return self.stands(ty, behind, node);
            }
            _ => (node, None),
        };
        if let Some(reflected) = self.reflected_ty(base) {
            self.reflected_ty_count += 1;
            if let Some(given) = &mut self.given {
                let index = index::from_usize(self.generic_scope.len() + given.len());
                given.push(base);
                let name = self.symbol(self.first_token(base));
                let marks = Marks::NONE;
                return self.intern(TyKind::Param(ParamTy { index, name, marks }));
            }
            return match reflected {
                Ok(_) if written.is_some() => self.not_generic(node),
                Ok(ty) => self.stands(ty, behind, node),
                Err(Reported(())) => self.intern(TyKind::Error),
            };
        }
        let named = match self.node(base) {
            Node::Name => {
                let token = self.first_token(base);
                let symbol = self.symbol(token);
                if let Some((nth, param)) = self.generic_named(symbol) {
                    let ty = self.param_ty(nth, param, written, node);
                    return self.stands(ty, behind, node);
                }
                if let Some(owner) = self.self_of
                    && Builtin::from_name(self.token_text(token)) == Some(Builtin::SelfType)
                {
                    return match (owner, written) {
                        (Ok(of), None) => {
                            let ty = self.self_of_ty(of);
                            self.stands(ty, behind, node)
                        }
                        (Ok(_), Some(_)) => self.not_generic(node),
                        (Err(Reported(())), _) => self.intern(TyKind::Error),
                    };
                }
                self.name_of_item(token)
            }
            Node::Field { base: inner, name } if self.is_type_name(inner) => {
                if written.is_some() {
                    return self.not_generic(node);
                }
                let of = self.ty_behind(inner, audience, Behind::Mark);
                // By the name: the type an impl is for is another's to state, as `I` in
                // `impl[I] X for I`.
                if let Some(Ok(SelfOf::Impl(self_ty))) = self.self_of
                    && self.is_self_written(inner)
                {
                    return self.own_assoc_ty(self_ty, name);
                }
                return self.assoc_ty(of, name, node);
            }
            Node::Field { base, name } => self.module_at(base).and_then(|module| {
                let def = self.member(module, name)?;
                Ok(Named::Def(def))
            }),
            _ => Err(self.expected(Expected::Type, base)),
        };
        if let Ok(Named::Def(def)) = named
            && matches!(self.program.defs[def].kind, DefKind::Struct | DefKind::Enum)
        {
            self.held_to(audience, def, base);
            return self.adt_ty(def, written, audience, node);
        }
        if let Ok(Named::Def(def)) = named
            && self.program.defs[def].kind == DefKind::TypeName
        {
            self.held_to(audience, def, base);
            if written.is_some() {
                return self.not_generic(node);
            }
            let ty = self.named_ty(def);
            return self.stands(ty, behind, node);
        }
        if named == Ok(Named::Builtin(Builtin::Array)) {
            return self.array_ty(written, audience, node);
        }
        if written.is_some() && named.is_ok() {
            return self.not_generic(node);
        }
        let ty = match named {
            Ok(Named::Builtin(Builtin::Number(NumberType::Int(ty)))) => TyKind::Int(ty),
            Ok(Named::Builtin(Builtin::Number(NumberType::Float(ty)))) => TyKind::Float(ty),
            Ok(Named::Builtin(Builtin::Bool)) => TyKind::Bool,
            Ok(Named::Builtin(Builtin::Char)) => TyKind::Char,
            Ok(Named::Builtin(Builtin::Never)) => TyKind::Never,
            Ok(Named::Builtin(Builtin::Str)) => {
                let ty = self.intern(TyKind::Str);
                return self.stands(ty, behind, node);
            }
            Ok(Named::Builtin(Builtin::SelfType)) => {
                unreachable!("`Self` is named as the struct it stands for")
            }
            Ok(Named::Builtin(Builtin::LangVariant(_))) => self.not_a_type(node),
            Ok(Named::Builtin(Builtin::Lang(_))) => {
                unreachable!("the library's items are named as they are")
            }
            Ok(Named::Builtin(Builtin::Array)) => unreachable!("read above"),
            Ok(Named::Def(def)) => match self.program.defs[def].kind {
                DefKind::Fn
                | DefKind::ExternFn
                | DefKind::Trait
                | DefKind::Effect
                | DefKind::Comptime => self.not_a_type(node),
                DefKind::Struct | DefKind::Enum | DefKind::TypeName => unreachable!("read above"),
                DefKind::Closure => unreachable!("a closure has no name a program writes"),
                DefKind::AssocType => unreachable!("an associated type is named after its type"),
            },
            Ok(Named::Module(_) | Named::Variant { .. }) => self.not_a_type(node),
            Err(Reported(())) => TyKind::Error,
        };
        self.intern(ty)
    }

    /// `ty` written at `node`, whose value stands as `behind` says: one of no size its type
    /// states stands behind an address alone.
    fn stands(&mut self, ty: TyId, behind: Behind, node: NodeId) -> TyId {
        if behind == Behind::Nothing && self.program.is_unsized(ty) {
            let at = self.at(node);
            self.error(SemaError::Resolve(ResolveError::UnsizedValue { ty, at }));
            return self.intern(TyKind::Error);
        }
        ty
    }

    /// `dyn Trait` written at `node`, of the trait written at `trait_node` and the marks
    /// `marks` after it, whose value stands as `behind` says. Whether the trait has a
    /// `dyn` is asked once its functions are read, and whether its arguments are ones a `dyn` takes
    /// where a body makes one. One of an effect is the reference its name gives.
    fn dyn_ty(
        &mut self,
        trait_node: NodeId,
        marks: NodeList,
        audience: Audience,
        behind: Behind,
        node: NodeId,
    ) -> TyId {
        let threads = self.thread_marks(marks, audience);
        let mut args = Vec::new();
        let Ok(def) = self.trait_written(trait_node, audience, Wanted::Either, &mut args) else {
            return self.intern(TyKind::Error);
        };
        let Ok(threads) = threads else {
            return self.intern(TyKind::Error);
        };
        if self.program.is_effect(def) {
            return self.effect_dyn(def, marks, behind, node);
        }
        let args = self.program.types.args.intern(&args);
        let dyn_ty = DynTy { def, args, threads };
        let at = self.at(node);
        self.program
            .dyns_written
            .push(DynWritten { ty: dyn_ty, at });
        let ty = self.intern(TyKind::Dyn(dyn_ty));
        self.stands(ty, behind, node)
    }

    /// `dyn Fs` written at `node`, of an effect made for sharing, behind a `&` and with no marks.
    fn effect_dyn(&mut self, effect: DefId, marks: NodeList, behind: Behind, node: NodeId) -> TyId {
        let why = if !self.program.is_shared_effect(effect) {
            EffectDynWhy::Changed
        } else if behind != Behind::Shared {
            EffectDynWhy::Behind
        } else if !marks.is_empty() {
            EffectDynWhy::Marked
        } else {
            let reference = self.program.effect_reference(effect);
            return self.program.pointee(reference);
        };
        let at = self.at(node);
        self.error(SemaError::Effect(EffectError::EffectDyn {
            effect,
            why,
            at,
        }));
        self.intern(TyKind::Error)
    }

    /// `+ Send + Sync`: the names `marks` at the end of a `fn` or a `dyn` type.
    fn thread_marks(
        &mut self,
        marks: NodeList,
        audience: Audience,
    ) -> Result<ThreadMarks, Reported> {
        let mut threads = ThreadMarks::NONE;
        let mut result = Ok(());
        for nth in 0..marks.len() {
            let mark = self.nth(marks, nth);
            let named = self.trait_written(mark, audience, Wanted::Trait, &mut Vec::new());
            let which = named.map(|def| {
                let item = self.program.lang.item_of(def);
                item.and_then(LangItem::thread_trait)
            });
            match which {
                Ok(Some(ThreadTrait::Send)) => threads.is_send = true,
                Ok(Some(ThreadTrait::Sync)) => threads.is_sync = true,
                Ok(None) => {
                    let at = self.at(mark);
                    result = Err(self.error(SemaError::Trait(TraitError::NoThreadMark { at })));
                }
                Err(reported) => result = Err(reported),
            }
        }
        result.map(|()| threads)
    }

    /// `Array[T, N]` written at `node`, with the arguments `written`: the type of its values,
    /// which may not be must-close, and their number, a `usize`.
    pub(crate) fn array_ty(
        &mut self,
        written: Option<NodeList>,
        audience: Audience,
        node: NodeId,
    ) -> TyId {
        let found = written.map_or(0, NodeList::len);
        let (Some(written), 2) = (written, found) else {
            let at = self.at(node);
            self.error(SemaError::Resolve(ResolveError::ArrayArgs { found, at }));
            return self.intern(TyKind::Error);
        };
        let (elem_node, len_node) = (self.nth(written, 0), self.nth(written, 1));
        let elem = self.ty(elem_node, audience);
        let len = self.value_arg(len_node, IntType::Usize);
        if self.program.types[elem] == TyKind::Error {
            return elem;
        }
        let at = self.at(elem_node);
        self.marked_arg(MarkedArg {
            ty: elem,
            of: ArgOf::Element,
            marks: Marks::NONE,
            at,
        });
        match len {
            Ok(len) => self.intern(TyKind::Array { elem, len }),
            Err(Reported(())) => self.intern(TyKind::Error),
        }
    }

    /// The generic parameter at a position of the scope, written as a type at `node`, with
    /// the arguments `written` where it has them.
    fn param_ty(
        &mut self,
        nth: u32,
        param: GenericParam,
        written: Option<NodeList>,
        node: NodeId,
    ) -> TyId {
        if written.is_some() {
            return self.not_generic(node);
        }
        match param.kind {
            GenericKind::Ty { marks, .. } => self.intern(TyKind::Param(ParamTy {
                index: nth,
                name: param.name,
                marks,
            })),
            GenericKind::Value(_) => {
                let kind = self.not_a_type(node);
                self.intern(kind)
            }
        }
    }

    /// The type of the `impl` block's struct or enum, `owner`, with the block's parameters
    /// for its own, as `Self` stands for it.
    /// The type of an `impl` block for `owner`, with the block's parameters for the type's,
    /// as `Self` stands for it: an array's are `T` and `N`, in this order.
    pub(super) fn owner_ty(&mut self, owner: Owner) -> TyId {
        match owner {
            Owner::Adt(def) => self.self_ty(def),
            Owner::Builtin(ty) => ty,
            Owner::Effect(_) => unreachable!("an effect is no type"),
            Owner::Str => self.intern(TyKind::Str),
            Owner::Slice => {
                debug_assert!(
                    !self.generic_scope.is_empty(),
                    "a slice's block has its `T`"
                );
                match self.param_arg(0) {
                    Ok(Arg::Ty(elem)) => self.intern(TyKind::Slice(elem)),
                    _ => self.intern(TyKind::Error),
                }
            }
            Owner::Array => {
                debug_assert!(
                    self.generic_scope.len() >= 2,
                    "an array's block has its `T` and `N`"
                );
                match (self.param_arg(0), self.param_arg(1)) {
                    (Ok(Arg::Ty(elem)), Ok(Arg::Value(len))) => {
                        self.intern(TyKind::Array { elem, len })
                    }
                    _ => self.intern(TyKind::Error),
                }
            }
            Owner::Ptr(mutability) => {
                debug_assert!(
                    !self.generic_scope.is_empty(),
                    "a pointer's block has its `T`"
                );
                match self.param_arg(0) {
                    Ok(Arg::Ty(pointee)) => self.intern(TyKind::Ptr {
                        mutability,
                        pointee,
                    }),
                    _ => self.intern(TyKind::Error),
                }
            }
        }
    }

    pub(crate) fn self_ty(&mut self, owner: DefId) -> TyId {
        let mark = self.args.len();
        let count = self.program.generics[owner].len();
        let mut result = Ok(());
        for nth in 0..index::from_usize(count) {
            match self.param_arg(nth) {
                Ok(arg) => self.args.push(arg),
                Err(reported) => result = Err(reported),
            }
        }
        let ty = match result {
            Ok(()) => {
                let args = self.program.types.args.intern(&self.args[mark..]);
                TyKind::Adt { def: owner, args }
            }
            Err(Reported(())) => TyKind::Error,
        };
        self.args.truncate(mark);
        self.intern(ty)
    }

    /// Whether `node` is a name of a type parameter, or `Self` where it stands for one, before
    /// a dot that names an associated type.
    fn is_type_name(&mut self, node: NodeId) -> bool {
        // `I.IntoIter`, before the dot of `I.IntoIter.Item`.
        if let Node::Field { base, .. } = self.node(node) {
            return self.is_type_name(base);
        }
        if self.node(node) != Node::Name {
            return false;
        }
        let token = self.first_token(node);
        let symbol = self.symbol(token);
        self.generic_named(symbol).is_some()
            || self.self_of.is_some()
                && Builtin::from_name(self.token_text(token)) == Some(Builtin::SelfType)
    }

    /// The type parameter named at `node`, or the `Self` of a trait, before the dot of a call
    /// of a function its bounds give it.
    pub(crate) fn param_before_dot(&mut self, node: NodeId) -> Option<TyId> {
        if self.node(node) != Node::Name {
            return None;
        }
        let token = self.first_token(node);
        let symbol = self.symbol(token);
        // A binding of the body hides it, but one of a type.
        match self.local(symbol) {
            Some(Local::Reflected(Reflected::Type(ty))) => return Some(ty),
            Some(_) => return None,
            None => {}
        }
        if let Some((nth, param)) = self.generic_named(symbol)
            && let GenericKind::Ty { .. } = param.kind
        {
            return match self.param_arg(nth) {
                Ok(Arg::Ty(ty)) => Some(ty),
                _ => unreachable!("a type parameter's argument is a type"),
            };
        }
        let is_self = Builtin::from_name(self.token_text(token)) == Some(Builtin::SelfType);
        (is_self && self.self_of == Some(Ok(SelfOf::Trait))).then(|| self.self_of_ty(SelfOf::Trait))
    }

    /// Whether the type written at `node` is `Self`.
    fn is_self_written(&self, node: NodeId) -> bool {
        let text = self.token_text(self.first_token(node));
        matches!(self.node(node), Node::Name) && Builtin::from_name(text) == Some(Builtin::SelfType)
    }

    /// Reports arguments written for what takes none, at `node`.
    fn not_generic(&mut self, node: NodeId) -> TyId {
        let at = self.at(node);
        self.error(SemaError::Resolve(ResolveError::NotGeneric { at }));
        self.intern(TyKind::Error)
    }

    /// The struct or enum `def` written at `node`, with the arguments `written`: a
    /// parameter after them takes its default. A type with an argument that is an error is
    /// the error.
    fn adt_ty(
        &mut self,
        def: DefId,
        written: Option<NodeList>,
        audience: Audience,
        node: NodeId,
    ) -> TyId {
        let reflected_ty_count = self.reflected_ty_count;
        let mark = self.args.len();
        let params = self.program.generics[def].clone();
        let count = params.end - params.start;
        let found = written.map_or(0, NodeList::len);
        let at = self.at(node);
        let mut result = if found > count {
            Err(
                self.error(SemaError::Resolve(ResolveError::GenericArgCount {
                    def,
                    found,
                    at,
                })),
            )
        } else {
            Ok(())
        };
        for nth in 0..count {
            if result.is_err() {
                break;
            }
            let param = self.program.generic_params[index::to_usize(params.start + nth)];
            let arg = match (written, param.kind) {
                (Some(written), _) if nth < found => {
                    let arg = self.nth(written, nth);
                    self.arg(def, param, arg, audience)
                }
                (
                    _,
                    GenericKind::Ty {
                        default: Some(_),
                        marks,
                    },
                ) => {
                    let default = self.default_ty(def, nth);
                    // Which regions of what a `fn` gives and takes its argument brings is not known
                    // while the fields that hold them are read.
                    if !self.program.are_structs_read && self.program.gives_param(default) {
                        result = Err(
                            self.error(SemaError::Resolve(ResolveError::DefaultHoldsFn { at }))
                        );
                        break;
                    }
                    let before = self.program.types.args.intern(&self.args[mark..]);
                    let ty = self.program.subst(default, before);
                    self.marked_arg(MarkedArg {
                        ty,
                        of: ArgOf::Param {
                            def,
                            name: param.name,
                        },
                        marks,
                        at,
                    });
                    Ok(Arg::Ty(ty))
                }
                _ => Err(
                    self.error(SemaError::Resolve(ResolveError::GenericArgCount {
                        def,
                        found,
                        at,
                    })),
                ),
            };
            match arg {
                Ok(Arg::Ty(ty)) if self.program.types[ty] == TyKind::Error => {
                    result = Err(Reported(()));
                }
                Ok(arg) => self.args.push(arg),
                Err(reported) => result = Err(reported),
            }
        }
        let ty = match result {
            Ok(()) => {
                let args = self.program.types.args.intern(&self.args[mark..]);
                // What a loop gives the member of a struct is known in each type of it, where the
                // member is read again.
                let is_reflected = self.reflected_ty_count > reflected_ty_count;
                let is_stand_in = is_reflected && !self.program.are_structs_read;
                if !is_stand_in && self.given.is_none() {
                    self.hold_type(def, args, at);
                }
                TyKind::Adt { def, args }
            }
            Err(Reported(())) => TyKind::Error,
        };
        self.args.truncate(mark);
        self.intern(ty)
    }

    /// Holds the arguments `args` of the struct or enum `def`, named at `at`, to the bounds it
    /// states, now or once every declaration is read.
    fn hold_type(&mut self, def: DefId, args: ArgsId, at: Location) {
        if args == Program::NO_ARGS {
            return;
        }
        let of = self.reading;
        let named = NamedType { def, args, of, at };
        if self.program.are_structs_read {
            self.hold_args(named);
        } else {
            self.program.named_types.push(named);
        }
    }

    /// Holds the arguments of a type named in another item than the one being read, once every
    /// declaration is.
    pub(crate) fn hold_elsewhere(&mut self, named: NamedType) {
        match named.of {
            Some(BoundsOf::Def(def)) => {
                self.enter_item(def);
                self.env = self.program.bounds[def].clone();
            }
            Some(BoundsOf::Impl(block)) => {
                self.enter(self.program.impls[block].module);
                self.env = self.program.impl_bounds[block].clone();
            }
            None => {}
        }
        self.reading = named.of;
        self.hold_args(named);
    }

    fn hold_args(&mut self, NamedType { def, args, at, .. }: NamedType) {
        for nth in self.program.bounds[def].clone() {
            let Bound { trait_ref, node } = self.program.predicates[index::to_usize(nth)];
            let goal = TraitRef {
                def: trait_ref.def,
                args: self.program.subst_args(trait_ref.args, args),
            };
            if let Err(unmet) = self.program.solve(goal, self.env()) {
                let bound_at = self.program.location(def, node);
                self.unmet(unmet, at, Some(bound_at));
            }
        }
    }

    /// Holds the argument of a type parameter to the parameter's mark, now or once every
    /// struct and enum is known must-close or not.
    pub(crate) fn marked_arg(&mut self, arg: MarkedArg) {
        match &mut self.marked_args {
            Some(pending) => pending.push(arg),
            None => {
                if let Some(error) = arg.error(self.program) {
                    self.error(error);
                }
            }
        }
    }

    /// The argument written at `node` for the generic parameter `param` of `def`.
    pub(crate) fn arg(
        &mut self,
        def: DefId,
        param: GenericParam,
        node: NodeId,
        audience: Audience,
    ) -> Result<Arg, Reported> {
        match param.kind {
            GenericKind::Ty { marks, .. } => {
                if matches!(
                    self.node(node),
                    Node::Int
                        | Node::Float
                        | Node::Unary {
                            op: UnaryOp::Neg | UnaryOp::Not,
                            ..
                        }
                ) {
                    let kind = self.not_a_type(node);
                    debug_assert_eq!(kind, TyKind::Error);
                    return Err(Reported(()));
                }
                let ty = self.ty_behind(node, audience, Behind::Mark);
                let ty = self.in_instance(ty);
                if self.program.types[ty] == TyKind::Error {
                    return Err(Reported(()));
                }
                let at = self.at(node);
                self.marked_arg(MarkedArg {
                    ty,
                    of: ArgOf::Param {
                        def,
                        name: param.name,
                    },
                    marks,
                    at,
                });
                Ok(Arg::Ty(ty))
            }
            GenericKind::Value(ty) => self.value_arg(node, ty?).map(Arg::Value),
        }
    }

    /// The value written at `node` for a value parameter of the type `ty`: an integer
    /// literal, a value parameter of the type, or a comptime value of it.
    pub(super) fn value_arg(&mut self, node: NodeId, ty: IntType) -> Result<ValueId, Reported> {
        let (literal, is_negative) = match self.node(node) {
            Node::Int => (node, false),
            Node::Unary {
                op: UnaryOp::Neg,
                operand,
            } if self.node(operand) == Node::Int => (operand, true),
            Node::Name => {
                let token = self.first_token(node);
                let symbol = self.symbol(token);
                match self.local(symbol) {
                    Some(Local::Comptime(def)) => return self.comptime_arg(def, node, ty),
                    Some(Local::Binding(_) | Local::Payload { .. } | Local::Outer) => {
                        let at = self.at(node);
                        return Err(
                            self.error(SemaError::Comptime(ComptimeError::NotComptime { at }))
                        );
                    }
                    Some(Local::Reflected(_)) => return Err(self.value_arg_error(node, ty)),
                    None => {}
                }
                return match self.generic_named(symbol) {
                    Some((nth, param)) if param.kind == GenericKind::Value(Ok(ty)) => {
                        match self.param_arg(nth)? {
                            Arg::Value(value) => Ok(value),
                            Arg::Ty(_) => unreachable!("a value parameter is a value"),
                        }
                    }
                    Some((_, param)) if param.kind == GenericKind::Value(Err(Reported(()))) => {
                        Err(Reported(()))
                    }
                    Some(_) => Err(self.value_arg_error(node, ty)),
                    None => match self.name_of_item(token)? {
                        Named::Def(def) => self.comptime_arg(def, node, ty),
                        Named::Module(_) | Named::Variant { .. } | Named::Builtin(_) => {
                            Err(self.value_arg_error(node, ty))
                        }
                    },
                };
            }
            Node::Field { base, name } => {
                let module = self.module_at(base)?;
                let def = self.member(module, name)?;
                return self.comptime_arg(def, node, ty);
            }
            _ => return Err(self.value_arg_error(node, ty)),
        };
        let text = self.token_text(self.first_token(literal));
        let number = NumberLiteral::read(text).expect("a tree with no error holds numbers");
        match number.suffix() {
            None if !number.has_point_or_exponent() => {}
            Some(NumberType::Int(suffix)) if suffix == ty => {}
            _ => return Err(self.value_arg_error(node, ty)),
        }
        let value = number
            .int_value()
            .and_then(|magnitude| Value::int(ty, magnitude, is_negative));
        let Some(value) = value else {
            let at = self.at(node);
            let ty = NumberType::Int(ty);
            return Err(self.error(SemaError::Check(CheckError::LiteralOutOfRange { ty, at })));
        };
        Ok(self.program.types.values.intern(value))
    }

    /// The value of `def`, written at `node` for a value parameter of the type `ty`, where
    /// it is a comptime value of the type.
    fn comptime_arg(&mut self, def: DefId, node: NodeId, ty: IntType) -> Result<ValueId, Reported> {
        if self.is_wrong_type_name(def) {
            return Err(Reported(()));
        }
        if self.program.defs[def].kind != DefKind::Comptime {
            return Err(self.value_arg_error(node, ty));
        }
        let at = self.at(node);
        if !self.program.are_structs_read {
            return Ok(self.program.named_value(def, ty, at));
        }
        // One of a body was computed where it is declared, so it sees no name of its own.
        match self.program.computed_arg(def, ty, at)? {
            Some(value) => Ok(value),
            None => Err(self.value_arg_error(node, ty)),
        }
    }

    fn value_arg_error(&mut self, node: NodeId, ty: IntType) -> Reported {
        let ty = self.intern(TyKind::Int(ty));
        let at = self.at(node);
        self.error(SemaError::Resolve(ResolveError::ValueArg { ty, at }))
    }

    /// The type the type parameter at the position `nth` of `def` takes where its argument
    /// is not written, read once: one that needs itself is reported, and is the error.
    pub(super) fn default_ty(&mut self, def: DefId, nth: u32) -> TyId {
        let slot = index::to_usize(self.program.generics[def].start + nth);
        let GenericKind::Ty {
            default: Some(TyDefault { node, ty }),
            ..
        } = self.program.generic_params[slot].kind
        else {
            unreachable!("a parameter with a default is read");
        };
        if let Lazy::Done(ty) = ty {
            let Ok(ty) = ty else {
                return self.intern(TyKind::Error);
            };
            let at = self.program.node_location(self.program.def_file(def), node);
            let ty = self.program.with_values(ty, at);
            self.keep_default(slot, ty);
            return ty;
        }
        if self.defaults_open.contains(&(def, nth)) {
            let at = self.program.node_location(self.program.def_file(def), node);
            self.error(SemaError::Resolve(ResolveError::DefaultCycle { at }));
            return self.intern(TyKind::Error);
        }
        // It may name an associated type of a parameter before it.
        self.type_bounds_of(def);
        self.defaults_open.push((def, nth));
        let ty = self.away(|resolver| {
            resolver.enter_adt(def);
            let start = resolver.program.generics[def].start;
            resolver.generic_scope = start..start + nth;
            resolver.ty(node, resolver.program.audience_of(def))
        });
        self.defaults_open.pop();
        self.keep_default(slot, ty);
        ty
    }

    fn keep_default(&mut self, slot: usize, ty: TyId) {
        let GenericKind::Ty {
            default: Some(default),
            ..
        } = &mut self.program.generic_params[slot].kind
        else {
            unreachable!("a parameter with a default is read");
        };
        default.ty = Lazy::Done(Ok(ty));
    }

    /// `fn(A, B) -> R uses dyn E`, of the parameters `params`, the result `returned`, the effects
    /// `uses`, each the pair its caller passes after them, and the marks `marks` at its end.
    fn fn_ty(
        &mut self,
        params: NodeList,
        returned: Returned,
        uses: NodeList,
        marks: NodeList,
        audience: Audience,
    ) -> TyId {
        let mut tys = Vec::with_capacity(index::to_usize(params.len()));
        let mut is_known = true;
        let mut names = Vec::with_capacity(tys.capacity());
        for nth in 0..params.len() {
            let param = self.nth(params, nth);
            let (name, ty) = match self.node(param) {
                Node::Param {
                    mutability,
                    name,
                    ty,
                } => {
                    if mutability == Mutability::Mutable {
                        unreachable!("a parameter of a `fn` type starts with its name");
                    }
                    (Some(name), ty)
                }
                _ => (None, param),
            };
            let ty = self.ty(ty, audience);
            is_known &= self.program.types[ty] != TyKind::Error;
            tys.push(ty);
            names.push(name);
        }
        let ret = match returned.ret {
            Some(ret) => self.ty(ret, audience),
            None => self.intern(TyKind::Unit),
        };
        let effects = self.used_effects(uses, UsesOf::FnTy, audience);
        let result_from = effects.and_then(|effects| {
            let mut effects: Vec<DefId> = effects.iter().map(|used| used.def).collect();
            effects.sort_unstable();
            tys.extend(effects.iter().map(|&def| self.program.effect_pair(def)));
            self.fn_from(returned.from, &names, &effects, &tys, ret)
        });
        let threads = self.thread_marks(marks, audience);
        let (Ok(threads), Ok(result_from), true) = (
            threads,
            result_from,
            is_known && self.program.types[ret] != TyKind::Error,
        ) else {
            return self.intern(TyKind::Error);
        };
        self.reports_several(params, returned, result_from);
        let params = self.program.types.lists.intern(&tys);
        self.intern(TyKind::Fn(FnTy {
            head: FnHead {
                result_from,
                threads,
            },
            params,
            ret,
            given: Program::NO_POSITIONS,
            given_params: Program::NO_POSITIONS,
        }))
    }

    /// A tuple type, `(w: i32, h: i32)`: a field each name once, in any order.
    fn tuple_ty(&mut self, fields: NodeList, audience: Audience) -> TyId {
        let mark = self.tuple_fields.len();
        let mut result = Ok(());
        for nth in 0..fields.len() {
            let field = self.nth(fields, nth);
            let Node::Labeled { name, value } = self.node(field) else {
                let at = self.at(field);
                result = Err(self.error(SemaError::Check(CheckError::UnlabeledField { at })));
                continue;
            };
            let ty = self.ty(value, audience);
            let name_symbol = self.symbol(name);
            let is_twice = self.tuple_fields[mark..]
                .iter()
                .any(|field| field.name == name_symbol);
            if is_twice {
                let at = self.at_token(name);
                result = Err(self.error(SemaError::Check(CheckError::SetTwice {
                    name: name_symbol,
                    at,
                })));
                continue;
            }
            self.tuple_fields.push(TupleField {
                name: name_symbol,
                ty,
            });
        }
        let ty = match result {
            Ok(()) => {
                let mut fields = self.tuple_fields.split_off(mark);
                let ty = self.program.tuple(&mut fields);
                self.tuple_fields.extend(fields);
                ty
            }
            Err(Reported(())) => self.intern(TyKind::Error),
        };
        self.tuple_fields.truncate(mark);
        ty
    }

    /// The type of a reference to a `pointee`.
    pub(crate) fn reference(&mut self, mutability: Mutability, pointee: TyId) -> TyId {
        if self.program.types[pointee] == TyKind::Error {
            return pointee;
        }
        self.intern(TyKind::Ref {
            mutability,
            pointee,
        })
    }

    /// Reports `def`, named at `node`, where what names it is seen by more than sees `def`: by
    /// `audience`.
    pub(super) fn held_to(&mut self, audience: Audience, def: DefId, node: NodeId) {
        let seen = self.program.audience_of(def);
        if !self.program.is_seen_by(seen, audience) {
            let (at, declared) = (self.at(node), self.program.def_location(def));
            self.error(SemaError::Resolve(ResolveError::SeenByFewer {
                at,
                declared,
                seen,
                audience,
            }));
        }
    }

    pub(super) fn not_a_type(&mut self, node: NodeId) -> TyKind {
        self.expected(Expected::Type, node);
        TyKind::Error
    }
}
