use hype_collections::index;
use hype_syntax::{Asyncness, Linkage, Node, NodeId, NodeList, Safety};

use crate::program::Program;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefKind};
use crate::program::error::SemaError;
use crate::program::impl_block::{ImplBlock, ImplId};
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;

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
                generics,
                implemented,
                items,
                ..
            } => {
                // What its functions mean is not known under a marker, under `unsafe`, with
                // parameters or as a trait's, so none of them is declared.
                let first = |list: NodeList| (!list.is_empty()).then(|| self.nth(module, list, 0));
                if let Some(node) = first(attributes)
                    .or_else(|| (safety == Safety::Unsafe).then_some(item))
                    .or_else(|| first(generics))
                    .or(implemented)
                {
                    return self.unsupported(module, node);
                }
                let block = self.program.impls.push(ImplBlock {
                    module,
                    node: item,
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
        let text = self.program.files[file].text();
        let (kind, name, visibility) = match ast.node(item) {
            Node::Fn {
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
                let unsupported = SemaError::Unsupported {
                    at: self.program.token_location(file, name),
                };
                // An external function of a type is not checked yet, and not declared.
                if block.is_some() && linkage == Linkage::Extern {
                    self.program.errors.push(unsupported);
                    return;
                }
                // A function of the program's own under `unsafe` is not checked yet, nor is
                // one that waits.
                if (safety, linkage) == (Safety::Unsafe, Linkage::Own)
                    || asyncness == Asyncness::Async
                {
                    self.program.errors.push(unsupported);
                }
                (kind, name, visibility)
            }
            Node::Struct {
                visibility, name, ..
            } => (DefKind::Struct, name, visibility),
            Node::Enum {
                visibility, name, ..
            } => (DefKind::Enum, name, visibility),
            Node::Trait {
                visibility, name, ..
            } => (DefKind::Trait, name, visibility),
            Node::Effect {
                visibility, name, ..
            } => (DefKind::Effect, name, visibility),
            Node::ComptimeLet {
                visibility, name, ..
            } => (DefKind::Comptime, name, visibility),
            node => unreachable!("{node:?} is no item of a file that parses"),
        };
        let at = self.program.token_location(file, name);
        if matches!(
            kind,
            DefKind::Enum | DefKind::Trait | DefKind::Effect | DefKind::Comptime
        ) {
            self.program.errors.push(SemaError::Unsupported { at });
        }
        let name_text = ast.tokens().text(text, name);
        // `value.drop()` is the language's on every type, so no type declares it.
        if Builtin::from_name(name_text).is_some() || (block.is_some() && name_text == "drop") {
            self.program.errors.push(SemaError::ReservedName { at });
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
        let def = self.program.defs.push(Def {
            kind,
            name: symbol,
            module,
            node: item,
            visibility,
            impl_block: block,
        });
        let signature = self.program.signatures.push(Lazy::Pending);
        debug_assert_eq!(signature, def);
        let fields = self.program.struct_fields.push(Lazy::Pending);
        debug_assert_eq!(fields, def);
        if block.is_none() {
            self.program.modules[module].items.insert(symbol, def);
        }
    }
}
