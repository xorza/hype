use alloc::string::String;
use alloc::vec::Vec;
use core::mem;

use hype_collections::index;
use hype_syntax::{Ast, Node, NodeId, NodeList, TokenId, TokenKind as T};

use crate::formatter::Formatter;
use crate::layout::{GroupKind, Op};

/// A `@derive(…)` of a run of them.
#[derive(Debug)]
struct Derive {
    traits: Vec<NodeId>,
    /// As it is written in the text.
    ops: Vec<Op>,
    /// The comment after it.
    trailing: Vec<Op>,
}

impl Derive {
    /// Whether it stays a line of its own: a comment is of what it stands beside.
    fn is_alone(&self) -> bool {
        !self.trailing.is_empty() || self.is_commented()
    }

    /// Whether a comment is in it, which keeps the order of its traits.
    fn is_commented(&self) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, Op::Comment(_) | Op::Trailing(_)))
    }
}

impl Formatter<'_> {
    /// The attributes of an item, a line each but for neighbouring derives, which are one.
    pub(super) fn attributes(&mut self, attributes: NodeList) {
        let attributes = self.list(attributes);
        let mut run = Vec::new();
        for (nth, &attribute) in attributes.iter().enumerate() {
            let Some(traits) = self.derived(attribute) else {
                self.attribute(attribute);
                self.trailing();
                self.layout.push(Op::Hard { is_blank: false });
                continue;
            };
            // A comment above it is not its own: it stays above the run it starts.
            self.comments();
            let start = self.layout.at();
            self.attribute(attribute);
            let ops = self.layout.take_from(start);
            self.trailing();
            run.push(Derive {
                traits,
                ops,
                trailing: self.layout.take_from(start),
            });
            let goes_on = attributes
                .get(nth + 1)
                .is_some_and(|&next| self.derived(next).is_some())
                && !self.is_commented();
            if !goes_on {
                self.derive_run(mem::take(&mut run));
            }
        }
    }

    /// The traits `attribute` names, where it is a `@derive(…)` of names alone.
    fn derived(&self, attribute: NodeId) -> Option<Vec<NodeId>> {
        let Node::Attribute { value } = self.node(attribute) else {
            unreachable!("a list of attributes holds nothing else");
        };
        let Node::Call { callee, args } = self.node(value) else {
            return None;
        };
        let args = self.list(args);
        let is_derive = self.node(callee) == Node::Name && self.path_text(callee) == "derive";
        let is_of_names = args.iter().all(|&arg| is_path(self.ast, arg));
        (is_derive && is_of_names && !args.is_empty()).then(|| args.to_vec())
    }

    /// Neighbouring derives: those with no comment are one, where the first of them stands, and the
    /// traits in each are in order.
    fn derive_run(&mut self, run: Vec<Derive>) {
        let mut lines: Vec<Derive> = Vec::new();
        let mut joined = None;
        for derive in run {
            if derive.is_alone() {
                lines.push(derive);
            } else if let Some(at) = joined {
                let first: &mut Derive = &mut lines[at];
                first.traits.extend(derive.traits);
            } else {
                joined = Some(lines.len());
                lines.push(derive);
            }
        }
        for mut line in lines {
            if line.is_commented() {
                for op in line.ops {
                    self.layout.push(op);
                }
            } else {
                line.traits.sort_by_cached_key(|&path| self.path_text(path));
                self.derive(&line.traits);
            }
            for op in line.trailing {
                self.layout.push(op);
            }
            self.layout.push(Op::Hard { is_blank: false });
        }
    }

    /// A `@derive(…)` with no comment in it.
    fn derive(&mut self, traits: &[NodeId]) {
        self.layout.push(Op::Fixed("@derive("));
        let group = self.layout.open(GroupKind::Whole);
        self.layout.push(Op::Indent(1));
        for (nth, &path) in traits.iter().enumerate() {
            if nth > 0 {
                self.layout.push(Op::Fixed(","));
            }
            self.layout.push(Op::Line {
                is_spaced: nth > 0,
                is_blank: false,
            });
            for token in self.path_tokens(path) {
                let span = self.ast.tokens().span(self.text, token);
                self.layout.push(Op::Text(span));
            }
        }
        self.layout.push(Op::IfBroken(","));
        self.layout.push(Op::Dedent(1));
        self.layout.push(Op::Line {
            is_spaced: false,
            is_blank: false,
        });
        self.layout.close(group, None);
        self.layout.push(Op::Fixed(")"));
    }

    fn path_text(&self, path: NodeId) -> String {
        let tokens = self.path_tokens(path).into_iter();
        tokens
            .map(|token| self.ast.tokens().text(self.text, token))
            .collect()
    }

    /// The names and the dots of a path.
    fn path_tokens(&self, path: NodeId) -> Vec<TokenId> {
        let (first, last) = self.ast.token_range(path);
        let tokens = self.ast.tokens();
        tokens
            .ids()
            .skip(index::to_usize(first.index()))
            .take_while(|id| id.index() <= last.index())
            .filter(|&id| tokens.get(id).kind != T::Newline)
            .collect()
    }
}

/// Whether it is names with dots between them.
fn is_path(ast: &Ast, mut node: NodeId) -> bool {
    while let Node::Field { base, .. } = ast.node(node) {
        node = base;
    }
    ast.node(node) == Node::Name
}
