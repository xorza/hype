use alloc::vec::Vec;

use hype_collections::index;
use hype_source::Span;

/// A comment between two tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Comment {
    pub(crate) at: Span,
    /// The line ends since the token or the comment before it: none where it stands on the
    /// line of a token.
    pub(crate) line_ends: u32,
}

/// What stands between two tokens: the comments, each at most once in what is written.
#[derive(Debug, Default)]
pub(crate) struct Gap {
    comments: Vec<Comment>,
    /// How many of `comments` are written.
    written: usize,
    /// The line ends after the last comment, or in the whole gap where there is none.
    line_ends: u32,
}

impl Gap {
    /// Reads the gap of `text` from the end of one token, or the text's start, to the start of
    /// the next. It holds blanks, comments and the commas that are not written as they stood.
    pub(crate) fn read(&mut self, text: &str, start: usize, end: usize) {
        self.comments.clear();
        self.written = 0;
        // A comment at the start of the text is on the line of no token.
        self.line_ends = u32::from(start == 0);
        let bytes = text.as_bytes();
        let mut at = start;
        while at < end {
            match bytes[at] {
                b'\n' => self.line_ends += 1,
                b'/' => {
                    let line = &text[at..end];
                    let line = line.find('\n').map_or(line, |found| &line[..found]);
                    let comment_end = at + line.trim_ascii_end().len();
                    self.comments.push(Comment {
                        at: Span::new(index::from_usize(at), index::from_usize(comment_end)),
                        line_ends: self.line_ends,
                    });
                    self.line_ends = 0;
                    at = comment_end;
                    continue;
                }
                byte => debug_assert!(byte.is_ascii_whitespace() || byte == b','),
            }
            at += 1;
        }
    }

    /// The next comment not written yet.
    pub(crate) fn next(&self) -> Option<Comment> {
        self.comments.get(self.written).copied()
    }

    /// The next comment, where it stands on the line of the token before it; it counts as
    /// written.
    pub(crate) fn take_trailing(&mut self) -> Option<Comment> {
        let comment = self.next().filter(|comment| comment.line_ends == 0)?;
        self.written += 1;
        Some(comment)
    }

    /// The next comment, which counts as written.
    pub(crate) fn take(&mut self) -> Option<Comment> {
        let comment = self.next()?;
        self.written += 1;
        Some(comment)
    }

    /// Whether a blank line stands before the next comment, or before the next token where every
    /// comment is written.
    pub(crate) fn is_blank_next(&self) -> bool {
        self.next()
            .map_or(self.line_ends, |comment| comment.line_ends)
            > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_is_its_comments_and_its_line_ends() {
        // `a` is byte 0 and `b` the last.
        let text = "a, // one \r\n\n  // two\n// three\n\nb";
        let mut gap = Gap::default();
        gap.read(text, 1, text.len() - 1);
        let mut found = Vec::new();
        let mut blanks = Vec::new();
        loop {
            blanks.push(gap.is_blank_next());
            let Some(comment) = gap.take() else { break };
            let at = index::to_usize(comment.at.start())..index::to_usize(comment.at.end());
            found.push((&text[at], comment.line_ends));
        }
        assert_eq!(found, [("// one", 0), ("// two", 2), ("// three", 1)]);
        assert_eq!(blanks, [false, true, false, true]);

        // At the start of a text no comment is on the line of a token.
        gap.read("// a\nb", 0, 5);
        assert_eq!(gap.take_trailing(), None);
        assert_eq!(gap.take().map(|comment| comment.line_ends), Some(1));
        gap.read(" // a\nb", 1, 6);
        assert_eq!(
            gap.take_trailing().map(|comment| comment.line_ends),
            Some(0)
        );
    }
}
