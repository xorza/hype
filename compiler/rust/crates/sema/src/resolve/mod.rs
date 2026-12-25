use alloc::string::String;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use collections::{BitSet, IndexMap, index};
use source::{FileId, Location, Span};
use syntax::{Function, Node, NodeId, NodeList, TokenId, TokenKind, Visibility};

use crate::hir::BindingId;
use crate::program::Program;
use crate::program::audience::Audience;
use crate::program::builtin::Builtin;
use crate::program::condition::{ConditionId, Conditions};
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::SemaError;
use crate::program::error::effect_error::{EffectBlockWhy, EffectError};
use crate::program::error::lang_error::{LangError, LangUse};
use crate::program::error::pattern_error::PatternError;
use crate::program::error::resolve_error::{ArgOf, Expected, ResolveError};
use crate::program::error::trait_error::TraitError;
use crate::program::field::Field;
use crate::program::generic_param::{ExactParam, GenericKind, GenericParam};
use crate::program::impl_block::{ImplBlock, ImplId, ImplMark, ImplOf, Owner, OwnerRef};
use crate::program::instance::Instance;
use crate::program::lazy::Lazy;
use crate::program::module::{Entity, ModuleId};
use crate::program::package::Symbol;
use crate::program::reflected::{FieldsIn, Reflected};
use crate::program::reported::Reported;
use crate::program::trait_ref::BoundsOf;
use crate::program::ty::{Arg, ArgsId, Closing, Marks, ParamTy, Sizing, TupleField, TyId, TyKind};
use crate::program::variant::Variant;
use crate::value::{Value, ValueId};

mod adts;
mod borrowed_from;
pub(crate) mod collect;
mod conditions;
mod derived;
pub(crate) mod dyn_types;
mod effect_uses;
mod generics;
mod impl_constant;
mod imports;
mod lang;
mod markers;
pub(crate) mod reflection;
mod signatures;
mod traits;
pub(crate) mod type_names;
mod types;

/// The program as one module sees it: what each name written in the module's file stands
/// for, and what each declaration it reaches states.
pub(crate) struct Resolver<'p> {
    pub(crate) program: &'p mut Program,
    module: ModuleId,
    /// The module's file.
    pub(crate) file: FileId,
    /// What `Self` stands for, where an item of an `impl` block or of a trait is being read.
    pub(crate) self_of: Option<Result<SelfOf, Reported>>,
    /// What states the bounds that hold where a type is being read, where anything does: the item,
    /// or the `impl` block whose header it is.
    reading: Option<BoundsOf>,
    /// The bounds that hold where the item is being read, a run of the program's
    /// `predicates`.
    env: Range<u32>,
    /// The names of a path being read.
    path: Vec<Symbol>,
    path_tokens: Vec<TokenId>,
    /// The types of a list being read.
    tys: Vec<TyId>,
    /// The fields of a struct or an enum being read.
    fields: Vec<Field>,
    /// The variants of an enum being read.
    variants: Vec<Variant>,
    /// The fields of a tuple type being read.
    tuple_fields: Vec<TupleField>,
    /// The generic parameters whose names a type written here may name: a run of the
    /// program's.
    generic_scope: Range<u32>,
    /// What holds in every build that has what is being read: an item under a condition is named
    /// where this implies it.
    pub(crate) known: ConditionId,
    /// While the header of an `impl` block is read, the condition of each item it names: the block
    /// is there where they are.
    gathered: Option<ConditionId>,
    /// What those parameters stand for in the body of one instance, where one is being read: a
    /// type written there is read by its parameters, and then has these put in.
    instance_args: Option<ArgsId>,
    /// Where a type a `comptime for` gives is written in the member of a derived struct whose
    /// regions are being found: each stands as a parameter past the struct's own.
    given: Option<Vec<NodeId>>,
    /// How many types read so far what is reflected gave.
    reflected_ty_count: u32,
    /// The arguments of the types being read, the innermost last.
    args: Vec<Arg>,
    /// The parameters whose default is being read, the innermost last: one that is again is
    /// in a circle.
    defaults_open: Vec<(DefId, u32)>,
    /// The arguments of type parameters written before every struct and enum is known
    /// must-close or not, which wait for it: none once [`structs`](Self::structs) knows.
    marked_args: Option<Vec<MarkedArg>>,
    /// The structs and enums with parameters whose bounds are still to be read.
    unread_types: BitSet<Def>,
    /// The parameters marked `@exact`, from where they are read to where [`structs`](Self::structs)
    /// takes them.
    exact_params: Vec<ExactParam>,
    /// What each name a body declares stands for where the body is being read, `None` past the
    /// block it is declared in: so a type written in a body sees it, as its expressions do.
    visible: IndexMap<Symbol, Option<Local>>,
    /// What each declaration of an open block hid, to put back at the block's end.
    hidden: Vec<(Symbol, Option<Local>)>,
}

/// What a name a body declares stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Local {
    /// A `let`, a `mut`, a parameter or a pattern's: a value the program computes as it runs.
    Binding(BindingId),
    /// A `comptime` binding: a value known when the program is compiled.
    Comptime(DefId),
    /// A binding of the body around a comptime value, which the value cannot read: it is
    /// computed before the body runs.
    Outer,
    /// The `a` of the pattern `v(a)`: all that the variant `of` holds, no value of its own.
    /// `first` and those after it are the bindings of its fields, in their order.
    Payload { of: FieldsIn, first: BindingId },
    /// The name of a `comptime for`, or a `comptime` binding of a type, a field or another
    /// thing a type is asked of.
    Reflected(Reflected),
}

/// A type argument, `ty`, of what `of` says, held to `marks`: with no `@must_close` it is no
/// must-close type, and with no `@unsized` none of no size it states.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MarkedArg {
    pub(crate) ty: TyId,
    pub(crate) of: ArgOf,
    pub(crate) marks: Marks,
    /// Where the argument is written, the type that takes it by default, or the item an
    /// expression names, whose argument is inferred.
    pub(crate) at: Location,
}

impl MarkedArg {
    /// What is wrong with the argument, where anything is.
    fn error(self, program: &Program) -> Option<SemaError> {
        let Self { ty, of, marks, at } = self;
        if marks.sizing == Sizing::Sized && program.is_unsized(ty) {
            return Some(SemaError::Resolve(ResolveError::UnsizedArg { ty, of, at }));
        }
        (marks.closing == Closing::Dropped && program.is_must_close(ty)).then_some(
            SemaError::Resolve(ResolveError::MustCloseArg { ty, of, at }),
        )
    }
}

/// What `Self` stands for in an item of an `impl` block or of a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelfOf {
    /// The type of a block of its functions, or of a field's default.
    Type(OwnerRef),
    /// The type of an impl of a trait.
    Impl(TyId),
    /// A trait's first parameter: the type that implements it.
    Trait,
}

/// What a name stands for where no binding of a body has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Named {
    Module(ModuleId),
    Def(DefId),
    /// `Some`, `None`, `Ok` or `Err`: the variant at `variant` of the library's enum `def`.
    Variant {
        def: DefId,
        variant: u32,
    },
    /// A name the language declares, but the library's items, which are named as a `Def` or a
    /// `Variant`.
    Builtin(Builtin),
}

impl From<Entity> for Named {
    fn from(entity: Entity) -> Self {
        match entity {
            Entity::Module(module) => Self::Module(module),
            Entity::Def(def) => Self::Def(def),
        }
    }
}

/// What a list of generic parameters is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParamsOf {
    /// A struct or an enum: its last type parameters may have a default, and each may be `@exact`.
    Adt,
    /// A function, a trait or an `impl` block. None has a default, as an argument left out of an
    /// expression is inferred, and none is `@exact`, as each has no fields.
    Other,
}

/// What a name written stands for: the kind a place takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    Trait,
    Effect,
    /// What an `impl` gives a type, or a `dyn` is of.
    Either,
}

/// What a written type stands behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Behind {
    /// Nothing: the value is held where the type is written.
    Nothing,
    /// A `&`: the type is what it refers to.
    Shared,
    /// A `&mut` or a pointer.
    Address,
    /// The parameter it is an argument of, or the block it is the type of, whose mark says
    /// what it may be.
    Mark,
}

/// Where the walk over the structs and enums is with one of them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    Unseen,
    /// On the path from the struct the walk started at.
    Open,
    Done,
}

impl<'p> Resolver<'p> {
    pub(crate) fn new(program: &'p mut Program, module: ModuleId) -> Self {
        let file = program.modules[module].file;
        let program_structs_read = program.are_structs_read;
        Self {
            program,
            module,
            file,
            self_of: None,
            reading: None,
            unread_types: BitSet::new(0),
            env: 0..0,
            path: Vec::new(),
            path_tokens: Vec::new(),
            tys: Vec::new(),
            fields: Vec::new(),
            variants: Vec::new(),
            tuple_fields: Vec::new(),
            generic_scope: 0..0,
            known: Conditions::ALWAYS,
            gathered: None,
            instance_args: None,
            given: None,
            reflected_ty_count: 0,
            args: Vec::new(),
            defaults_open: Vec::new(),
            marked_args: (!program_structs_read).then(Vec::new),
            exact_params: Vec::new(),
            visible: IndexMap::new(),
            hidden: Vec::new(),
        }
    }

    /// What a name a body declares stands for where the body is being read, if one does.
    pub(crate) fn local(&self, name: Symbol) -> Option<Local> {
        *self.visible.get(&name)?
    }

    /// Declares `name` for `local`: it hides what has the name until the block it is in
    /// ends.
    pub(crate) fn declare_local(&mut self, name: Symbol, local: Local) {
        let before = self.visible.insert(name, Some(local));
        self.hidden.push((name, before.flatten()));
    }

    /// The names declared where the body being read is, as a comptime value of it sees
    /// them, written to `out`: its bindings as ones it cannot read.
    pub(crate) fn outer_scope(&self, out: &mut Vec<(Symbol, Local)>) {
        out.clear();
        out.extend(self.hidden.iter().map(|&(name, _)| {
            let local = self.local(name).expect("a name declared is visible");
            let local = match local {
                Local::Binding(_) | Local::Payload { .. } | Local::Outer => Local::Outer,
                Local::Comptime(_) | Local::Reflected(_) => local,
            };
            (name, local)
        }));
    }

    /// Where the names declared from here on start: what [`leave`](Self::leave) takes.
    pub(crate) const fn locals_mark(&self) -> usize {
        self.hidden.len()
    }

    /// Ends the blocks opened since the names declared were `mark` many.
    pub(crate) fn leave(&mut self, mark: usize) {
        while self.hidden.len() > mark {
            let (name, before) = self.hidden.pop().expect("longer than the mark");
            self.visible.insert(name, before);
        }
    }

    /// Moves to another module, outside every `impl` block and every generic definition of
    /// it.
    pub(crate) fn enter(&mut self, module: ModuleId) {
        self.module = module;
        self.file = self.program.modules[module].file;
        self.self_of = None;
        self.reading = None;
        self.env = 0..0;
        self.generic_scope = 0..0;
        self.instance_args = None;
        self.known = self.program.conditions.of_module(module);
    }

    /// Moves to the module of `def`, where what holds with `def` is known.
    pub(crate) fn enter_item(&mut self, def: DefId) {
        self.enter(self.program.defs[def].module);
        self.known = self.program.condition_of(def);
    }

    /// Moves to an item: its module, and the `impl` block or the trait it is in.
    pub(crate) fn enter_function(&mut self, def: DefId) {
        self.enter_item(def);
        self.self_of = match self.program.defs[def].parent {
            Parent::Module => None,
            Parent::Impl(block) => self.block_self(block),
            Parent::Trait(_) => Some(Ok(SelfOf::Trait)),
            // Read below, in the scope of the struct's parameters.
            Parent::Struct(_) => None,
            Parent::Body(_) => unreachable!("a closure is checked with its body"),
        };
        self.reading = Some(BoundsOf::Def(def));
        // The body of one instance names the parameters of its function.
        let declared = match self.program.specialized(def) {
            Some(Instance { def, args }) => {
                self.instance_args = Some(args);
                def
            }
            None => def,
        };
        self.env = self.program.bounds[declared].clone();
        self.generic_scope = self.program.generics[declared].clone();
        if let Parent::Struct(owner) = self.program.defs[def].parent {
            let args = self.own_args(owner).ok_or(Reported(()));
            let owner = Owner::Adt(owner);
            self.self_of = Some(args.map(|args| SelfOf::Type(OwnerRef { owner, args })));
        }
    }

    /// `ty`, written in the parameters of the scope, with what each stands for in the instance
    /// being read put in, where one is.
    pub(crate) fn in_instance(&mut self, ty: TyId) -> TyId {
        match self.instance_args {
            Some(args) => self.program.subst(ty, args),
            None => ty,
        }
    }

    /// Generic arguments, as [`in_instance`](Self::in_instance) gives a type.
    pub(crate) fn args_in_instance(&mut self, inner: ArgsId) -> ArgsId {
        match self.instance_args {
            Some(args) => self.program.subst_args(inner, args),
            None => inner,
        }
    }

    /// A value of a type's argument, as [`in_instance`](Self::in_instance) gives a type.
    fn value_in_instance(&self, value: ValueId) -> ValueId {
        match self.instance_args {
            Some(args) => self.program.subst_value(value, args),
            None => value,
        }
    }

    /// Whether the body of one instance is being read.
    pub(crate) const fn is_in_instance(&self) -> bool {
        self.instance_args.is_some()
    }

    /// The bounds that hold where the item is being read, a run of the program's
    /// `predicates`.
    pub(crate) fn env(&self) -> Range<u32> {
        self.env.clone()
    }

    /// What the item being read is declared in.
    pub(crate) fn current_parent(&self) -> Option<Parent> {
        match self.reading {
            Some(BoundsOf::Def(def)) => Some(self.program.defs[def].parent),
            Some(BoundsOf::Impl(_)) | None => None,
        }
    }

    /// What `Self` stands for in the `impl` block `block`, whose type is read: nothing in one of an
    /// effect.
    fn block_self(&self, block: ImplId) -> Option<Result<SelfOf, Reported>> {
        match self.program.impls[block].of {
            ImplOf::Type {
                target:
                    Lazy::Done(Ok(OwnerRef {
                        owner: Owner::Effect(_),
                        ..
                    })),
                ..
            } => None,
            ImplOf::Type {
                target: Lazy::Done(target),
                ..
            } => Some(target.map(SelfOf::Type)),
            ImplOf::Trait {
                header: Lazy::Done(header),
                ..
            } => Some(header.map(|header| SelfOf::Impl(self.program.self_arg(header)))),
            ImplOf::Type { .. } | ImplOf::Trait { .. } => {
                unreachable!("an item is read after every block's type")
            }
        }
    }

    /// The type `Self` is: the type of a block, as its header writes it, or a trait's first
    /// parameter.
    pub(crate) fn self_of_ty(&mut self, of: SelfOf) -> TyId {
        match of {
            SelfOf::Type(target) => target.ty(&mut self.program.types),
            SelfOf::Impl(ty) => ty,
            SelfOf::Trait => match self.param_arg(0) {
                Ok(Arg::Ty(ty)) => ty,
                _ => unreachable!("a trait's first parameter is its type, `Self`"),
            },
        }
    }

    /// The generic arguments of the struct or enum that `token` names, where it is `Self`.
    fn args_of_self(&mut self, token: TokenId) -> Option<ArgsId> {
        if Builtin::from_name(self.token_text(token)) != Some(Builtin::SelfType) {
            return None;
        }
        let ty = self.self_of_ty(self.self_of?.ok()?);
        let ty = self.in_instance(ty);
        match self.program.types[ty] {
            TyKind::Adt { args, .. } => Some(args),
            _ => None,
        }
    }

    /// Moves into a struct or an enum, to read its fields in the scope of its parameters.
    fn enter_adt(&mut self, def: DefId) {
        self.enter_item(def);
        self.reading = Some(BoundsOf::Def(def));
        self.env = self.program.bounds[def].clone();
        self.generic_scope = self.program.generics[def].clone();
    }

    /// Reads something declared elsewhere, by `read`, which moves there, and comes back. It sees no
    /// name that a body being read here declares.
    fn away<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        let (known, gathered) = (self.known, self.gathered.take());
        let (module, self_of, reading, env, scope, instance_args) = (
            self.module,
            self.self_of,
            self.reading,
            self.env.clone(),
            self.generic_scope.clone(),
            self.instance_args,
        );
        let (visible, hidden) = (mem::take(&mut self.visible), mem::take(&mut self.hidden));
        let result = read(self);
        self.visible = visible;
        self.hidden = hidden;
        self.enter(module);
        self.self_of = self_of;
        self.reading = reading;
        self.env = env;
        self.generic_scope = scope;
        self.instance_args = instance_args;
        self.known = known;
        self.gathered = gathered;
        result
    }

    /// The generic parameter named `name` in the scope here, by its position in the run of
    /// its definition.
    pub(crate) fn generic_named(&self, name: Symbol) -> Option<(u32, GenericParam)> {
        let run =
            index::to_usize(self.generic_scope.start)..index::to_usize(self.generic_scope.end);
        let params = &self.program.generic_params[run];
        let nth = params.iter().position(|param| param.name == name)?;
        Some((index::from_usize(nth), params[nth]))
    }

    /// A generic parameter of the scope here as its definition's argument for itself: a
    /// type parameter as its type, a value parameter as its value.
    pub(crate) fn param_arg(&mut self, nth: u32) -> Result<Arg, Reported> {
        let param = self.program.generic_params[index::to_usize(self.generic_scope.start + nth)];
        Ok(match param.kind {
            GenericKind::Ty { marks, .. } => Arg::Ty(self.intern(TyKind::Param(ParamTy {
                index: nth,
                name: param.name,
                marks,
            }))),
            GenericKind::Value(ty) => {
                let value = Value::Param {
                    index: nth,
                    name: param.name,
                    ty: ty?,
                };
                Arg::Value(self.program.types.values.intern(value))
            }
        })
    }

    /// The value parameter at the position `nth` of the scope here, as a body names it.
    pub(crate) fn param_value(&mut self, nth: u32) -> ValueId {
        let Ok(Arg::Value(value)) = self.param_arg(nth) else {
            unreachable!("a value parameter of a type is a value");
        };
        match self.instance_args {
            Some(args) => self.program.subst_value(value, args),
            None => value,
        }
    }

    pub(crate) const fn module(&self) -> ModuleId {
        self.module
    }

    pub(crate) fn node(&self, node: NodeId) -> Node {
        self.program.asts[self.file].node(node)
    }

    pub(crate) fn function(&self, node: NodeId) -> Function {
        self.program.asts[self.file].function(node)
    }

    /// Pushes to `out` the nodes right under `node`.
    pub(crate) fn children(&self, node: NodeId, out: &mut Vec<NodeId>) {
        self.program.asts[self.file].children(node, out);
    }

    /// The `nth` node of a list, which has one: a list is read by position, as holding it
    /// would hold the program.
    pub(crate) fn nth(&self, list: NodeList, nth: u32) -> NodeId {
        self.program.asts[self.file].list(list)[index::to_usize(nth)]
    }

    pub(crate) fn first_token(&self, node: NodeId) -> TokenId {
        self.program.asts[self.file].token_range(node).0
    }

    pub(crate) fn last_token(&self, node: NodeId) -> TokenId {
        self.program.asts[self.file].token_range(node).1
    }

    /// The token after `token`, which is of `kind`: the word after an expression, as `else`,
    /// which the parser takes on its line alone.
    pub(crate) fn token_after(&self, token: TokenId, kind: TokenKind) -> TokenId {
        let next = TokenId::new(token.index() + 1);
        debug_assert_eq!(self.program.asts[self.file].tokens().get(next).kind, kind);
        next
    }

    /// The first token of `kind` in `node`, which holds one: a word before a function's `fn`.
    pub(crate) fn token_of(&self, node: NodeId, kind: TokenKind) -> TokenId {
        let ast = &self.program.asts[self.file];
        let (first, last) = ast.token_range(node);
        (first.index()..=last.index())
            .map(TokenId::new)
            .find(|&token| ast.tokens().get(token).kind == kind)
            .expect("the node holds a token of the kind")
    }

    pub(crate) fn token_text(&self, token: TokenId) -> &str {
        let text = self.program.files[self.file].text();
        self.program.asts[self.file].tokens().text(text, token)
    }

    /// Appends the text the piece of a string at `token` stands for.
    pub(crate) fn push_text(&self, token: TokenId, out: &mut String) {
        let text = self.program.files[self.file].text();
        let tokens = self.program.asts[self.file].tokens();
        tokens.push_text(text, token, out);
    }

    pub(crate) fn symbol(&mut self, token: TokenId) -> Symbol {
        let text = self.program.files[self.file].text();
        let name = self.program.asts[self.file].tokens().text(text, token);
        self.program.symbols.intern(name)
    }

    /// What the source writes at `node`, as the name of what has none of its own.
    pub(crate) fn node_symbol(&mut self, node: NodeId) -> Symbol {
        let span = self.at(node).span;
        let text = self.program.files[self.file].text();
        let span = index::to_usize(span.start())..index::to_usize(span.end());
        self.program.symbols.intern(&text[span])
    }

    /// The name of the parameter at a position of the function `def`, as its declaration writes it.
    pub(crate) fn param_name(&mut self, def: DefId, nth: u32) -> Symbol {
        self.away(|resolver| {
            resolver.enter_item(def);
            let node = resolver.program.defs[def].node;
            let param = resolver.nth(resolver.function(node).params, nth);
            let Node::Param { name, .. } = resolver.node(param) else {
                unreachable!("a tree with no error holds whole parameters");
            };
            resolver.symbol(name)
        })
    }

    pub(crate) fn at(&self, node: NodeId) -> Location {
        self.program.node_location(self.file, node)
    }

    /// Where a list written with no brackets stands: from its first node to its last.
    pub(crate) fn at_run(&self, first: NodeId, last: NodeId) -> Location {
        let (first, last) = (self.at(first), self.at(last));
        Location {
            file: first.file,
            span: Span::new(first.span.start(), last.span.end()),
        }
    }

    pub(crate) fn at_token(&self, token: TokenId) -> Location {
        self.program.token_location(self.file, token)
    }

    pub(crate) fn error(&mut self, error: SemaError) -> Reported {
        self.program.errors.push(error);
        Reported(())
    }

    /// Reports that `what` belongs where `node` stands.
    pub(crate) fn expected(&mut self, what: Expected, node: NodeId) -> Reported {
        let at = self.at(node);
        self.error(SemaError::Resolve(ResolveError::Expected { what, at }))
    }

    pub(crate) fn intern(&mut self, ty: TyKind) -> TyId {
        self.program.types.intern(ty)
    }

    /// Reports a name the language declares, written at `token` to declare something.
    pub(crate) fn declarable(&mut self, token: TokenId) -> Result<(), Reported> {
        if Builtin::from_name(self.token_text(token)).is_none() {
            return Ok(());
        }
        let at = self.at_token(token);
        Err(self.error(SemaError::Resolve(ResolveError::ReservedName { at })))
    }

    /// Where the module declares `name`, as an item or by a `use`.
    pub(crate) fn declared(&self, name: Symbol) -> Option<Location> {
        let module = &self.program.modules[self.module];
        if let Some(&def) = module.items.get(&name) {
            return Some(self.program.def_location(def));
        }
        let import = module.imports.get(&name)?;
        Some(self.at_token(import.name))
    }

    /// The item that `name` stands for in the module, by an item or by a `use`.
    pub(super) fn item_known(&self, name: Symbol) -> Option<DefId> {
        let module = &self.program.modules[self.module];
        if let Some(&def) = module.items.get(&name) {
            return Some(def);
        }
        match module.imports.get(&name)?.target {
            Ok(Entity::Def(def)) => Some(def),
            _ => None,
        }
    }

    /// Whether what is written at `node` names an effect.
    pub(super) fn is_effect_named(&mut self, node: NodeId) -> bool {
        let path = match self.node(node) {
            Node::Bracket { base, .. } => base,
            _ => node,
        };
        if self.node(path) != Node::Name {
            return false;
        }
        let name = self.symbol(self.first_token(path));
        self.item_known(name)
            .is_some_and(|def| self.program.is_effect(def))
    }

    /// Where the constant that the name `name` stands for here is declared: a `comptime` binding of
    /// a value, of a body or of a module, or a `comptime` parameter.
    fn constant(&self, name: Symbol) -> Option<Location> {
        if let Some(local) = self.local(name) {
            return match local {
                Local::Comptime(def) => Some(self.program.def_location(def)),
                _ => None,
            };
        }
        if let Some((_, param)) = self.generic_named(name) {
            return matches!(param.kind, GenericKind::Value(_)).then(|| self.at(param.node));
        }
        let def = self.item_known(name)?;
        let is_value = self.program.defs[def].kind == DefKind::Comptime;
        is_value.then(|| self.program.def_location(def))
    }

    /// Whether the name at `token`, which a pattern would bind, is a constant's, which is reported: a
    /// reader takes it for a test against the value, and it would match anything.
    pub(crate) fn is_constant_refused(&mut self, token: TokenId) -> bool {
        let name = self.symbol(token);
        let Some(declared) = self.constant(name) else {
            return false;
        };
        let at = self.at_token(token);
        self.error(SemaError::Pattern(PatternError::ConstantInPattern {
            at,
            declared,
        }));
        true
    }

    /// What the name at `token` stands for in the module, which uses it.
    pub(crate) fn name(&mut self, token: TokenId) -> Result<Named, Reported> {
        let named = self.stands_for(token)?;
        let at = self.at_token(token);
        match named {
            // `Self` is another name of what it is written in.
            Named::Def(_)
                if Builtin::from_name(self.token_text(token)) == Some(Builtin::SelfType) => {}
            Named::Def(def) => self.used(def, at),
            Named::Variant { def, variant } => self.used_variant(def, variant, at),
            Named::Module(_) | Named::Builtin(_) => {}
        }
        Ok(named)
    }

    /// [`name`](Self::name) where no variant stands, as for a type, a trait or a module:
    /// `Some` stays the language's name, with its enum not read, as a field of that enum may be
    /// what names it.
    pub(super) fn name_of_item(&mut self, token: TokenId) -> Result<Named, Reported> {
        match Builtin::from_name(self.token_text(token)) {
            Some(builtin @ Builtin::LangVariant(_)) => Ok(Named::Builtin(builtin)),
            _ => self.name(token),
        }
    }

    /// Tells that the item `def` is named at `at`: where it is deprecated, and where it may not
    /// be there.
    pub(crate) fn used(&mut self, def: DefId, at: Location) {
        let Def { node, name, .. } = self.program.defs[def];
        self.program.note_use(def, node, name, at);
        let needed = self.program.condition_of(def);
        if let Some(gathered) = self.gathered {
            self.gathered = Some(self.program.conditions.and(gathered, needed));
        } else if !self.program.conditions.implies(self.known, needed) {
            let declared = self.program.def_location(def);
            self.error(SemaError::Resolve(ResolveError::NotKnownThere {
                at,
                declared,
                needed,
            }));
        }
    }

    /// Reads the header of the `impl` block `block` by `read`: the block is there where its own
    /// condition holds and all its header names is.
    fn gathering<T>(&mut self, block: ImplId, read: impl FnOnce(&mut Self) -> T) -> T {
        self.reading = Some(BoundsOf::Impl(block));
        self.gathered = Some(self.program.condition_of_impl(block));
        let result = read(self);
        let gathered = self.gathered.take().expect("set above");
        self.program.conditions.set_impl(block, gathered);
        result
    }

    /// Whether the header of an `impl` block is being read, before the bounds of its parameters are.
    pub(crate) const fn is_in_header(&self) -> bool {
        self.gathered.is_some()
    }

    /// Tells that the variant at `variant` of the enum `def`, whose variants are read, is named
    /// at `at`, where it is deprecated.
    pub(crate) fn used_variant(&mut self, def: DefId, variant: u32, at: Location) {
        let Variant { node, name, .. } = self.program.variants(def)[index::to_usize(variant)];
        self.program.note_use(def, node, name, at);
    }

    /// What the name at `token` stands for in the module.
    fn stands_for(&mut self, token: TokenId) -> Result<Named, Reported> {
        let name = self.symbol(token);
        let module = &self.program.modules[self.module];
        if let Some(&def) = module.items.get(&name) {
            return Ok(Named::Def(def));
        }
        if let Some(import) = module.imports.get(&name) {
            return import.target.map(Named::from);
        }
        let at = self.at_token(token);
        match Builtin::from_name(self.token_text(token)) {
            Some(Builtin::SelfType) => match self.self_of {
                Some(Ok(of)) => {
                    let ty = self.self_of_ty(of);
                    let ty = self.in_instance(ty);
                    match self.program.types[ty] {
                        TyKind::Adt { def, .. } => Ok(Named::Def(def)),
                        // A built-in type's functions are named through the type, and a
                        // trait's through a value.
                        _ => {
                            Err(self
                                .error(SemaError::Resolve(ResolveError::SelfOfNoAdt { ty, at })))
                        }
                    }
                }
                Some(Err(reported)) => Err(reported),
                None if let Some(Parent::Impl(_)) = self.current_parent() => {
                    let why = EffectBlockWhy::SelfName;
                    Err(self.error(SemaError::Effect(EffectError::EffectBlock { why, at })))
                }
                None => Err(self.error(SemaError::Resolve(ResolveError::SelfOutsideImpl { at }))),
            },
            Some(Builtin::Lang(item)) => self.lang_def(item, LangUse::Name, at).map(Named::Def),
            Some(Builtin::LangVariant(item)) => {
                let def = self.lang_def(item, LangUse::Name, at)?;
                self.enum_variants(def)?;
                // A lang enum of another shape is reported.
                let variant = self.program.variant_indices.get(&(def, name));
                variant
                    .map(|&variant| Named::Variant { def, variant })
                    .ok_or(Reported(()))
            }
            Some(builtin) => Ok(Named::Builtin(builtin)),
            None => Err(self.error(SemaError::Resolve(ResolveError::Unresolved { at }))),
        }
    }

    /// The item of `module` named at `token`, which this module may name, and uses.
    pub(crate) fn member(&mut self, module: ModuleId, token: TokenId) -> Result<DefId, Reported> {
        let def = self.item_of(module, token)?;
        let at = self.at_token(token);
        self.used(def, at);
        Ok(def)
    }

    /// The item of `module` named at `token`, which this module may name.
    fn item_of(&mut self, module: ModuleId, token: TokenId) -> Result<DefId, Reported> {
        let name = self.symbol(token);
        let at = self.at_token(token);
        let Some(&def) = self.program.modules[module].items.get(&name) else {
            return Err(self.error(SemaError::Resolve(ResolveError::Unresolved { at })));
        };
        if !self
            .program
            .sees(self.module, module, self.program.defs[def].visibility)
        {
            return Err(self.unseen(def, at));
        }
        Ok(def)
    }

    /// The module the expression before a dot names, in a type.
    fn module_at(&mut self, node: NodeId) -> Result<ModuleId, Reported> {
        let Node::Name = self.node(node) else {
            let at = self.at(node);
            return Err(self.error(SemaError::Resolve(ResolveError::NoModule { at })));
        };
        match self.name_of_item(self.first_token(node))? {
            Named::Module(module) => Ok(module),
            Named::Def(_) | Named::Variant { .. } | Named::Builtin(_) => {
                let at = self.at(node);
                Err(self.error(SemaError::Resolve(ResolveError::NoModule { at })))
            }
        }
    }

    /// Reports that `def`, named at `at`, is not seen there.
    pub(crate) fn unseen(&mut self, def: DefId, at: Location) -> Reported {
        let declared = self.program.def_location(def);
        let seen = self.program.audience_of(def);
        self.error(SemaError::Resolve(ResolveError::Unseen {
            at,
            declared,
            seen,
        }))
    }

    /// Who sees a field of `owner` declared with `visibility`: who sees the struct too.
    pub(super) fn member_audience(&self, owner: DefId, visibility: Visibility) -> Audience {
        let module = self.program.defs[owner].module;
        let member = self.program.audience(module, visibility);
        self.program.both(member, self.program.audience_of(owner))
    }

    /// Reads the type of every `impl` block, and the header of every impl of a trait with
    /// what it gives the trait's associated types; finds each block's functions a place under
    /// their type, where a second function of one name is reported.
    pub(crate) fn impls(&mut self) {
        for block in self.program.impls.ids() {
            let ImplBlock { module, node, of } = self.program.impls[block];
            let ImplOf::Type { mark, .. } = of else {
                self.trait_header(block);
                continue;
            };
            let scope = self.program.impl_generics[block].clone();
            self.enter(module);
            self.generic_scope = scope.clone();
            let Node::Impl { ty: written, .. } = self.node(node) else {
                unreachable!("a block's node is its `impl`");
            };
            if self.is_effect_named(written) {
                let target = self.gathering(block, |resolver| {
                    resolver.effect_target(written, mark, &scope, module)
                });
                self.program.impls[block].of = ImplOf::Type {
                    mark,
                    target: Lazy::Done(target),
                };
                continue;
            }
            let ty = self.gathering(block, |resolver| {
                resolver.ty_behind(written, Audience::Module, Behind::Mark)
            });
            let at = self.at(written);
            let target = match (mark, self.program.types[ty]) {
                (_, TyKind::Error) => Err(Reported(())),
                (ImplMark::Own, _) => self.own_target(ty, &scope, module, written),
                (ImplMark::Integer, TyKind::Param(_)) => {
                    self.whole_target(Owner::Integer, &[Arg::Ty(ty)], at)
                }
                // A block's parameters would be the type's, and these have none.
                (ImplMark::Lang, TyKind::Bool | TyKind::Char | TyKind::Float(_))
                    if scope.is_empty() =>
                {
                    Ok((Owner::Builtin(ty), Program::NO_ARGS))
                }
                (ImplMark::Lang, TyKind::Adt { .. }) => {
                    Err(self.error(SemaError::Lang(LangError::LangImplOfType { at })))
                }
                (ImplMark::Lang, TyKind::Str) if scope.is_empty() => {
                    Ok((Owner::Str, Program::NO_ARGS))
                }
                (ImplMark::Lang, TyKind::Slice(elem)) => {
                    self.whole_target(Owner::Slice, &[Arg::Ty(elem)], at)
                }
                (ImplMark::Lang, TyKind::Array { elem, len }) => {
                    self.whole_target(Owner::Array, &[Arg::Ty(elem), Arg::Value(len)], at)
                }
                (
                    ImplMark::Lang,
                    TyKind::Ptr {
                        mutability,
                        pointee,
                    },
                ) => self.whole_target(Owner::Ptr(mutability), &[Arg::Ty(pointee)], at),
                (ImplMark::Lang, TyKind::Tuple(_)) => {
                    Err(self.error(SemaError::Trait(TraitError::ImplOfTuple { at })))
                }
                (ImplMark::Integer, _)
                | (
                    ImplMark::Lang,
                    TyKind::Bool
                    | TyKind::Char
                    | TyKind::Int(_)
                    | TyKind::Float(_)
                    | TyKind::Unit
                    | TyKind::Never
                    | TyKind::Ref { .. }
                    | TyKind::Str
                    | TyKind::Dyn(_)
                    | TyKind::Fn(_)
                    | TyKind::Param(_)
                    | TyKind::Assoc(_),
                ) => Err(self.error(SemaError::Lang(LangError::LangImplForm { at }))),
                (ImplMark::Lang, TyKind::Closure(_)) => {
                    unreachable!("a closure's type is written nowhere")
                }
                (ImplMark::Lang, TyKind::Infer(_)) => {
                    unreachable!("a type written is stated")
                }
            };
            self.program.impls[block].of = ImplOf::Type {
                mark,
                target: Lazy::Done(target.map(|(owner, args)| OwnerRef { owner, args })),
            };
        }
        for def in self.program.defs.ids() {
            let Def {
                kind, name, parent, ..
            } = self.program.defs[def];
            let Some(ImplOf::Type {
                target: Lazy::Done(Ok(OwnerRef { owner, .. })),
                ..
            }) = parent.block().map(|block| self.program.impls[block].of)
            else {
                continue;
            };
            let operation = match owner {
                Owner::Effect(effect) => self.program.trait_items.get(&(effect, name)),
                _ => None,
            };
            let first = operation
                .or_else(|| self.program.methods.get(&(owner, name)))
                .or_else(|| self.program.constants.get(&(owner, name)));
            if let Some(&first) = first {
                let (at, first) = (
                    self.program.def_location(def),
                    self.program.def_location(first),
                );
                self.error(SemaError::Resolve(ResolveError::Redeclared { at, first }));
            } else if kind == DefKind::Fn {
                self.program.methods.insert((owner, name), def);
            } else {
                self.program.constants.insert((owner, name), def);
            }
        }
        self.program.are_members_found = true;
    }

    /// The effect a block marked `mark` with the parameters `scope` is for, written at `node` in
    /// `module`: one of its own module.
    fn effect_target(
        &mut self,
        node: NodeId,
        mark: ImplMark,
        scope: &Range<u32>,
        module: ModuleId,
    ) -> Result<OwnerRef, Reported> {
        let effect = self.effect_named(node, Audience::Module)?;
        let at = self.at(node);
        if self.program.defs[effect].module != module {
            let declared = self.program.def_location(effect);
            return Err(self.error(SemaError::Trait(TraitError::ImplElsewhere { at, declared })));
        }
        if mark != ImplMark::Own {
            return Err(self.error(SemaError::Lang(LangError::LangImplOfType { at })));
        }
        if !scope.is_empty() {
            let why = EffectBlockWhy::Generic;
            return Err(self.error(SemaError::Effect(EffectError::EffectBlock { why, at })));
        }
        Ok(OwnerRef {
            owner: Owner::Effect(effect),
            args: Program::NO_ARGS,
        })
    }

    /// The type of the language's own `owner` that a block of its functions, written at `at`, is for,
    /// with the arguments `args`: each a parameter of the block, in their order, which has no other.
    fn whole_target(
        &mut self,
        owner: Owner,
        args: &[Arg],
        at: Location,
    ) -> Result<(Owner, ArgsId), Reported> {
        let args = self.program.types.args.intern(args);
        let is_whole = self.program.types.args[args].len() == self.generic_scope.len();
        if is_whole && self.program.types.are_params(args) {
            return Ok((owner, args));
        }
        Err(self.error(SemaError::Lang(LangError::LangImplForm { at })))
    }

    /// The struct or enum a block with no marker is for, `ty`, written at `node` in `module`
    /// with the block's parameters `scope`: one of its own module, whose arguments name each of
    /// them.
    fn own_target(
        &mut self,
        ty: TyId,
        scope: &Range<u32>,
        module: ModuleId,
        node: NodeId,
    ) -> Result<(Owner, ArgsId), Reported> {
        let at = self.at(node);
        match self.program.types[ty] {
            TyKind::Adt { def, .. } if self.program.defs[def].module != module => {
                let declared = self.program.def_location(def);
                Err(self.error(SemaError::Trait(TraitError::ImplElsewhere { at, declared })))
            }
            TyKind::Adt { def, args } => {
                self.header_arg(Arg::Ty(ty), node)?;
                if !self.names_each_param(args, scope) {
                    return Err(Reported(()));
                }
                Ok((Owner::Adt(def), args))
            }
            TyKind::Bool
            | TyKind::Char
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Ref { .. }
            | TyKind::Ptr { .. }
            | TyKind::Array { .. }
            | TyKind::Str
            | TyKind::Slice(_)
            | TyKind::Param(_)
            | TyKind::Assoc(_)
            | TyKind::Fn(_)
            | TyKind::Dyn(_) => {
                Err(self.error(SemaError::Trait(TraitError::ImplBuiltin { ty, at })))
            }
            TyKind::Tuple(_) => Err(self.error(SemaError::Trait(TraitError::ImplOfTuple { at }))),
            TyKind::Error => Err(Reported(())),
            TyKind::Infer(_) => unreachable!("a type written is stated"),
            TyKind::Closure(_) => unreachable!("a closure's type is written nowhere"),
        }
    }
}
