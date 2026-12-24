use alloc::string::String;
use alloc::vec::Vec;

use collections::index;
use source::{FileId, Location};
use syntax::{Node, NodeId, NodeList};

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::marker_error::MarkerError;
use crate::program::error::resolve_error::ResolveError;
use crate::program::impl_block::{ImplOf, Owner, OwnerRef};
use crate::program::lazy::Lazy;
use crate::program::package::Symbol;
use crate::program::ty::TyKind;
use crate::program::warning::{Warning, WarningKind};

impl Program {
    /// Whether the marker `attribute` of `file` is `@deprecated`, whatever it takes.
    pub(crate) fn is_deprecated(&self, file: FileId, attribute: NodeId) -> bool {
        let ast = &self.asts[file];
        let Node::Attribute { value } = ast.node(attribute) else {
            unreachable!("a marker's node is its attribute");
        };
        let named = match ast.node(value) {
            Node::Call { callee, .. } => callee,
            _ => value,
        };
        let text = self.files[file].text();
        ast.node(named) == Node::Name
            && ast.tokens().text(text, ast.token_range(named).0) == "deprecated"
    }

    /// Keeps what the `@deprecated` among `attributes`, the markers of the item, the field or the
    /// variant `of` in `file`, says, where there is one. One that says nothing is reported.
    pub(crate) fn read_deprecated(&mut self, file: FileId, of: NodeId, attributes: NodeList) {
        let mut first = None;
        for nth in 0..attributes.len() {
            let attribute = self.asts[file].list(attributes)[index::to_usize(nth)];
            if !self.is_deprecated(file, attribute) {
                continue;
            }
            let at = self.node_location(file, attribute);
            if let Some(first) = first {
                self.errors
                    .push(SemaError::Resolve(ResolveError::WrittenTwice { at, first }));
                continue;
            }
            first = Some(at);
            match self.deprecated_text(file, attribute) {
                Some(text) => {
                    let text = self.symbols.intern(&text);
                    self.deprecated.insert((file, of), text);
                }
                None => self
                    .errors
                    .push(SemaError::Marker(MarkerError::DeprecatedForm { at })),
            }
        }
    }

    /// The text `@deprecated` takes: one literal that nothing is put into and that says something.
    fn deprecated_text(&self, file: FileId, attribute: NodeId) -> Option<String> {
        let ast = &self.asts[file];
        let Node::Attribute { value } = ast.node(attribute) else {
            unreachable!("a marker's node is its attribute");
        };
        let Node::Call { args, .. } = ast.node(value) else {
            return None;
        };
        let &[arg] = ast.list(args) else {
            return None;
        };
        let Node::Str { pieces } = ast.node(arg) else {
            return None;
        };
        let mut text = String::new();
        for &piece in ast.list(pieces) {
            if let Node::Subst { .. } = ast.node(piece) {
                return None;
            }
            let token = ast.token_range(piece).0;
            ast.tokens()
                .push_text(self.files[file].text(), token, &mut text);
        }
        (!text.trim().is_empty()).then_some(text)
    }

    /// Keeps that `of`, the item `owner` or a field or a variant of it, is named `name` at `at`,
    /// where it is deprecated.
    pub(crate) fn note_use(&mut self, owner: DefId, of: NodeId, name: Symbol, at: Location) {
        let Some(&text) = self.deprecated.get(&(self.def_file(owner), of)) else {
            return;
        };
        let kind = WarningKind::Deprecated { name, text };
        self.warn(Warning { kind, at });
    }

    /// Where each thing that is deprecated is written.
    pub(super) fn deprecated_places(&self) -> Vec<Location> {
        let mut places: Vec<Location> = self
            .deprecated
            .keys()
            .map(|&(file, of)| self.node_location(file, of))
            .collect();
        places.extend(self.deprecated_blocks());
        places
    }

    /// Each `impl` block of a deprecated type, which is a part of the type.
    fn deprecated_blocks(&self) -> Vec<Location> {
        let mut blocks = Vec::new();
        for block in &self.impls {
            let target = match block.of {
                ImplOf::Type {
                    target:
                        Lazy::Done(Ok(OwnerRef {
                            owner: Owner::Adt(def) | Owner::Effect(def),
                            ..
                        })),
                    ..
                } => def,
                ImplOf::Trait {
                    header: Lazy::Done(Ok(header)),
                    ..
                } => match self.types[self.self_arg(header)] {
                    TyKind::Adt { def, .. } => def,
                    _ => continue,
                },
                ImplOf::Type { .. } | ImplOf::Trait { .. } => continue,
            };
            let of = (self.def_file(target), self.defs[target].node);
            if self.deprecated.contains_key(&of) {
                blocks.push(self.node_location(self.modules[block.module].file, block.node));
            }
        }
        blocks
    }
}
