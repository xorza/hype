use alloc::vec::Vec;

use collections::{BitSet, index};
use syntax::{Ast, Linkage, Node, NodeId, NodeList, Safety, TokenId, TokenKind, Visibility};

use crate::program::Program;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefId, DefKind, Parent};
use crate::program::error::SemaError;
use crate::program::error::lang_error::LangError;
use crate::program::error::marker_error::MarkerError;
use crate::program::error::resolve_error::{Holder, ResolveError};
use crate::program::error::trait_error::TraitError;
use crate::program::impl_block::{ImplBlock, ImplMark, ImplOf};
use crate::program::lang::{LangItem, LangMarker};
use crate::program::lazy::Lazy;
use crate::program::module::{Module, ModuleId};
use crate::program::reflected::Reflected;
use crate::program::reported::Reported;

/// The first pass: every module's items become definitions, each under its name, and the
/// functions of its `impl` blocks with them. A package comes after those it depends on, so of two
/// of one lang item theirs is the first.
pub(crate) struct Collector<'p> {
    pub(crate) program: &'p mut Program,
}

impl Collector<'_> {
    pub(crate) fn run(&mut self) {
        for module in self.modules_in_order() {
            self.parents_at_top(module);
            let file = self.program.modules[module].file;
            let root = self.program.asts[file].node(self.program.asts[file].root());
            let Node::File { items, .. } = root else {
                self.options(module);
                continue;
            };
            for nth in 0..items.len() {
                let item = self.nth(module, items, nth);
                self.item(module, item);
            }
        }
        self.trait_functions();
    }

    /// Lists the functions of the traits by their names, once every item is read.
    fn trait_functions(&mut self) {
        let program = &mut *self.program;
        let functions = program
            .trait_items
            .iter()
            .filter(|&(_, &def)| program.defs[def].kind == DefKind::Fn);
        let mut found: Vec<_> = functions.map(|(&(of, name), _)| (name, of)).collect();
        found.sort_unstable();
        program.trait_functions = found;
    }

    /// The modules of each package after those of the packages it depends on, `core` first, and
    /// otherwise as they were added.
    fn modules_in_order(&self) -> Vec<ModuleId> {
        let Program {
            packages,
            modules,
            core,
            ..
        } = &*self.program;
        let mut seen = BitSet::new(packages.len());
        let mut ordered = Vec::new();
        // Each with whether what it depends on is ordered.
        let mut open = Vec::new();
        for root in core.iter().copied().chain(packages.ids()) {
            open.push((root, false));
            while let Some((package, is_ready)) = open.pop() {
                if is_ready {
                    ordered.extend(modules.ids().filter(|&id| modules[id].package == package));
                } else if !seen.contains(package) {
                    seen.insert(package);
                    open.push((package, true));
                    let dependencies = packages[package].dependencies.values();
                    open.extend(dependencies.map(|&dependency| (dependency, false)));
                }
            }
        }
        ordered
    }

    /// Declares the options of a package, whose module `module` is its manifest.
    fn options(&mut self, module: ModuleId) {
        let package = &self.program.packages[self.program.modules[module].package];
        let manifest = package.manifest.as_ref();
        let options = manifest.expect("a manifest that declares options is read");
        for option in options.options().to_vec() {
            self.declare(module, option.field, Parent::Module);
        }
    }

    /// Reports each `pub(parent)` of a module with none above it.
    fn parents_at_top(&mut self, module: ModuleId) {
        let Module { file, parent, .. } = self.program.modules[module];
        if !self.program.paths[parent].is_empty() {
            return;
        }
        let tokens = self.program.asts[file].tokens();
        let kind = |id: TokenId| tokens.get(id).kind;
        // Nothing else in the language has a `(` after a `pub`.
        let found: Vec<_> = tokens
            .ids()
            .zip(tokens.ids().skip(1))
            .filter(|&(first, next)| {
                kind(first) == TokenKind::KwPub && kind(next) == TokenKind::LParen
            })
            .map(|(first, _)| first)
            .collect();
        for token in found {
            let at = self.program.token_location(file, token);
            self.program
                .errors
                .push(SemaError::Resolve(ResolveError::ParentAtTop { at }));
        }
    }

    fn nth(&self, module: ModuleId, list: NodeList, nth: u32) -> NodeId {
        let file = self.program.modules[module].file;
        self.program.asts[file].list(list)[index::to_usize(nth)]
    }

    /// Reports the item at `node`, of a kind that `holder` holds none of.
    fn misplaced(&mut self, holder: Holder, module: ModuleId, node: NodeId) {
        let file = self.program.modules[module].file;
        let at = self.program.node_location(file, node);
        self.program
            .errors
            .push(SemaError::Resolve(ResolveError::ItemPlace { holder, at }));
    }

    /// Reports the marker `attribute` of an `impl` block or a `comptime` binding, which takes none
    /// such.
    fn refuse_marker(&mut self, module: ModuleId, attribute: NodeId) {
        let file = self.program.modules[module].file;
        let at = self.program.node_location(file, attribute);
        let error = self.program.misplaced_marker(file, attribute);
        self.program
            .errors
            .push(error.unwrap_or(SemaError::Marker(MarkerError::MarkerPlace { at })));
    }

    fn item(&mut self, module: ModuleId, item: NodeId) {
        let file = self.program.modules[module].file;
        match self.program.asts[file].node(item) {
            Node::Impl {
                attributes,
                safety,
                implemented,
                items,
                ..
            } => {
                let ast = &self.program.asts[file];
                let text = self.program.files[file].text();
                let markers = ast.list(attributes);
                let lang_of = |marker| match LangMarker::read(ast, text, marker) {
                    LangMarker::Bare => Some(ImplMark::Lang),
                    LangMarker::Named(name)
                        if ast.tokens().text(text, ast.token_range(name).0) == "integer" =>
                    {
                        Some(ImplMark::Integer)
                    }
                    LangMarker::Named(_) | LangMarker::Malformed | LangMarker::Other => None,
                };
                if let Some(&named) = markers.iter().find(|&&marker| {
                    lang_of(marker).is_none()
                        && LangMarker::read(ast, text, marker) != LangMarker::Other
                }) {
                    let at = self.program.node_location(file, named);
                    self.program
                        .errors
                        .push(SemaError::Lang(LangError::LangForm { at }));
                    return;
                }
                let (mark, other) = match *markers {
                    [marker] => match lang_of(marker) {
                        Some(mark) => (mark, None),
                        // Of an effect, which its header tells.
                        None if implemented.is_some() && is_default(ast, text, marker) => {
                            (ImplMark::Own, None)
                        }
                        None => (ImplMark::Own, Some(marker)),
                    },
                    [] => (ImplMark::Own, None),
                    [first, ..] => (ImplMark::Own, Some(first)),
                };
                // What its functions mean is not known under another marker, so none of them is
                // declared.
                if let Some(marker) = other {
                    return self.refuse_marker(module, marker);
                }
                let of = match (implemented, mark) {
                    (None, _) if safety == Safety::Unsafe => {
                        let at = self.program.node_location(file, item);
                        self.program
                            .errors
                            .push(SemaError::Trait(TraitError::ImplUnsafe { at }));
                        return;
                    }
                    (None, _) => ImplOf::Type {
                        mark,
                        target: Lazy::Pending,
                    },
                    (Some(_), ImplMark::Own) => ImplOf::Trait {
                        derived: None,
                        safety,
                        header: Lazy::Pending,
                    },
                    (Some(_), ImplMark::Lang | ImplMark::Integer) => {
                        let at = self.program.node_location(file, markers[0]);
                        self.program
                            .errors
                            .push(SemaError::Lang(LangError::LangForm { at }));
                        return;
                    }
                };
                let block = self.program.impls.push(ImplBlock {
                    module,
                    node: item,
                    of,
                });
                for nth in 0..items.len() {
                    let member = self.nth(module, items, nth);
                    match (self.program.asts[file].node(member), of) {
                        (Node::Fn { .. }, _)
                        | (Node::AssocType { .. }, ImplOf::Trait { .. })
                        | (Node::ComptimeLet { .. }, ImplOf::Type { .. }) => {
                            self.declare(module, member, Parent::Impl(block));
                        }
                        (Node::Test { name, .. }, _) => {
                            let at = self.program.token_location(file, name);
                            self.program
                                .errors
                                .push(SemaError::Marker(MarkerError::TestPlace { at }));
                        }
                        (_, ImplOf::Type { .. }) => self.misplaced(Holder::Impl, module, member),
                        (_, ImplOf::Trait { .. }) => {
                            self.misplaced(Holder::ImplOfTrait, module, member);
                        }
                    }
                }
            }
            Node::Let { .. } => {
                let at = self.program.node_location(file, item);
                self.program
                    .errors
                    .push(SemaError::Resolve(ResolveError::GlobalBinding { at }));
            }
            // Resolved once every module's items are known.
            Node::Use { .. } => {}
            Node::Test {
                attributes, name, ..
            } => {
                for nth in 0..attributes.len() {
                    let attribute = self.nth(module, attributes, nth);
                    let at = self.program.node_location(file, attribute);
                    self.program
                        .errors
                        .push(SemaError::Marker(MarkerError::TestMarker { at }));
                }
                self.test(module, item, name);
            }
            // An associated type stands in a trait or in an impl of one.
            Node::AssocType { .. } => self.misplaced(Holder::Module, module, item),
            _ => self.declare(module, item, Parent::Module),
        }
    }

    /// Declares a test, whose name is that of no other test of its module.
    fn test(&mut self, module: ModuleId, item: NodeId, name: TokenId) {
        let file = self.program.modules[module].file;
        let text = self.program.files[file].text();
        let name_text = self.program.asts[file].tokens().text(text, name);
        let symbol = self.program.symbols.intern(name_text);
        if let Some(&first) = self.program.modules[module].tests.get(&symbol) {
            let at = self.program.token_location(file, name);
            let first = self.program.def_location(first);
            let error = SemaError::Resolve(ResolveError::Redeclared { at, first });
            self.program.errors.push(error);
            return;
        }
        let def = self.program.push_def(Def {
            kind: DefKind::Fn,
            name: symbol,
            module,
            node: item,
            visibility: Visibility::Private,
            parent: Parent::Module,
        });
        self.program.modules[module].tests.insert(symbol, def);
    }

    /// Declares an item that has a name: one of a module, under the name; a function of a
    /// type's `impl` block, which is found by its type once the block's is known; or an item of
    /// a trait or of an impl of one, under its name there. A trait's items, and the impls a
    /// struct's or an enum's `@derive` stands for, are declared with it.
    fn declare(&mut self, module: ModuleId, item: NodeId, parent: Parent) {
        let file = self.program.modules[module].file;
        let ast = &self.program.asts[file];
        let (kind, name, visibility, attributes) = match ast.node(item) {
            Node::Fn {
                attributes,
                visibility,
                linkage,
                name,
                ..
            } => {
                let kind = match linkage {
                    Linkage::Own => DefKind::Fn,
                    Linkage::Extern => DefKind::ExternFn,
                };
                let at = self.program.token_location(file, name);
                if parent != Parent::Module && linkage == Linkage::Extern {
                    self.program
                        .errors
                        .push(SemaError::Trait(TraitError::ExternInImpl { at }));
                    return;
                }
                (kind, name, visibility, Some(attributes))
            }
            Node::Struct {
                attributes,
                visibility,
                name,
                ..
            } => (DefKind::Struct, name, visibility, Some(attributes)),
            Node::Enum {
                attributes,
                visibility,
                name,
                ..
            } => (DefKind::Enum, name, visibility, Some(attributes)),
            Node::Trait {
                attributes,
                visibility,
                safety,
                name,
                ..
            } => {
                if safety == Safety::Unsafe && self.program.is_unsafe_refused(module) {
                    let at = self.program.token_location(file, name);
                    self.program
                        .errors
                        .push(SemaError::Resolve(ResolveError::UnsafeRefused { at }));
                }
                (DefKind::Trait, name, visibility, Some(attributes))
            }
            Node::Effect {
                attributes,
                visibility,
                name,
                ..
            } => (DefKind::Effect, name, visibility, Some(attributes)),
            Node::ComptimeLet {
                attributes,
                visibility,
                name,
                ..
            } => (DefKind::Comptime, name, visibility, Some(attributes)),
            Node::Labeled { name, .. } => (DefKind::Comptime, name, Visibility::Exported, None),
            Node::AssocType { name, .. } => (DefKind::AssocType, name, Visibility::Private, None),
            node => unreachable!("{node:?} is no item of a file that parses"),
        };
        // A trait's items are seen where it is.
        let visibility = match parent {
            Parent::Trait(def) => self.program.defs[def].visibility,
            Parent::Module | Parent::Impl(_) => visibility,
            Parent::Struct(_) | Parent::Body(_) => {
                unreachable!("a default and a closure are declared with what they are in")
            }
        };
        let at = self.program.token_location(file, name);
        let lang = attributes.map_or(Ok(None), |attributes| {
            self.lang(module, kind, name, attributes)
        });
        let ast = &self.program.asts[file];
        let text = self.program.files[file].text();
        let name_text = ast.tokens().text(text, name);
        // `value.drop()` is the language's on every type, so no type declares it; a lang item
        // alone declares the name it stands for, and one whose marker is wrong is reported. No constant
        // of a type has the name of what is read of one, as `Self.fields`.
        if lang == Ok(None)
            && (Builtin::from_name(name_text).is_some()
                || (parent != Parent::Module && name_text == "drop")
                || (matches!(parent, Parent::Impl(_))
                    && kind == DefKind::Comptime
                    && Reflected::OF_TYPE.contains(&name_text)))
        {
            self.program
                .errors
                .push(SemaError::Resolve(ResolveError::ReservedName { at }));
            return;
        }
        // The second of a lang item is not declared, as the first holds its name.
        if let Ok(Some(item)) = lang
            && let Some(first) = self.program.lang.get(item)
        {
            let first = self.program.def_location(first);
            let error = SemaError::Lang(LangError::LangTwice { item, at, first });
            self.program.errors.push(error);
            return;
        }
        let symbol = self.program.symbols.intern(name_text);
        let first = match parent {
            Parent::Module => self.program.modules[module].items.get(&symbol),
            Parent::Trait(def) => self.program.trait_items.get(&(def, symbol)),
            Parent::Impl(block) => self.program.impl_items.get(&(block, symbol)),
            Parent::Struct(_) | Parent::Body(_) => {
                unreachable!("a default and a closure are declared with what they are in")
            }
        };
        if let Some(&first) = first {
            let first = self.program.def_location(first);
            self.program
                .errors
                .push(SemaError::Resolve(ResolveError::Redeclared { at, first }));
            return;
        }
        if let Some(attributes) = attributes {
            self.deprecated(module, item, parent, attributes);
        }
        let def = self.program.push_def(Def {
            kind,
            name: symbol,
            module,
            node: item,
            visibility,
            parent,
        });
        match parent {
            Parent::Module => {
                self.program.modules[module].items.insert(symbol, def);
            }
            Parent::Trait(owner) => {
                self.program.trait_items.insert((owner, symbol), def);
            }
            // A type's functions and constants are found by the type, once it is read.
            Parent::Impl(block) => {
                if matches!(self.program.impls[block].of, ImplOf::Trait { .. }) {
                    self.program.impl_items.insert((block, symbol), def);
                }
            }
            Parent::Struct(_) | Parent::Body(_) => {
                unreachable!("a default and a closure are declared with what they are in")
            }
        }
        if let Ok(Some(item)) = lang {
            self.program.lang.set(item, def);
        }
        match self.program.asts[file].node(item) {
            Node::Trait { items, .. } | Node::Effect { items, .. } => {
                for nth in 0..items.len() {
                    let member = self.nth(module, items, nth);
                    match (self.program.asts[file].node(member), kind) {
                        (Node::Fn { .. }, _) | (Node::AssocType { .. }, DefKind::Trait) => {
                            self.declare(module, member, Parent::Trait(def));
                        }
                        (Node::Test { name, .. }, _) => {
                            let at = self.program.token_location(file, name);
                            self.program
                                .errors
                                .push(SemaError::Marker(MarkerError::TestPlace { at }));
                        }
                        (_, DefKind::Effect) => self.misplaced(Holder::Effect, module, member),
                        _ => self.misplaced(Holder::Trait, module, member),
                    }
                }
            }
            Node::Struct {
                attributes,
                members,
                ..
            } => {
                self.derives(module, def, attributes);
                self.defaults(module, def, members);
            }
            Node::Enum { attributes, .. } => self.derives(module, def, attributes),
            _ => {}
        }
    }

    /// Reads the `@deprecated` of `item`, and refuses any other marker of a `comptime` binding but
    /// the `@lang` read before. A function of a trait's impl has the name the trait gives it, and
    /// is deprecated there.
    fn deprecated(&mut self, module: ModuleId, item: NodeId, parent: Parent, attributes: NodeList) {
        let file = self.program.modules[module].file;
        let is_of_trait = matches!(
            parent,
            Parent::Impl(block) if matches!(self.program.impls[block].of, ImplOf::Trait { .. })
        );
        if !is_of_trait {
            self.program.read_deprecated(file, item, attributes);
        }
        let is_comptime = matches!(self.program.asts[file].node(item), Node::ComptimeLet { .. });
        for nth in 0..attributes.len() {
            let attribute = self.nth(module, attributes, nth);
            let ast = &self.program.asts[file];
            let is_refused = if self.program.is_deprecated(file, attribute) {
                is_of_trait
            } else {
                let text = self.program.files[file].text();
                is_comptime && LangMarker::read(ast, text, attribute) == LangMarker::Other
            };
            if is_refused {
                self.refuse_marker(module, attribute);
            }
        }
    }

    /// Declares the default of each field of the struct `def` that has one, a constant named as the
    /// field is: of two fields of one name, which is an error, the first one's.
    fn defaults(&mut self, module: ModuleId, def: DefId, members: NodeList) {
        let file = self.program.modules[module].file;
        for nth in 0..members.len() {
            let member = self.nth(module, members, nth);
            let ast = &self.program.asts[file];
            let Node::FieldDecl {
                name,
                default: Some(_),
                ..
            } = ast.node(member)
            else {
                continue;
            };
            let text = self.program.files[file].text();
            let name = ast.tokens().text(text, ast.token_range(name).0);
            let name = self.program.symbols.intern(name);
            if self.program.field_defaults.contains_key(&(def, name)) {
                continue;
            }
            let default = self.program.push_def(Def {
                kind: DefKind::Comptime,
                name,
                module,
                node: member,
                visibility: Visibility::Private,
                parent: Parent::Struct(def),
            });
            self.program.field_defaults.insert((def, name), default);
        }
    }

    /// Declares the impl each trait `@derive(…)` names stands for, on the struct or the enum
    /// `def`: its header and its bounds are read with every other impl's.
    fn derives(&mut self, module: ModuleId, def: DefId, attributes: NodeList) {
        let file = self.program.modules[module].file;
        for nth in 0..attributes.len() {
            let attribute = self.nth(module, attributes, nth);
            let ast = &self.program.asts[file];
            let text = self.program.files[file].text();
            let Some(traits) = ast.derive_list(text, attribute) else {
                continue;
            };
            for &named in ast.list(traits) {
                self.program.impls.push(ImplBlock {
                    module,
                    node: named,
                    of: ImplOf::Trait {
                        derived: Some(def),
                        safety: Safety::Safe,
                        header: Lazy::Pending,
                    },
                });
            }
        }
    }

    /// The lang item the markers of an item of the kind `kind`, named at `name`, say it is,
    /// where one does and it is that item: of its kind, with its name. A marker that says
    /// anything else is reported.
    fn lang(
        &mut self,
        module: ModuleId,
        kind: DefKind,
        name: TokenId,
        attributes: NodeList,
    ) -> Result<Option<LangItem>, Reported> {
        let file = self.program.modules[module].file;
        let mut found = Ok(None);
        for nth in 0..attributes.len() {
            let attribute = self.nth(module, attributes, nth);
            let ast = &self.program.asts[file];
            let text = self.program.files[file].text();
            let error = match LangMarker::read(ast, text, attribute) {
                LangMarker::Other => continue,
                LangMarker::Bare | LangMarker::Malformed => SemaError::Lang(LangError::LangForm {
                    at: self.program.node_location(file, attribute),
                }),
                LangMarker::Named(named) => {
                    let at = self.program.node_location(file, named);
                    let marker = ast.tokens().text(text, ast.token_range(named).0);
                    match LangItem::from_marker(marker) {
                        None => SemaError::Lang(LangError::LangUnknown { at }),
                        Some(item) if item.kind() != kind => {
                            SemaError::Lang(LangError::LangKind { item, at })
                        }
                        Some(item) if ast.tokens().text(text, name) != item.name() => {
                            let at = self.program.token_location(file, name);
                            SemaError::Lang(LangError::LangName { item, at })
                        }
                        Some(item) if found == Ok(None) => {
                            found = Ok(Some(item));
                            continue;
                        }
                        Some(_) => SemaError::Lang(LangError::LangForm {
                            at: self.program.node_location(file, attribute),
                        }),
                    }
                }
            };
            self.program.errors.push(error);
            found = Err(Reported(()));
        }
        found
    }
}

/// Whether the marker `attribute` is `@default`, of an impl of an effect: `text` is the file's.
fn is_default(ast: &Ast, text: &str, attribute: NodeId) -> bool {
    let Node::Attribute { value } = ast.node(attribute) else {
        unreachable!("a marker's node is its attribute");
    };
    ast.node(value) == Node::Name && ast.tokens().text(text, ast.token_range(value).0) == "default"
}
