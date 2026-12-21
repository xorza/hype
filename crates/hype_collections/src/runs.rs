use alloc::vec::Vec;
use core::ops::Range;

use crate::index;

/// The runs one buffer is cut into, back to back: each starts where the one before it ends, so
/// its end alone is stored.
#[derive(Debug, Clone, Default)]
pub(crate) struct Runs {
    ends: Vec<u32>,
}

impl Runs {
    pub(crate) const fn new() -> Self {
        Self { ends: Vec::new() }
    }

    pub(crate) fn len(&self) -> u32 {
        index::from_usize(self.ends.len())
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Adds the run from the last one's end up to `end`, the buffer's new length, and returns its
    /// index.
    pub(crate) fn push(&mut self, end: usize) -> u32 {
        let index = self.len();
        let end = index::from_usize(end);
        debug_assert!(self.ends.last().is_none_or(|&last| last <= end));
        self.ends.push(end);
        index
    }

    pub(crate) fn range(&self, index: u32) -> Range<usize> {
        let slot = index::to_usize(index);
        let start = slot.checked_sub(1).map_or(0, |before| self.ends[before]);
        index::to_usize(start)..index::to_usize(self.ends[slot])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_starts_where_the_last_ended() {
        let mut runs = Runs::new();
        assert!(runs.is_empty());
        assert_eq!([runs.push(2), runs.push(2), runs.push(5)], [0, 1, 2]);
        assert_eq!(runs.len(), 3);
        assert_eq!(
            [runs.range(0), runs.range(1), runs.range(2)],
            [0..2, 2..2, 2..5]
        );
    }
}
