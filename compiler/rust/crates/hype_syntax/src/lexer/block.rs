use core::ops::Range;

/// A block: a text of several lines between two runs of quotes. The closing one stands first
/// on its line, and the white space before it is taken from the start of every line.
#[derive(Debug, Clone, Copy)]
pub(super) struct Block {
    /// The count of quotes that open it.
    pub(super) quotes: usize,
    /// The offset of the quotes that close it.
    pub(super) close: usize,
    /// The bytes of white space before them on their line.
    indent: usize,
}

/// What the quotes that open a block are followed by.
pub(super) struct Opened {
    /// Text on their own line, where none may stand.
    pub(super) stray: Range<usize>,
    /// The block, or `None` where nothing closes it.
    pub(super) block: Option<Block>,
    /// The offset of its first piece or of the closing quotes, and with no block the text's
    /// end.
    pub(super) first: usize,
}

impl Block {
    /// The least quotes that open a block: two are an empty string.
    pub(super) const QUOTES_MIN: usize = 3;

    /// The count of quotes at `at`.
    pub(super) fn quotes_at(text: &str, at: usize) -> usize {
        let rest = &text.as_bytes()[at..];
        rest.iter().take_while(|&&byte| byte == b'"').count()
    }

    /// Reads on from the quotes at `open` for the first line that starts with as many: where
    /// the block closes. Quotes that end their own line close it too, for the block that is
    /// written on one line.
    pub(super) fn open(text: &str, open: usize) -> Opened {
        let quotes = Self::quotes_at(text, open);
        let after = open + quotes;
        let line_end = Self::line_break(text, after);
        let line = &text[after..line_end];
        let start = after + (line.len() - line.trim_ascii_start().len());
        let stray = start..start.max(after + line.trim_ascii_end().len());

        let on_line = text[stray.clone()].find(&text[open..after]);
        if let Some(found) = on_line {
            let close = stray.start + found;
            let block = Self {
                quotes,
                close,
                indent: 0,
            };
            return Opened {
                stray: stray.start..close,
                block: Some(block),
                first: close,
            };
        }

        let mut line_start = line_end + 1;
        while line_start <= text.len() {
            let indent = Self::white_space(text, line_start);
            let close = line_start + indent;
            if Self::quotes_at(text, close) >= quotes {
                let block = Self {
                    quotes,
                    close,
                    indent,
                };
                return Opened {
                    stray,
                    block: Some(block),
                    first: block.line_start(text, line_end + 1),
                };
            }
            line_start = Self::line_break(text, close) + 1;
        }
        Opened {
            stray,
            block: None,
            first: text.len(),
        }
    }

    /// Where the text of the line that starts at `line` starts, or the closing quotes: after
    /// the white space the block takes, or as much of it as the line has.
    pub(super) fn line_start(&self, text: &str, line: usize) -> usize {
        self.settled(text, line + Self::white_space(text, line).min(self.indent))
    }

    /// `at`, or the closing quotes where only a line end stands between: the last line end is
    /// no part of the text.
    pub(super) fn settled(&self, text: &str, at: usize) -> usize {
        let line = self.close - self.indent;
        let is_last = at < line && matches!(&text[at..line], "\n" | "\r\n");
        if is_last { self.close } else { at }
    }

    /// Whether the line whose text starts at `at` starts with the block's white space.
    pub(super) fn is_indented(&self, text: &str, at: usize) -> bool {
        text[..at].ends_with(&text[self.close - self.indent..self.close])
            && text[..at - self.indent].ends_with('\n')
    }

    /// Where the run of text at `at` ends: at a substitution, or with its line.
    pub(super) fn text_end(text: &str, at: usize) -> usize {
        let line_end = Self::line_text_end(text, Self::line_break(text, at));
        text[at..line_end]
            .find("${")
            .map_or(line_end, |found| at + found)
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

    /// Where the string that opens at `at`, in a substitution, ends: after its closing quote,
    /// or after the opening one where its line has no other.
    pub(super) fn str_end(text: &str, at: usize) -> usize {
        let line = &text[at + 1..Self::line_break(text, at)];
        at + line.find('"').map_or(1, |close| close + 2)
    }

    fn white_space(text: &str, at: usize) -> usize {
        let rest = &text.as_bytes()[at..];
        rest.iter()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count()
    }
}
