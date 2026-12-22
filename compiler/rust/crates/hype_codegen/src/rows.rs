use alloc::vec::Vec;

/// Where the code of a function was written: the start of each run of it, and the place in the
/// function's file.
#[derive(Debug, Default)]
pub(crate) struct Rows {
    list: Vec<CodeRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CodeRow {
    /// In bytes from the function's start.
    pub(crate) at: u32,
    /// In bytes from the file's.
    pub(crate) source: u32,
}

impl Rows {
    pub(crate) fn clear(&mut self) {
        self.list.clear();
    }

    /// The first is the function's own, whose code makes the frame, and the second where its
    /// body begins. None for a function no source file holds.
    pub(crate) fn list(&self) -> &[CodeRow] {
        &self.list
    }

    /// The code from `at` on, up to the next row, was written at `source`.
    pub(crate) fn push(&mut self, at: u32, source: u32) {
        // A step with no code gives its place to the next one.
        if self.list.last().is_some_and(|last| last.at == at) {
            self.list.pop();
        }
        let goes_on = self.list.last().is_some_and(|last| last.source == source);
        // The body begins a row of its own, wherever it is written.
        if self.list.len() < 2 || !goes_on {
            self.list.push(CodeRow { at, source });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_begins_where_the_place_changes() {
        let mut rows = Rows::default();
        // The function at 5, its body at 5 too; a step at 9 with no code before one at 7; one
        // at 7 again; and a step at 9 with no code before another at 7.
        for (at, source) in [(0, 5), (8, 5), (12, 9), (12, 7), (16, 7), (20, 9), (20, 7)] {
            rows.push(at, source);
        }
        let list = [(0, 5), (8, 5), (12, 7)].map(|(at, source)| CodeRow { at, source });
        assert_eq!(rows.list(), list);
    }
}
