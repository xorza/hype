use hype_collections::index;
use hype_syntax::{Asyncness, Linkage, Node, NodeId, NodeList, Safety, TokenId};

use crate::program::Program;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefKind};
use crate::program::error::SemaError;
use crate::program::impl_block::{ImplBlock, ImplId, ImplMark};
use crate::program::lang::{LangItem, LangMarker};
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;
use crate::program::reported::Reported;

/// The first pass: every module's items become definitions, each under its name, and the
/// functions of its `impl` blocks with them.
pub(crate) struct Collector<'p> {
    pub(crate) program: &'p mut Program,
}

impl Collector<'_> {
    pub(crate) fn run(&mut self) {
        for module in self.program.modules.ids() {
            let file = self.program.modules[module].file;
            let Node::File { items } = self.program.asts[file].node(self.program.asts[file].root())
            else {
                unreachable!("a module's tree is `Ast::parse`'s");
            };
            for nth in 0..items.len() {
                let item = self.nth(module, items, nth);
                self.item(module, item);
            }
        }
    }

    fn nth(&self, module: ModuleId, list: NodeList, nth: u32) -> NodeId {
        let file = self.program.modules[module].file;
        self.program.asts[file].list(list)[index::to_usize(nth)]
    }

    fn unsupported(&mut self, module: ModuleId, node: NodeId) {
        let file = self.program.modules[module].file;
        let at = self.program.node_location(file, node);
        self.program.errors.push(SemaError::Unsupported { at });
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
                // `@lang` alone marks a block of a built-in type's functions.
                let ast = &self.program.asts[file];
                let text = self.program.files[file].text();
                let markers = ast.list(attributes);
                if let Some(&named) = markers.iter().find(|&&marker| {
                    matches!(
                        LangMarker::read(ast, text, marker),
                        LangMarker::Named(_) | LangMarker::Malformed
                    )
                }) {
                    let at = self.program.node_location(file, named);
                    self.program.errors.push(SemaError::LangForm { at });
                    return;
                }
                let (mark, other) = match *markers {
                    [marker] if LangMarker::read(ast, text, marker) == LangMarker::Bare => {
                        (ImplMark::Lang, None)
                    }
                    [] => (ImplMark::Own, None),
                    [first, ..] => (ImplMark::Own, Some(first)),
                };
                // What its functions mean is not known under another marker, under `unsafe`
                // or as a trait's, so none of them is declared.
                if let Some(node) = other
                    .or_else(|| (safety == Safety::Unsafe).then_some(item))
                    .or(implemented)
                {
                    return self.unsupported(module, node);
                }
                let block = self.program.impls.push(ImplBlock {
                    module,
                    node: item,
                    mark,
                    target: Lazy::Pending,
                });
                for nth in 0..items.len() {
                    let function = self.nth(module, items, nth);
                    match self.program.asts[file].node(function) {
                        Node::Fn { .. } => self.declare(module, function, Some(block)),
                        _ => self.unsupported(module, function),
                    }
                }
            }
            Node::Let { .. } => {
                let at = self.program.node_location(file, item);
                self.program.errors.push(SemaError::GlobalBinding { at });
            }
            // Resolved once every module's items are known.
            Node::Use { .. } => {}
            _ => self.declare(module, item, None),
        }
    }

    /// Declares an item that has a name: one of a module, under the name, or a function of
    /// the `impl` block `block`, which is found by its type once the block's is known.
    fn declare(&mut self, module: ModuleId, item: NodeId, block: Option<ImplId>) {
        let file = self.program.modules[module].file;
        let ast = &self.program.asts[file];
        let (kind, name, visibility, attributes) = match ast.node(item) {
            Node::Fn {
                attributes,
                visibility,
                asyncness,
                safety,
                linkage,
                name,
                ..
            } => {
                let kind = match linkage {
                    Linkage::Own => DefKind::Fn,
                    Linkage::Extern => DefKind::ExternFn,
                };
                let at = self.program.token_location(file, name);
                if block.is_some() && linkage == Linkage::Extern {
                    self.program.errors.push(SemaError::ExternInImpl { at });
                    return;
                }
                // A function of the program's own under `unsafe` is not checked yet, nor is
                // one that waits.
                if (safety, linkage) == (Safety::Unsafe, Linkage::Own)
                    || asyncness == Asyncness::Async
                {
                    self.program.errors.push(SemaError::Unsupported { at });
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
                name,
                ..
            } => (DefKind::Trait, name, visibility, Some(attributes)),
            Node::Effect {
                attributes,
                visibility,
                name,
                ..
            } => (DefKind::Effect, name, visibility, Some(attributes)),
            Node::ComptimeLet {
                visibility, name, ..
            } => (DefKind::Comptime, name, visibility, None),
            node => unreachable!("{node:?} is no item of a file that parses"),
        };
        let at = self.program.token_location(file, name);
        if matches!(kind, DefKind::Trait | DefKind::Effect) {
            self.program.errors.push(SemaError::Unsupported { at });
        }
        let lang = attributes.map_or(Ok(None), |attributes| {
            self.lang(module, kind, name, attributes)
        });
        let ast = &self.program.asts[file];
        let text = self.program.files[file].text();
        let name_text = ast.tokens().text(text, name);
        // `value.drop()` is the language's on every type, so no type declares it; a lang item
        // alone declares the name it stands for, and one whose marker is wrong is reported.
        if lang == Ok(None)
            && (Builtin::from_name(name_text).is_some() || (block.is_some() && name_text == "drop"))
        {
            self.program.errors.push(SemaError::ReservedName { at });
            return;
        }
        // The second of a lang item is not declared, as the first holds its name.
        if let Ok(Some(item)) = lang
            && let Some(first) = self.program.lang.get(item)
        {
            let first = self.program.def_location(first);
            let error = SemaError::LangTwice { item, at, first };
            self.program.errors.push(error);
            return;
        }
        let symbol = self.program.symbols.intern(name_text);
        if block.is_none()
            && let Some(&first) = self.program.modules[module].items.get(&symbol)
        {
            let first = self.program.def_location(first);
            self.program
                .errors
                .push(SemaError::Redeclared { at, first });
            return;
        }
        let def = self.program.push_def(Def {
            kind,
            name: symbol,
            module,
            node: item,
            visibility,
            impl_block: block,
        });
        if block.is_none() {
            self.program.modules[module].items.insert(symbol, def);
        }
        if let Ok(Some(item)) = lang {
            self.program.lang.set(item, def);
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
                LangMarker::Bare | LangMarker::Malformed => SemaError::LangForm {
                    at: self.program.node_location(file, attribute),
                },
                LangMarker::Named(named) => {
                    let at = self.program.node_location(file, named);
                    let marker = ast.tokens().text(text, ast.token_range(named).0);
                    match LangItem::from_marker(marker) {
                        None => SemaError::LangUnknown { at },
                        Some(item) if item.kind() != kind => SemaError::LangKind { item, at },
                        Some(item) if ast.tokens().text(text, name) != item.name() => {
                            let at = self.program.token_location(file, name);
                            SemaError::LangName { item, at }
                        }
                        Some(item) if found == Ok(None) => {
                            found = Ok(Some(item));
                            continue;
                        }
                        Some(_) => SemaError::LangForm {
                            at: self.program.node_location(file, attribute),
                        },
                    }
                }
            };
            self.program.errors.push(error);
            found = Err(Reported(()));
        }
        found
    }
}
