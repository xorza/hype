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
    #[should_panic(expected = "a span ends at or after its start")]
    fn a_span_that_ends_before_its_start_is_refused() {
        let _ = Span::new(4, 3);
    }
}
