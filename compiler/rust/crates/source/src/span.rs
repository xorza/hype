use crate::source_file::FileId;

/// A run of bytes in one file, from `start` up to `end`, which is never before `start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    start: u32,
    end: u32,
}

impl Span {
    pub const fn new(start: u32, end: u32) -> Self {
        assert!(start <= end, "a span ends at or after its start");
        Self { start, end }
    }

    pub const fn start(self) -> u32 {
        self.start
    }

    pub const fn end(self) -> u32 {
        self.end
    }
}

/// A span and the file it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Location {
    pub file: FileId,
    pub span: Span,
}

impl Location {
    /// Whether `inner` is in this one's text.
    pub fn holds(self, inner: Self) -> bool {
        self.file == inner.file
            && self.span.start <= inner.span.start
            && inner.span.end <= self.span.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_keeps_its_ends() {
        let span = Span::new(3, 7);
        assert_eq!((span.start(), span.end()), (3, 7));
        assert_eq!(Span::new(3, 3).end(), 3);
    }

    #[test]
    fn a_location_holds_what_is_in_its_text() {
        let at = |file, start, end| Location {
            file: FileId::new(file),
            span: Span::new(start, end),
        };
        let whole = at(0, 3, 7);
        for inner in [whole, at(0, 3, 4), at(0, 6, 7), at(0, 5, 5)] {
            assert!(whole.holds(inner), "{inner:?}");
        }
        for other in [at(0, 2, 4), at(0, 6, 8), at(0, 0, 1), at(1, 4, 5)] {
            assert!(!whole.holds(other), "{other:?}");
        }
    }

    #[test]
    #[should_panic(expected = "a span ends at or after its start")]
    fn a_span_that_ends_before_its_start_is_refused() {
        let _ = Span::new(4, 3);
    }
}
