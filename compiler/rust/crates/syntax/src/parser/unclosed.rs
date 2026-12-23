//! Which `{` of a text nothing closes, and where the item it is in ends, by how the lines are
//! indented: an item that starts no deeper than one still open is no part of it. As rustc finds
//! [the brace to report](https://github.com/rust-lang/rust/blob/master/compiler/rustc_parse/src/lexer/diagnostics.rs),
//! which reads no further. Refused: the end of the file, which has each item below read as a
//! statement of the one open, and be an error.

use alloc::vec::Vec;

use collections::{Id, index};

use crate::parser::Parser;
use crate::token::TokenKind as T;

/// A `{` that nothing closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Lost {
    /// The first token of the item it is in, past its documentation.
    item: u32,
    brace: u32,
}

/// An item with such a `{`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Cut {
    item: u32,
    /// The first such `{`.
    pub(super) brace: u32,
    /// The first token past the item.
    pub(super) end: u32,
}

/// What a text's braces lack, each list by where the items start.
#[derive(Debug, Default)]
pub(super) struct Unclosed {
    lost: Vec<Lost>,
    cuts: Vec<Cut>,
}

/// A `{` that is still open.
#[derive(Debug, Clone, Copy)]
struct Brace {
    at: u32,
    /// Where its line's text starts, or where its item does if it opens the item's body, which may
    /// stand under a `uses` on a line of its own: a `}` first on its line stands there too.
    column: usize,
}

/// An item that no other one has ended.
#[derive(Debug, Clone, Copy)]
struct Open {
    column: usize,
    start: u32,
    /// How many braces were open before it.
    outer_count: usize,
    /// The token past the last `}` of its own, where none is open.
    end: Option<u32>,
    /// The first `{` of its own that nothing closes.
    lost: Option<u32>,
    /// Whether only its attributes have been met, each on a line that starts as an item does.
    is_marks: bool,
}

struct Scan {
    braces: Vec<Brace>,
    items: Vec<Open>,
    found: Unclosed,
}

impl Unclosed {
    /// None where each `{` is closed, the braces lack a `{` instead, or they nest past what is read,
    /// which is one error and no `{`'s.
    pub(super) fn find(parser: &mut Parser<'_>) -> Self {
        let count = parser.ast.tokens().count();
        let braces_of = |kind| {
            let kinds = (0..count).map(|at| parser.ast.tokens().kind_at(at));
            kinds.filter(|&each| each == kind).count()
        };
        if braces_of(T::LBrace) <= braces_of(T::RBrace) {
            return Self::default();
        }
        let mut scan = Scan {
            braces: Vec::new(),
            items: Vec::new(),
            found: Self::default(),
        };
        let mut line_column = 0;
        let mut read = 0;
        let mut docs = None;
        for at in 0..count - 1 {
            parser.pos = at;
            let kind = parser.kind();
            let start = index::to_usize(parser.ast.tokens().get(Id::new(at)).start);
            let line_end = parser.text[read..start].rfind('\n');
            let is_first = at == 0 || line_end.is_some();
            if is_first {
                line_column = start - line_end.map_or(0, |line_end| read + line_end + 1);
            }
            read = start;
            if is_first && parser.at_item_line(scan.items.last(), line_column) {
                scan.start(at, docs.unwrap_or(at), line_column, kind == T::At);
            }
            match kind {
                T::Doc => docs = docs.or(Some(at)),
                T::Newline => {}
                _ => docs = None,
            }
            match kind {
                T::LBrace if scan.braces.len() == usize::from(Parser::DEPTH_MAX) => {
                    parser.pos = 0;
                    return Self::default();
                }
                T::LBrace => scan.open(at, line_column),
                T::RBrace => scan.close(at, is_first.then_some(line_column)),
                _ => {}
            }
        }
        parser.pos = 0;
        while let Some(item) = scan.items.pop() {
            scan.finish(item, count - 1);
        }
        let mut found = scan.found;
        found.lost.sort_unstable();
        found.cuts.sort_unstable();
        found
    }

    /// The item that starts at a token, where a `{` in it is not closed.
    pub(super) fn cut_of(&self, item: u32) -> Option<Cut> {
        let nth = self.cuts.binary_search_by_key(&item, |cut| cut.item).ok()?;
        Some(self.cuts[nth])
    }

    /// Each `{` in the item that starts at a token, and in no item inside, that nothing closes.
    pub(super) fn braces_of(&self, item: u32) -> impl Iterator<Item = u32> {
        let first = self.lost.partition_point(|lost| lost.item < item);
        let of_item = self.lost[first..].iter();
        let of_item = of_item.take_while(move |lost| lost.item == item);
        of_item.map(|lost| lost.brace)
    }
}

impl Scan {
    /// An item starts at `at`, first on its line, and its documentation at `docs`.
    fn start(&mut self, at: u32, docs: u32, column: usize, is_marks: bool) {
        if let Some(last) = self.items.last_mut()
            && last.is_marks
            && last.column == column
            && last.outer_count == self.braces.len()
        {
            last.is_marks = is_marks;
            return;
        }
        while let Some(item) = self.items.pop_if(|item| item.column >= column) {
            self.finish(item, docs);
        }
        self.items.push(Open {
            column,
            start: at,
            outer_count: self.braces.len(),
            end: None,
            lost: None,
            is_marks,
        });
    }

    fn open(&mut self, at: u32, line_column: usize) {
        let mut column = line_column;
        if let Some(item) = self.items.last_mut()
            && item.outer_count == self.braces.len()
        {
            column = item.column;
            item.end = None;
        }
        self.braces.push(Brace { at, column });
    }

    /// Closes the `{` that a `}` at `column`, where that is first on its line, stands under, or else
    /// the last one open.
    fn close(&mut self, at: u32, column: Option<usize>) {
        let Some(last) = self.braces.len().checked_sub(1) else {
            return;
        };
        let under = column.and_then(|column| {
            let mut above = self.braces.iter().rev();
            above.position(|brace| brace.column == column)
        });
        let closed = last - under.unwrap_or(0);
        while self.braces.len() > closed + 1 {
            self.lose(at);
        }
        self.end_inside(closed, at);
        self.braces.pop();
        if let Some(item) = self.items.last_mut()
            && item.outer_count == closed
        {
            item.end = Some(at + 1);
        }
    }

    /// Ends each item that starts inside the `{` at a position, before the token `at`.
    fn end_inside(&mut self, brace: usize, at: u32) {
        while let Some(item) = self.items.pop_if(|item| item.outer_count > brace) {
            self.finish(item, at);
        }
    }

    /// The last `{` open is one that nothing closes, as the token `at` is past it.
    fn lose(&mut self, at: u32) {
        self.end_inside(self.braces.len() - 1, at);
        let brace = self.braces.pop().expect("a brace is open").at;
        if let Some(item) = self.items.last_mut() {
            item.lost = Some(item.lost.map_or(brace, |first| first.min(brace)));
            let item = item.start;
            self.found.lost.push(Lost { item, brace });
        }
    }

    /// `item`, whose last token is before `end`, is read.
    fn finish(&mut self, mut item: Open, end: u32) {
        while self.braces.len() > item.outer_count {
            let brace = self.braces.pop().expect("a brace is open").at;
            item.lost = Some(item.lost.map_or(brace, |first| first.min(brace)));
            let item = item.start;
            self.found.lost.push(Lost { item, brace });
        }
        if let Some(brace) = item.lost {
            self.found.cuts.push(Cut {
                item: item.start,
                brace,
                end: item.end.unwrap_or(end),
            });
        }
    }
}

impl Parser<'_> {
    /// Whether the line that starts here, at `column`, starts an item. A `comptime` starts one where
    /// it stands no deeper than the item before, and else a statement of that.
    fn at_item_line(&self, before: Option<&Open>, column: usize) -> bool {
        let is_constant =
            self.at(T::KwComptime) && !matches!(self.nth(1), T::KwIf | T::KwFor | T::KwMatch);
        self.at_item() || is_constant && before.is_none_or(|item| column <= item.column)
    }
}
