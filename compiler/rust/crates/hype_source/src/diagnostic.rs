use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt::Write;
use core::iter;

use hype_collections::{Table, index};

use crate::source_file::{FileId, SourceFile};
use crate::span::Location;
use crate::width::Width;

/// What a person or a tool reads about one error or one warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub place: Place,
    pub notes: Vec<Note>,
}

/// Whether what a diagnostic tells stops the program from being compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    const fn label(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

/// What a diagnostic is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A file itself, as its name: no line of it is shown.
    File(FileId),
    Span(Location),
}

/// The order errors print in: file by file, what is about a file itself before what is in it, and
/// that by place.
impl Ord for Place {
    fn cmp(&self, other: &Self) -> Ordering {
        let key = |place: &Self| match *place {
            Self::File(file) => (file, None),
            Self::Span(Location { file, span }) => (file, Some((span.start(), span.end()))),
        };
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for Place {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A related place, or a remark with none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub message: String,
    pub location: Option<Location>,
}

impl Diagnostic {
    const TAB: &'static str = "    ";
    const REPLACEMENT: &'static str = "\u{fffd}";

    /// Appends `path:line:col: error: message`, or `warning` by its severity, the source line and
    /// a line of carets under the span, then each note the same way under `note`. Lines and
    /// columns print from 1. What is about a file itself is `path: error: message` alone.
    ///
    /// Of a span that runs past its first line, that line's part is marked; an empty span gets one
    /// caret. A tab prints as four spaces, and another control character or one that sets the
    /// direction of the text after it as U+FFFD, in a message too, which may quote one, so a file's bytes can neither drive the terminal
    /// nor show a line in another order than it is read in. Carets are counted in the cells a
    /// terminal gives each character, so they stay under East Asian wide characters; a character
    /// with no cell, as a combining mark, is marked with the one it follows.
    pub fn render(&self, files: &Table<SourceFile>, out: &mut String) {
        let label = self.severity.label();
        match self.place {
            Place::File(file) => {
                write!(out, "{}: {label}: ", files[file].name())
                    .expect("a String takes every write");
                Self::push_line(&self.message, out);
            }
            Place::Span(location) => {
                Self::render_place(files, location, label, &self.message, out);
            }
        }
        for note in &self.notes {
            if let Some(location) = note.location {
                Self::render_place(files, location, "note", &note.message, out);
            } else {
                out.push_str("note: ");
                Self::push_line(&note.message, out);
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
        write!(out, "{}: {label}: ", file.position(span.start()))
            .expect("a String takes every write");
        Self::push_line(message, out);

        let line_span = file.line_span(at.line);
        let line = file.slice(line_span);
        Self::push_line(line, out);

        // The marked bytes of `line`. A span that starts in the line's end starts where the text
        // stops.
        let start = span.start().min(line_span.end());
        let end = span.end().clamp(start, line_span.end());
        let start = index::to_usize(start - line_span.start());
        let end = index::to_usize(end - line_span.start());
        let mut carets = 0;
        let mut chars = line.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            // What is drawn in one place: a character and those after it that have no cell.
            let cells = Self::cells(c);
            let mut group_end = at + c.len_utf8();
            while let Some((at, c)) = chars.next_if(|&(_, c)| Self::cells(c) == 0) {
                group_end = at + c.len_utf8();
            }
            // A group the span starts inside is marked whole.
            let mark = if group_end <= start {
                ' '
            } else if at < end {
                carets += cells;
                '^'
            } else {
                break;
            };
            out.extend(iter::repeat_n(mark, cells));
        }
        // An empty span, one at the line's end, and one of characters with no cell before the
        // line's first that has any.
        if carets == 0 {
            out.push('^');
        }
        out.push('\n');
    }

    /// Appends `text` as it prints, and a line end.
    fn push_line(text: &str, out: &mut String) {
        for c in text.chars() {
            match Self::replacement(c) {
                Some(text) => out.push_str(text),
                None => out.push(c),
            }
        }
        out.push('\n');
    }

    /// What prints in place of a character a terminal would act on: a control character, or one
    /// of the nine that embed, override or isolate the direction of the text after them
    /// ([UAX #9](https://www.unicode.org/reports/tr9/#Explicit_Directional_Formatting_Characters)).
    const fn replacement(c: char) -> Option<&'static str> {
        match c {
            '\t' => Some(Self::TAB),
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => Some(Self::REPLACEMENT),
            c if c.is_control() => Some(Self::REPLACEMENT),
            _ => None,
        }
    }

    /// The cells of what `c` prints as.
    fn cells(c: char) -> usize {
        match Self::replacement(c) {
            Some(text) => text.chars().map(|c| Width::of(c).cells()).sum(),
            None => Width::of(c).cells(),
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::borrow::ToOwned;

    use super::*;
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
            severity: Severity::Error,
            message: "wrong".to_owned(),
            place: Place::Span(Location {
                file,
                span: Span::new(start, end),
            }),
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
    fn carets_count_the_cells_of_wide_characters() {
        // `名` and `前` are three bytes and two cells each: `x` is byte 9, the sixth character,
        // after 2 + 2 + 3 cells.
        let (files, ids) = files(&[("a.hype", "名前 = x")]);
        assert_eq!(
            rendered(&error(ids[0], 9, 10), &files),
            "a.hype:1:6: error: wrong\n名前 = x\n       ^\n"
        );
        // `前` alone: two carets after the two cells of `名`.
        assert_eq!(
            rendered(&error(ids[0], 3, 6), &files),
            "a.hype:1:2: error: wrong\n名前 = x\n  ^^\n"
        );
        // A span that ends inside `名` marks both its cells.
        assert_eq!(
            rendered(&error(ids[0], 0, 1), &files),
            "a.hype:1:1: error: wrong\n名前 = x\n^^\n"
        );
    }

    #[test]
    fn a_character_with_no_cell_is_marked_with_the_one_it_follows() {
        // `e`, U+0301 in bytes 1..3, then ` = x` with `x` at byte 6: the sixth character, after
        // 1 + 0 + 3 cells.
        let (files, ids) = files(&[
            ("a.hype", "e\u{301} = x"),
            ("b.hype", "\u{301}a"),
            ("c.hype", "x\u{200b} = 1"),
        ]);
        assert_eq!(
            rendered(&error(ids[0], 6, 7), &files),
            "a.hype:1:6: error: wrong\ne\u{301} = x\n    ^\n"
        );
        // The mark alone, the `e` alone and the place between them: each the cell of both.
        for (start, end, col) in [(1, 3, 2), (0, 1, 1), (1, 1, 2)] {
            assert_eq!(
                rendered(&error(ids[0], start, end), &files),
                alloc::format!("a.hype:1:{col}: error: wrong\ne\u{301} = x\n^\n")
            );
        }
        // The place after the mark is the next cell's.
        assert_eq!(
            rendered(&error(ids[0], 3, 3), &files),
            "a.hype:1:3: error: wrong\ne\u{301} = x\n ^\n"
        );
        // A mark that follows nothing has no cell to share: one caret where the line starts,
        // which is where `a` is too.
        assert_eq!(
            rendered(&error(ids[1], 0, 2), &files),
            "b.hype:1:1: error: wrong\n\u{301}a\n^\n"
        );
        assert_eq!(
            rendered(&error(ids[1], 2, 3), &files),
            "b.hype:1:2: error: wrong\n\u{301}a\n^\n"
        );
        // A zero width space, bytes 1..4: under the `x` before it.
        assert_eq!(
            rendered(&error(ids[2], 1, 4), &files),
            "c.hype:1:2: error: wrong\nx\u{200b} = 1\n^\n"
        );
    }

    #[test]
    fn a_character_that_sets_the_direction_prints_as_a_replacement() {
        // Each of the nine is three bytes and prints as one cell: `b` is byte 4.
        for c in "\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}".chars()
        {
            let (files, ids) = files(&[("a.hype", &alloc::format!("a{c}b"))]);
            assert_eq!(
                rendered(&error(ids[0], 4, 5), &files),
                "a.hype:1:3: error: wrong\na\u{fffd}b\n  ^\n"
            );
        }
        // Each side of the two runs is a character like any other: these four have no cell.
        for c in "\u{2029}\u{202f}\u{2065}\u{206a}".chars() {
            assert_eq!(Diagnostic::replacement(c), None);
        }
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
    fn a_file_itself_shows_no_line() {
        let (files, ids) = files(&[("src/a.hype", "let a = 1\n"), ("src/my-file.hype", "")]);
        let mut diagnostic = error(ids[0], 4, 5);
        diagnostic.place = Place::File(ids[1]);
        assert_eq!(
            rendered(&diagnostic, &files),
            "src/my-file.hype: error: wrong\n"
        );
        // A note under it is shown as under any other.
        diagnostic.notes = alloc::vec![Note {
            message: "see".to_owned(),
            location: Some(Location {
                file: ids[0],
                span: Span::new(4, 5),
            }),
        }];
        assert_eq!(
            rendered(&diagnostic, &files),
            "src/my-file.hype: error: wrong\nsrc/a.hype:1:5: note: see\nlet a = 1\n    ^\n"
        );
    }

    #[test]
    fn a_warning_is_labeled_one() {
        let (files, ids) = files(&[("a.hype", "f(x)\n")]);
        let mut diagnostic = error(ids[0], 2, 3);
        diagnostic.severity = Severity::Warning;
        assert_eq!(
            rendered(&diagnostic, &files),
            "a.hype:1:3: warning: wrong\nf(x)\n  ^\n"
        );
        diagnostic.place = Place::File(ids[0]);
        assert_eq!(rendered(&diagnostic, &files), "a.hype: warning: wrong\n");
    }

    #[test]
    fn a_message_prints_its_control_characters_as_a_line_of_the_file_does() {
        let (files, ids) = files(&[("a.hype", "f(x)\n")]);
        let mut diagnostic = error(ids[0], 2, 3);
        diagnostic.message = "a\u{1b}b\nc\u{202e}".to_owned();
        assert_eq!(
            rendered(&diagnostic, &files),
            "a.hype:1:3: error: a\u{fffd}b\u{fffd}c\u{fffd}\nf(x)\n  ^\n"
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
