use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use hype_collections::index;
use hype_source::{FileId, Location};
use hype_syntax::{Node, NodeId, NodeList, NumberType, TokenId, Visibility};

use crate::program::Program;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefId, DefKind};
use crate::program::error::{Expected, SemaError};
use crate::program::field::Field;
use crate::program::lazy::Lazy;
use crate::program::module::{Entity, Import, ModuleId};
use crate::program::package::Symbol;
use crate::program::reported::Reported;
use crate::program::signature::Signature;
use crate::program::ty::{TyId, TyKind};
use crate::value::layout::Layout;

pub(crate) mod collect;

/// The program as one module sees it: what each name written in the module's file stands
/// for, and what each declaration it reaches states.
pub(crate) struct Resolver<'p> {
    pub(crate) program: &'p mut Program,
    module: ModuleId,
    /// The module's file.
    file: FileId,
    /// The names of a path being read.
    path: Vec<Symbol>,
    path_tokens: Vec<TokenId>,
    /// The types of a list being read.
    tys: Vec<TyId>,
    /// The fields of a struct being read.
    fields: Vec<Field>,
}

/// What a name stands for where no binding of a body has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Named {
    Module(ModuleId),
    Def(DefId),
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

/// Where the walk over the structs is with one of them.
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
        Self {
            program,
            module,
            file,
            path: Vec::new(),
            path_tokens: Vec::new(),
            tys: Vec::new(),
            fields: Vec::new(),
        }
    }

    /// Moves to another module.
    pub(crate) fn enter(&mut self, module: ModuleId) {
        self.module = module;
        self.file = self.program.modules[module].file;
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
        if let Some(builtin) = Builtin::from_name(self.token_text(token)) {
            return Ok(Named::Builtin(builtin));
        }
        let at = self.at_token(token);
        Err(self.error(SemaError::Unresolved { at }))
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
    /// beside it.
    pub(crate) fn imports(&mut self) {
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

        let modules = &self.program.packages[self.program.modules[self.module].package].modules;
        let whole = self.program.paths.intern(&self.path);
        let parent = self.program.paths.intern(&self.path[..self.path.len() - 1]);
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
        let named = match self.node(node) {
            Node::Unit => return self.intern(TyKind::Unit),
            Node::Paren { inner } => return self.ty(inner, visibility),
            Node::Name => self.name(self.first_token(node)),
            Node::Field { base, name } => self.module_at(base).and_then(|module| {
                let def = self.member(module, name)?;
                Ok(Named::Def(def))
            }),
            _ => Err(self.unsupported(node)),
        };
        let ty = match named {
            Ok(Named::Builtin(Builtin::Number(NumberType::Int(ty)))) => TyKind::Int(ty),
            Ok(Named::Builtin(Builtin::Number(NumberType::Float(ty)))) => TyKind::Float(ty),
            Ok(Named::Builtin(Builtin::Bool)) => TyKind::Bool,
            Ok(Named::Builtin(Builtin::Never)) => TyKind::Never,
            Ok(Named::Builtin(Builtin::Unchecked)) => {
                self.unsupported(node);
                TyKind::Error
            }
            Ok(Named::Def(def)) => match self.program.defs[def].kind {
                DefKind::Struct => {
                    self.held_to(visibility, def, node);
                    TyKind::Adt { def }
                }
                DefKind::Fn | DefKind::ExternFn => self.not_a_type(node),
                // Reported where it is declared.
                DefKind::Enum => {
                    self.held_to(visibility, def, node);
                    TyKind::Error
                }
                DefKind::Trait | DefKind::Effect | DefKind::Comptime => TyKind::Error,
            },
            Ok(Named::Module(_)) => self.not_a_type(node),
            Err(Reported(())) => TyKind::Error,
        };
        self.intern(ty)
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
            Named::Def(_) | Named::Builtin(_) => Err(self.unsupported(node)),
        }
    }

    /// What the declaration of a function states, read once.
    pub(crate) fn signature(&mut self, def: DefId) -> Result<Signature, Reported> {
        if let Lazy::Done(signature) = self.program.signatures[def] {
            return signature;
        }
        let home = self.module;
        self.enter(self.program.defs[def].module);
        let signature = self.read_signature(self.program.defs[def]);
        self.enter(home);
        self.program.signatures[def] = Lazy::Done(signature);
        signature
    }

    fn read_signature(&mut self, function: Def) -> Result<Signature, Reported> {
        let visibility = function.visibility;
        let Node::Fn {
            attributes,
            generics,
            params,
            ret,
            uses,
            ..
        } = self.node(function.node)
        else {
            unreachable!("a function's node is its declaration");
        };
        let mut unsupported = Ok(());
        for list in [attributes, generics, uses] {
            if !list.is_empty() {
                unsupported = Err(self.unsupported(self.nth(list, 0)));
            }
        }
        unsupported?;
        self.tys.clear();
        for nth in 0..params.len() {
            let Node::Param { ty, .. } = self.node(self.nth(params, nth)) else {
                unreachable!("a tree with no error holds whole parameters");
            };
            let ty = self.ty(ty, visibility);
            self.tys.push(ty);
        }
        let params = self.program.ty_lists.intern(&self.tys);
        let ret = match ret {
            Some(ret) => self.ty(ret, visibility),
            None => self.intern(TyKind::Unit),
        };
        Ok(Signature { params, ret })
    }

    /// Reads the fields of every struct, reports each struct that holds itself, and lays
    /// out the others.
    pub(crate) fn structs(&mut self) {
        for def in self.program.defs.ids() {
            if self.program.defs[def].kind == DefKind::Struct {
                let _fields = self.struct_fields(def);
            }
        }
        self.nest();
    }

    /// The fields of a struct, as a run of the program's, read once.
    pub(crate) fn struct_fields(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        if let Lazy::Done(fields) = &self.program.struct_fields[def] {
            return fields.clone();
        }
        let home = self.module;
        self.enter(self.program.defs[def].module);
        let fields = self.read_fields(def);
        self.enter(home);
        self.program.struct_fields[def] = Lazy::Done(fields.clone());
        fields
    }

    fn read_fields(&mut self, def: DefId) -> Result<Range<u32>, Reported> {
        let Node::Struct {
            attributes,
            generics,
            members,
            ..
        } = self.node(self.program.defs[def].node)
        else {
            unreachable!("a struct's node is its declaration");
        };
        let mut result = Ok(());
        for list in [attributes, generics] {
            if !list.is_empty() {
                result = Err(self.unsupported(self.nth(list, 0)));
            }
        }
        // What the fields mean is not known under a marker or with parameters.
        result?;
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
        let start = index::from_usize(self.program.fields.len());
        self.program.fields.extend(&self.fields);
        Ok(start..index::from_usize(self.program.fields.len()))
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
        let seen = match (self.program.defs[owner].visibility, visibility) {
            (Visibility::Public, Visibility::Public) => Visibility::Public,
            (Visibility::Private, _) | (_, Visibility::Private) => Visibility::Private,
        };
        Ok(Field {
            name: symbol,
            ty: self.ty(ty, seen),
            visibility,
            offset: 0,
            node: member,
        })
    }

    /// Walks every struct after the structs it holds. One that holds itself through fields
    /// is reported at the field that closes the circle, whose type becomes an error; every
    /// other is laid out. Each struct's fields are walked once, on a stack of the walk's own,
    /// as structs nest without a bound.
    fn nest(&mut self) {
        let mut visits = vec![Visit::Unseen; index::to_usize(self.program.defs.len())];
        // The structs from the first to the one being read, each with its next field.
        let mut open: Vec<(DefId, Range<u32>)> = Vec::new();
        for root in self.program.defs.ids() {
            if visits[index::to_usize(root.index())] != Visit::Unseen {
                continue;
            }
            self.open(root, &mut visits, &mut open);
            while let Some((def, rest)) = open.last_mut() {
                let def = *def;
                let Some(field) = rest.next() else {
                    visits[index::to_usize(def.index())] = Visit::Done;
                    open.pop();
                    self.lay_out(def);
                    continue;
                };
                let field = index::to_usize(field);
                let TyKind::Adt { def: inner } = self.program.types[self.program.fields[field].ty]
                else {
                    continue;
                };
                match visits[index::to_usize(inner.index())] {
                    Visit::Unseen => self.open(inner, &mut visits, &mut open),
                    Visit::Open => {
                        self.enter(self.program.defs[def].module);
                        let Node::FieldDecl { ty, .. } = self.node(self.program.fields[field].node)
                        else {
                            unreachable!("a field's node is its declaration");
                        };
                        let at = self.at(ty);
                        self.error(SemaError::Cycle { def: inner, at });
                        self.program.fields[field].ty = self.intern(TyKind::Error);
                    }
                    Visit::Done => {}
                }
            }
        }
    }

    /// Lays out a struct whose fields are read, after the structs it holds: each field at
    /// its alignment, in the order declared. A struct with a field that has no layout, as
    /// its type is an error, has none either.
    fn lay_out(&mut self, def: DefId) {
        let Lazy::Done(Ok(fields)) = &self.program.struct_fields[def] else {
            unreachable!("the walk opens a struct whose fields are read");
        };
        let mut layout = Layout::EMPTY;
        for field in fields.clone() {
            let field = index::to_usize(field);
            let Some(of_field) = self.program.layout(self.program.fields[field].ty) else {
                return;
            };
            let Some((extended, offset)) = layout.extend(of_field) else {
                return self.too_large(def);
            };
            self.program.fields[field].offset = offset;
            layout = extended;
        }
        let Some(layout) = layout.pad_to_align() else {
            return self.too_large(def);
        };
        let ty = self.intern(TyKind::Adt { def });
        self.program.layouts.insert(ty, layout);
    }

    fn too_large(&mut self, def: DefId) {
        let at = self.program.def_location(def);
        self.error(SemaError::TooLarge { at });
    }

    /// Starts the walk of one definition: a struct with fields goes on the stack.
    fn open(&self, def: DefId, visits: &mut [Visit], open: &mut Vec<(DefId, Range<u32>)>) {
        let slot = index::to_usize(def.index());
        if let Lazy::Done(Ok(fields)) = &self.program.struct_fields[def] {
            visits[slot] = Visit::Open;
            open.push((def, fields.clone()));
        } else {
            visits[slot] = Visit::Done;
        }
    }
}
