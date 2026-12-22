use alloc::vec::Vec;

use hype_collections::{StrInterner, index};
use hype_source::Span;
use hype_syntax::{Ast, Node, NodeId};

use crate::error::{Form, ManifestError, ManifestFile};

/// A manifest being read: its tree, and where what it names and what is wrong with it go.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    pub(crate) ast: &'a Ast,
    /// The text of the tree.
    pub(crate) text: &'a str,
    pub(crate) symbols: &'a mut StrInterner,
    errors: &'a mut Vec<ManifestError>,
    /// Whether the file is no manifest: something in it is reported, here or by the parser.
    pub(crate) is_wrong: bool,
}

/// A line of a manifest, `key = value`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry<K> {
    key: K,
    pub(crate) key_at: Span,
    pub(crate) value: NodeId,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(
        ast: &'a Ast,
        text: &'a str,
        symbols: &'a mut StrInterner,
        errors: &'a mut Vec<ManifestError>,
    ) -> Self {
        Self {
            ast,
            text,
            symbols,
            errors,
            is_wrong: !ast.errors().is_empty(),
        }
    }

    /// The lines of the file, each key once: one of no key or of one written before is reported.
    pub(crate) fn entries<K: Copy + PartialEq>(
        &mut self,
        of: ManifestFile,
        key: fn(&str) -> Option<K>,
    ) -> Vec<Entry<K>> {
        let ast = self.ast;
        let Node::Manifest { entries } = ast.node(ast.root()) else {
            unreachable!("the tree is `Ast::parse_manifest`'s");
        };
        let mut read: Vec<Entry<K>> = Vec::new();
        for &entry in ast.list(entries) {
            // A line the parser reported is an `Error` node.
            let Node::Entry { key: token, value } = ast.node(entry) else {
                continue;
            };
            let key_at = ast.tokens().span(self.text, token);
            let Some(key) = key(ast.tokens().text(self.text, token)) else {
                self.error(ManifestError::UnknownKey { of, at: key_at });
                continue;
            };
            if read.iter().any(|entry| entry.key == key) {
                self.error(ManifestError::DuplicateKey { at: key_at });
                continue;
            }
            read.push(Entry { key, key_at, value });
        }
        read
    }

    pub(crate) fn error(&mut self, error: ManifestError) {
        self.errors.push(error);
        self.is_wrong = true;
    }

    /// Reports that `value` is not of the form it should be, but where the parser told already.
    pub(crate) fn expected(&mut self, form: Form, value: NodeId) {
        if self.ast.node(value) != Node::Error {
            let at = self.ast.span(self.text, value);
            self.error(ManifestError::Expected { form, at });
        }
    }

    /// The text at `at`, as it is written.
    pub(crate) fn written(&self, at: Span) -> &'a str {
        &self.text[index::to_usize(at.start())..index::to_usize(at.end())]
    }

    /// The text of a string that is text alone, between its quotes as it is written. Any other
    /// value is reported.
    pub(crate) fn string(&mut self, value: NodeId) -> Option<&'a str> {
        let (ast, text) = (self.ast, self.text);
        if let Node::Str { pieces } = ast.node(value) {
            match *ast.list(pieces) {
                [] => return Some(""),
                [piece] if ast.node(piece) == Node::StrText => {
                    return Some(self.written(ast.span(text, piece)));
                }
                _ => {}
            }
        }
        self.expected(Form::Str, value);
        None
    }
}

impl<K: Copy + PartialEq> Entry<K> {
    /// The line of a key, where the file has it.
    pub(crate) fn find(entries: &[Self], key: K) -> Option<Self> {
        entries.iter().find(|entry| entry.key == key).copied()
    }
}
