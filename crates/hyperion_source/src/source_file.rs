use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use hyperion_collections::{Id, index};

use crate::error::SourceError;
use crate::span::Span;

/// One file's text, read once and kept for the run.
#[derive(Debug)]
pub struct SourceFile {
    name: String,
    text: String,
    /// The offset each line starts at; the first is 0.
    line_starts: Vec<u32>,
}

pub type FileId = Id<SourceFile>;

/// A position as a reader counts it, both from 0; `col` counts characters, not bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineCol {
    pub line: u32,
    pub col: u32,
}

/// A place in a file as it prints: `path:line:col`, the line and the column from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position<'f> {
    name: &'f str,
    at: LineCol,
}

impl fmt::Display for Position<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let LineCol { line, col } = self.at;
        write!(f, "{}:{}:{}", self.name, line + 1, col + 1)
    }
}

impl SourceFile {
    /// `name` is the path as the driver shows it; nothing here opens it.
    pub fn new(name: String, text: String) -> Result<Self, SourceError> {
        // Lossless: no host of the compiler has a `usize` wider than 64 bits.
        check_len(text.len() as u64)?;
        let line_starts = [0]
            .into_iter()
            .chain(
                text.bytes()
                    .zip(1..)
                    .filter_map(|(byte, after)| (byte == b'\n').then_some(after)),
            )
            .collect();
        Ok(Self {
            name,
            text,
            line_starts,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The line and column of `offset`, which may be the end of the text. An offset inside a
    /// character counts as that character's start.
    pub fn line_col(&self, offset: u32) -> LineCol {
        assert!(
            index::to_usize(offset) <= self.text.len(),
            "the offset is in the file"
        );
        let line = self.line_starts.partition_point(|&start| start <= offset) - 1;
        let start = self.line_starts[line];
        let col = self.text[index::to_usize(start)..]
            .char_indices()
            .take_while(|&(at, c)| at + c.len_utf8() <= index::to_usize(offset - start))
            .count();
        LineCol {
            line: index::from_usize(line),
            col: index::from_usize(col),
        }
    }

    /// The place of an offset, as an error and a panic name it.
    pub fn position(&self, offset: u32) -> Position<'_> {
        Position {
            name: &self.name,
            at: self.line_col(offset),
        }
    }

    /// The span of a line, without its line end.
    pub(crate) fn line_span(&self, line: u32) -> Span {
        let line = index::to_usize(line);
        let start = self.line_starts[line];
        let end = self
            .line_starts
            .get(line + 1)
            .map_or(self.text.len(), |&next| index::to_usize(next));
        let text = &self.text[index::to_usize(start)..end];
        let text = text.strip_suffix('\n').unwrap_or(text);
        let text = text.strip_suffix('\r').unwrap_or(text);
        Span::new(start, start + index::from_usize(text.len()))
    }

    pub(crate) fn slice(&self, span: Span) -> &str {
        &self.text[index::to_usize(span.start())..index::to_usize(span.end())]
    }
}

/// An offset is 32 bits, the one at the end of the text among them.
fn check_len(bytes: u64) -> Result<(), SourceError> {
    match u32::try_from(bytes) {
        Ok(_) => Ok(()),
        Err(_) => Err(SourceError::TooLarge { bytes }),
    }
}

#[cfg(test)]
mod tests {
    use alloc::borrow::ToOwned;

    use super::*;

    fn file(text: &str) -> SourceFile {
        SourceFile::new("a.hype".to_owned(), text.to_owned()).unwrap()
    }

    fn at(file: &SourceFile, offset: u32) -> (u32, u32) {
        let LineCol { line, col } = file.line_col(offset);
        (line, col)
    }

    #[test]
    fn a_position_prints_from_one() {
        use alloc::string::ToString;
        // `é` is two bytes: the offset 6 is the third character of the second line.
        let file = file("ab\nxéy\n");
        assert_eq!(file.position(0).to_string(), "a.hype:1:1");
        assert_eq!(file.position(6).to_string(), "a.hype:2:3");
        assert_eq!(file.position(8).to_string(), "a.hype:3:1");
    }

    #[test]
    fn name_and_text_are_kept() {
        let file = file("let x\n");
        assert_eq!(file.name(), "a.hype");
        assert_eq!(file.text(), "let x\n");
    }

    #[test]
    fn positions_in_lines() {
        // Offsets: a=0 b=1 \n=2 c=3 \n=4, end=5.
        let file = file("ab\nc\n");
        assert_eq!(file.line_starts, [0, 3, 5]);
        assert_eq!(at(&file, 0), (0, 0));
        assert_eq!(at(&file, 1), (0, 1));
        // A line end belongs to the line it ends.
        assert_eq!(at(&file, 2), (0, 2));
        assert_eq!(at(&file, 3), (1, 0));
        assert_eq!(at(&file, 4), (1, 1));
        // After the last newline: an empty last line.
        assert_eq!(at(&file, 5), (2, 0));
    }

    #[test]
    fn a_file_with_no_newline_is_one_line() {
        let file = file("abc");
        assert_eq!(file.line_starts, [0]);
        assert_eq!(at(&file, 0), (0, 0));
        assert_eq!(at(&file, 3), (0, 3));
        assert_eq!(file.slice(file.line_span(0)), "abc");

        let empty = self::file("");
        assert_eq!(at(&empty, 0), (0, 0));
        assert_eq!(empty.line_span(0), Span::new(0, 0));
    }

    #[test]
    fn a_column_counts_characters() {
        // "é" is two bytes, "日" three: a=0 é=1..3 日=3..6 b=6.
        let file = file("aé日b");
        assert_eq!(at(&file, 1), (0, 1));
        assert_eq!(at(&file, 3), (0, 2));
        assert_eq!(at(&file, 6), (0, 3));
        assert_eq!(at(&file, 7), (0, 4));
        // Inside a character: its start.
        assert_eq!(at(&file, 2), (0, 1));
        assert_eq!(at(&file, 4), (0, 2));
        assert_eq!(at(&file, 5), (0, 2));
    }

    #[test]
    fn a_carriage_return_is_part_of_the_line_end() {
        // a=0 \r=1 \n=2 b=3 \r=4 \n=5.
        let file = file("a\r\nb\r\n");
        assert_eq!(file.line_starts, [0, 3, 6]);
        assert_eq!(at(&file, 3), (1, 0));
        assert_eq!(file.line_span(0), Span::new(0, 1));
        assert_eq!(file.line_span(1), Span::new(3, 4));
        assert_eq!(file.line_span(2), Span::new(6, 6));
    }

    #[test]
    #[should_panic(expected = "the offset is in the file")]
    fn an_offset_past_the_end_is_refused() {
        file("ab").line_col(3);
    }

    #[test]
    fn a_file_is_bounded_by_its_offsets() {
        assert_eq!(check_len(0), Ok(()));
        // 4 GiB - 1 is the last length whose end is an offset.
        assert_eq!(check_len(0xffff_ffff), Ok(()));
        assert_eq!(
            check_len(0x1_0000_0000),
            Err(SourceError::TooLarge {
                bytes: 0x1_0000_0000
            })
        );
    }
}
