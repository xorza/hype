use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use hype_collections::{Id, index};
use hype_source::{FileId, Location};
use hype_syntax::{
    Asyncness, BitWidth, IntType, Mutability, Node, NodeId, NodeList, NumberLiteral, NumberType,
    Safety, Signedness, TokenId, TokenKind, UnaryOp, Visibility,
};

use crate::hir::BindingId;
use crate::program::Program;
use crate::program::builtin::Builtin;
use crate::program::comptime::ComptimeValue;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::{ArgOf, Expected, LangUse, SemaError};
use crate::program::field::Field;
use crate::program::generic_param::{GenericKind, GenericParam, Held, TyDefault};
use crate::program::impl_block::{ImplBlock, ImplId, ImplMark, ImplOf, Owner};
use crate::program::intrinsic::Intrinsic;
use crate::program::lang::{LangFieldTy, LangItem, LangMarker};
use crate::program::layout_marker::LayoutMarker;
use crate::program::lazy::Lazy;
use crate::program::module::{Entity, Import, ModuleId};
use crate::program::must_close::MustClose;
use crate::program::package::{Package, Symbol};
use crate::program::reported::Reported;
use crate::program::signature::{Arity, ResultSource, Signature};
use crate::program::ty::{Arg, Closing, DynTy, FnTy, ParamTy, TupleField, TyId, TyKind, TysId};
use crate::program::variant::Variant;
use crate::value::{Value, ValueId};

pub(crate) mod collect;
mod traits;

/// The program as one module sees it: what each name written in the module's file stands
/// for, and what each declaration it reaches states.
pub(crate) struct Resolver<'p> {
    pub(crate) program: &'p mut Program,
    module: ModuleId,
    /// The module's file.
    file: FileId,
    /// What `Self` stands for, where an item of an `impl` block or of a trait is being read.
    self_of: Option<Result<SelfOf, Reported>>,
    /// The item being read, where one is.
    item: Option<DefId>,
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
    /// The arguments of the types being read, the innermost last.
    args: Vec<Arg>,
    /// The parameters whose default is being read, the innermost last: one that is again is
    /// in a circle.
    defaults_open: Vec<(DefId, u32)>,
    /// The arguments of type parameters written before every struct and enum is known
    /// must-close or not, which wait for it: none once [`structs`](Self::structs) knows.
    closing_args: Option<Vec<ClosingArg>>,
    /// What each name a body declares stands for where the body is being read, by the
    /// name's index: so a type written in a body sees it, as its expressions do.
    visible: Vec<Option<Local>>,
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
}

/// A type argument, `ty`, of what `of` says, held to `closing`: one with no `@must_close`
/// refuses a must-close type.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ClosingArg {
    pub(crate) ty: TyId,
    pub(crate) of: ArgOf,
    pub(crate) closing: Closing,
    /// Where the argument is written, the type that takes it by default, or the item an
    /// expression names, whose argument is inferred.
    pub(crate) at: Location,
}

impl ClosingArg {
    /// What is wrong with the argument, where anything is.
    fn error(self, program: &Program) -> Option<SemaError> {
        (self.closing == Closing::Dropped && program.is_must_close(self.ty)).then_some(
            SemaError::MustCloseArg {
                ty: self.ty,
                of: self.of,
                at: self.at,
            },
        )
    }
}

/// What `Self` stands for in an item of an `impl` block or of a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelfOf {
    /// The type of a block of its functions.
    Type(Owner),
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

/// Whether a list of generic parameters may give a type parameter a default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Defaults {
    /// A struct's or an enum's last ones may.
    Last,
    /// A function's and an `impl` block's do not: an argument left out of an expression is
    /// inferred, never defaulted.
    Refused,
}

/// What a written type stands behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Behind {
    Nothing,
    /// A `&` or a `&mut`: the type is what it refers to.
    Reference,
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
            item: None,
            env: 0..0,
            path: Vec::new(),
            path_tokens: Vec::new(),
            tys: Vec::new(),
            fields: Vec::new(),
            variants: Vec::new(),
            tuple_fields: Vec::new(),
            generic_scope: 0..0,
            args: Vec::new(),
            defaults_open: Vec::new(),
            closing_args: (!program_structs_read).then(Vec::new),
            visible: Vec::new(),
            hidden: Vec::new(),
        }
    }

    /// What a name a body declares stands for where the body is being read, if one does.
    pub(crate) fn local(&self, name: Symbol) -> Option<Local> {
        *self.visible.get(index::to_usize(name.index()))?
    }

    /// Declares `name` for `local`: it hides what has the name until the block it is in
    /// ends.
    pub(crate) fn declare_local(&mut self, name: Symbol, local: Local) {
        let slot = index::to_usize(name.index());
        if slot >= self.visible.len() {
            self.visible.resize(slot + 1, None);
        }
        self.hidden.push((name, self.visible[slot].replace(local)));
    }

    /// The names declared where the body being read is, as a comptime value of it sees
    /// them, written to `out`: its bindings as ones it cannot read.
    pub(crate) fn outer_scope(&self, out: &mut Vec<(Symbol, Local)>) {
        out.clear();
        out.extend(self.hidden.iter().map(|&(name, _)| {
            let local = self.local(name).expect("a name declared is visible");
            let local = match local {
                Local::Binding(_) | Local::Outer => Local::Outer,
                Local::Comptime(def) => Local::Comptime(def),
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
            self.visible[index::to_usize(name.index())] = before;
        }
    }

    /// Moves to another module, outside every `impl` block and every generic definition of
    /// it.
    pub(crate) fn enter(&mut self, module: ModuleId) {
        self.module = module;
        self.file = self.program.modules[module].file;
        self.self_of = None;
        self.item = None;
        self.env = 0..0;
        self.generic_scope = 0..0;
    }

    /// Moves to an item: its module, and the `impl` block or the trait it is in.
    pub(crate) fn enter_function(&mut self, def: DefId) {
        let Def { module, parent, .. } = self.program.defs[def];
        self.enter(module);
        self.self_of = match parent {
            Parent::Module => None,
            Parent::Impl(block) => Some(self.block_self(block)),
            Parent::Trait(_) => Some(Ok(SelfOf::Trait)),
            Parent::Body(_) => unreachable!("a closure is checked with its body"),
        };
        self.item = Some(def);
        self.env = self.program.bounds[def].clone();
        self.generic_scope = self.program.generics[def].clone();
    }

    /// The bounds that hold where the item is being read, a run of the program's
    /// `predicates`.
    pub(crate) fn env(&self) -> Range<u32> {
        self.env.clone()
    }

    /// What the item being read is declared in.
    pub(crate) fn current_parent(&self) -> Option<Parent> {
        self.item.map(|def| self.program.defs[def].parent)
    }

    /// What `Self` stands for in the `impl` block `block`, whose type is read.
    fn block_self(&self, block: ImplId) -> Result<SelfOf, Reported> {
        match self.program.impls[block].of {
            ImplOf::Type {
                target: Lazy::Done(target),
                ..
            } => target.map(SelfOf::Type),
            ImplOf::Trait {
                header: Lazy::Done(header),
                ..
            } => header.map(|header| SelfOf::Impl(self.program.self_arg(header))),
            ImplOf::Type { .. } | ImplOf::Trait { .. } => {
                unreachable!("an item is read after every block's type")
            }
        }
    }

    /// The type `Self` is: the type of a block, with the block's parameters for the type's,
    /// or a trait's first parameter.
    pub(crate) fn self_of_ty(&mut self, of: SelfOf) -> TyId {
        match of {
            SelfOf::Type(owner) => self.owner_ty(owner),
            SelfOf::Impl(ty) => ty,
            SelfOf::Trait => match self.param_arg(0) {
                Ok(Arg::Ty(ty)) => ty,
                _ => unreachable!("a trait's first parameter is its type, `Self`"),
            },
        }
    }

    /// Moves into a struct or an enum, to read its fields in the scope of its parameters.
    fn enter_adt(&mut self, def: DefId) {
        self.enter(self.program.defs[def].module);
        self.generic_scope = self.program.generics[def].clone();
    }

    /// Reads something declared elsewhere, by `read`, which moves there, and comes back.
    fn away<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        let (module, self_of, item, env, scope) = (
            self.module,
            self.self_of,
            self.item,
            self.env.clone(),
            self.generic_scope.clone(),
        );
        let result = read(self);
        self.enter(module);
        self.self_of = self_of;
        self.item = item;
        self.env = env;
        self.generic_scope = scope;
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
            GenericKind::Ty { closing, .. } => Arg::Ty(self.intern(TyKind::Param(ParamTy {
                index: nth,
                name: param.name,
                closing,
            }))),
            GenericKind::Value(ty) => {
                let value = Value::Param {
                    index: nth,
                    name: param.name,
                    ty: ty?,
                };
                Arg::Value(self.program.values.intern(value))
            }
        })
    }

    pub(crate) const fn module(&self) -> ModuleId {
        self.module
    }

    pub(crate) fn node(&self, node: NodeId) -> Node {
        self.program.asts[self.file].node(node)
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

    pub(crate) fn symbol(&mut self, token: TokenId) -> Symbol {
        let text = self.program.files[self.file].text();
        let name = self.program.asts[self.file].tokens().text(text, token);
        self.program.symbols.intern(name)
    }

    pub(crate) fn at(&self, node: NodeId) -> Location {
        self.program.node_location(self.file, node)
    }

    pub(crate) fn at_token(&self, token: TokenId) -> Location {
        self.program.token_location(self.file, token)
    }

    pub(crate) fn error(&mut self, error: SemaError) -> Reported {
        self.program.errors.push(error);
        Reported(())
    }

    pub(crate) fn unsupported(&mut self, node: NodeId) -> Reported {
        let at = self.at(node);
        self.error(SemaError::Unsupported { at })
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
        Err(self.error(SemaError::ReservedName { at }))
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

    /// The module a `use` brought in under `name`.
    pub(crate) fn imported_module(&self, name: Symbol) -> Option<ModuleId> {
        match self.program.modules[self.module].imports.get(&name)?.target {
            Ok(Entity::Module(module)) => Some(module),
            Ok(Entity::Def(_)) | Err(Reported(())) => None,
        }
    }

    /// What the name at `token` stands for in the module.
    pub(crate) fn name(&mut self, token: TokenId) -> Result<Named, Reported> {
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
                Some(Ok(SelfOf::Type(Owner::Adt(def)))) => Ok(Named::Def(def)),
                Some(Ok(SelfOf::Impl(ty)))
                    if let TyKind::Adt { def, .. } = self.program.types[ty] =>
                {
                    Ok(Named::Def(def))
                }
                // A built-in type's functions are named through the type, and a trait's
                // through a value.
                Some(Ok(SelfOf::Type(_) | SelfOf::Impl(_) | SelfOf::Trait)) => {
                    Err(self.error(SemaError::Unsupported { at }))
                }
                Some(Err(reported)) => Err(reported),
                None => Err(self.error(SemaError::SelfOutsideImpl { at })),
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
            None => Err(self.error(SemaError::Unresolved { at })),
        }
    }

    /// The library's item `item`, taken at `at` as `by` says: an error where no package
    /// declares it.
    pub(crate) fn lang_def(
        &mut self,
        item: LangItem,
        by: LangUse,
        at: Location,
    ) -> Result<DefId, Reported> {
        match self.program.lang.get(item) {
            Some(def) => Ok(def),
            None => Err(self.error(SemaError::LangMissing { item, by, at })),
        }
    }

    /// Whether `def`, the struct marked as `item`, has the shape the compiler builds it by:
    /// one type parameter, and the fields `item` names in their order, each of its type.
    pub(crate) fn is_lang_struct(&self, item: LangItem, def: DefId) -> bool {
        let program = &*self.program;
        let Some(fields) = program.adt_fields(def) else {
            return false;
        };
        let generics = program.generics[def].clone();
        let params =
            &program.generic_params[index::to_usize(generics.start)..index::to_usize(generics.end)];
        let fields = program.fields(fields);
        params.len() == item.params().len()
            && params
                .iter()
                .all(|param| matches!(param.kind, GenericKind::Ty { .. }))
            && fields.len() == item.fields().len()
            && fields.iter().zip(item.fields()).all(|(field, shape)| {
                program.symbols[field.name] == *shape.name
                    && match (shape.ty, program.types[field.ty]) {
                        (LangFieldTy::Param(nth), TyKind::Param(param)) => param.index == nth,
                        (LangFieldTy::Item(item), TyKind::Adt { def, args }) => {
                            program.lang.get(item) == Some(def) && args == Program::NO_ARGS
                        }
                        (LangFieldTy::Unit, TyKind::Unit) => true,
                        _ => false,
                    }
            })
    }

    /// Whether the name at `token`, which no binding has, is `Some`, `None`, `Ok` or `Err`:
    /// a pattern that writes one matches the variant, as no binding is named so.
    pub(crate) fn is_lang_variant(&self, token: TokenId) -> bool {
        matches!(
            Builtin::from_name(self.token_text(token)),
            Some(Builtin::LangVariant(_))
        )
    }

    /// The item of `module` named at `token`, which this module may name.
    pub(crate) fn member(&mut self, module: ModuleId, token: TokenId) -> Result<DefId, Reported> {
        let name = self.symbol(token);
        let at = self.at_token(token);
        let Some(&def) = self.program.modules[module].items.get(&name) else {
            return Err(self.error(SemaError::Unresolved { at }));
        };
        if self.program.defs[def].visibility == Visibility::Private && module != self.module {
            let declared = self.program.def_location(def);
            return Err(self.error(SemaError::Private { at, declared }));
        }
        Ok(def)
    }

    /// Reads every module's `use` lines, and reports an item that has the name of a module
    /// beside it, and a dependency that has the name of a module of its package.
    pub(crate) fn imports(&mut self) {
        let mut clashes = Vec::new();
        for package in self.program.packages.ids() {
            let Package {
                ref manifest,
                ref modules,
                manifest_file,
                ..
            } = self.program.packages[package];
            let Ok(manifest) = manifest else {
                continue;
            };
            let paths = &self.program.paths;
            for dependency in manifest.dependencies() {
                let first = modules
                    .iter()
                    .find(|&(&path, _)| paths[path][0] == dependency.name);
                if let Some((_, &module)) = first {
                    let at = Location {
                        file: manifest_file,
                        span: dependency.at,
                    };
                    clashes.push((at, module));
                }
            }
        }
        for (at, module) in clashes {
            self.error(SemaError::DependencyNamesModule { at, module });
        }
        for module in self.program.modules.ids() {
            self.enter(module);
            self.shared_name();
            let Node::File { items } = self.node(self.program.asts[self.file].root()) else {
                unreachable!("a module's tree is `Ast::parse`'s");
            };
            for nth in 0..items.len() {
                if let Node::Use { path } = self.node(self.nth(items, nth)) {
                    self.import(path);
                }
            }
        }
    }

    /// Reports the item of the module's parent that has the module's name.
    fn shared_name(&mut self) {
        let module = &self.program.modules[self.module];
        let package = module.package;
        self.path.clear();
        self.path.extend(&self.program.paths[module.path]);
        let name = self.path.pop().expect("a module has a name");
        let parent = self.program.paths.intern(&self.path);
        let Some(&parent) = self.program.packages[package].modules.get(&parent) else {
            return;
        };
        if let Some(&def) = self.program.modules[parent].items.get(&name) {
            let at = self.program.def_location(def);
            let module = self.module;
            self.error(SemaError::SharesModuleName { at, module });
        }
    }

    /// Reads `use path`: the path leads to a module, or to an item of one.
    fn import(&mut self, path: NodeId) {
        self.path_tokens.clear();
        let mut node = path;
        loop {
            match self.node(node) {
                Node::Field { base, name } => {
                    self.path_tokens.push(name);
                    node = base;
                }
                Node::Name => {
                    self.path_tokens.push(self.first_token(node));
                    break;
                }
                _ => {
                    let at = self.at(path);
                    self.error(SemaError::Expected {
                        what: Expected::Path,
                        at,
                    });
                    return;
                }
            }
        }
        self.path_tokens.reverse();
        self.path.clear();
        for nth in 0..self.path_tokens.len() {
            let name = self.symbol(self.path_tokens[nth]);
            self.path.push(name);
        }
        let last = *self.path_tokens.last().expect("a path has a name");
        let name = *self.path.last().expect("a path has a name");

        // A path that starts with a dependency's name, and goes on, is a path in it.
        let package = self.program.modules[self.module].package;
        let dependency = self.program.packages[package]
            .dependencies
            .get(&self.path[0]);
        let (package, start) = match dependency {
            Some(&dependency) if self.path.len() > 1 => (dependency, 1),
            _ => (package, 0),
        };
        let modules = &self.program.packages[package].modules;
        let whole = self.program.paths.intern(&self.path[start..]);
        let parent = self
            .program
            .paths
            .intern(&self.path[start..self.path.len() - 1]);
        let target = if let Some(&module) = modules.get(&whole) {
            Ok(Entity::Module(module))
        } else if let Some(&parent) = modules.get(&parent) {
            self.member(parent, last).map(Entity::Def)
        } else {
            let at = self.at(path);
            Err(self.error(SemaError::UnresolvedPath { at }))
        };

        if self.declarable(last).is_err() {
            return;
        }
        if let Some(first) = self.declared(name) {
            let at = self.at_token(last);
            self.error(SemaError::Redeclared { at, first });
            return;
        }
        let import = Import { target, name: last };
        self.program.modules[self.module]
            .imports
            .insert(name, import);
    }

    /// The type written at `node`, in what something of `visibility` declares: a `pub`
    /// item's parameter, result or `pub` field, which names only `pub` types, or anything
    /// else, as a body, which names any. A private type named for a `pub` item is reported
    /// and is the type all the same.
    pub(crate) fn ty(&mut self, node: NodeId, visibility: Visibility) -> TyId {
        self.ty_behind(node, visibility, Behind::Nothing)
    }

    /// The type written at `node`, which a reference reaches where `behind` says so.
    fn ty_behind(&mut self, node: NodeId, visibility: Visibility, behind: Behind) -> TyId {
        let (base, written) = match self.node(node) {
            Node::Unit => return self.intern(TyKind::Unit),
            Node::Paren { inner } => return self.ty_behind(inner, visibility, behind),
            Node::Tuple { fields } => return self.tuple_ty(fields, visibility),
            Node::Unary {
                op: op @ (UnaryOp::Ref | UnaryOp::RefMut),
                operand,
            } => {
                let mutability = match op {
                    UnaryOp::Ref => Mutability::Shared,
                    _ => Mutability::Mutable,
                };
                let pointee = self.ty_behind(operand, visibility, Behind::Reference);
                return self.reference(mutability, pointee);
            }
            // A pointer is one word, to a value whose size its type states.
            Node::Unary {
                op: op @ (UnaryOp::Deref | UnaryOp::DerefMut),
                operand,
            } => {
                let mutability = match op {
                    UnaryOp::Deref => Mutability::Shared,
                    _ => Mutability::Mutable,
                };
                let pointee = self.ty_behind(operand, visibility, Behind::Nothing);
                if self.program.types[pointee] == TyKind::Error {
                    return pointee;
                }
                return self.intern(TyKind::Ptr {
                    mutability,
                    pointee,
                });
            }
            Node::Dyn { ty, marks } => return self.dyn_ty(ty, marks, visibility, behind, node),
            Node::FnType {
                asyncness,
                params,
                ret,
                uses,
                marks,
            } => {
                // An `async fn`, the effects a `fn` names and a mark after it are not
                // checked yet.
                if asyncness == Asyncness::Async || !uses.is_empty() || !marks.is_empty() {
                    self.unsupported(node);
                    return self.intern(TyKind::Error);
                }
                return self.fn_ty(params, ret, visibility);
            }
            Node::Bracket { base, args } => (base, Some(args)),
            // `[u8]`: a slice, which a reference reaches.
            Node::Array { items } if items.len() == 1 => {
                // Where its number of values would be is not decided, as a `Str`'s.
                if behind == Behind::Nothing {
                    self.unsupported(node);
                    return self.intern(TyKind::Error);
                }
                let elem = self.ty(self.nth(items, 0), visibility);
                if self.program.types[elem] == TyKind::Error {
                    return elem;
                }
                let at = self.at(node);
                self.closing_arg(ClosingArg {
                    ty: elem,
                    of: ArgOf::Element,
                    closing: Closing::Dropped,
                    at,
                });
                return self.intern(TyKind::Slice(elem));
            }
            _ => (node, None),
        };
        let named = match self.node(base) {
            Node::Name => {
                let token = self.first_token(base);
                let symbol = self.symbol(token);
                if let Some((nth, param)) = self.generic_named(symbol) {
                    return self.param_ty(nth, param, written, node);
                }
                if let Some(owner) = self.self_of
                    && Builtin::from_name(self.token_text(token)) == Some(Builtin::SelfType)
                {
                    return match (owner, written) {
                        (Ok(of), None) => self.self_of_ty(of),
                        (Ok(_), Some(_)) => self.not_generic(node),
                        (Err(Reported(())), _) => self.intern(TyKind::Error),
                    };
                }
                self.name(token)
            }
            Node::Field { base: inner, name } if self.is_type_name(inner) => {
                if written.is_some() {
                    return self.not_generic(node);
                }
                let of = self.ty(inner, visibility);
                return self.assoc_ty(of, name, node);
            }
            Node::Field { base, name } => self.module_at(base).and_then(|module| {
                let def = self.member(module, name)?;
                Ok(Named::Def(def))
            }),
            _ => Err(self.unsupported(base)),
        };
        if let Ok(Named::Def(def)) = named
            && matches!(self.program.defs[def].kind, DefKind::Struct | DefKind::Enum)
        {
            self.held_to(visibility, def, base);
            return self.adt_ty(def, written, visibility, node);
        }
        if named == Ok(Named::Builtin(Builtin::Array)) {
            return self.array_ty(written, visibility, node);
        }
        if written.is_some() && named.is_ok() {
            return self.not_generic(node);
        }
        let ty = match named {
            Ok(Named::Builtin(Builtin::Number(NumberType::Int(ty)))) => TyKind::Int(ty),
            Ok(Named::Builtin(Builtin::Number(NumberType::Float(ty)))) => TyKind::Float(ty),
            Ok(Named::Builtin(Builtin::Bool)) => TyKind::Bool,
            Ok(Named::Builtin(Builtin::Never)) => TyKind::Never,
            Ok(Named::Builtin(Builtin::Str)) => match behind {
                Behind::Reference => TyKind::Str,
                // Where its length would be is not decided: a value of no size the type
                // states.
                Behind::Nothing => {
                    self.unsupported(node);
                    TyKind::Error
                }
            },
            Ok(Named::Builtin(Builtin::Unchecked)) => {
                self.unsupported(node);
                TyKind::Error
            }
            Ok(Named::Builtin(Builtin::SelfType)) => {
                unreachable!("`Self` is named as the struct it stands for")
            }
            Ok(Named::Builtin(Builtin::Lang(_) | Builtin::LangVariant(_))) => {
                unreachable!("the library's items are named as they are")
            }
            Ok(Named::Builtin(Builtin::Array)) => unreachable!("read above"),
            Ok(Named::Def(def)) => match self.program.defs[def].kind {
                DefKind::Fn | DefKind::ExternFn => self.not_a_type(node),
                // Reported where it is declared.
                DefKind::Trait | DefKind::Effect | DefKind::Comptime => TyKind::Error,
                DefKind::Struct | DefKind::Enum => unreachable!("read above"),
                DefKind::Closure => unreachable!("a closure has no name a program writes"),
                DefKind::AssocType => unreachable!("an associated type is named after its type"),
            },
            Ok(Named::Module(_) | Named::Variant { .. }) => self.not_a_type(node),
            Err(Reported(())) => TyKind::Error,
        };
        self.intern(ty)
    }

    /// `dyn Trait` written at `node`, of the trait written at `trait_node` and the marks
    /// `marks` after it, which a reference reaches where `behind` says so. Whether the trait
    /// and its arguments are ones a `dyn` takes is asked where a body makes one.
    fn dyn_ty(
        &mut self,
        trait_node: NodeId,
        marks: NodeList,
        visibility: Visibility,
        behind: Behind,
        node: NodeId,
    ) -> TyId {
        // A `dyn` held by value, in a `Box`, waits for the library's containers, and `Send`
        // and `Sync` for threads.
        if behind == Behind::Nothing || !marks.is_empty() {
            self.unsupported(node);
            return self.intern(TyKind::Error);
        }
        let mut args = Vec::new();
        let Ok(def) = self.trait_written(trait_node, visibility, &mut args) else {
            return self.intern(TyKind::Error);
        };
        let args = self.program.args.intern(&args);
        self.intern(TyKind::Dyn(DynTy { def, args }))
    }

    /// `Array[T, N]` written at `node`, with the arguments `written`: the type of its values,
    /// which may not be must-close, and their number, a `usize`.
    fn array_ty(
        &mut self,
        written: Option<NodeList>,
        visibility: Visibility,
        node: NodeId,
    ) -> TyId {
        let found = written.map_or(0, NodeList::len);
        let (Some(written), 2) = (written, found) else {
            let at = self.at(node);
            self.error(SemaError::ArrayArgs { found, at });
            return self.intern(TyKind::Error);
        };
        let (elem_node, len_node) = (self.nth(written, 0), self.nth(written, 1));
        let elem = self.ty(elem_node, visibility);
        let len = self.value_arg(len_node, IntType::Usize);
        if self.program.types[elem] == TyKind::Error {
            return elem;
        }
        let at = self.at(elem_node);
        self.closing_arg(ClosingArg {
            ty: elem,
            of: ArgOf::Element,
            closing: Closing::Dropped,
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
            GenericKind::Ty { closing, .. } => self.intern(TyKind::Param(ParamTy {
                index: nth,
                name: param.name,
                closing,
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
    fn owner_ty(&mut self, owner: Owner) -> TyId {
        match owner {
            Owner::Adt(def) => self.self_ty(def),
            Owner::Builtin(ty) => ty,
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
                let args = self.program.args.intern(&self.args[mark..]);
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
        // A binding of the body hides it.
        if self.local(symbol).is_some() {
            return None;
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

    /// Reports arguments written for what takes none, at `node`.
    fn not_generic(&mut self, node: NodeId) -> TyId {
        let at = self.at(node);
        self.error(SemaError::NotGeneric { at });
        self.intern(TyKind::Error)
    }

    /// The struct or enum `def` written at `node`, with the arguments `written`: a
    /// parameter after them takes its default. A type with an argument that is an error is
    /// the error.
    fn adt_ty(
        &mut self,
        def: DefId,
        written: Option<NodeList>,
        visibility: Visibility,
        node: NodeId,
    ) -> TyId {
        let mark = self.args.len();
        let params = self.program.generics[def].clone();
        let count = params.end - params.start;
        let found = written.map_or(0, NodeList::len);
        let at = self.at(node);
        let mut result = if found > count {
            Err(self.error(SemaError::GenericArgCount { def, found, at }))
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
                    self.arg(def, param, arg, visibility)
                }
                (
                    _,
                    GenericKind::Ty {
                        default: Some(_),
                        closing,
                    },
                ) => {
                    let default = self.default_ty(def, nth);
                    let before = self.program.args.intern(&self.args[mark..]);
                    let ty = self.program.subst(default, before);
                    self.closing_arg(ClosingArg {
                        ty,
                        of: ArgOf::Param {
                            def,
                            name: param.name,
                        },
                        closing,
                        at,
                    });
                    Ok(Arg::Ty(ty))
                }
                _ => Err(self.error(SemaError::GenericArgCount { def, found, at })),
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
                let args = self.program.args.intern(&self.args[mark..]);
                TyKind::Adt { def, args }
            }
            Err(Reported(())) => TyKind::Error,
        };
        self.args.truncate(mark);
        self.intern(ty)
    }

    /// Holds the argument of a type parameter to the parameter's mark, now or once every
    /// struct and enum is known must-close or not.
    pub(crate) fn closing_arg(&mut self, arg: ClosingArg) {
        match &mut self.closing_args {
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
        visibility: Visibility,
    ) -> Result<Arg, Reported> {
        match param.kind {
            GenericKind::Ty { closing, .. } => {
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
                let ty = self.ty(node, visibility);
                if self.program.types[ty] == TyKind::Error {
                    return Err(Reported(()));
                }
                let at = self.at(node);
                self.closing_arg(ClosingArg {
                    ty,
                    of: ArgOf::Param {
                        def,
                        name: param.name,
                    },
                    closing,
                    at,
                });
                Ok(Arg::Ty(ty))
            }
            GenericKind::Value(ty) => self.value_arg(node, ty?).map(Arg::Value),
        }
    }

    /// The value written at `node` for a value parameter of the type `ty`: an integer
    /// literal, a value parameter of the type, or a comptime value of it.
    fn value_arg(&mut self, node: NodeId, ty: IntType) -> Result<ValueId, Reported> {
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
                    Some(Local::Binding(_) | Local::Outer) => {
                        let at = self.at(node);
                        return Err(self.error(SemaError::NotComptime { at }));
                    }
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
                    None => match self.name(token)? {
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
            return Err(self.error(SemaError::LiteralOutOfRange { ty, at }));
        };
        Ok(self.program.values.intern(value))
    }

    /// The value of `def`, written at `node` for a value parameter of the type `ty`, where
    /// it is a comptime value of the type.
    fn comptime_arg(&mut self, def: DefId, node: NodeId, ty: IntType) -> Result<ValueId, Reported> {
        if self.program.defs[def].kind != DefKind::Comptime {
            return Err(self.value_arg_error(node, ty));
        }
        // What a body computes may name any type, so a type that every struct's analysis
        // reads is read before any is computed.
        if !self.program.are_structs_read {
            return Err(self.unsupported(node));
        }
        let at = self.at(node);
        // One of a body was computed where it is declared, so it sees no name of its own.
        let comptime = self.program.comptime(def, at, &[])?;
        match comptime.value {
            ComptimeValue::Value(value) if self.program.types[comptime.ty] == TyKind::Int(ty) => {
                Ok(value)
            }
            ComptimeValue::Value(_) | ComptimeValue::Global(_) => {
                Err(self.value_arg_error(node, ty))
            }
        }
    }

    fn value_arg_error(&mut self, node: NodeId, ty: IntType) -> Reported {
        let ty = self.intern(TyKind::Int(ty));
        let at = self.at(node);
        self.error(SemaError::ValueArg { ty, at })
    }

    /// The type the type parameter at the position `nth` of `def` takes where its argument
    /// is not written, read once: one that needs itself is reported, and is the error.
    fn default_ty(&mut self, def: DefId, nth: u32) -> TyId {
        let slot = index::to_usize(self.program.generics[def].start + nth);
        let GenericKind::Ty {
            default: Some(TyDefault { node, ty }),
            ..
        } = self.program.generic_params[slot].kind
        else {
            unreachable!("a parameter with a default is read");
        };
        if let Lazy::Done(ty) = ty {
            return ty.unwrap_or_else(|Reported(())| self.intern(TyKind::Error));
        }
        if self.defaults_open.contains(&(def, nth)) {
            let at = self.program.node_location(self.program.def_file(def), node);
            self.error(SemaError::DefaultCycle { at });
            return self.intern(TyKind::Error);
        }
        self.defaults_open.push((def, nth));
        let ty = self.away(|resolver| {
            resolver.enter(resolver.program.defs[def].module);
            let start = resolver.program.generics[def].start;
            resolver.generic_scope = start..start + nth;
            resolver.ty(node, resolver.program.defs[def].visibility)
        });
        self.defaults_open.pop();
        let GenericKind::Ty {
            default: Some(default),
            ..
        } = &mut self.program.generic_params[slot].kind
        else {
            unreachable!("read above");
        };
        // A circle reported inside reads it as the error already.
        if default.ty == Lazy::Pending {
            default.ty = Lazy::Done(Ok(ty));
        }
        ty
    }

    /// A tuple type, `(w: i32, h: i32)`: a field each name once, in any order.
    /// `fn(A, B) -> R`, of the parameters `params` and the result `ret`, `()` where none is
    /// written.
    fn fn_ty(&mut self, params: NodeList, ret: Option<NodeId>, visibility: Visibility) -> TyId {
        let mut tys = Vec::with_capacity(index::to_usize(params.len()));
        let mut is_known = true;
        for nth in 0..params.len() {
            let ty = self.ty(self.nth(params, nth), visibility);
            is_known &= self.program.types[ty] != TyKind::Error;
            tys.push(ty);
        }
        let ret = match ret {
            Some(ret) => self.ty(ret, visibility),
            None => self.intern(TyKind::Unit),
        };
        if !is_known || self.program.types[ret] == TyKind::Error {
            return self.intern(TyKind::Error);
        }
        let params = self.program.ty_lists.intern(&tys);
        self.intern(TyKind::Fn(FnTy { params, ret }))
    }

    fn tuple_ty(&mut self, fields: NodeList, visibility: Visibility) -> TyId {
        let mark = self.tuple_fields.len();
        let mut result = Ok(());
        for nth in 0..fields.len() {
            let field = self.nth(fields, nth);
            let Node::Labeled { name, value } = self.node(field) else {
                let at = self.at(field);
                result = Err(self.error(SemaError::UnlabeledField { at }));
                continue;
            };
            let ty = self.ty(value, visibility);
            let name_symbol = self.symbol(name);
            let is_twice = self.tuple_fields[mark..]
                .iter()
                .any(|field| field.name == name_symbol);
            if is_twice {
                let at = self.at_token(name);
                result = Err(self.error(SemaError::SetTwice { at }));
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

    /// Reports the private `def`, named at `node`, where what names it is `pub`.
    fn held_to(&mut self, visibility: Visibility, def: DefId, node: NodeId) {
        if visibility == Visibility::Public
            && self.program.defs[def].visibility == Visibility::Private
        {
            let (at, declared) = (self.at(node), self.program.def_location(def));
            self.error(SemaError::PrivateInPub { at, declared });
        }
    }

    fn not_a_type(&mut self, node: NodeId) -> TyKind {
        let at = self.at(node);
        self.error(SemaError::Expected {
            what: Expected::Type,
            at,
        });
        TyKind::Error
    }

    /// The module the expression before a dot names, in a type.
    fn module_at(&mut self, node: NodeId) -> Result<ModuleId, Reported> {
        let Node::Name = self.node(node) else {
            return Err(self.unsupported(node));
        };
        match self.name(self.first_token(node))? {
            Named::Module(module) => Ok(module),
            Named::Def(_) | Named::Variant { .. } | Named::Builtin(_) => {
                Err(self.unsupported(node))
            }
        }
    }

    /// What the declaration of a function states, read once.
    pub(crate) fn signature(&mut self, def: DefId) -> Result<Signature, Reported> {
        if let Lazy::Done(signature) = self.program.signatures[def] {
            return signature;
        }
        let signature = self.away(|resolver| {
            resolver.enter_function(def);
            resolver.read_signature(def)
        });
        self.program.signatures[def] = Lazy::Done(signature);
        signature
    }

    fn read_signature(&mut self, def: DefId) -> Result<Signature, Reported> {
        let function = self.program.defs[def];
        // A function of a type is seen outside its module where it and the type both are
        // `pub`; one of a block for no struct states nothing.
        let self_of = self.self_of.transpose()?;
        let visibility = match self_of {
            Some(SelfOf::Type(Owner::Adt(owner))) => {
                Self::seen(function.visibility, self.program.defs[owner].visibility)
            }
            // A built-in type is seen everywhere, and a trait's items where it is.
            Some(
                SelfOf::Type(Owner::Builtin(_) | Owner::Array | Owner::Ptr(_))
                | SelfOf::Impl(_)
                | SelfOf::Trait,
            )
            | None => function.visibility,
        };
        let self_ty = self_of.map(|of| self.self_of_ty(of));
        let Node::Fn {
            attributes,
            safety,
            params,
            variadic,
            ret,
            uses,
            ..
        } = self.node(function.node)
        else {
            unreachable!("a function's node is its declaration");
        };
        let mut unsupported = Ok(());
        // `@lang` is the collector's, and `@intrinsic` marks a function of the program's
        // own once.
        let mut is_intrinsic = false;
        for nth in 0..attributes.len() {
            let marker = self.nth(attributes, nth);
            if self.is_lang(marker) {
                continue;
            }
            if self.is_marker(marker, "intrinsic") && !is_intrinsic && function.kind == DefKind::Fn
            {
                is_intrinsic = true;
                continue;
            }
            unsupported = Err(self.unsupported(marker));
            break;
        }
        if !uses.is_empty() {
            unsupported = Err(self.unsupported(self.nth(uses, 0)));
        }
        unsupported?;
        let mut receiver = Ok(false);
        self.tys.clear();
        for nth in 0..params.len() {
            let Node::Param {
                name, ty: written, ..
            } = self.node(self.nth(params, nth))
            else {
                unreachable!("a tree with no error holds whole parameters");
            };
            let ty = self.ty(written, visibility);
            self.tys.push(ty);
            let Some(self_ty) = self_ty.filter(|_| self.token_text(name) == "self") else {
                continue;
            };
            let at = if nth > 0 {
                Some(self.at_token(name))
            } else {
                (!self.is_receiver(ty, self_ty)).then(|| self.at(written))
            };
            receiver = match at {
                Some(at) => Err(self.error(SemaError::Receiver { at })),
                None => receiver.map(|_| true),
            };
        }
        let params = self.program.ty_lists.intern(&self.tys);
        let ret = match ret {
            Some(ret) => self.ty(ret, visibility),
            None => self.intern(TyKind::Unit),
        };
        let has_receiver = receiver?;
        let result_from = self.result_from(params, ret, self_of.filter(|_| has_receiver));
        let signature = Signature {
            params,
            ret,
            has_receiver,
            safety,
            arity: match variadic {
                Some(_) => Arity::Variadic,
                None => Arity::Fixed,
            },
            result_from,
        };
        if is_intrinsic {
            self.intrinsic(def, self_of, self_ty, signature)?;
        }
        Ok(signature)
    }

    /// Reads which function the compiler supplies the function `def` marked `@intrinsic`
    /// is, declared in a module, `self_of` `None`, or in a block, whose type is `self_ty`:
    /// the one of its name, of the shape the compiler takes. None is a trait's or an impl's.
    fn intrinsic(
        &mut self,
        def: DefId,
        self_of: Option<SelfOf>,
        self_ty: Option<TyId>,
        signature: Signature,
    ) -> Result<(), Reported> {
        let at = self.program.def_location(def);
        let name = self.program.name(def);
        let found = match self_of {
            None => Intrinsic::find(None, name),
            Some(SelfOf::Type(owner)) => Intrinsic::find(Some(owner), name),
            Some(SelfOf::Impl(_) | SelfOf::Trait) => None,
        };
        let Some(intrinsic) = found else {
            let reported = self.error(SemaError::UnknownIntrinsic { at });
            self.program.intrinsics.insert(def, Err(reported));
            return Err(reported);
        };
        self.program.intrinsics.insert(def, Ok(intrinsic));
        let usize_ty = self.intern(TyKind::Int(IntType::Usize));
        let isize_ty = self.intern(TyKind::Int(IntType::Isize));
        let bytes = self.bytes_ptr();
        let program = &*self.program;
        let generics = program.generics[def].clone();
        let generics =
            &program.generic_params[index::to_usize(generics.start)..index::to_usize(generics.end)];
        let is_ty = |nth: usize| {
            matches!(
                generics.get(nth).map(|param| param.kind),
                Some(GenericKind::Ty { default: None, .. })
            )
        };
        let params = &program.ty_lists[signature.params];
        let Signature {
            ret,
            has_receiver,
            safety,
            ..
        } = signature;
        let is_shape = match (intrinsic, self_ty) {
            (Intrinsic::Target, None) => {
                generics.is_empty()
                    && params.is_empty()
                    && safety == Safety::Safe
                    && self.is_lang_target(ret)
            }
            (Intrinsic::SizeOf | Intrinsic::AlignOf, None) => {
                generics.len() == 1
                    && is_ty(0)
                    && params.is_empty()
                    && ret == usize_ty
                    && safety == Safety::Safe
            }
            (Intrinsic::Add | Intrinsic::Sub, Some(self_ty)) => {
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty, usize_ty]
                    && ret == self_ty
                    && safety == Safety::Unsafe
            }
            // `*U` of the mutability of `self`, `U` the function's own parameter.
            (Intrinsic::Cast, Some(self_ty)) => {
                let is_cast = match (program.types[self_ty], program.types[ret]) {
                    (
                        TyKind::Ptr { mutability, .. },
                        TyKind::Ptr {
                            mutability: to,
                            pointee,
                        },
                    ) => {
                        mutability == to
                            && matches!(
                                program.types[pointee],
                                TyKind::Param(ParamTy { index: 1, .. })
                            )
                    }
                    _ => false,
                };
                generics.len() == 2
                    && is_ty(1)
                    && has_receiver
                    && *params == [self_ty]
                    && is_cast
                    && safety == Safety::Safe
            }
            (Intrinsic::OffsetFrom, Some(self_ty)) => {
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty, self_ty]
                    && ret == isize_ty
                    && safety == Safety::Unsafe
            }
            (Intrinsic::Address, Some(self_ty)) => {
                generics.len() == 1
                    && has_receiver
                    && *params == [self_ty]
                    && ret == usize_ty
                    && safety == Safety::Safe
            }
            (Intrinsic::FromAddress, None) => {
                let is_pointer = matches!(
                    program.types[ret],
                    TyKind::Ptr { mutability: Mutability::Mutable, pointee }
                        if matches!(program.types[pointee], TyKind::Param(ParamTy { index: 0, .. }))
                );
                generics.len() == 1
                    && is_ty(0)
                    && *params == [usize_ty]
                    && is_pointer
                    && safety == Safety::Safe
            }
            (Intrinsic::Syscall, None) => {
                generics.is_empty()
                    && *params == [usize_ty; 7]
                    && ret == isize_ty
                    && safety == Safety::Unsafe
            }
            (Intrinsic::HeapAlloc, None) => {
                generics.is_empty()
                    && *params == [usize_ty, usize_ty]
                    && program.is_option_of(ret, bytes)
                    && safety == Safety::Unsafe
            }
            (Intrinsic::HeapFree, None) => {
                generics.is_empty()
                    && *params == [bytes, usize_ty, usize_ty]
                    && program.types[ret] == TyKind::Unit
                    && safety == Safety::Unsafe
            }
            (Intrinsic::OutOfMemory, None) => {
                generics.is_empty()
                    && params.is_empty()
                    && program.types[ret] == TyKind::Never
                    && safety == Safety::Safe
            }
            _ => unreachable!("an intrinsic is found where it is declared"),
        };
        if !is_shape {
            return Err(self.error(SemaError::IntrinsicShape { intrinsic, at }));
        }
        Ok(())
    }

    /// Whether a marker is the bare name `name`, as `@must_close`.
    fn is_marker(&self, attribute: NodeId, name: &str) -> bool {
        let Node::Attribute { value } = self.node(attribute) else {
            unreachable!("a list of attributes holds attributes");
        };
        self.node(value) == Node::Name && self.token_text(self.first_token(value)) == name
    }

    /// The parameters a function's result depends on, by `DESIGN.md`'s rules: a method's on
    /// `self`, or on what `self` refers to where its struct is a view; a function's on every
    /// reference parameter. A result that holds no reference depends on nothing, and one with
    /// nothing to depend on refers to the program's constant data. `method_of` is what the
    /// `Self` of a method is, which `self` is or refers to: a trait's method, and an impl's of
    /// one, depends on `self` alone, whatever type implements it.
    fn result_from(
        &mut self,
        params: TysId,
        ret: TyId,
        method_of: Option<SelfOf>,
    ) -> Id<[ResultSource]> {
        let Some(owner) = method_of else {
            return self.program.function_result_from(params, ret, 0);
        };
        let program = &*self.program;
        let mut sources = Vec::new();
        if program.region_count(ret) > 0 {
            let params = &program.ty_lists[params];
            let is_reference = |ty: TyId| matches!(program.types[ty], TyKind::Ref { .. });
            let region = match owner {
                SelfOf::Type(Owner::Adt(def)) => program.adt_regions.get(&def),
                SelfOf::Type(Owner::Builtin(_) | Owner::Array | Owner::Ptr(_)) => None,
                SelfOf::Impl(_) | SelfOf::Trait => {
                    sources.push(if is_reference(params[0]) {
                        ResultSource::Borrow(0)
                    } else {
                        ResultSource::Inner(0)
                    });
                    return self.program.result_sources.intern(&sources);
                }
            };
            let is_view = region.is_some_and(|region| !region.holds_mut);
            if is_reference(params[0]) && !is_view {
                sources.push(ResultSource::Borrow(0));
            } else if region.is_some() {
                sources.push(ResultSource::Inner(0));
            }
        }
        self.program.result_sources.intern(&sources)
    }

    /// Whether a type is one a method's `self` has: `Self`, `self_ty`, or a reference to it.
    /// A type that is an error passes, as its error is reported.
    fn is_receiver(&self, ty: TyId, self_ty: TyId) -> bool {
        // `Self` is a reference itself in an impl for `&Vec2`.
        ty == self_ty
            || match self.program.types[ty] {
                TyKind::Ref { pointee, .. } => pointee == self_ty,
                TyKind::Error => true,
                _ => false,
            }
    }

    /// How far what two visibilities both apply to is seen.
    const fn seen(a: Visibility, b: Visibility) -> Visibility {
        match (a, b) {
            (Visibility::Public, Visibility::Public) => Visibility::Public,
            (Visibility::Private, _) | (_, Visibility::Private) => Visibility::Private,
        }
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
            let ty = self.ty(written, Visibility::Private);
            let at = self.at(written);
            let target = match (mark, self.program.types[ty]) {
                (_, TyKind::Error) => Err(Reported(())),
                (ImplMark::Own, _) => self.own_target(ty, &scope, module, at),
                // A block's parameters would be the type's, and these have none.
                (ImplMark::Lang, TyKind::Bool | TyKind::Int(_) | TyKind::Float(_))
                    if !scope.is_empty() =>
                {
                    Err(self.error(SemaError::Unsupported { at }))
                }
                (ImplMark::Lang, TyKind::Bool | TyKind::Int(_) | TyKind::Float(_)) => {
                    Ok(Owner::Builtin(ty))
                }
                (ImplMark::Lang, TyKind::Adt { .. }) => {
                    Err(self.error(SemaError::LangImplOfType { at }))
                }
                (ImplMark::Lang, TyKind::Array { .. })
                    if scope.len() == 2 && ty == self.owner_ty(Owner::Array) =>
                {
                    Ok(Owner::Array)
                }
                (ImplMark::Lang, TyKind::Ptr { mutability, .. })
                    if scope.len() == 1 && ty == self.owner_ty(Owner::Ptr(mutability)) =>
                {
                    Ok(Owner::Ptr(mutability))
                }
                (ImplMark::Lang, TyKind::Tuple(_)) => {
                    Err(self.error(SemaError::ImplBuiltin { ty, at }))
                }
                // A block for some arguments of an array alone is not checked yet, as one of
                // a struct's; a type reached through a reference takes its functions with
                // `@intrinsic`, which reads its length.
                (
                    ImplMark::Lang,
                    TyKind::Unit
                    | TyKind::Never
                    | TyKind::Ref { .. }
                    | TyKind::Ptr { .. }
                    | TyKind::Array { .. }
                    | TyKind::Fn(_)
                    | TyKind::Param(_)
                    | TyKind::Assoc(_),
                ) => Err(self.error(SemaError::Unsupported { at })),
                (ImplMark::Lang, TyKind::Closure(_)) => {
                    unreachable!("a closure's type is written nowhere")
                }
                (
                    ImplMark::Lang,
                    TyKind::Infer(_) | TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_),
                ) => {
                    unreachable!(
                        "a type written is stated, and no `Str`, slice or `dyn` stands alone"
                    )
                }
            };
            self.program.impls[block].of = ImplOf::Type {
                mark,
                target: Lazy::Done(target),
            };
        }
        for def in self.program.defs.ids() {
            let Def { name, parent, .. } = self.program.defs[def];
            let Some(ImplOf::Type {
                target: Lazy::Done(Ok(owner)),
                ..
            }) = parent.block().map(|block| self.program.impls[block].of)
            else {
                continue;
            };
            if let Some(&first) = self.program.methods.get(&(owner, name)) {
                let (at, first) = (
                    self.program.def_location(def),
                    self.program.def_location(first),
                );
                self.error(SemaError::Redeclared { at, first });
            } else {
                self.program.methods.insert((owner, name), def);
            }
        }
    }

    /// The struct or enum a block with no marker is for, `ty`, written at `at` in `module`
    /// with the block's parameters `scope`: one of its own module, with every parameter its
    /// own, in their order.
    fn own_target(
        &mut self,
        ty: TyId,
        scope: &Range<u32>,
        module: ModuleId,
        at: Location,
    ) -> Result<Owner, Reported> {
        let is_whole = match self.program.types[ty] {
            TyKind::Adt { def, .. } => {
                self.program.generics[def].len() == scope.len() && ty == self.self_ty(def)
            }
            _ => false,
        };
        match self.program.types[ty] {
            TyKind::Adt { def, .. } if self.program.defs[def].module != module => {
                let declared = self.program.def_location(def);
                Err(self.error(SemaError::ImplElsewhere { at, declared }))
            }
            // A block for some arguments of a type alone is not checked yet: its parameters
            // are the type's, in their order.
            TyKind::Adt { .. } if !is_whole => Err(self.error(SemaError::Unsupported { at })),
            TyKind::Adt { def, .. } => Ok(Owner::Adt(def)),
            TyKind::Bool
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Unit
            | TyKind::Never
            | TyKind::Ref { .. }
            | TyKind::Ptr { .. }
            | TyKind::Tuple(_)
            | TyKind::Array { .. } => Err(self.error(SemaError::ImplBuiltin { ty, at })),
            TyKind::Param(_) | TyKind::Assoc(_) | TyKind::Fn(_) => {
                Err(self.error(SemaError::Unsupported { at }))
            }
            TyKind::Error => Err(Reported(())),
            TyKind::Infer(_) => unreachable!("a type written is stated"),
            TyKind::Closure(_) => unreachable!("a closure's type is written nowhere"),
            TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_) => {
                unreachable!("a `Str`, a slice and a `dyn` are reached through a reference alone")
            }
        }
    }

    /// Reports each lang item of another shape than the compiler's, once its variants are
    /// read.
    pub(crate) fn lang_shapes(&mut self) {
        let items: Vec<_> = self.program.lang.iter().collect();
        for (item, def) in items {
            if item.kind() == DefKind::Trait {
                // A marker trait holds no item; another, the items the compiler calls, among
                // any others the library's.
                let is_marker = item.items().is_empty();
                let has_any = self
                    .program
                    .trait_items
                    .keys()
                    .any(|&(owner, _)| owner == def);
                let has_items = item.items().iter().all(|declared| {
                    let name = self.program.symbols.intern(declared.name);
                    let Some(&found) = self.program.trait_items.get(&(def, name)) else {
                        return false;
                    };
                    if self.program.defs[found].kind != declared.kind() {
                        return false;
                    }
                    let Some(params) = declared.params else {
                        return true;
                    };
                    // A function's own parameters, which a call does not state, are none.
                    let is_own_generic =
                        self.program.generics[found].len() != self.program.generics[def].len();
                    // An error in its signature is reported.
                    let arity = self.signature(found).map_or(params.len(), |signature| {
                        self.program.ty_lists[signature.params].len()
                    });
                    !is_own_generic && arity == params.len()
                });
                let is_shape = self.program.generics[def].len() == 1 + item.params().len();
                let is_typed = item != LangItem::Destroy || self.is_destroy_typed(def);
                if (is_marker && has_any) || !has_items || !is_shape || !is_typed {
                    let at = self.program.def_location(def);
                    self.error(SemaError::LangShape { item, at });
                }
                continue;
            }
            if item.kind() == DefKind::Fn {
                // A signature in error is reported.
                if let Ok(signature) = self.signature(def)
                    && !self.is_runtime_typed(item, def, signature)
                {
                    let at = self.program.def_location(def);
                    self.error(SemaError::LangShape { item, at });
                }
                continue;
            }
            if item.kind() == DefKind::Struct {
                // A struct whose fields are in error is reported.
                if self.program.adt_fields(def).is_some() && !self.is_lang_struct(item, def) {
                    let at = self.program.def_location(def);
                    self.error(SemaError::LangShape { item, at });
                }
                continue;
            }
            // An enum whose variants are in error is reported.
            if self.enum_variants(def).is_ok() && !self.is_lang_enum(item, def) {
                let at = self.program.def_location(def);
                self.error(SemaError::LangShape { item, at });
            }
        }
    }

    /// Whether `runtime_alloc` or `runtime_free`, `def`, of `signature`, is declared as an
    /// executable's heap calls it: of no generic parameter and safe, given a `*mut` to a
    /// struct of none first, and `runtime_free` the one `runtime_alloc` is given.
    fn is_runtime_typed(&mut self, item: LangItem, def: DefId, signature: Signature) -> bool {
        let usize_ty = self.intern(TyKind::Int(IntType::Usize));
        let bytes = self.bytes_ptr();
        let program = &*self.program;
        let params = &program.ty_lists[signature.params];
        let Some((&state, rest)) = params.split_first() else {
            return false;
        };
        let is_state = match program.types[state] {
            TyKind::Ptr {
                mutability: Mutability::Mutable,
                pointee,
            } => matches!(
                program.types[pointee],
                TyKind::Adt { def, args } if program.defs[def].kind == DefKind::Struct
                    && args == Program::NO_ARGS
            ),
            _ => false,
        };
        let is_ret = match item {
            LangItem::RuntimeAlloc => {
                *rest == [usize_ty, usize_ty] && program.is_option_of(signature.ret, bytes)
            }
            LangItem::RuntimeFree => {
                *rest == [bytes, usize_ty, usize_ty] && program.types[signature.ret] == TyKind::Unit
            }
            _ => unreachable!("the runtime's functions are these two"),
        };
        // `runtime_alloc`'s first parameter, where it is read without an error.
        let alloc = program.lang.get(LangItem::RuntimeAlloc);
        let is_shared = match alloc.filter(|_| item == LangItem::RuntimeFree) {
            Some(alloc) => match self.signature(alloc) {
                Ok(alloc) => self.program.ty_lists[alloc.params].first() == Some(&state),
                Err(Reported(())) => true,
            },
            None => true,
        };
        self.program.generics[def].is_empty()
            && signature.safety == Safety::Safe
            && is_state
            && is_ret
            && is_shared
    }

    /// `*mut u8`, which the heap gives and takes.
    fn bytes_ptr(&mut self) -> TyId {
        let u8_ty = self.intern(TyKind::Int(IntType::Bits {
            signedness: Signedness::Unsigned,
            width: BitWidth::new(8).expect("8 bits is a width"),
        }));
        self.intern(TyKind::Ptr {
            mutability: Mutability::Mutable,
            pointee: u8_ty,
        })
    }

    /// Whether the trait `Destroy`, `def`, whose `destroy` is found, declares it as the
    /// compiler calls it: given a `&mut` to the value, and giving nothing.
    fn is_destroy_typed(&mut self, def: DefId) -> bool {
        let name = self.program.symbols.intern("destroy");
        let Some(&destroy) = self.program.trait_items.get(&(def, name)) else {
            return false;
        };
        let Ok(signature) = self.signature(destroy) else {
            return true;
        };
        let program = &*self.program;
        let is_self =
            |ty: TyId| matches!(program.types[ty], TyKind::Param(param) if param.index == 0);
        let is_receiver = match program.ty_lists[signature.params] {
            [param] => matches!(
                program.types[param],
                TyKind::Ref { mutability: Mutability::Mutable, pointee } if is_self(pointee)
            ),
            _ => false,
        };
        is_receiver && program.types[signature.ret] == TyKind::Unit
    }

    /// Whether the enum `def`, whose variants are read, has the shape of the lang item
    /// `item`.
    fn is_lang_enum(&self, item: LangItem, def: DefId) -> bool {
        let program = &*self.program;
        let generics = program.generics[def].clone();
        let params =
            &program.generic_params[index::to_usize(generics.start)..index::to_usize(generics.end)];
        let is_param = |ty: TyId, nth: u32| matches!(program.types[ty], TyKind::Param(param) if param.index == nth);
        let variants = program.variants(def);
        params.len() == item.params().len()
            && params
                .iter()
                .all(|param| matches!(param.kind, GenericKind::Ty { .. }))
            && variants.len() == item.variants().len()
            && variants
                .iter()
                .zip(item.variants())
                .all(|(variant, shape)| {
                    let fields = program.fields(variant.fields.clone());
                    program.symbols[variant.name] == *shape.name
                        && match (shape.holds, fields) {
                            (Some(nth), [field]) => is_param(field.ty, nth),
                            (None, []) => true,
                            _ => false,
                        }
                })
    }

    /// Whether `ty` is the lang item `Target`, of its shape, of fields of the shapes of
    /// `Arch` and `Os`: what the compiler builds `target()`'s answer of.
    fn is_lang_target(&mut self, ty: TyId) -> bool {
        let Some(target) = self.program.lang.get(LangItem::Target) else {
            return false;
        };
        let is_target = self.program.types[ty]
            == TyKind::Adt {
                def: target,
                args: Program::NO_ARGS,
            };
        is_target
            && self.struct_fields(target).is_ok()
            && self.is_lang_struct(LangItem::Target, target)
            && [LangItem::Arch, LangItem::Os].into_iter().all(|item| {
                let def = self.program.lang.get(item);
                def.is_some_and(|def| {
                    self.enum_variants(def).is_ok() && self.is_lang_enum(item, def)
                })
            })
    }

    /// Reads the fields of every struct and the variants of every enum, reports each that
    /// holds itself, and lays out the others; then finds which are must-close and which hold
    /// a reference.
    pub(crate) fn structs(&mut self) {
        for def in self.program.defs.ids() {
            match self.program.defs[def].kind {
                DefKind::Struct => {
                    let _fields = self.struct_fields(def);
                }
                DefKind::Enum => {
                    let _variants = self.enum_variants(def);
                }
                _ => {}
            }
        }
        self.program.find_held_params();
        self.nest();
        self.program.find_must_close();
        self.program.find_adt_regions();
        // A default no type takes is read all the same, for what is wrong with it.
        for def in self.program.defs.ids() {
            let start = self.program.generics[def].start;
            for nth in 0..index::from_usize(self.program.generics[def].len()) {
                let param = self.program.generic_params[index::to_usize(start + nth)];
                if let GenericKind::Ty {
                    default: Some(_), ..
                } = param.kind
                {
                    self.default_ty(def, nth);
                }
            }
        }
        let pending = self
            .closing_args
            .take()
            .expect("the arguments wait until here, once");
        for arg in pending {
            self.closing_arg(arg);
        }
    }

    /// Reads the generic parameters of every `impl` block and every definition, in their
    /// order: an item of a block or of a trait takes the block's or the trait's first, and a
    /// trait's first is `Self`. An impl `@derive` stands for takes its type's. Its types are
    /// read where it is named: a default's when first taken.
    pub(crate) fn generics(&mut self) {
        for block in self.program.impls.ids() {
            let ImplBlock { module, node, of } = self.program.impls[block];
            self.enter(module);
            let start = index::from_usize(self.program.generic_params.len());
            // A derived impl's are its type's, which are read below.
            if !matches!(
                of,
                ImplOf::Trait {
                    derived: Some(_),
                    ..
                }
            ) {
                let Node::Impl { generics, .. } = self.node(node) else {
                    unreachable!("a written block's node is its `impl`");
                };
                self.generic_list(generics, start, Defaults::Refused);
            }
            let run = start..index::from_usize(self.program.generic_params.len());
            let row = self.program.impl_generics.push(run);
            debug_assert_eq!(row, block);
        }
        for def in self.program.defs.ids() {
            let Def {
                module,
                node,
                parent,
                ..
            } = self.program.defs[def];
            self.enter(module);
            let start = index::from_usize(self.program.generic_params.len());
            let before = match parent {
                Parent::Module => 0..0,
                Parent::Impl(block) => self.program.impl_generics[block].clone(),
                Parent::Trait(owner) => self.program.generics[owner].clone(),
                Parent::Body(_) => unreachable!("a closure has the parameters of its body"),
            };
            self.program
                .generic_params
                .extend_from_within(index::to_usize(before.start)..index::to_usize(before.end));
            let (list, defaults) = match self.node(node) {
                Node::Fn { generics, .. } => (generics, Defaults::Refused),
                Node::Struct { generics, .. } | Node::Enum { generics, .. } => {
                    (generics, Defaults::Last)
                }
                Node::Trait {
                    attributes,
                    generics,
                    ..
                } => {
                    let name = self.program.symbols.intern("Self");
                    let closing = self.trait_markers(attributes);
                    self.program.generic_params.push(GenericParam {
                        name,
                        kind: GenericKind::Ty {
                            default: None,
                            closing,
                        },
                        node,
                        held: Held::default(),
                    });
                    (generics, Defaults::Refused)
                }
                _ => (NodeList::default(), Defaults::Refused),
            };
            self.generic_list(list, start, defaults);
            let run = start..index::from_usize(self.program.generic_params.len());
            let row = self.program.generics.push(run);
            debug_assert_eq!(row, def);
        }
        for block in self.program.impls.ids() {
            if let ImplOf::Trait {
                derived: Some(def), ..
            } = self.program.impls[block].of
            {
                let run = self.program.generics[def].clone();
                let start = index::from_usize(self.program.generic_params.len());
                self.program
                    .generic_params
                    .extend_from_within(index::to_usize(run.start)..index::to_usize(run.end));
                self.program.impl_generics[block] =
                    start..index::from_usize(self.program.generic_params.len());
            }
        }
    }

    /// Reads a list of generic parameters, the next of the run that starts at `start`, each
    /// pushed even where something is wrong with it, so each stays at the position its
    /// argument is written at.
    fn generic_list(&mut self, list: NodeList, start: u32, defaults: Defaults) {
        let mut first_default = None;
        for nth in 0..list.len() {
            let node = self.nth(list, nth);
            let (name, kind) = match self.node(node) {
                // Its bound is read with every definition's, once traits are.
                Node::TypeParam {
                    attributes,
                    name,
                    default,
                    ..
                } => {
                    let closing = self.param_markers(attributes);
                    let default = default.and_then(|default| match defaults {
                        Defaults::Last => Some(TyDefault {
                            node: default,
                            ty: Lazy::Pending,
                        }),
                        Defaults::Refused => {
                            let at = self.at(default);
                            self.error(SemaError::DefaultRefused { at });
                            None
                        }
                    });
                    (name, GenericKind::Ty { default, closing })
                }
                Node::ValueParam { name, ty } => {
                    (name, GenericKind::Value(self.value_param_ty(ty)))
                }
                _ => unreachable!("a tree with no error holds whole parameters"),
            };
            match (kind, first_default) {
                (
                    GenericKind::Ty {
                        default: Some(_), ..
                    },
                    None,
                ) => first_default = Some(node),
                (
                    GenericKind::Ty {
                        default: Some(_), ..
                    },
                    Some(_),
                ) => {}
                (_, Some(first)) => {
                    let (at, default) = (self.at(node), self.at(first));
                    self.error(SemaError::DefaultNotLast { at, default });
                }
                (_, None) => {}
            }
            let symbol = self.symbol(name);
            let run = index::to_usize(start)..self.program.generic_params.len();
            let first = self.program.generic_params[run]
                .iter()
                .find(|param| param.name == symbol)
                .map(|param| param.node);
            if self.declarable(name).is_ok()
                && let Some(first) = first
            {
                let (Node::TypeParam { name: first, .. } | Node::ValueParam { name: first, .. }) =
                    self.node(first)
                else {
                    unreachable!("a generic parameter's node is its declaration");
                };
                let (at, first) = (self.at_token(name), self.at_token(first));
                self.error(SemaError::Redeclared { at, first });
            }
            self.program.generic_params.push(GenericParam {
                name: symbol,
                kind,
                node,
                held: Held::default(),
            });
        }
    }

    /// Reads the markers of a type parameter: `@must_close` is the one it takes.
    fn param_markers(&mut self, attributes: NodeList) -> Closing {
        let mut closing = Closing::Dropped;
        for nth in 0..attributes.len() {
            let attribute = self.nth(attributes, nth);
            if self.is_marker(attribute, "must_close") {
                closing = Closing::MustClose;
            } else {
                self.unsupported(attribute);
            }
        }
        closing
    }

    /// What a trait's markers say of its `Self`: a trait marked `@must_close` is implemented
    /// for a must-close type, and its default bodies never drop `Self`. Its `@lang` is read
    /// where items are declared.
    fn trait_markers(&mut self, attributes: NodeList) -> Closing {
        let mut closing = Closing::Dropped;
        for nth in 0..attributes.len() {
            let attribute = self.nth(attributes, nth);
            if self.is_lang(attribute) {
                continue;
            }
            if self.is_marker(attribute, "must_close") {
                closing = Closing::MustClose;
            } else {
                self.unsupported(attribute);
            }
        }
        closing
    }

    /// The type of a value parameter, written at `node`: an integer type's name.
    fn value_param_ty(&mut self, node: NodeId) -> Result<IntType, Reported> {
        if self.node(node) == Node::Name
            && let Some(Builtin::Number(NumberType::Int(ty))) =
                Builtin::from_name(self.token_text(self.first_token(node)))
        {
            return Ok(ty);
        }
        let at = self.at(node);
        Err(self.error(SemaError::ValueParamType { at }))
    }

    /// The fields of a struct, as a run of the program's, read once.
    pub(crate) fn struct_fields(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        if let Lazy::Done(fields) = &self.program.struct_fields[def] {
            return fields.clone();
        }
        let fields = self.away(|resolver| {
            resolver.enter_adt(def);
            resolver.read_fields(def)
        });
        self.program.struct_fields[def] = Lazy::Done(fields.clone());
        fields
    }

    /// The variants of an enum, as a run of the program's, read once.
    pub(crate) fn enum_variants(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        if let Lazy::Done(variants) = &self.program.enum_variants[def] {
            return variants.clone();
        }
        let variants = self.away(|resolver| {
            resolver.enter_adt(def);
            resolver.read_variants(def)
        });
        self.program.enum_variants[def] = Lazy::Done(variants.clone());
        variants
    }

    /// Reads the markers of a struct or an enum: `@must_close`, and `@lang`, which the
    /// collector reads.
    fn markers(&mut self, def: DefId, attributes: NodeList) -> Result<(), Reported> {
        let mut result = Ok(());
        for nth in 0..attributes.len() {
            let attribute = self.nth(attributes, nth);
            let Node::Attribute { value } = self.node(attribute) else {
                unreachable!("a marker's node is its attribute");
            };
            // Read where items are declared.
            if self.is_lang(attribute) || self.is_derive(attribute) {
                continue;
            }
            let file = self.program.modules[self.module].file;
            let (ast, text) = (&self.program.asts[file], self.program.files[file].text());
            let error = match LayoutMarker::read(ast, text, attribute) {
                LayoutMarker::C if self.program.defs[def].kind == DefKind::Struct => continue,
                LayoutMarker::C => Some(SemaError::LayoutOfEnum {
                    at: self.at(attribute),
                }),
                LayoutMarker::Malformed => Some(SemaError::LayoutMarker {
                    at: self.at(attribute),
                }),
                LayoutMarker::Other => None,
            };
            if let Some(error) = error {
                result = Err(self.error(error));
            } else if self.node(value) == Node::Name
                && self.token_text(self.first_token(value)) == "must_close"
            {
                self.program.must_close.insert(def, MustClose::Marked);
            } else {
                result = Err(self.unsupported(attribute));
            }
        }
        result
    }

    /// Whether a marker is `@lang`, which the collector reads where items are declared.
    fn is_lang(&self, attribute: NodeId) -> bool {
        let file = self.program.modules[self.module].file;
        let (ast, text) = (&self.program.asts[file], self.program.files[file].text());
        LangMarker::read(ast, text, attribute) != LangMarker::Other
    }

    fn read_fields(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        let Node::Struct {
            attributes,
            members,
            ..
        } = self.node(self.program.defs[def].node)
        else {
            unreachable!("a struct's node is its declaration");
        };
        // What the fields mean is not known under another marker.
        self.markers(def, attributes)?;
        let mut result = Ok(());
        self.fields.clear();
        for nth in 0..members.len() {
            let member = self.nth(members, nth);
            match self.field(def, member) {
                Ok(field) => self.fields.push(field),
                Err(reported) => result = Err(reported),
            }
        }
        // A struct with a field in doubt has no fields, so nothing is said of a value of it.
        result?;
        if self.program.has_c_layout(def) {
            for nth in 0..self.fields.len() {
                let field = self.fields[nth];
                if !self.is_c_field(field.ty) {
                    let Node::FieldDecl { ty, .. } = self.node(field.node) else {
                        unreachable!("a field's node is its declaration");
                    };
                    let at = self.at(ty);
                    self.error(SemaError::LayoutField { at });
                }
            }
        }
        let start = index::from_usize(self.program.fields.len());
        self.program.fields.extend(&self.fields);
        Ok(start..index::from_usize(self.program.fields.len()))
    }

    /// Whether a field of the type `ty` lies as C lays it out: a number, `bool`, a raw
    /// pointer, an array of them or a struct marked `@layout(c)`.
    fn is_c_field(&self, ty: TyId) -> bool {
        match self.program.types[ty] {
            TyKind::Bool
            | TyKind::Int(_)
            | TyKind::Float(_)
            | TyKind::Ptr { .. }
            | TyKind::Error => true,
            TyKind::Array { elem, .. } => self.is_c_field(elem),
            TyKind::Adt { def, .. } => self.program.has_c_layout(def),
            _ => false,
        }
    }

    /// Reads an enum's variants and their fields, which are seen wherever the enum is.
    fn read_variants(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        let Node::Enum {
            attributes,
            variants,
            ..
        } = self.node(self.program.defs[def].node)
        else {
            unreachable!("an enum's node is its declaration");
        };
        let markers = self.markers(def, attributes);
        // An enum with no variant has no value, which nothing written here takes yet.
        if variants.is_empty() {
            let at = self.program.def_location(def);
            return Err(self.error(SemaError::Unsupported { at }));
        }
        markers?;
        let mut result = Ok(());
        let visibility = self.program.defs[def].visibility;
        self.fields.clear();
        self.variants.clear();
        for nth in 0..variants.len() {
            let node = self.nth(variants, nth);
            match self.variant(def, node, visibility) {
                Ok(variant) => self.variants.push(variant),
                Err(reported) => result = Err(reported),
            }
        }
        result?;
        // The fields' runs are of `self.fields` so far, and move with them.
        let fields_start = index::from_usize(self.program.fields.len());
        self.program.fields.extend(&self.fields);
        let start = index::from_usize(self.program.variants.len());
        for variant in &mut self.variants {
            variant.fields = variant.fields.start + fields_start..variant.fields.end + fields_start;
        }
        self.program.variants.append(&mut self.variants);
        Ok(start..index::from_usize(self.program.variants.len()))
    }

    /// Reads one variant of an enum seen as `visibility`, its fields the next of
    /// `self.fields`.
    fn variant(
        &mut self,
        owner: DefId,
        node: NodeId,
        visibility: Visibility,
    ) -> Result<Variant, Reported> {
        let Node::Variant {
            attributes,
            name,
            fields,
        } = self.node(node)
        else {
            unreachable!("an enum's variants are variants");
        };
        if !attributes.is_empty() {
            return Err(self.unsupported(self.nth(attributes, 0)));
        }
        // A lang item declares the names of its variants, as `Some`.
        let text = self.token_text(name);
        let is_lang = self
            .program
            .lang
            .item_of(owner)
            .is_some_and(|item| item.variants().iter().any(|variant| variant.name == text));
        if !is_lang {
            self.declarable(name)?;
        }
        let symbol = self.symbol(name);
        let position = index::from_usize(self.variants.len());
        if let Some(&first) = self.program.variant_indices.get(&(owner, symbol)) {
            let first = self.variants[index::to_usize(first)].node;
            let Node::Variant { name: first, .. } = self.node(first) else {
                unreachable!("a variant's node is its declaration");
            };
            let (at, first) = (self.at_token(name), self.at_token(first));
            return Err(self.error(SemaError::Redeclared { at, first }));
        }
        // A function of the enum's is named as a variant is: `Shape.Circle`.
        if let Some(&method) = self.program.methods.get(&(Owner::Adt(owner), symbol)) {
            let (at, first) = (self.program.def_location(method), self.at_token(name));
            self.error(SemaError::Redeclared { at, first });
        }
        self.program
            .variant_indices
            .insert((owner, symbol), position);
        let start = index::from_usize(self.fields.len());
        let mut result = Ok(());
        for nth in 0..fields.len() {
            let member = self.nth(fields, nth);
            let Node::FieldDecl {
                attributes,
                visibility: written,
                name: field_name,
                ty,
            } = self.node(member)
            else {
                result = Err(self.unsupported(member));
                continue;
            };
            if !attributes.is_empty() {
                result = Err(self.unsupported(self.nth(attributes, 0)));
                continue;
            }
            if written == Visibility::Public {
                let at = self.at(member);
                result = Err(self.error(SemaError::PubInVariant { at }));
                continue;
            }
            let Node::Name = self.node(field_name) else {
                result = Err(self.unsupported(field_name));
                continue;
            };
            let token = self.first_token(field_name);
            if let Err(reported) = self.declarable(token) {
                result = Err(reported);
                continue;
            }
            let field_symbol = self.symbol(token);
            let first = self.fields[index::to_usize(start)..]
                .iter()
                .find(|field| field.name == field_symbol)
                .map(|field| field.node);
            if let Some(first) = first {
                let Node::FieldDecl { name: first, .. } = self.node(first) else {
                    unreachable!("a field's node is its declaration");
                };
                let (at, first) = (self.at_token(token), self.at(first));
                result = Err(self.error(SemaError::Redeclared { at, first }));
                continue;
            }
            let ty = self.ty(ty, visibility);
            self.fields.push(Field {
                name: field_symbol,
                ty,
                visibility,
                node: member,
            });
        }
        result?;
        Ok(Variant {
            name: symbol,
            fields: start..index::from_usize(self.fields.len()),
            node,
        })
    }

    /// Reads one member of a struct, the next of `self.fields`.
    fn field(&mut self, owner: DefId, member: NodeId) -> Result<Field, Reported> {
        let Node::FieldDecl {
            attributes,
            visibility,
            name,
            ty,
        } = self.node(member)
        else {
            return Err(self.unsupported(member));
        };
        if !attributes.is_empty() {
            return Err(self.unsupported(self.nth(attributes, 0)));
        }
        let Node::Name = self.node(name) else {
            return Err(self.unsupported(name));
        };
        let token = self.first_token(name);
        self.declarable(token)?;
        let symbol = self.symbol(token);
        let position = index::from_usize(self.fields.len());
        // An entry stays where the struct turns out to have no fields, and is never read: a
        // field is looked up in a struct whose fields were read.
        if let Some(&first) = self.program.field_indices.get(&(owner, symbol)) {
            let Node::FieldDecl { name: first, .. } =
                self.node(self.fields[index::to_usize(first)].node)
            else {
                unreachable!("a field's node is its declaration");
            };
            let (at, first) = (self.at_token(token), self.at(first));
            return Err(self.error(SemaError::Redeclared { at, first }));
        }
        self.program.field_indices.insert((owner, symbol), position);
        // A field is seen outside its module where it and its struct both are `pub`.
        let seen = Self::seen(self.program.defs[owner].visibility, visibility);
        Ok(Field {
            name: symbol,
            ty: self.ty(ty, seen),
            visibility,
            node: member,
        })
    }

    /// Walks every struct and enum after those it holds by value, in a field or in a tuple
    /// a field is. One that holds itself is reported at the field that closes the circle,
    /// whose type becomes an error; every other is laid out. Each one's fields are walked
    /// once, on a stack of the walk's own, as types nest without a bound.
    fn nest(&mut self) {
        let mut visits = vec![Visit::Unseen; index::to_usize(self.program.defs.len())];
        // The structs and enums from the first to the one being read, each with its edges
        // still to walk: a run of `edges`, which holds those of every one open, each one's
        // after those of the one below it.
        let mut open: Vec<(DefId, Range<usize>)> = Vec::new();
        // A field, and a struct or an enum it holds by value.
        let mut edges: Vec<(u32, DefId)> = Vec::new();
        for root in self.program.defs.ids() {
            if visits[index::to_usize(root.index())] != Visit::Unseen {
                continue;
            }
            self.open(root, &mut visits, &mut open, &mut edges);
            while let Some((def, rest)) = open.last_mut() {
                let def = *def;
                let Some(edge) = rest.next() else {
                    visits[index::to_usize(def.index())] = Visit::Done;
                    // Its edges are the last of `edges`, as every one it opened is done.
                    let (_, run) = open.pop().expect("it has a last");
                    edges.truncate(run.end);
                    self.lay_out(def);
                    continue;
                };
                let (field, inner) = edges[edge];
                let field = index::to_usize(field);
                match visits[index::to_usize(inner.index())] {
                    Visit::Unseen => self.open(inner, &mut visits, &mut open, &mut edges),
                    // A field whose type already closed a circle holds nothing more.
                    Visit::Open
                        if self.program.types[self.program.fields[field].ty] != TyKind::Error =>
                    {
                        self.enter(self.program.defs[def].module);
                        let Node::FieldDecl { ty, .. } = self.node(self.program.fields[field].node)
                        else {
                            unreachable!("a field's node is its declaration");
                        };
                        let at = self.at(ty);
                        self.error(SemaError::Cycle { def: inner, at });
                        self.program.fields[field].ty = self.intern(TyKind::Error);
                    }
                    Visit::Open | Visit::Done => {}
                }
            }
        }
    }

    /// Starts the walk of one definition: a struct or an enum with fields goes on the stack,
    /// with an edge for each struct or enum a field holds by value.
    fn open(
        &self,
        def: DefId,
        visits: &mut [Visit],
        open: &mut Vec<(DefId, Range<usize>)>,
        edges: &mut Vec<(u32, DefId)>,
    ) {
        let slot = index::to_usize(def.index());
        let Some(fields) = self.program.adt_fields(def) else {
            visits[slot] = Visit::Done;
            return;
        };
        visits[slot] = Visit::Open;
        let start = edges.len();
        for field in fields {
            self.held(field, self.program.fields[index::to_usize(field)].ty, edges);
        }
        open.push((def, start..edges.len()));
    }

    /// Adds an edge from `field` for each struct or enum a value of `ty` holds by value:
    /// one with arguments, and each of its arguments it holds so.
    fn held(&self, field: u32, ty: TyId, edges: &mut Vec<(u32, DefId)>) {
        match self.program.types[ty] {
            TyKind::Adt { def, args } => {
                edges.push((field, def));
                let start = index::to_usize(self.program.generics[def].start);
                for (nth, &arg) in self.program.args[args].iter().enumerate() {
                    if let Arg::Ty(arg) = arg
                        && self.program.generic_params[start + nth].held.by_value
                    {
                        self.held(field, arg, edges);
                    }
                }
            }
            TyKind::Tuple(fields) => {
                for inner in &self.program.tuples[fields] {
                    self.held(field, inner.ty, edges);
                }
            }
            TyKind::Array { elem, .. } => self.held(field, elem, edges),
            _ => {}
        }
    }

    /// Lays out a struct or an enum of no parameters whose fields are read, after those it
    /// holds; a generic one is laid out for each type with its arguments a body holds.
    fn lay_out(&mut self, def: DefId) {
        if !self.program.generics[def].is_empty() {
            return;
        }
        let fields = self
            .program
            .adt_fields(def)
            .expect("the walk opens a type whose fields are read");
        for field in fields {
            self.program
                .fill(self.program.fields[index::to_usize(field)].ty);
        }
        let ty = self.intern(TyKind::Adt {
            def,
            args: Program::NO_ARGS,
        });
        self.program.lay_out(ty);
    }
}
