/// A block: a text of several lines, from a `"` that ends its line to one that starts a line as far
/// in. The lines between stand deeper, and the white space they share is no part of the text.
#[derive(Debug, Clone, Copy)]
pub(super) struct Block {
    /// The offset of the quote that closes it.
    pub(super) close: usize,
    /// The start of the line that quote is on.
    close_line: usize,
    /// The start of its first line that is not blank, or 0 where each is.
    model: usize,
    /// The bytes of white space that every line but a blank one starts with, and no fewer than a
    /// line has where each is blank.
    indent: usize,
}

/// What follows the quote that opens a block.
#[derive(Debug, Clone, Copy)]
pub(super) enum Opened {
    Closed(Block),
    /// The quote that closes it stands less far in than the line that opens it, or behind other
    /// white space.
    Misplaced(Block),
    /// No quote closes it before a line that is not deeper, whose line end before it is at `next`,
    /// or the text's end.
    Open {
        next: usize,
    },
}

impl Block {
    /// Three quotes, which open nothing.
    pub(super) const TRIPLE: &str = "\"\"\"";

    /// Whether the quote at `at` opens a block: nothing else is on its line.
    pub(super) fn opens_at(text: &str, at: usize) -> bool {
        Self::is_blank(text, at + 1)
    }

    /// Reads on from the quote at `open` to the first line that is not blank and stands no deeper
    /// than the quote's own.
    pub(super) fn open(text: &str, open: usize) -> Opened {
        let line = text[..open].rfind('\n').map_or(0, |end| end + 1);
        let margin = &text[line..line + Self::white_space(text, line)];
        let mut block = Self {
            close: 0,
            close_line: 0,
            model: 0,
            indent: usize::MAX,
        };
        let mut at = Self::line_break(text, open) + 1;
        while at <= text.len() {
            let start = at + Self::white_space(text, at);
            let white_space = &text[at..start];
            if !Self::is_blank(text, start) {
                if white_space.len() <= margin.len() {
                    if !text[start..].starts_with('"') {
                        return Opened::Open { next: at - 1 };
                    }
                    block.close = start;
                    block.close_line = at;
                    return if white_space == margin {
                        Opened::Closed(block)
                    } else {
                        Opened::Misplaced(block)
                    };
                }
                if block.indent == usize::MAX {
                    block.model = at;
                }
                block.indent = block.indent.min(white_space.len());
            }
            at = Self::line_break(text, start) + 1;
        }
        Opened::Open { next: text.len() }
    }

    /// Where the text of the line that starts at `line` starts, or the closing quote: after the
    /// white space the lines share, or as much of it as a blank line has.
    pub(super) fn line_start(&self, text: &str, line: usize) -> usize {
        self.settled(text, line + Self::white_space(text, line).min(self.indent))
    }

    /// `at`, or the closing quote where only a line end stands between: the last line end is no
    /// part of the text.
    pub(super) fn settled(&self, text: &str, at: usize) -> usize {
        let is_last = at < self.close_line && matches!(&text[at..self.close_line], "\n" | "\r\n");
        if is_last { self.close } else { at }
    }

    /// Whether the line whose text starts at `at` starts with the white space of the first.
    pub(super) fn is_indented(&self, text: &str, at: usize) -> bool {
        text[at - self.indent..at] == text[self.model..self.model + self.indent]
    }

    /// Where the text between three quotes and three more ends, or the first of them where none
    /// close it: on their line, or below it where nothing else is on it.
    pub(super) fn triple_end(text: &str, at: usize) -> usize {
        let quotes_end = |at: usize| text.len() - text[at..].trim_start_matches('"').len();
        let after = quotes_end(at);
        let end = if Self::is_blank(text, after) {
            text.len()
        } else {
            Self::line_break(text, after)
        };
        text[after..end]
            .find(Self::TRIPLE)
            .map_or(after, |found| quotes_end(after + found))
    }

    /// The end of the text before the line end at `line_break`: a carriage return belongs to
    /// the line end after it.
    pub(super) fn line_text_end(text: &str, line_break: usize) -> usize {
        let is_return = line_break < text.len() && text[..line_break].ends_with('\r');
        line_break - usize::from(is_return)
    }

    /// The offset of the first `\n` from `at` on, or the text's end.
    pub(super) fn line_break(text: &str, at: usize) -> usize {
        text[at..].find('\n').map_or(text.len(), |found| at + found)
    }

    /// Whether nothing but white space is on the line from `at` on.
    fn is_blank(text: &str, at: usize) -> bool {
        let rest = &text[at + Self::white_space(text, at)..];
        rest.is_empty() || rest.starts_with('\n') || rest.starts_with("\r\n")
    }

    fn white_space(text: &str, at: usize) -> usize {
        let rest = &text.as_bytes()[at..];
        rest.iter()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count()
    }
}
