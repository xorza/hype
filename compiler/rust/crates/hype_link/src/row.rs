use core::ops::Range;

use hype_collections::Id;

pub type SourceId = Id<Source>;

/// A source file code was written in, by the path a debugger looks for it under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub(crate) name: Range<u32>,
}

/// Where the code from an offset on was written, up to the next row's: a table of these is
/// what a debugger steps by, in whatever form an executable's format holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// In the object's code.
    pub offset: u32,
    /// `None` for code no source file holds.
    pub place: Option<SourcePlace>,
    /// The first instruction past what makes a function's frame, where a debugger that stops
    /// at the function finds its arguments in place.
    pub is_prologue_end: bool,
}

/// A place in a source file, the line and the column counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourcePlace {
    pub source: SourceId,
    pub line: u32,
    pub col: u32,
}
