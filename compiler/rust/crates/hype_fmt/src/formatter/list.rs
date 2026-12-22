use hype_syntax::{Node, NodeId, TokenKind as T};

use crate::formatter::Formatter;
use crate::layout::{GroupKind, Mark, Op};

/// How a list's items stand between its brackets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Brackets {
    /// `(a, b)`, or an item a line.
    Tight,
    /// `[1, 2]`, or lines of as many items as fit.
    Filled,
    /// `{ a, b }`, or an item a line, a blank line between two kept.
    Braces,
    /// `{`, an item a line and `}`, a blank line between two kept.
    Lines,
}

/// A list that is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct List {
    /// The group between its brackets, where it holds an item.
    pub(super) group: Option<Mark>,
    /// The block its last item ends with, where that is all that may break.
    pub(super) tail: Option<Mark>,
}

impl Formatter<'_> {
    /// A list from its opening bracket, `open`, to its closing one, each item written by
    /// `item`, which gives its tail.
    pub(super) fn comma_list(
        &mut self,
        open: T,
        items: &[NodeId],
        brackets: Brackets,
        item: fn(&mut Self, NodeId) -> Option<Mark>,
    ) -> List {
        self.take(open);
        if items.is_empty() {
            self.empty(brackets);
            return List {
                group: None,
                tail: None,
            };
        }
        let mark = self.layout.open(GroupKind::Whole);
        let tail = self.comma_items(items, brackets, item);
        self.close(mark, tail);
        self.take_any();
        List {
            group: Some(mark),
            tail,
        }
    }

    /// The items of a list and the line ends inside its brackets, which are the group's
    /// around it.
    pub(super) fn comma_items(
        &mut self,
        items: &[NodeId],
        brackets: Brackets,
        item: fn(&mut Self, NodeId) -> Option<Mark>,
    ) -> Option<Mark> {
        let mut tail = None;
        self.start_list(brackets);
        for (nth, &node) in items.iter().enumerate() {
            tail = item(self, node);
            let is_comptime = matches!(self.node(node), Node::Comptime { .. });
            let is_last = nth + 1 == items.len();
            if is_last || is_comptime {
                if !is_comptime {
                    self.last_comma(brackets);
                }
                self.skip_comma();
            } else {
                self.take(T::Comma);
            }
            if is_last {
                continue;
            }
            // No comma stands after a `comptime` block, so the next item is told from it by
            // the line.
            self.between(if is_comptime {
                Brackets::Lines
            } else {
                brackets
            });
        }
        self.end_list(brackets);
        // A `comptime` block after other items is one more of them.
        let is_alone = items.len() == 1;
        let is_comptime = |&last: &NodeId| matches!(self.node(last), Node::Comptime { .. });
        tail.filter(|_| is_alone || !items.last().is_some_and(is_comptime))
    }

    /// The comma after the last item, where the item is on a line of its own.
    pub(super) fn last_comma(&mut self, brackets: Brackets) {
        if self.is_in_subst {
            return;
        }
        self.layout.push(match brackets {
            Brackets::Tight | Brackets::Filled | Brackets::Braces => Op::IfBroken(","),
            Brackets::Lines => Op::Fixed(","),
        });
    }

    /// The line end after the opening bracket.
    pub(super) fn start_list(&mut self, brackets: Brackets) {
        self.trailing();
        self.indent();
        self.list_line(brackets, false);
    }

    /// The line end after a comma.
    pub(super) fn between(&mut self, brackets: Brackets) {
        self.trailing();
        match brackets {
            Brackets::Tight => self.line(true),
            Brackets::Filled if !self.is_in_subst => self.layout.push(Op::Fill),
            Brackets::Filled => self.space(),
            Brackets::Braces | Brackets::Lines => {
                self.list_line(brackets, self.gap.is_blank_next());
            }
        }
    }

    /// The line end before the closing bracket.
    pub(super) fn end_list(&mut self, brackets: Brackets) {
        self.last_comments();
        self.dedent();
        self.list_line(brackets, false);
    }

    fn list_line(&mut self, brackets: Brackets, is_blank: bool) {
        if self.is_in_subst {
            if matches!(brackets, Brackets::Braces | Brackets::Lines) {
                self.space();
            }
            return;
        }
        self.layout.push(match brackets {
            Brackets::Tight | Brackets::Filled | Brackets::Braces => Op::Line {
                is_spaced: brackets == Brackets::Braces,
                is_blank,
            },
            Brackets::Lines => Op::Hard { is_blank },
        });
    }

    /// What stands between brackets that hold no item, and the closing one: the comments, or
    /// a space in braces.
    pub(super) fn empty(&mut self, brackets: Brackets) {
        if self.is_commented() {
            let mark = self.layout.open(GroupKind::Whole);
            self.trailing();
            self.indent();
            self.last_comments();
            self.dedent();
            self.layout.push(Op::Hard { is_blank: false });
            self.close(mark, None);
        } else if matches!(brackets, Brackets::Braces | Brackets::Lines) {
            self.space();
        }
        self.take_any();
    }
}
