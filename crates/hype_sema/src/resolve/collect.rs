use hype_collections::index;
use hype_syntax::{Linkage, Node, NodeId, Safety};

use crate::program::Program;
use crate::program::builtin::Builtin;
use crate::program::def::{Def, DefKind};
use crate::program::error::SemaError;
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;

/// The first pass: every module's items become definitions, each under its name.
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
                let item = self.program.asts[file].list(items)[index::to_usize(nth)];
                self.item(module, item);
            }
        }
    }

    fn item(&mut self, module: ModuleId, item: NodeId) {
        let file = self.program.modules[module].file;
        let ast = &self.program.asts[file];
        let text = self.program.files[file].text();
        let (kind, name, visibility) = match ast.node(item) {
            Node::Fn {
                visibility,
                safety,
                linkage,
                name,
                ..
            } => {
                let kind = match linkage {
                    Linkage::Own => DefKind::Fn,
                    Linkage::Extern => DefKind::ExternFn,
                };
                // An external function is called in an `unsafe` block with the mark and
                // without it; one of the program's own with it is not checked yet.
                if (safety, linkage) == (Safety::Unsafe, Linkage::Own) {
                    let at = self.program.token_location(file, name);
                    self.program.errors.push(SemaError::Unsupported { at });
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
            Node::Impl { .. } => {
                let at = self.program.token_location(file, ast.token_range(item).0);
                self.program.errors.push(SemaError::Unsupported { at });
                return;
            }
            Node::Let { .. } => {
                let at = self.program.node_location(file, item);
                self.program.errors.push(SemaError::GlobalBinding { at });
                return;
            }
            // Resolved once every module's items are known.
            Node::Use { .. } => return,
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
        if Builtin::from_name(name_text).is_some() {
            self.program.errors.push(SemaError::ReservedName { at });
            return;
        }
        let symbol = self.program.symbols.intern(name_text);
        if let Some(&first) = self.program.modules[module].items.get(&symbol) {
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
        });
        let signature = self.program.signatures.push(Lazy::Pending);
        debug_assert_eq!(signature, def);
        let fields = self.program.struct_fields.push(Lazy::Pending);
        debug_assert_eq!(fields, def);
        self.program.modules[module].items.insert(symbol, def);
    }
}
