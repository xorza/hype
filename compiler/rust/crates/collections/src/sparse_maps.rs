use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use crate::id::Id;
use crate::index;
use crate::sparse_map::SparseMap;

/// Many [`SparseMap`]s over one table, kept while none is in use: the entries of each a run of one
/// buffer, so they take what is in them and no more than as much again.
#[derive(Debug)]
pub struct SparseMaps<T, V> {
    entries: Vec<(Id<T>, V)>,
    runs: Vec<Range<u32>>,
    /// How many of the entries are some map's: the rest is what a map had before it grew.
    live_count: usize,
    /// Which rows the map has that others join.
    held: SparseMap<T, ()>,
}

impl<T, V: Copy + PartialEq> SparseMaps<T, V> {
    /// As many empty maps as `count`, over a table of `row_count` rows.
    pub fn new(count: u32, row_count: u32) -> Self {
        Self {
            entries: Vec::new(),
            runs: vec![0..0; index::to_usize(count)],
            live_count: 0,
            held: SparseMap::new(row_count),
        }
    }

    pub fn entries(&self, nth: u32) -> &[(Id<T>, V)] {
        let run = &self.runs[index::to_usize(nth)];
        &self.entries[index::to_usize(run.start)..index::to_usize(run.end)]
    }

    /// Makes a map hold what `map` does.
    pub fn set(&mut self, nth: u32, map: &SparseMap<T, V>) {
        let run = self.runs[index::to_usize(nth)].clone();
        let len = index::to_usize(run.end - run.start);
        if map.len() <= len {
            let start = index::to_usize(run.start);
            self.entries[start..start + map.len()].copy_from_slice(map.entries());
            self.runs[index::to_usize(nth)].end = run.start + index::from_usize(map.len());
            self.live_count -= len - map.len();
        } else {
            let start = self.entries.len();
            self.entries.extend_from_slice(map.entries());
            self.put(nth, start);
        }
    }

    /// Gives each row that `map` or the map at `nth` has the value `join` says, from the one it has
    /// in either, and says whether that changed anything there.
    pub fn join(
        &mut self,
        nth: u32,
        map: &SparseMap<T, V>,
        join: impl Fn(Option<V>, Option<V>) -> V,
    ) -> bool {
        let run = self.runs[index::to_usize(nth)].clone();
        let run = index::to_usize(run.start)..index::to_usize(run.end);
        let mut is_changed = false;
        let mut shared_count = 0;
        for (id, value) in &mut self.entries[run.clone()] {
            let other = map.get(*id);
            shared_count += usize::from(other.is_some());
            let joined = join(Some(*value), other);
            is_changed |= joined != *value;
            *value = joined;
        }
        if shared_count == map.len() {
            return is_changed;
        }
        self.held.clear();
        for &(id, _) in &self.entries[run.clone()] {
            self.held.insert(id, ());
        }
        let start = self.entries.len();
        self.entries.extend_from_within(run);
        for &(id, value) in map.entries() {
            if !self.held.contains(id) {
                self.entries.push((id, join(None, Some(value))));
            }
        }
        self.put(nth, start);
        true
    }

    /// The map at `nth` is what the buffer holds from `start` on, and no more what it was.
    fn put(&mut self, nth: u32, start: usize) {
        let run = &mut self.runs[index::to_usize(nth)];
        self.live_count -= index::to_usize(run.end - run.start);
        self.live_count += self.entries.len() - start;
        *run = index::from_usize(start)..index::from_usize(self.entries.len());
        if self.entries.len() <= 2 * self.live_count {
            return;
        }
        let mut entries = Vec::with_capacity(2 * self.live_count);
        for run in &mut self.runs {
            let start = index::from_usize(entries.len());
            let old = index::to_usize(run.start)..index::to_usize(run.end);
            entries.extend_from_slice(&self.entries[old]);
            *run = start..index::from_usize(entries.len());
        }
        debug_assert_eq!(entries.len(), self.live_count);
        self.entries = entries;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(rows: &[(u32, u8)]) -> SparseMap<u8, u8> {
        let mut map = SparseMap::new(100);
        for &(row, value) in rows {
            map.insert(Id::new(row), value);
        }
        map
    }

    fn sorted(maps: &SparseMaps<u8, u8>, nth: u32) -> Vec<(u32, u8)> {
        let rows = maps.entries(nth).iter();
        let mut rows: Vec<_> = rows.map(|&(id, value)| (id.index(), value)).collect();
        rows.sort_unstable();
        rows
    }

    /// The larger, and 9 where one of the two has none.
    fn join(a: Option<u8>, b: Option<u8>) -> u8 {
        a.zip(b).map_or(9, |(a, b)| a.max(b))
    }

    #[test]
    fn a_map_joins_what_another_has() {
        let mut maps = SparseMaps::new(2, 100);
        assert_eq!(sorted(&maps, 1), []);
        maps.set(1, &map(&[(5, 1), (7, 2)]));
        assert_eq!(sorted(&maps, 1), [(5, 1), (7, 2)]);
        assert_eq!(sorted(&maps, 0), []);

        // Nothing new, then a larger value, a row the other lacks, and a row of the other's.
        assert!(!maps.join(1, &map(&[(7, 2), (5, 0)]), join));
        assert!(maps.join(1, &map(&[(5, 3), (7, 2)]), join));
        assert_eq!(sorted(&maps, 1), [(5, 3), (7, 2)]);
        assert!(maps.join(1, &map(&[(5, 3)]), join));
        assert_eq!(sorted(&maps, 1), [(5, 3), (7, 9)]);
        assert!(maps.join(1, &map(&[(1, 4), (5, 3), (7, 9)]), join));
        assert_eq!(sorted(&maps, 1), [(1, 9), (5, 3), (7, 9)]);
        assert!(!maps.join(1, &map(&[(1, 4), (5, 3), (7, 9)]), join));

        maps.set(1, &map(&[(2, 2)]));
        assert_eq!(sorted(&maps, 1), [(2, 2)]);
        assert_eq!(maps.live_count, 1);
    }

    #[test]
    fn what_a_map_had_takes_no_more_than_what_the_maps_have() {
        let mut maps = SparseMaps::new(2, 100);
        maps.set(0, &map(&[(99, 1)]));
        let mut grown = map(&[]);
        for row in 0..50 {
            grown.insert(Id::new(row), 0);
            maps.join(1, &grown, |a, b| a.or(b).unwrap());
            assert!(maps.entries.len() <= 2 * maps.live_count);
        }
        assert_eq!(maps.live_count, 51);
        assert_eq!(sorted(&maps, 0), [(99, 1)]);
        assert!(sorted(&maps, 1).into_iter().eq((0..50).map(|row| (row, 0))));
    }
}
