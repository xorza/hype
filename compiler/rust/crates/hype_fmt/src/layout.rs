use alloc::vec::Vec;

use hype_collections::index;
use hype_source::Span;

/// One step of what is written. A line end is one of its group's: a group is on one line, or
/// every line end in it that is not in a group of its own is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    /// A piece of the source text.
    Text(Span),
    Fixed(&'static str),
    Space,
    /// A line end where the group is broken, a blank line with it where `is_blank`; else a
    /// space where `is_spaced`, or nothing.
    Line {
        is_spaced: bool,
        is_blank: bool,
    },
    /// A line end where the group is broken and what follows, up to the next of them, does not
    /// fit the line; else a space.
    Fill,
    /// A line end always, and a blank line with it where `is_blank`.
    Hard {
        is_blank: bool,
    },
    /// A line end of a block of text: each one counts, and none is a blank line's.
    TextLine,
    /// A comment on lines of its own.
    Comment(Span),
    /// A comment after what stands on its line.
    Trailing(Span),
    /// Written where the group is broken.
    IfBroken(&'static str),
    Open(Group),
    Close,
    /// So many levels in, up to the `Dedent` of as many, where the group is broken.
    Indent(u8),
    Dedent(u8),
}

impl Op {
    /// Whether it ends the line, however the groups around it are written.
    const fn is_hard(self) -> bool {
        matches!(
            self,
            Self::Hard { .. } | Self::TextLine | Self::Comment(_) | Self::Trailing(_)
        )
    }
}

/// What a group is, its positions counted from its own `Open`, so that a run of ops may move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) kind: GroupKind,
    /// How far its `Close` is.
    pub(crate) len: u32,
    /// How far the group is that ends it, and may break while this one stays on its line: the
    /// block of `each(|p| { … })`. Zero for none.
    pub(crate) tail: u32,
    pub(crate) fit: Fit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GroupKind {
    /// On one line where all of it fits.
    Whole,
    /// What follows an `=`, whose one line end stands first: it is taken where the text up to
    /// the first line end that may be taken inside does not fit.
    Head,
}

/// What a group's line ends that are always taken leave open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fit {
    /// There is none: the group may be on one line.
    Line,
    /// Each is in the tail, so what is before the tail may be on one line.
    Tail,
    /// The group is broken.
    Never,
}

/// What a formatter writes, in order.
#[derive(Debug, Default)]
pub(crate) struct Layout {
    pub(crate) ops: Vec<Op>,
    /// The positions of the ops that end a line always, in order.
    hard: Vec<u32>,
}

/// A group that is open, or one that may be another's tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Mark(u32);

impl Layout {
    pub(crate) fn push(&mut self, op: Op) {
        if op.is_hard() {
            self.hard.push(self.at());
        }
        self.ops.push(op);
    }

    pub(crate) fn at(&self) -> u32 {
        index::from_usize(self.ops.len())
    }

    pub(crate) fn open(&mut self, kind: GroupKind) -> Mark {
        let mark = Mark(self.at());
        // The rest is known where it closes.
        self.ops.push(Op::Open(Group {
            kind,
            len: 0,
            tail: 0,
            fit: Fit::Line,
        }));
        mark
    }

    /// Closes the group opened last of those open, whose tail is `tail`.
    pub(crate) fn close(&mut self, mark: Mark, tail: Option<Mark>) {
        let end = self.at();
        self.ops.push(Op::Close);
        let count = |start: u32, end: u32| {
            let before = |at: u32| self.hard.partition_point(|&hard| hard < at);
            before(end) - before(start)
        };
        let tail_end = |tail: Mark| {
            let Op::Open(group) = self.ops[index::to_usize(tail.0)] else {
                unreachable!("a mark is a group's");
            };
            tail.0 + group.len
        };
        let hard_count = count(mark.0, end);
        let fit = match tail {
            // What ends a line in the value leaves the value's start where it is.
            _ if hard_count == 0 || self.kind(mark) == GroupKind::Head => Fit::Line,
            Some(tail) if count(tail.0, tail_end(tail)) == hard_count => Fit::Tail,
            _ => Fit::Never,
        };
        let Op::Open(group) = &mut self.ops[index::to_usize(mark.0)] else {
            unreachable!("a mark is a group's");
        };
        group.len = end - mark.0;
        group.tail = tail.map_or(0, |tail| tail.0 - mark.0);
        group.fit = fit;
    }

    fn kind(&self, mark: Mark) -> GroupKind {
        let Op::Open(group) = self.ops[index::to_usize(mark.0)] else {
            unreachable!("a mark is a group's");
        };
        group.kind
    }

    /// Takes the ops from `start` on out, in none of which a group is open.
    pub(crate) fn take_from(&mut self, start: u32) -> Vec<Op> {
        let kept = self.hard.partition_point(|&hard| hard < start);
        self.hard.truncate(kept);
        self.ops.split_off(index::to_usize(start))
    }

    /// Breaks the group `mark`, which is closed, whatever is in it.
    pub(crate) fn break_group(&mut self, mark: Mark) {
        let Op::Open(group) = &mut self.ops[index::to_usize(mark.0)] else {
            unreachable!("a mark is a group's");
        };
        group.fit = Fit::Never;
    }
}
