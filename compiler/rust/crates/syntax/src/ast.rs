use alloc::string::String;
use alloc::vec::Vec;
use core::iter;

use collections::{Id, ListPool, index};
use source::Span;

use crate::error::SyntaxError;
use crate::node::{Node, NodeId, NodeKind, NodeList, Shown};
use crate::parser::Parser;
use crate::token::{TokenId, TokenKind};
use crate::tokens::Tokens;

/// The tree of one text, a column a field, with its tokens and everything wrong with it. The
/// last node is the root, and no node stands deeper than 256 levels under it, so a walk may
/// recurse.
#[derive(Debug)]
pub struct Ast {
    tokens: Tokens,
    kinds: Vec<NodeKind>,
    /// Where each node's fields start in `words`, then where the last one's end.
    word_starts: Vec<u32>,
    words: Vec<u32>,
    first_tokens: Vec<TokenId>,
    last_tokens: Vec<TokenId>,
    lists: ListPool<Node>,
    errors: Vec<SyntaxError>,
}

impl Ast {
    /// The tree of a source file. Total: any text under 4 GiB gives a tree and its errors.
    pub fn parse(text: &str) -> Self {
        let mut ast = Self::lexed(text);
        Parser::new(&mut ast, text).file();
        ast
    }

    /// The tree of a manifest: lines of `key = value`, each value an expression.
    pub fn parse_manifest(text: &str) -> Self {
        let mut ast = Self::lexed(text);
        Parser::new(&mut ast, text).manifest();
        ast
    }

    #[cfg(test)]
    pub(crate) fn parse_snippet(text: &str) -> Self {
        let mut ast = Self::lexed(text);
        Parser::new(&mut ast, text).snippet();
        ast
    }

    fn lexed(text: &str) -> Self {
        let mut errors = Vec::new();
        let tokens = Tokens::lex(text, &mut errors);
        Self {
            tokens,
            kinds: Vec::new(),
            word_starts: alloc::vec![0],
            words: Vec::new(),
            first_tokens: Vec::new(),
            last_tokens: Vec::new(),
            lists: ListPool::new(),
            errors,
        }
    }

    pub(crate) fn push(&mut self, node: &Node, first: TokenId, last: TokenId) -> NodeId {
        debug_assert!(first <= last);
        let id = Id::new(index::from_usize(self.kinds.len()));
        self.kinds.push(node.kind());
        node.write(&mut self.words);
        self.word_starts.push(index::from_usize(self.words.len()));
        self.first_tokens.push(first);
        self.last_tokens.push(last);
        id
    }

    pub(crate) fn push_list(&mut self, nodes: &[NodeId]) -> NodeList {
        self.lists.push(nodes)
    }

    pub(crate) fn push_error(&mut self, error: SyntaxError) {
        self.errors.push(error);
    }

    pub const fn tokens(&self) -> &Tokens {
        &self.tokens
    }

    /// A `File` or a `Manifest`.
    pub fn root(&self) -> NodeId {
        Id::new(index::from_usize(self.kinds.len() - 1))
    }

    pub fn node(&self, id: NodeId) -> Node {
        let slot = index::to_usize(id.index());
        let words =
            index::to_usize(self.word_starts[slot])..index::to_usize(self.word_starts[slot + 1]);
        Node::read(self.kinds[slot], &self.words[words])
    }

    pub fn list(&self, list: NodeList) -> &[NodeId] {
        &self.lists[list]
    }

    /// Appends the nodes `id` holds itself, in the order its fields are declared.
    pub fn children(&self, id: NodeId, out: &mut Vec<NodeId>) {
        self.node(id).fields(|_, shown| match shown {
            Shown::Node(child) => out.extend(child),
            Shown::List(list) => out.extend_from_slice(self.list(list)),
            Shown::Token(_) | Shown::Tag(_) => {}
        });
    }

    /// The first and the last token of a node.
    pub fn token_range(&self, id: NodeId) -> (TokenId, TokenId) {
        let slot = index::to_usize(id.index());
        (self.first_tokens[slot], self.last_tokens[slot])
    }

    /// The traits the marker `attribute` names where it is `@derive(…)`, one or more: `text` is
    /// the text this tree was parsed from.
    pub fn derive_list(&self, text: &str, attribute: NodeId) -> Option<NodeList> {
        let Node::Attribute { value } = self.node(attribute) else {
            unreachable!("a marker's node is its attribute");
        };
        let Node::Call { callee, args } = self.node(value) else {
            return None;
        };
        let is_derive = self.node(callee) == Node::Name
            && self.tokens().text(text, self.token_range(callee).0) == "derive";
        (is_derive && !args.is_empty()).then_some(args)
    }

    /// Where a node is in `text`, the text this tree was parsed from.
    pub fn span(&self, text: &str, id: NodeId) -> Span {
        let (first, last) = self.token_range(id);
        Span::new(
            self.tokens.get(first).start,
            self.tokens.span(text, last).end(),
        )
    }

    /// What is wrong with the text, the lexer's findings among them, in no order.
    pub fn errors(&self) -> &[SyntaxError] {
        &self.errors
    }

    /// Appends the tree of a node as indented text, a node a line: its kind, its tokens and tags
    /// beside it, its children below. `text` is the text this tree was parsed from.
    pub fn dump(&self, text: &str, id: NodeId, out: &mut String) {
        self.dump_node(text, id, 0, None, out);
    }

    fn dump_node(
        &self,
        text: &str,
        id: NodeId,
        indent: usize,
        label: Option<&str>,
        out: &mut String,
    ) {
        const INDENT: &str = "  ";
        let node = self.node(id);
        out.extend(iter::repeat_n(INDENT, indent));
        if let Some(label) = label {
            out.extend([label, ": "]);
        }
        out.push_str(node.kind().name());

        let mut has_field = false;
        node.fields(|name, shown| {
            has_field = true;
            let value = match shown {
                Shown::Token(Some(token)) => self.tokens.text(text, token),
                Shown::Tag(tag) => tag,
                Shown::Token(None) | Shown::Node(_) | Shown::List(_) => return,
            };
            out.extend([" ", name, "=", value]);
        });
        let (first, last) = self.token_range(id);
        let is_shown = !matches!(
            self.tokens.get(first).kind,
            TokenKind::Newline | TokenKind::BlockLine | TokenKind::Eof
        );
        if !has_field && first == last && is_shown {
            // The text of what starts no token may go on over lines, and this is one.
            out.push(' ');
            out.extend(self.tokens.text(text, first).lines().next());
        }
        out.push('\n');

        node.fields(|name, shown| match shown {
            Shown::Node(Some(child)) => self.dump_node(text, child, indent + 1, Some(name), out),
            Shown::List(list) if !list.is_empty() => {
                out.extend(iter::repeat_n(INDENT, indent + 1));
                out.extend([name, ":\n"]);
                for &child in self.list(list) {
                    self.dump_node(text, child, indent + 2, None, out);
                }
            }
            Shown::Token(_) | Shown::Tag(_) | Shown::Node(None) | Shown::List(_) => {}
        });
    }
}
