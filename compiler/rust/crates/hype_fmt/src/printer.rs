use alloc::string::String;
use alloc::vec::Vec;
use core::{iter, mem};

use hype_collections::index;
use hype_source::{Span, Width};

use crate::layout::{Fit, Group, GroupKind, Layout, Op};

/// The columns a line has.
const COLUMNS: usize = 100;
/// The columns of a level.
const LEVEL: usize = 4;

/// How a group is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// No line end of it is taken.
    Flat,
    /// As `Flat`, but for its tail, the group that opens at the position, which is broken.
    UpTo(usize),
    /// Its own line end is not taken, and each group in it is written as it fits.
    Head,
    Broken,
}

/// What stands between the last thing written and the next. The later ones win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Pending {
    Nothing,
    Space,
    LineEnd,
    BlankLine,
}

/// How far a line is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Until {
    /// To the group's end and on to the first line end that may be taken after it.
    End,
    /// To the first line end inside the group that opens at the position.
    Tail(usize),
    /// To the first line end that may be taken after the group's own.
    First,
}

/// Writes a layout as text, in one pass.
#[derive(Debug)]
pub(crate) struct Printer<'a> {
    text: &'a str,
    ops: &'a [Op],
    out: String,
    /// The cells written of the last line.
    column: usize,
    pending: Pending,
    /// The levels the next line starts at.
    indent: usize,
    /// The groups open, the innermost last.
    modes: Vec<Mode>,
}

impl<'a> Printer<'a> {
    pub(crate) fn print(text: &'a str, layout: &'a Layout) -> String {
        let mut printer = Self {
            text,
            ops: &layout.ops,
            out: String::with_capacity(text.len() + text.len() / 8),
            column: 0,
            pending: Pending::Nothing,
            indent: 0,
            modes: Vec::new(),
        };
        for at in 0..printer.ops.len() {
            printer.op(at);
        }
        debug_assert!(printer.modes.is_empty());
        debug_assert_eq!(printer.indent, 0);
        if !printer.out.is_empty() {
            printer.out.push('\n');
        }
        printer.out
    }

    fn op(&mut self, at: usize) {
        match self.ops[at] {
            Op::Text(span) => self.write(source(self.text, span)),
            Op::Fixed(text) => self.write(text),
            Op::Space => self.pend(Pending::Space),
            Op::Line {
                is_spaced,
                is_blank,
            } => {
                if self.mode() == Mode::Broken {
                    self.line_end(is_blank);
                } else if is_spaced {
                    self.pend(Pending::Space);
                }
            }
            Op::Fill => {
                let is_taken = self.mode() == Mode::Broken && !self.next_fits(at);
                self.pend(if is_taken {
                    Pending::LineEnd
                } else {
                    Pending::Space
                });
            }
            Op::Hard { is_blank } => self.line_end(is_blank),
            Op::TextLine => {
                debug_assert_eq!(self.pending, Pending::Nothing);
                self.out.push('\n');
                self.column = 0;
            }
            Op::Comment(span) => {
                self.pend(Pending::LineEnd);
                self.write(source(self.text, span));
                self.pend(Pending::LineEnd);
            }
            Op::Trailing(span) => {
                self.pend(Pending::Space);
                self.write(source(self.text, span));
                self.pend(Pending::LineEnd);
            }
            Op::IfBroken(text) => {
                if self.mode() == Mode::Broken {
                    self.write(text);
                }
            }
            Op::Open(group) => {
                let mode = self.choose(at, group);
                self.modes.push(mode);
            }
            Op::Close => {
                self.modes.pop();
            }
            Op::Indent(levels) => {
                if self.mode() == Mode::Broken {
                    self.indent += usize::from(levels);
                }
            }
            Op::Dedent(levels) => {
                if self.mode() == Mode::Broken {
                    self.indent -= usize::from(levels);
                }
            }
        }
    }

    /// The mode of the innermost group. What is in none is on lines of its own.
    fn mode(&self) -> Mode {
        self.modes.last().copied().unwrap_or(Mode::Broken)
    }

    fn pend(&mut self, pending: Pending) {
        self.pending = self.pending.max(pending);
    }

    fn line_end(&mut self, is_blank: bool) {
        self.pend(if is_blank {
            Pending::BlankLine
        } else {
            Pending::LineEnd
        });
    }

    fn write(&mut self, text: &str) {
        let pending = mem::replace(&mut self.pending, Pending::Nothing);
        if !self.out.is_empty() {
            match pending {
                Pending::Nothing => {}
                Pending::Space => {
                    self.out.push(' ');
                    self.column += 1;
                }
                Pending::LineEnd | Pending::BlankLine => {
                    let line_ends = if pending == Pending::BlankLine { 2 } else { 1 };
                    self.out.extend(iter::repeat_n('\n', line_ends));
                    self.column = 0;
                }
            }
        }
        if self.column == 0 {
            self.column = self.indent * LEVEL;
            self.out.extend(iter::repeat_n(' ', self.column));
        }
        self.out.push_str(text);
        self.column += cells(text);
    }

    /// How the group that opens at `at` is written, by the group around it and what fits.
    fn choose(&self, at: usize, group: Group) -> Mode {
        match self.mode() {
            Mode::Flat => return Mode::Flat,
            Mode::UpTo(tail) => {
                return if at == tail {
                    Mode::Broken
                } else if at < tail && tail < at + index::to_usize(group.len) {
                    Mode::UpTo(tail)
                } else {
                    Mode::Flat
                };
            }
            Mode::Head | Mode::Broken => {}
        }
        if group.kind == GroupKind::Head {
            let fits = group.fit != Fit::Never && self.fits(at, Until::First);
            return if fits { Mode::Head } else { Mode::Broken };
        }
        if group.fit == Fit::Line && self.fits(at, Until::End) {
            return Mode::Flat;
        }
        let tail = at + index::to_usize(group.tail);
        if group.fit != Fit::Never && tail != at && self.fits(at, Until::Tail(tail)) {
            return Mode::UpTo(tail);
        }
        Mode::Broken
    }

    /// Whether what stands between the `Fill` at `at` and the next line end fits after a space.
    fn next_fits(&self, at: usize) -> bool {
        let mut column = self.column + 1;
        for &op in &self.ops[at + 1..] {
            match op {
                Op::Text(span) => column += cells(source(self.text, span)),
                Op::Fixed(text) | Op::IfBroken(text) => column += cells(text),
                Op::Space => column += 1,
                _ => break,
            }
        }
        column <= COLUMNS
    }

    /// Whether what follows the group's `Open` at `at` fits its line up to `until`, with no
    /// line end taken before. It stops where the line is full, so its cost has a bound.
    fn fits(&self, at: usize, until: Until) -> bool {
        let mut column = match self.pending {
            Pending::Nothing if self.column > 0 => self.column,
            Pending::Space => self.column + 1,
            Pending::Nothing | Pending::LineEnd | Pending::BlankLine => self.indent * LEVEL,
        };
        // The groups open of those from `at` on, the group itself the first, and once it is
        // closed how many are open around it.
        let mut depth = 1_usize;
        let mut around = self.modes.len();
        let mut is_after = false;
        let mut is_first = true;
        for (at, &op) in self.ops.iter().enumerate().skip(at + 1) {
            match op {
                Op::Text(span) => column += cells(source(self.text, span)),
                Op::Fixed(text) => column += cells(text),
                Op::Space => column += 1,
                Op::Line { .. } | Op::Fill => {
                    let is_taken = if is_after {
                        // One of a group not chosen yet may be.
                        depth > 0 || around == 0 || self.modes[around - 1] == Mode::Broken
                    } else {
                        match until {
                            Until::End => false,
                            Until::Tail(tail) => at > tail,
                            Until::First => !mem::replace(&mut is_first, false),
                        }
                    };
                    if is_taken {
                        return true;
                    }
                    let is_tight = matches!(
                        op,
                        Op::Line {
                            is_spaced: false,
                            ..
                        }
                    );
                    column += usize::from(!is_tight);
                }
                Op::Hard { .. } | Op::TextLine | Op::Comment(_) | Op::Trailing(_) => return true,
                Op::Open(_) => depth += 1,
                Op::Close if depth > 0 => {
                    depth -= 1;
                    is_after |= depth == 0;
                }
                Op::Close => around -= 1,
                Op::IfBroken(text) => {
                    if is_after && depth == 0 && self.modes[around - 1] == Mode::Broken {
                        column += cells(text);
                    }
                }
                Op::Indent(_) | Op::Dedent(_) => {}
            }
            if column > COLUMNS {
                return false;
            }
        }
        true
    }
}

fn source(text: &str, span: Span) -> &str {
    &text[index::to_usize(span.start())..index::to_usize(span.end())]
}

/// The cells `text`, a part of one line, takes in a terminal.
fn cells(text: &str) -> usize {
    if text.is_ascii() {
        return text.len();
    }
    let cells = |c: char| {
        if c.is_control() {
            1
        } else {
            Width::of(c).cells()
        }
    };
    text.chars().map(cells).sum()
}
