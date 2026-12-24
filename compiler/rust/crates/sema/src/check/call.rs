//! Calls: what is named, its generic arguments, and the arguments it takes.

use core::mem;
use core::ops::Range;

use collections::index;
use source::Location;
use syntax::{FloatType, IntType, Mutability, Node, NodeId, NodeList, NumberType, Safety, TokenId};

use crate::check::body_tables::Inferred;
use crate::check::walk::Called;
use crate::check::{BeforeDot, Change, Checker, Expect, Inference, Reach, StatedArgs, Use};
use crate::hir::{Borrow, Expr, ExprId};
use crate::program::Program;
use crate::program::audience::Audience;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefId, DefKind};
use crate::program::error::check_error::{CheckError, NumberFunction};
use crate::program::error::place_error::PlaceError;
use crate::program::error::resolve_error::{ArgOf, Expected, ResolveError};
use crate::program::error::trait_error::TraitError;
use crate::program::error::{FieldsOwner, SemaError};
use crate::program::generic_param::GenericKind;
use crate::program::impl_block::{Owner, OwnerRef};
use crate::program::intrinsic::Intrinsic;
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::signature::{Arity, Signature};
use crate::program::ty::{
    Arg, ArgsId, AssocTy, Closing, DynTy, FnTy, Marks, Sizing, TyId, TyKind, VarKind,
};
use crate::program::warning::{Warning, WarningKind};
use crate::resolve::{MarkedArg, Named};
use crate::value::{Value, ValueId};

impl Checker<'_> {
    /// Whether an `extern` function takes a value of the type, called as C calls a function:
    /// with what a register holds. A type that is an error passes, as its error is reported.
    /// Holds each argument a call gives past a variadic function's parameters to the types
    /// C's promotions leave: an `i32`, `u32`, `i64`, `u64`, `isize`, `usize`, `f64` or a raw
    /// pointer.
    pub(super) fn check_variadic(&mut self) {
        for expr in self.body.exprs.ids() {
            let Expr::Call { callee, args, .. } = self.body.exprs[expr] else {
                continue;
            };
            let Ok(signature) = self.names.signature(callee) else {
                continue;
            };
            if signature.arity == Arity::Fixed {
                continue;
            }
            let named = self.names.program.types.lists[signature.params].len();
            for nth in named..self.body.lists[args].len() {
                let arg = self.body.lists[args][nth];
                let ty = self.body.tys[arg];
                let is_taken = match self.kind(ty) {
                    // `isize` and `usize` are 64 bits.
                    TyKind::Int(int) => matches!(int.bits(), 32 | 64),
                    TyKind::Float(float) => float == FloatType::F64,
                    TyKind::Ptr { pointee, .. } => !self.names.program.is_unsized(pointee),
                    TyKind::Error => true,
                    _ => false,
                };
                if !is_taken {
                    let at = self.names.at(self.node(arg));
                    self.names
                        .error(SemaError::Check(CheckError::VariadicType { ty, at }));
                }
            }
        }
    }

    pub(super) fn is_passed_in_a_register(&self, ty: TyId) -> bool {
        match self.kind(ty) {
            TyKind::Bool | TyKind::Int(_) | TyKind::Float(_) | TyKind::Error => true,
            // One to a value of no size its type states is two words.
            TyKind::Ptr { pointee, .. } => !self.names.program.is_unsized(pointee),
            // C has no type whose every value is a character.
            TyKind::Char
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Adt { .. }
            | TyKind::Tuple(_)
            | TyKind::Array { .. }
            | TyKind::Slice(_)
            | TyKind::Dyn(_)
            | TyKind::Fn(_)
            | TyKind::Ref { .. }
            | TyKind::Closure(_)
            | TyKind::Param(_)
            | TyKind::Assoc(_) => false,
            TyKind::Infer(_) => unreachable!("a signature states its types"),
        }
    }

    /// A type as a definition declares it, `ty`, for the arguments `args` of its generic
    /// parameters.
    pub(super) fn declared(&mut self, ty: TyId, args: ArgsId) -> TyId {
        if self.names.program.types.args[args].is_empty() {
            return ty;
        }
        self.names.program.subst(ty, args)
    }

    /// The generic arguments of `def` where it is named at `node`, with the arguments
    /// `written`: each after them is inferred by the end of the body, as an expression
    /// takes no default.
    pub(super) fn item_args(
        &mut self,
        def: DefId,
        written: StatedArgs,
        node: NodeId,
    ) -> Result<ArgsId, Reported> {
        let params = self.names.program.generics[def].clone();
        match written {
            StatedArgs::None if params.is_empty() => return Ok(Program::NO_ARGS),
            StatedArgs::Own(args) => return Ok(args),
            StatedArgs::None | StatedArgs::First(_) => {}
        }
        let mark = self.walk.arg_stack.len();
        let pushed = self.push_args(def, params, written.first(), node);
        Ok(self.take_args(def, mark, pushed?, node))
    }

    /// The generic arguments of a method, `def`, of the type `owner` with its arguments
    /// `owner_args`, as the value it is called on or the type before the dot has them: the
    /// method's own are inferred, and those of a block that writes other arguments than the type's
    /// parameters are what makes them `owner_args`. An argument of the type's parameter marked
    /// `@must_close` is held to the `impl` block's, which may not be. `at` is the method's name.
    fn method_args(
        &mut self,
        def: DefId,
        owner: Owner,
        owner_args: ArgsId,
        at: Location,
        node: NodeId,
    ) -> Result<ArgsId, Reported> {
        let target = self.names.program.owner_ref(def);
        let target = target.expect("a method is declared by a block of functions");
        if !self.names.program.types.are_params(target.args) {
            return self.args_of_header(def, target, owner_args, at, node);
        }
        let params = self.names.program.generics[def].clone();
        let owned = index::from_usize(self.names.program.types.args[owner_args].len());
        debug_assert!(owned <= params.end - params.start);
        for nth in 0..owned {
            let (type_marks, of_impl) = (
                match owner {
                    Owner::Adt(owner) => {
                        let slot = self.names.program.generics[owner].start + nth;
                        match self.names.program.generic_params[index::to_usize(slot)].kind {
                            GenericKind::Ty { marks, .. } => marks,
                            GenericKind::Value(_) => continue,
                        }
                    }
                    // A pointer points to a value of any type.
                    Owner::Ptr(_) => Marks {
                        closing: Closing::MustClose,
                        sizing: Sizing::Unsized,
                    },
                    // The values of an array and a slice are of a type with neither mark.
                    Owner::Builtin(_)
                    | Owner::Integer
                    | Owner::Str
                    | Owner::Array
                    | Owner::Slice
                    | Owner::Effect(_) => break,
                },
                self.names.program.generic_params[index::to_usize(params.start + nth)],
            );
            if let (GenericKind::Ty { marks, .. }, Arg::Ty(ty)) = (
                of_impl.kind,
                self.names.program.types.args[owner_args][index::to_usize(nth)],
            ) && marks != type_marks
            {
                let at = self.names.at(node);
                self.body.held.push(MarkedArg {
                    ty,
                    of: ArgOf::Param {
                        def,
                        name: of_impl.name,
                    },
                    marks,
                    at,
                });
            }
        }
        if owned == params.end - params.start {
            return Ok(owner_args);
        }
        let mark = self.walk.arg_stack.len();
        for nth in 0..index::to_usize(owned) {
            let arg = self.names.program.types.args[owner_args][nth];
            self.walk.arg_stack.push(arg);
        }
        let own = params.start + owned..params.end;
        let inference = self.push_args(def, own, None, node).inspect_err(|_| {
            self.walk.arg_stack.truncate(mark);
        })?;
        Ok(self.take_args(def, mark, inference, node))
    }

    /// The generic arguments of `def`, a function of a block for `target`, for which the block's
    /// header is the type with the arguments `owner_args`: an error at `at` where none make it so.
    fn args_of_header(
        &mut self,
        def: DefId,
        target: OwnerRef,
        owner_args: ArgsId,
        at: Location,
        node: NodeId,
    ) -> Result<ArgsId, Reported> {
        let mark = self.walk.arg_stack.len();
        let params = self.names.program.generics[def].clone();
        let inference = self.push_args(def, params, None, node)?;
        let args = self.take_args(def, mark, inference, node);
        let header = self.names.program.subst_args(target.args, args);
        let of_args = |args| OwnerRef { args, ..target };
        let types = &mut self.names.program.types;
        let (found, expected) = (of_args(owner_args).ty(types), of_args(header).ty(types));
        if self.is_same(found, expected, at) {
            return Ok(args);
        }
        self.forget_args(args);
        let error = CheckError::MethodOfOther {
            header: target.ty(&mut self.names.program.types),
            ty: self.resolved(found),
            at,
            declared: self.names.program.def_location(def),
        };
        Err(self.names.error(SemaError::Check(error)))
    }

    /// Pushes the arguments of the generic parameters `params` of `def`, a part of its run,
    /// to `arg_stack`: those `written`, then a variable for each after them. Whether any is
    /// a variable; on an error, `arg_stack` is as it was.
    pub(super) fn push_args(
        &mut self,
        def: DefId,
        params: Range<u32>,
        written: Option<NodeList>,
        node: NodeId,
    ) -> Result<Inference, Reported> {
        let mark = self.walk.arg_stack.len();
        let count = params.end - params.start;
        let found = written.map_or(0, NodeList::len);
        // What stands for an effect's implementation is no argument written.
        let all = self.names.program.generics[def].len();
        let hidden = index::from_usize(all) - self.names.program.written_generic_count(def);
        if found + hidden > count {
            let at = self.names.at(node);
            return Err(self
                .names
                .error(SemaError::Resolve(ResolveError::GenericArgCount {
                    def,
                    found,
                    at,
                })));
        }
        let mut result = Ok(if found < count {
            Inference::Some
        } else {
            Inference::None
        });
        let first = self.names.program.generics[def].start;
        for nth in 0..count {
            let param = self.names.program.generic_params[index::to_usize(params.start + nth)];
            // A trait's `Self` is a type of no size too, a `dyn` of the trait.
            let is_trait_self =
                params.start + nth == first && self.names.program.defs[def].kind == DefKind::Trait;
            let arg = match (written, param.kind) {
                (Some(written), _) if nth < found => {
                    let arg = self.names.nth(written, nth);
                    self.names.arg(def, param, arg, Audience::Module)
                }
                (_, GenericKind::Ty { mut marks, .. }) => {
                    if is_trait_self {
                        marks.sizing = Sizing::Unsized;
                    }
                    let types = &mut self.names.program.types;
                    let ty = self.body.infer.fresh(VarKind::Any, types);
                    let at = self.names.at(node);
                    self.body.held.push(MarkedArg {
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
                (_, GenericKind::Value(ty)) => ty.map(|ty| {
                    let values = &mut self.names.program.types.values;
                    Arg::Value(self.body.infer.fresh_value(ty, values))
                }),
            };
            match arg {
                Ok(arg) => self.walk.arg_stack.push(arg),
                Err(reported) => result = Err(reported),
            }
        }
        if result.is_err() {
            self.walk.arg_stack.truncate(mark);
        }
        result
    }

    /// The arguments of `def` pushed to `arg_stack` since it was `mark` long, named at
    /// `node`: where any is a variable, it is to be known by the end of the body.
    pub(super) fn take_args(
        &mut self,
        def: DefId,
        mark: usize,
        inference: Inference,
        node: NodeId,
    ) -> ArgsId {
        let args = self
            .names
            .program
            .types
            .args
            .intern(&self.walk.arg_stack[mark..]);
        self.walk.arg_stack.truncate(mark);
        if inference == Inference::Some {
            self.body.inferred.push(Inferred { def, args, node });
        }
        args
    }

    /// Binds each variable of `args` that is free to the error: what is reported says why
    /// nothing states it.
    pub(super) fn forget_args(&mut self, args: ArgsId) {
        for nth in 0..self.names.program.types.args[args].len() {
            match self.names.program.types.args[args][nth] {
                Arg::Ty(ty) => self.forget_ty(ty),
                Arg::Value(value) => self.forget_value(value),
            }
        }
    }

    /// As [`forget_args`](Self::forget_args), of each variable in `ty`.
    pub(super) fn forget_ty(&mut self, ty: TyId) {
        let ty = self.body.infer.resolve(&self.names.program.types, ty);
        match self.kind(ty) {
            TyKind::Infer(var) => self.body.infer.bind(var, self.error),
            TyKind::Ref { pointee: inner, .. }
            | TyKind::Ptr { pointee: inner, .. }
            | TyKind::Slice(inner) => self.forget_ty(inner),
            TyKind::Array { elem, len } => {
                self.forget_ty(elem);
                self.forget_value(len);
            }
            TyKind::Tuple(fields) => {
                for nth in 0..self.names.program.types.tuples[fields].len() {
                    self.forget_ty(self.names.program.types.tuples[fields][nth].ty);
                }
            }
            TyKind::Adt { args, .. }
            | TyKind::Dyn(DynTy { args, .. })
            | TyKind::Assoc(AssocTy { args, .. }) => self.forget_args(args),
            TyKind::Fn(FnTy { params, ret, .. }) => {
                for nth in 0..self.names.program.types.lists[params].len() {
                    self.forget_ty(self.names.program.types.lists[params][nth]);
                }
                self.forget_ty(ret);
            }
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Str
            | TyKind::Closure(_)
            | TyKind::Param(_)
            | TyKind::Error => {}
        }
    }

    fn forget_value(&mut self, value: ValueId) {
        let values = &self.names.program.types.values;
        let resolved = self.body.infer.resolve_value(values, value);
        if let Ok(Value::Infer { index, .. }) = resolved.map(|value| values[value]) {
            self.body.infer.bind_value(index, Err(Reported(())));
        }
    }

    /// A call, written where `expect` says what takes its result.
    pub(super) fn call(
        &mut self,
        callee: NodeId,
        args: NodeList,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        if let Some((ty, variant)) = self.variant_of_name(callee) {
            return self.reflected_variant_value(ty, variant, args, node);
        }
        let named = match self.names.node(callee) {
            Node::Field { base, name } => {
                if let Some(read) = self.marker_read(base, name, args, node) {
                    return read;
                }
                if let Some(len) = self.reflected_len(base, name, args, node) {
                    return len;
                }
                if let Some(module) = self.module_before_dot(base) {
                    self.names
                        .member_with_args(module, name, callee)
                        .map(|(named, own)| (named, StatedArgs::own(own)))
                } else if self.names.token_text(name) == "drop" {
                    return self.drop(base, args, node);
                } else if self.names.token_text(name) == "move" {
                    return self.move_(base, args, node);
                } else if let Some(owner) = self.type_before_dot(base) {
                    return self.call_on_type(owner, base, name, args, node, expect);
                } else {
                    return self.method_call(base, name, args, node, expect);
                }
            }
            Node::Name | Node::Bracket { .. } => match self.named_before_dot(callee) {
                Some((named, written)) => named.map(|named| (named, written)),
                None if self.names.node(callee) == Node::Name
                    && self.names.is_lang_variant(self.names.first_token(callee)) =>
                {
                    self.names
                        .name(self.names.first_token(callee))
                        .map(|named| (named, StatedArgs::None))
                }
                // A binding or a value indexed, which may be a `fn` or refer to one.
                None => {
                    let place = self.place(callee, Expect::None);
                    return self.call_fn(place, callee, args, node);
                }
            },
            _ => {
                let place = self.place(callee, Expect::None);
                return self.call_fn(place, callee, args, node);
            }
        };
        match named {
            Ok((Named::Def(def), written)) => match self.names.program.defs[def].kind {
                DefKind::Fn | DefKind::ExternFn => {
                    if let Ok(instance) = self.item_args(def, written, callee) {
                        return self.call_function(def, None, instance, args, node, expect);
                    }
                }
                DefKind::Struct => return self.struct_value(def, written, args, node),
                DefKind::Enum | DefKind::Trait | DefKind::Effect => {
                    self.expected(Expected::Function, callee);
                }
                DefKind::Comptime => {
                    let place = self.place(callee, Expect::None);
                    return self.call_fn(place, callee, args, node);
                }
                DefKind::TypeName => unreachable!("a name for a type is gone through"),
                DefKind::AssocType => unreachable!("an associated type is named after its type"),
                DefKind::Closure => unreachable!("a closure has no name a program writes"),
            },
            Ok((Named::Variant { def, variant }, _)) => {
                return self.variant_value(def, StatedArgs::None, variant, args, node);
            }
            Ok((Named::Module(_) | Named::Builtin(_), _)) => {
                self.expected(Expected::Function, callee);
            }
            Err(Reported(())) => {}
        }
        self.arguments_alone(args);
        self.error_expr(node)
    }

    /// `Shape.Circle(1.0)`, `Vec[i32].new(a)` or `i32.abs(n)`: a variant of an enum, or a
    /// function of a type, `owner`, named before the dot with the arguments written there.
    fn call_on_type(
        &mut self,
        before: Result<(BeforeDot, StatedArgs), Reported>,
        base: NodeId,
        name: TokenId,
        args: NodeList,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        // A parameter is a number in the body of one instance, and has its functions after what
        // its bounds give.
        let number = match before {
            Ok((BeforeDot::Type(Owner::Builtin(ty)), _)) => Some(ty),
            Ok((BeforeDot::Type(Owner::Integer), StatedArgs::Own(args))) => {
                let owner = Owner::Integer;
                Some(OwnerRef { owner, args }.ty(&mut self.names.program.types))
            }
            Ok((BeforeDot::Param(ty), _)) => {
                let ty = self.names.in_instance(ty);
                let symbol = self.names.symbol(name);
                (!self.has_bound_method(ty, symbol)).then_some(ty)
            }
            _ => None,
        };
        if let Some(ty) = number
            && let Some(function) = NumberFunction::of(self.kind(ty), self.names.token_text(name))
        {
            return self.conversion(function, ty, base, name, args, node);
        }
        let owner = match before {
            Ok((BeforeDot::Trait(def), written)) => {
                if let Ok((def, instance)) = self.trait_call(def, written.first(), name, node) {
                    return self.call_function(def, None, instance, args, node, expect);
                }
                self.arguments_alone(args);
                return self.error_expr(node);
            }
            Ok((BeforeDot::Effect(def), written)) => {
                let Some(found) = self.function_of_effect(def, written, name, node) else {
                    return self.operation(def, written.first(), name, args, node);
                };
                if let Ok((def, instance)) = found {
                    return self.call_function(def, None, instance, args, node, expect);
                }
                self.arguments_alone(args);
                return self.error_expr(node);
            }
            Ok((BeforeDot::Param(ty), _)) => {
                let found = self.trait_method(ty, name, node).unwrap_or_else(|| {
                    if self.names.has_unread_bound(ty) {
                        return Err(Reported(()));
                    }
                    let (of, at) = (FieldsOwner::Ty(ty), self.names.at_token(name));
                    Err(self
                        .names
                        .error(SemaError::Check(CheckError::NoMethod { of, at })))
                });
                if let Ok((def, instance)) = found {
                    return self.call_function(def, None, instance, args, node, expect);
                }
                self.arguments_alone(args);
                return self.error_expr(node);
            }
            Ok((BeforeDot::Type(owner), written)) => Ok((owner, written)),
            Err(reported) => Err(reported),
        };
        if let Ok((Owner::Adt(owner), written)) = owner
            && self.names.program.defs[owner].kind == DefKind::Enum
            && self.names.enum_variants(owner).is_ok()
        {
            let symbol = self.names.symbol(name);
            let variant = self.names.program.variant_indices.get(&(owner, symbol));
            if let Some(&variant) = variant {
                let at = self.names.at_token(name);
                self.names.used_variant(owner, variant, at);
                return self.variant_value(owner, written, variant, args, node);
            }
        }
        // A method too, its `self` the first argument: the dot is short for this. A type's
        // own first, then a trait's.
        let called = owner.and_then(|(owner, written)| {
            let owner_args = self.args_before_dot(owner, written, name, base)?;
            let args = owner_args;
            let ty = OwnerRef { owner, args }.ty(&mut self.names.program.types);
            let of = match owner {
                Owner::Adt(def) => FieldsOwner::Def(def),
                _ => FieldsOwner::Ty(ty),
            };
            let at = self.names.at_token(name);
            let symbol = self.names.symbol(name);
            let found = if self.has_own_method(owner, ty, symbol) {
                self.method_named(owner, of, name)
                    .and_then(|def| Ok((def, self.method_args(def, owner, owner_args, at, node)?)))
            } else {
                self.trait_method(ty, name, node).unwrap_or_else(|| {
                    Err(self
                        .names
                        .error(SemaError::Check(CheckError::NoMethod { of, at })))
                })
            };
            if found.is_err() {
                self.forget_args(owner_args);
            }
            found
        });
        if let Ok((def, instance)) = called {
            return self.call_function(def, None, instance, args, node, expect);
        }
        self.arguments_alone(args);
        self.error_expr(node)
    }

    /// The arguments of the type `owner`, named at `base` with those `written`, before `name`.
    fn args_before_dot(
        &mut self,
        owner: Owner,
        written: StatedArgs,
        name: TokenId,
        base: NodeId,
    ) -> Result<ArgsId, Reported> {
        match owner {
            Owner::Adt(def) => self.item_args(def, written, base),
            Owner::Builtin(_) | Owner::Str => Ok(Program::NO_ARGS),
            Owner::Array => self.array_args(written, name, base),
            Owner::Integer => match written {
                StatedArgs::Own(args) => Ok(args),
                StatedArgs::None | StatedArgs::First(_) => {
                    unreachable!("an integer's type is its own argument")
                }
            },
            Owner::Slice | Owner::Ptr(_) => {
                unreachable!("a slice and a pointer have no name before a dot")
            }
            Owner::Effect(_) if written.first().is_none() => Ok(Program::NO_ARGS),
            Owner::Effect(_) => {
                let at = self.names.at(base);
                Err(self
                    .names
                    .error(SemaError::Resolve(ResolveError::NotGeneric { at })))
            }
        }
    }

    /// The constant `name` of the type or the effect `named`, written at `base` with the arguments
    /// `written`: `None` where its blocks have none.
    pub(super) fn constant_of(
        &mut self,
        named: Named,
        written: StatedArgs,
        base: NodeId,
        name: TokenId,
        node: NodeId,
    ) -> Option<ExprId> {
        let owner = self.owner_named(named)?;
        let symbol = self.names.symbol(name);
        let &def = self.names.program.constants.get(&(owner, symbol))?;
        let at = self.names.at_token(name);
        if !self.may_call(def) {
            self.names.unseen(def, at);
            return Some(self.error_expr(node));
        }
        self.names.used(def, at);
        let written = match named {
            Named::Builtin(Builtin::Number(NumberType::Int(ty))) => self.integer_args(ty),
            _ => written,
        };
        let generics = self
            .args_before_dot(owner, written, name, base)
            .and_then(|args| {
                let generics = self.method_args(def, owner, args, at, node);
                generics.inspect_err(|_| self.forget_args(args))
            });
        Some(match generics {
            Ok(generics) => self.named_constant(def, generics, node),
            Err(Reported(())) => self.error_expr(node),
        })
    }

    /// The argument that the type `ty` is to the block of every integer.
    fn integer_args(&mut self, ty: IntType) -> StatedArgs {
        let ty = self.names.intern(TyKind::Int(ty));
        StatedArgs::Own(self.names.program.types.args.intern(&[Arg::Ty(ty)]))
    }

    /// Whose blocks hold what is named after `named` and a dot: `None` of what has no block.
    pub(super) fn owner_named(&mut self, named: Named) -> Option<Owner> {
        let kind = match named {
            Named::Def(def) => {
                return match self.names.program.defs[def].kind {
                    DefKind::Struct | DefKind::Enum => Some(Owner::Adt(def)),
                    DefKind::Effect => Some(Owner::Effect(def)),
                    _ => None,
                };
            }
            Named::Builtin(Builtin::Array) => return Some(Owner::Array),
            Named::Builtin(Builtin::Str) => return Some(Owner::Str),
            Named::Builtin(Builtin::Number(NumberType::Int(_))) => return Some(Owner::Integer),
            Named::Builtin(Builtin::Number(NumberType::Float(ty))) => TyKind::Float(ty),
            Named::Builtin(Builtin::Bool) => TyKind::Bool,
            Named::Builtin(Builtin::Char) => TyKind::Char,
            Named::Builtin(_) | Named::Module(_) | Named::Variant { .. } => return None,
        };
        Some(Owner::Builtin(self.names.intern(kind)))
    }

    /// The type of the values and their number of the `Array` at `base`, before the function
    /// `name`: those `written`, or, before a function of its own blocks, ones the end of the body
    /// states.
    fn array_args(
        &mut self,
        written: StatedArgs,
        name: TokenId,
        base: NodeId,
    ) -> Result<ArgsId, Reported> {
        let symbol = self.names.symbol(name);
        let program = &*self.names.program;
        let own = program.methods.get(&(Owner::Array, symbol));
        let own = own.or_else(|| program.constants.get(&(Owner::Array, symbol)));
        let ty = match (written, own.copied()) {
            (StatedArgs::Own(args), _) => return Ok(args),
            (StatedArgs::None, Some(def)) => {
                let types = &mut self.names.program.types;
                let elem = self.body.infer.fresh(VarKind::Any, types);
                let len = self
                    .body
                    .infer
                    .fresh_value(IntType::Usize, &mut types.values);
                let args = types.args.intern(&[Arg::Ty(elem), Arg::Value(len)]);
                self.body.inferred.push(Inferred {
                    def,
                    args,
                    node: base,
                });
                self.body.held.push(MarkedArg {
                    ty: elem,
                    of: ArgOf::Element,
                    marks: Marks::NONE,
                    at: self.names.at(base),
                });
                return Ok(args);
            }
            _ => self.names.array_ty(written.first(), Audience::Module, base),
        };
        let ty = self.names.in_instance(ty);
        match self.kind(ty) {
            TyKind::Array { elem, len } => {
                let args = [Arg::Ty(elem), Arg::Value(len)];
                Ok(self.names.program.types.args.intern(&args))
            }
            _ => Err(Reported(())),
        }
    }

    /// Checks the arguments of a call that nothing states the parameters of, each by itself.
    pub(super) fn arguments_alone(&mut self, args: NodeList) {
        for nth in 0..args.len() {
            let arg = match self.names.node(self.names.nth(args, nth)) {
                Node::Labeled { value, .. } => value,
                // Its fields may be right, were what takes them known.
                Node::Comptime { inner } if self.holds_fields(inner) => continue,
                _ => self.names.nth(args, nth),
            };
            // Nothing takes it, so a place is not held to how it is given.
            self.place(arg, Expect::Type(self.error));
        }
    }

    /// The struct or enum that stands at `base`, before the dot of a callee, where a type
    /// does and no value, with the generic arguments written after it: a name that is no
    /// binding, or a member of a module. Anything else such a name stands for has no
    /// function to call, and is reported.
    fn type_before_dot(
        &mut self,
        base: NodeId,
    ) -> Option<Result<(BeforeDot, StatedArgs), Reported>> {
        if let Some(ty) = self.names.param_before_dot(base) {
            return Some(Ok((BeforeDot::Param(ty), StatedArgs::None)));
        }
        let (named, written) = self.named_before_dot(base)?;
        Some(named.and_then(|named| {
            let builtin = match named {
                Named::Def(def) => {
                    return match self.names.program.defs[def].kind {
                        DefKind::Struct | DefKind::Enum => {
                            Ok((BeforeDot::Type(Owner::Adt(def)), written))
                        }
                        DefKind::Trait => Ok((BeforeDot::Trait(def), written)),
                        DefKind::Fn | DefKind::ExternFn => Err(self.nothing_after_dot(base)),
                        DefKind::Closure => unreachable!("a closure has no name a program writes"),
                        DefKind::Effect => Ok((BeforeDot::Effect(def), written)),
                        DefKind::Comptime => {
                            unreachable!("a comptime binding before a dot is a value")
                        }
                        DefKind::TypeName => unreachable!("a name for a type is gone through"),
                        DefKind::AssocType => {
                            unreachable!("an associated type is named after its type")
                        }
                    };
                }
                Named::Builtin(Builtin::Number(NumberType::Int(ty)))
                    if matches!(written, StatedArgs::None) =>
                {
                    return Ok((BeforeDot::Type(Owner::Integer), self.integer_args(ty)));
                }
                Named::Builtin(Builtin::Number(NumberType::Float(ty)))
                    if matches!(written, StatedArgs::None) =>
                {
                    TyKind::Float(ty)
                }
                Named::Builtin(Builtin::Bool) if matches!(written, StatedArgs::None) => {
                    TyKind::Bool
                }
                Named::Builtin(Builtin::Char) if matches!(written, StatedArgs::None) => {
                    TyKind::Char
                }
                Named::Builtin(Builtin::Str) if matches!(written, StatedArgs::None) => {
                    return Ok((BeforeDot::Type(Owner::Str), StatedArgs::None));
                }
                Named::Builtin(Builtin::Array) => {
                    return Ok((BeforeDot::Type(Owner::Array), written));
                }
                Named::Variant { .. } => unreachable!("a variant is a value before a dot"),
                Named::Builtin(_) if !matches!(written, StatedArgs::None) => {
                    let at = self.names.at(base);
                    return Err(self
                        .names
                        .error(SemaError::Resolve(ResolveError::NotGeneric { at })));
                }
                Named::Module(_) | Named::Builtin(_) => return Err(self.nothing_after_dot(base)),
            };
            Ok((
                BeforeDot::Type(Owner::Builtin(self.names.intern(builtin))),
                StatedArgs::None,
            ))
        }))
    }

    fn nothing_after_dot(&mut self, base: NodeId) -> Reported {
        let at = self.names.at(base);
        self.names
            .error(SemaError::Resolve(ResolveError::NothingAfterDot { at }))
    }

    /// The function `name` that the blocks of `effect`, with the arguments `written`, hold, with its
    /// generic arguments. `None` where none has the name.
    fn function_of_effect(
        &mut self,
        effect: DefId,
        written: StatedArgs,
        name: TokenId,
        node: NodeId,
    ) -> Option<Result<(DefId, ArgsId), Reported>> {
        let owner = Owner::Effect(effect);
        let symbol = self.names.symbol(name);
        if !self.names.program.methods.contains_key(&(owner, symbol)) {
            return None;
        }
        if written.first().is_some() {
            let at = self.names.at(node);
            return Some(Err(self
                .names
                .error(SemaError::Resolve(ResolveError::NotGeneric { at }))));
        }
        let found = self.method_named(owner, FieldsOwner::Def(effect), name);
        Some(found.and_then(|def| {
            let at = self.names.at_token(name);
            let args = self.method_args(def, owner, Program::NO_ARGS, at, node)?;
            Ok((def, args))
        }))
    }

    /// Whether `symbol` is a function of the type `ty` itself, `owner`, for the module being
    /// checked: one private to another module stands behind a trait's.
    fn has_own_method(&mut self, owner: Owner, ty: TyId, symbol: Symbol) -> bool {
        let own = self.names.program.methods.get(&(owner, symbol)).copied();
        own.is_some_and(|own| self.may_call(own) || self.trait_candidates(ty, symbol).is_empty())
    }

    /// Whether the module being checked may name the function `def`.
    fn may_call(&self, def: DefId) -> bool {
        let Def {
            visibility, module, ..
        } = self.names.program.defs[def];
        self.names
            .program
            .sees(self.names.module(), module, visibility)
    }

    /// The function of the type `owner`, `of` as an error names it, that is named at `name`,
    /// which the module being checked may call.
    fn method_named(
        &mut self,
        owner: Owner,
        of: FieldsOwner,
        name: TokenId,
    ) -> Result<DefId, Reported> {
        let symbol = self.names.symbol(name);
        let at = self.names.at_token(name);
        let Some(&def) = self.names.program.methods.get(&(owner, symbol)) else {
            return Err(self
                .names
                .error(SemaError::Check(CheckError::NoMethod { of, at })));
        };
        if !self.may_call(def) {
            return Err(self.names.unseen(def, at));
        }
        self.names.used(def, at);
        Ok(def)
    }

    /// `base.name(args)` where `base` is a value: a call of a method of its type, through
    /// every reference, which lends the value or takes it as the method's `self` says.
    fn method_call(
        &mut self,
        base: NodeId,
        name: TokenId,
        args: NodeList,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        if let Some(read) = self.get(base, name, args, node) {
            return read;
        }
        if let Some(read) = self.payload_field(base, name, args, node) {
            return read;
        }
        let mut receiver = self.place(base, Expect::None);
        // Each `Box` on the way is of a value whose type is the smaller, so this ends.
        let found = loop {
            let mut ty = self.ty(receiver);
            while let TyKind::Ref { pointee, .. } = self.kind(ty) {
                ty = pointee;
            }
            let ty = self.known_or_assoc(ty, base);
            if let Some(function) = self.value_function(ty, self.names.token_text(name)) {
                let value = self.through_references(receiver);
                return self.value_call(function, value, ty, args, node);
            }
            if ty == self.error {
                break Err(Reported(()));
            }
            if let Some(found) = self.method_of(ty, name, node) {
                break found;
            }
            // Its value's where a `Box` has none, and last what a field holds.
            if let Some(value) = self.box_get(receiver) {
                receiver = value;
                continue;
            }
            if let Some(callee) = self.fn_field(receiver, name) {
                let at = self.names.at_token(name);
                self.names
                    .error(SemaError::Check(CheckError::FieldCalled { at }));
                return self.call_fn(callee, base, args, node);
            }
            if self.names.token_text(name) == "field" && args.len() == 1 {
                return self.field_by_name(receiver, self.names.nth(args, 0), node);
            }
            if self.names.has_unread_bound(ty) {
                break Err(Reported(()));
            }
            let symbol = self.names.symbol(name);
            if self.is_open_assoc(ty) || self.may_have_method(ty, symbol) {
                self.not_known(ty, base);
                break Err(Reported(()));
            }
            let of = match self.kind(ty) {
                TyKind::Adt { def, .. } => FieldsOwner::Def(def),
                _ => FieldsOwner::Ty(ty),
            };
            let at = self.names.at_token(name);
            break Err(self
                .names
                .error(SemaError::Check(CheckError::NoMethod { of, at })));
        };
        let method = found.and_then(|(def, instance)| {
            if let Some(effect) = self.names.program.operation_of(def) {
                self.operation_on_reference(def, effect, name, node)?;
            }
            let signature = self.names.signature(def);
            let signature = match signature {
                Ok(signature) if signature.has_receiver => signature,
                Ok(_) => {
                    let at = self.names.at_token(name);
                    let declared = self.names.program.def_location(def);
                    self.names
                        .error(SemaError::Check(CheckError::NoReceiver { at, declared }));
                    self.forget_args(instance);
                    return Err(Reported(()));
                }
                Err(reported) => {
                    self.forget_args(instance);
                    return Err(reported);
                }
            };
            Ok((def, signature, instance))
        });
        let Ok((def, signature, instance)) = method else {
            self.arguments_alone(args);
            return self.error_expr(node);
        };
        let this = self.names.program.types.lists[signature.params][0];
        let this = self.declared(this, instance);
        let receiver = match self.kind(this) {
            // A `&` is copied to the method; a `&mut` is lent on, as anything else is lent.
            TyKind::Ref {
                mutability: Mutability::Shared,
                ..
            } if self.ty(receiver) == this => receiver,
            TyKind::Ref { mutability, .. } => {
                let place = self.through_references(receiver);
                let borrow = match mutability {
                    Mutability::Shared => Borrow::Shared,
                    Mutability::Mutable => {
                        self.changeable(place, Change::Borrow);
                        Borrow::TwoPhase
                    }
                };
                self.push(Expr::Ref { borrow, place }, this, base)
            }
            _ => {
                let value = self.through_references(receiver);
                self.taken(value)
            }
        };
        self.call_function(def, Some(receiver), instance, args, node, expect)
    }

    /// The function `name` a value of the type `ty` has, the type's own first, then a
    /// trait's, with its generic arguments: `None` where it has none.
    fn method_of(
        &mut self,
        ty: TyId,
        name: TokenId,
        node: NodeId,
    ) -> Option<Result<(DefId, ArgsId), Reported>> {
        let ty = self.resolved(ty);
        let Some(OwnerRef { owner, args }) = OwnerRef::of(ty, &mut self.names.program.types) else {
            return self.trait_method(ty, name, node);
        };
        let of = match owner {
            Owner::Adt(def) => FieldsOwner::Def(def),
            _ => FieldsOwner::Ty(ty),
        };
        let symbol = self.names.symbol(name);
        if self.has_bound_method(ty, symbol) || !self.has_own_method(owner, ty, symbol) {
            return self.trait_method(ty, name, node);
        }
        let own = self.names.program.methods.get(&(owner, symbol)).copied();
        if let Some(own) = own.filter(|&own| self.may_call(own))
            && let Some(given) = self.trait_candidates(ty, symbol).first()
        {
            let error = SemaError::Trait(TraitError::MethodOwnAndTrait {
                at: self.names.at_token(name),
                of,
                own: self.names.program.def_location(own),
                given_by: given.def,
            });
            return Some(Err(self.names.error(error)));
        }
        let at = self.names.at_token(name);
        let found = self.method_named(owner, of, name);
        Some(found.and_then(|def| Ok((def, self.method_args(def, owner, args, at, node)?))))
    }

    /// A call of the function `def`, with the generic arguments `instance`, and the
    /// arguments written, after `receiver` where it is a method called on one, where `expect`
    /// takes the result.
    pub(super) fn call_function(
        &mut self,
        def: DefId,
        receiver: Option<ExprId>,
        instance: ArgsId,
        args: NodeList,
        node: NodeId,
        expect: Expect,
    ) -> ExprId {
        let signature = self.names.signature(def);
        if self.names.program.is_destructor(def) {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Check(CheckError::DestroyCalled { at }));
        }
        if let Ok(Signature {
            safety: Safety::Unsafe,
            ..
        }) = signature
            && self.walk.unsafe_depth == 0
        {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Check(CheckError::UnsafeCall { at }));
        }
        let intrinsic = self.names.program.intrinsics.get(&def);
        if matches!(intrinsic, Some(Ok(Intrinsic::NotImplemented))) {
            let (kind, at) = (WarningKind::NotImplemented, self.names.at(node));
            self.names.program.warn(Warning { kind, at });
        }
        // A method's `self` is no argument that is written.
        let first = u32::from(receiver.is_some());
        let param_count = signature.map_or(args.len(), |signature| {
            self.names.program.written_count(signature) - first
        });
        let arity = signature.map_or(Arity::Fixed, |signature| signature.arity);
        let is_counted = match arity {
            Arity::Fixed => args.len() == param_count,
            Arity::Variadic => args.len() >= param_count,
        };
        if !is_counted {
            let at = self.names.at(node);
            self.names.error(match arity {
                Arity::Fixed => SemaError::Check(CheckError::ArgumentCount {
                    expected: param_count,
                    found: args.len(),
                    at,
                }),
                Arity::Variadic => SemaError::Check(CheckError::ArgumentCountLeast {
                    least: param_count,
                    found: args.len(),
                    at,
                }),
            });
        }
        // What is reported says why nothing states an argument.
        if signature.is_err() || !is_counted {
            self.forget_args(instance);
        }
        let boxed = match signature {
            Ok(signature) => self.boxed_fn(signature.ret, instance, expect),
            Err(Reported(())) => None,
        };
        let called = match (signature, expect.ty()) {
            (Ok(signature), Some(expected)) => {
                let ty = self.declared(signature.ret, instance);
                Some(Called { ty, expected })
            }
            _ => None,
        };
        let around = mem::replace(&mut self.walk.called, called);
        let mark = self.walk.stack.len();
        self.walk.stack.extend(receiver);
        for nth in 0..args.len() {
            let mut arg = self.names.nth(args, nth);
            let mut param = signature.ok().and_then(|signature| {
                let params = &self.names.program.types.lists[signature.params];
                let param = params.get(index::to_usize(nth + first)).copied();
                param.filter(|_| nth < param_count)
            });
            if let Node::Labeled { value, .. } = self.names.node(arg) {
                let at = self.names.at(arg);
                self.names
                    .error(SemaError::Check(CheckError::LabeledArgument { at }));
                (arg, param) = (value, None);
            }
            let expect = match (param, arity) {
                (Some(param), _) => {
                    let ty = self.declared(param, instance);
                    match boxed {
                        Some((of, fn_ty)) if self.resolved(ty) == of => Expect::Boxed { ty, fn_ty },
                        _ => Expect::Type(ty),
                    }
                }
                // Past `...` an argument states its own type, held to the few a variadic
                // function takes once every type is known.
                (None, Arity::Variadic) => Expect::None,
                (None, Arity::Fixed) => Expect::Type(self.error),
            };
            let arg = self.argument(arg, expect);
            self.walk.stack.push(arg);
        }
        self.walk.called = around;
        if let Ok(signature) = signature
            && signature.effects != Program::NO_EFFECTS
        {
            self.pass_effects(def, signature.effects, instance, param_count + first, node);
        }
        let args = self.take_list(mark);
        let ty = match signature {
            Ok(signature) => self.declared(signature.ret, instance),
            Err(Reported(())) => self.error,
        };
        self.oblige(def, instance, node);
        let call = Expr::Call {
            callee: def,
            generics: instance,
            args,
        };
        self.push(call, ty, node)
    }

    /// Where the declared result `ret` of a call is a `Box` of a type no argument states yet,
    /// and `expect` takes a `Box` of a `fn`: that type, and the `fn`.
    fn boxed_fn(&mut self, ret: TyId, instance: ArgsId, expect: Expect) -> Option<(TyId, FnTy)> {
        let expected = self.resolved(expect.ty()?);
        let TyKind::Fn(fn_ty) = self.kind(self.boxed(expected)?) else {
            return None;
        };
        let ret = self.declared(ret, instance);
        let ret = self.resolved(ret);
        let of = self.boxed(ret)?;
        let of = self.resolved(of);
        matches!(self.kind(of), TyKind::Infer(_)).then_some((of, fn_ty))
    }

    /// Reports the arguments of a call of `.drop()` or `.move()`, which takes none.
    fn no_arguments(&mut self, args: NodeList, node: NodeId) {
        if !args.is_empty() {
            let at = self.names.at(node);
            self.names
                .error(SemaError::Check(CheckError::ArgumentCount {
                    expected: 0,
                    found: args.len(),
                    at,
                }));
        }
    }

    /// `value.drop()`: a place ends whatever its type, and a value in no place as it is. A
    /// must-close value ends by being closed alone.
    pub(super) fn drop(&mut self, value: NodeId, args: NodeList, node: NodeId) -> ExprId {
        self.no_arguments(args, node);
        let value = self.place(value, Expect::None);
        let ty = self.ty(value);
        // One that may not is reported, and ends all the same.
        let _is_allowed = self.allowed(ty, self.names.at(node), Use::Dropped);
        let value = match self.reach(value) {
            Some(reach) => self.ended(value, reach),
            None => value,
        };
        self.push(Expr::Drop(value), self.unit, node)
    }

    /// `place.move()`: the place ends whatever its type, and a value in no place is given
    /// away as it is, with no `.move()`.
    fn move_(&mut self, base: NodeId, args: NodeList, node: NodeId) -> ExprId {
        self.no_arguments(args, node);
        let place = self.place(base, Expect::None);
        if self.ty(place) == self.error {
            return self.error_expr(node);
        }
        let Some(reach) = self.reach(place) else {
            let at = self.names.at(base);
            self.names
                .error(SemaError::Place(PlaceError::MoveOfValue { at }));
            return self.error_expr(node);
        };
        self.ended(place, reach)
    }

    /// A place that `.move()` or `.drop()` ends, moved out of: one behind a reference is
    /// not the body's to end.
    fn ended(&mut self, place: ExprId, reach: Reach) -> ExprId {
        let (ty, node) = (self.ty(place), self.node(place));
        match reach {
            Reach::Owned => self.push(Expr::Move(place), ty, node),
            Reach::Borrowed(_) | Reach::Indexed | Reach::Captured(..) | Reach::Guarded(_) => {
                let at = self.names.at(node);
                self.names.error(match reach {
                    Reach::Indexed => SemaError::Place(PlaceError::EndOfIndex { at }),
                    Reach::Captured(binding, why) => self.out_of_capture(binding, why, at),
                    Reach::Guarded(binding) => self.taken_in_guard(binding, at),
                    Reach::Borrowed(through) => {
                        SemaError::Place(PlaceError::EndBehindReference { through, at })
                    }
                    Reach::Owned => unreachable!("matched above"),
                });
                self.body.tys[place] = self.error;
                place
            }
        }
    }
}
