use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::iter;

use hyperion_collections::{Table, index};

use crate::source_file::SourceFile;
use crate::span::Location;

/// What a person or a tool reads about one error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    pub location: Location,
    pub notes: Vec<Note>,
}

/// A related place, or a remark with none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub message: String,
    pub location: Option<Location>,
}

impl Diagnostic {
    const TAB: &'static str = "    ";

    /// Appends `path:line:col: error: message`, the source line and a line of carets under the
    /// span, then each note the same way under `note`. Lines and columns print from 1.
    ///
    /// Of a span that runs past its first line, that line's part is marked; an empty span gets one
    /// caret. A tab prints as four spaces and another control character as U+FFFD, so the carets
    /// stay under their text and a file's bytes cannot drive the terminal. Every other character
    /// is taken as one cell wide: there is no table of widths, so carets drift on a line with
    /// East Asian wide characters or combining marks.
    pub fn render(&self, files: &Table<SourceFile>, out: &mut String) {
        Self::render_place(files, self.location, "error", &self.message, out);
        for note in &self.notes {
            if let Some(location) = note.location {
                Self::render_place(files, location, "note", &note.message, out);
            } else {
                out.push_str("note: ");
                out.push_str(&note.message);
                out.push('\n');
            }
        }
    }

    fn render_place(
        files: &Table<SourceFile>,
        location: Location,
        label: &str,
        message: &str,
        out: &mut String,
    ) {
        let file = &files[location.file];
        let span = location.span;
        let at = file.line_col(span.start());
        writeln!(
            out,
            "{}:{}:{}: {label}: {message}",
            file.name(),
            at.line + 1,
            at.col + 1
        )
        .expect("a String takes every write");

        let line_span = file.line_span(at.line);
        let line = file.slice(line_span);
        for c in line.chars() {
            match c {
                '\t' => out.push_str(Self::TAB),
                c if c.is_control() => out.push(char::REPLACEMENT_CHARACTER),
                c => out.push(c),
            }
        }
        out.push('\n');

        // The marked bytes of `line`. A span that starts in the line's end starts where the text
        // stops.
        let start = span.start().min(line_span.end());
        let end = span.end().clamp(start, line_span.end());
        let start = index::to_usize(start - line_span.start());
        let end = index::to_usize(end - line_span.start());
        let mut is_marked = false;
        for (at, c) in line.char_indices() {
            // A character the span starts inside is marked whole.
            let mark = if at + c.len_utf8() <= start {
                ' '
            } else if at < end {
                is_marked = true;
                '^'
            } else {
                break;
            };
            let cells = if c == '\t' { Self::TAB.len() } else { 1 };
            out.extend(iter::repeat_n(mark, cells));
        }
        if !is_marked {
            out.push('^');
        }
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use alloc::borrow::ToOwned;

    use super::*;
    use crate::source_file::FileId;
    use crate::span::Span;

    fn files(texts: &[(&str, &str)]) -> (Table<SourceFile>, Vec<FileId>) {
        let mut files = Table::new();
        let ids = texts
            .iter()
            .map(|&(name, text)| {
                files.push(SourceFile::new(name.to_owned(), text.to_owned()).unwrap())
            })
            .collect();
        (files, ids)
    }

    fn error(file: FileId, start: u32, end: u32) -> Diagnostic {
        Diagnostic {
            message: "wrong".to_owned(),
            location: Location {
                file,
                span: Span::new(start, end),
            },
            notes: Vec::new(),
        }
    }

    fn rendered(diagnostic: &Diagnostic, files: &Table<SourceFile>) -> String {
        let mut out = String::new();
        diagnostic.render(files, &mut out);
        out
    }

    #[test]
    fn a_span_in_one_line() {
        // Line 2 starts at byte 10 and is "  let b = x": `x` is bytes 20..21, column 11.
        let (files, ids) = files(&[("src/a.hype", "let a = 1\n  let b = x\n")]);
        assert_eq!(
            rendered(&error(ids[0], 20, 21), &files),
            "src/a.hype:2:11: error: wrong\n  let b = x\n          ^\n"
        );
        // `let b` is bytes 12..17.
        assert_eq!(
            rendered(&error(ids[0], 12, 17), &files),
            "src/a.hype:2:3: error: wrong\n  let b = x\n  ^^^^^\n"
        );
        // The whole first line, from the file's first byte.
        assert_eq!(
            rendered(&error(ids[0], 0, 9), &files),
            "src/a.hype:1:1: error: wrong\nlet a = 1\n^^^^^^^^^\n"
        );
    }

    #[test]
    fn a_span_across_lines_marks_its_first_line() {
        // `(1,` is bytes 2..5 and the span runs on to byte 9, inside line 2.
        let (files, ids) = files(&[("a.hype", "f(1,\r\n  2)\n")]);
        assert_eq!(
            rendered(&error(ids[0], 1, 9), &files),
            "a.hype:1:2: error: wrong\nf(1,\n ^^^\n"
        );
        // From the line end itself: one caret where the text stops.
        assert_eq!(
            rendered(&error(ids[0], 4, 9), &files),
            "a.hype:1:5: error: wrong\nf(1,\n    ^\n"
        );
        assert_eq!(
            rendered(&error(ids[0], 5, 6), &files),
            "a.hype:1:6: error: wrong\nf(1,\n    ^\n"
        );
    }

    #[test]
    fn an_empty_span_is_one_caret() {
        let (files, ids) = files(&[("a.hype", "ab\ncd"), ("b.hype", "ab\n"), ("c.hype", "")]);
        // Between `a` and `b`.
        assert_eq!(
            rendered(&error(ids[0], 1, 1), &files),
            "a.hype:1:2: error: wrong\nab\n ^\n"
        );
        // At the end of a file whose last line has no line end.
        assert_eq!(
            rendered(&error(ids[0], 5, 5), &files),
            "a.hype:2:3: error: wrong\ncd\n  ^\n"
        );
        // At the end of a file that ends in a line end: its empty last line.
        assert_eq!(
            rendered(&error(ids[1], 3, 3), &files),
            "b.hype:2:1: error: wrong\n\n^\n"
        );
        assert_eq!(
            rendered(&error(ids[2], 0, 0), &files),
            "c.hype:1:1: error: wrong\n\n^\n"
        );
    }

    #[test]
    fn carets_stay_under_wide_bytes_tabs_and_control_characters() {
        // "é" is two bytes: `x` is byte 6, the fifth character.
        let (files, ids) = files(&[
            ("a.hype", "é = x"),
            ("b.hype", "\ta\tb"),
            ("c.hype", "a\u{1b}b"),
        ]);
        assert_eq!(
            rendered(&error(ids[0], 5, 6), &files),
            "a.hype:1:5: error: wrong\né = x\n    ^\n"
        );
        // A span that starts inside `é` marks it whole.
        assert_eq!(
            rendered(&error(ids[0], 1, 2), &files),
            "a.hype:1:1: error: wrong\né = x\n^\n"
        );
        // A tab is four cells in both lines; the column still counts it as one character.
        assert_eq!(
            rendered(&error(ids[1], 1, 4), &files),
            "b.hype:1:2: error: wrong\n    a    b\n    ^^^^^^\n"
        );
        assert_eq!(
            rendered(&error(ids[2], 2, 3), &files),
            "c.hype:1:3: error: wrong\na\u{fffd}b\n  ^\n"
        );
    }

    #[test]
    fn notes_follow_with_and_without_a_place() {
        let (files, ids) = files(&[("a.hype", "f(x)\n"), ("b.hype", "\nfn f() {}\n")]);
        let mut diagnostic = error(ids[0], 2, 3);
        diagnostic.notes = alloc::vec![
            Note {
                message: "`f` is declared here".to_owned(),
                location: Some(Location {
                    file: ids[1],
                    span: Span::new(4, 5),
                }),
            },
            Note {
                message: "it takes no arguments".to_owned(),
                location: None,
            },
        ];
        assert_eq!(
            rendered(&diagnostic, &files),
            "a.hype:1:3: error: wrong\n\
             f(x)\n  ^\n\
             b.hype:2:4: note: `f` is declared here\n\
             fn f() {}\n   ^\n\
             note: it takes no arguments\n"
        );
    }

    #[test]
    fn render_appends() {
        let (files, ids) = files(&[("a.hype", "a")]);
        let mut out = "kept\n".to_owned();
        error(ids[0], 0, 1).render(&files, &mut out);
        assert_eq!(out, "kept\na.hype:1:1: error: wrong\na\n^\n");
    }
}
