//! A tree to a layout. Every token is taken in the order of the text, so none is lost and a
//! comment is written where it stands among them; only a list's last comma is not.

mod derives;
mod expression;
mod item;
mod list;
pub(crate) mod used_names;

use alloc::vec::Vec;

use hype_collections::{Id, index};
use hype_syntax::{Ast, Node, NodeId, NodeList, TokenId, TokenKind as T};

use crate::gap::Gap;
use crate::layout::{GroupKind, Layout, Mark, Op};

/// One walk over a tree.
#[derive(Debug)]
pub(crate) struct Formatter<'a> {
    ast: &'a Ast,
    text: &'a str,
    layout: Layout,
    /// The token to take next, which is no line end.
    next: TokenId,
    /// Where the last token taken ends.
    end: usize,
    /// What stands between the two.
    gap: Gap,
    /// Whether it is in a substitution, which has one line: nothing in it may break.
    is_in_subst: bool,
    /// The calls, fields and brackets of the chains being written, the innermost chain last.
    links: Vec<NodeId>,
}

/// Whether something takes the value of what is written: a block that has none is broken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Statement,
    Value,
}

impl<'a> Formatter<'a> {
    pub(crate) fn run(ast: &'a Ast, text: &'a str) -> Layout {
        let mut formatter = Self {
            ast,
            text,
            layout: Layout::default(),
            next: Id::new(0),
            end: 0,
            gap: Gap::default(),
            is_in_subst: false,
            links: Vec::new(),
        };
        formatter.reach(0);
        match ast.node(ast.root()) {
            Node::File { docs, items } => formatter.file(docs, items),
            Node::Manifest { entries } => formatter.manifest(entries),
            _ => unreachable!("a root is a file or a manifest"),
        }
        formatter.comments();
        debug_assert_eq!(formatter.kind(), T::Eof, "every token is taken");
        formatter.layout
    }

    fn kind(&self) -> T {
        self.ast.tokens().get(self.next).kind
    }

    /// Whether a comment stands before the next token.
    fn is_commented(&self) -> bool {
        self.gap.next().is_some()
    }

    fn list(&self, list: NodeList) -> &'a [NodeId] {
        self.ast.list(list)
    }

    fn node(&self, id: NodeId) -> Node {
        self.ast.node(id)
    }

    fn first(&self, id: NodeId) -> TokenId {
        self.ast.token_range(id).0
    }

    /// Goes on to the token at `index`, or to the first after it that is no line end.
    fn reach(&mut self, mut index: u32) {
        let tokens = self.ast.tokens();
        while tokens.get(Id::new(index)).kind == T::Newline {
            index += 1;
        }
        self.next = Id::new(index);
        let start = index::to_usize(tokens.get(self.next).start);
        self.gap.read(self.text, self.end, start);
    }

    /// Writes the next token, which is of `kind`, after the comments before it.
    fn take(&mut self, kind: T) {
        debug_assert_eq!(self.kind(), kind);
        self.take_any();
    }

    fn take_any(&mut self) {
        self.comments();
        let span = self.ast.tokens().span(self.text, self.next);
        self.layout.push(Op::Text(span));
        self.pass();
    }

    /// Goes past the next token, which something else is written for.
    fn pass(&mut self) {
        let span = self.ast.tokens().span(self.text, self.next);
        self.end = index::to_usize(span.end());
        self.reach(self.next.index() + 1);
    }

    /// Writes the next token, a word, and a space.
    fn word(&mut self, kind: T) {
        self.take(kind);
        self.space();
    }

    /// Whether the next token is of `kind`, and then writes it.
    fn eat(&mut self, kind: T) -> bool {
        let is_next = self.kind() == kind;
        if is_next {
            self.take_any();
        }
        is_next
    }

    /// Goes past a comma that is not written as it stands.
    fn skip_comma(&mut self) {
        if self.kind() == T::Comma {
            debug_assert!(!self.is_commented(), "a comma starts no line");
            self.reach(self.next.index() + 1);
        }
    }

    fn space(&mut self) {
        self.layout.push(Op::Space);
    }

    /// Writes the comment that stands on the line of the last token.
    fn trailing(&mut self) {
        if let Some(comment) = self.gap.take_trailing() {
            self.layout.push(Op::Trailing(comment.at));
        }
    }

    /// Writes the comments before the next token, each on its line but the one on the last
    /// token's. A blank line between two of them stays, and one before the token.
    fn comments(&mut self) {
        self.trailing();
        while let Some(comment) = self.gap.take() {
            self.layout.push(Op::Comment(comment.at));
            let is_blank = self.gap.is_blank_next();
            self.layout.push(Op::Hard { is_blank });
        }
    }

    /// Writes the comments that end a block or a list, before its closing token.
    fn last_comments(&mut self) {
        self.trailing();
        let mut is_blank = self.gap.is_blank_next();
        while let Some(comment) = self.gap.take() {
            self.layout.push(Op::Hard { is_blank });
            self.layout.push(Op::Comment(comment.at));
            is_blank = self.gap.is_blank_next();
        }
    }

    /// A line end that is always taken, and a blank line where there was one. In a
    /// substitution, which has one line, it is a space.
    fn line_end(&mut self) {
        self.trailing();
        if self.is_in_subst {
            self.space();
            return;
        }
        let is_blank = self.gap.is_blank_next();
        self.layout.push(Op::Hard { is_blank });
    }

    /// A line end the group around it may take, else a space or nothing.
    fn line(&mut self, is_spaced: bool) {
        self.trailing();
        if !self.is_in_subst {
            self.layout.push(Op::Line {
                is_spaced,
                is_blank: false,
            });
        } else if is_spaced {
            self.space();
        }
    }

    /// Opens a group that starts at the next token. The comments before it are none of it, so
    /// they leave it on one line.
    fn open(&mut self) -> Mark {
        self.comments();
        self.layout.open(GroupKind::Whole)
    }

    fn close(&mut self, mark: Mark, tail: Option<Mark>) {
        self.layout.close(mark, tail);
    }

    fn indent(&mut self) {
        self.layout.push(Op::Indent(1));
    }

    fn dedent(&mut self) {
        self.layout.push(Op::Dedent(1));
    }

    /// The manifest's lines.
    fn manifest(&mut self, entries: NodeList) {
        for (nth, &entry) in self.list(entries).iter().enumerate() {
            if nth > 0 {
                self.line_end();
            }
            let Node::Entry { value, .. } = self.node(entry) else {
                unreachable!("a manifest's lines are entries");
            };
            self.take_any();
            self.space();
            self.assigned(T::Eq, value);
        }
    }
}
