use alloc::vec;
use alloc::vec::Vec;

use crate::id::Id;
use crate::index;

/// What some rows of a `Table<T>` have, a `V` each, in no order that means anything. Whatever is
/// done with all of them costs what those rows cost, and nothing for the others: the
/// [sparse set](https://doi.org/10.1145/176454.176484) of Briggs and Torczon.
#[derive(Debug)]
pub struct SparseMap<T, V> {
    entries: Vec<(Id<T>, V)>,
    /// One past the position of each row's entry, or 0 for a row with none.
    slots: Vec<u32>,
}

impl<T, V: Copy> SparseMap<T, V> {
    /// The empty map over a table of `row_count` rows.
    pub fn new(row_count: u32) -> Self {
        Self {
            entries: Vec::new(),
            slots: vec![0; index::to_usize(row_count)],
        }
    }

    pub const fn len(&self) -> usize {
        self.entries.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn position(&self, id: Id<T>) -> Option<usize> {
        self.slots[id.slot()].checked_sub(1).map(index::to_usize)
    }

    pub fn contains(&self, id: Id<T>) -> bool {
        self.slots[id.slot()] != 0
    }

    pub fn get(&self, id: Id<T>) -> Option<V> {
        self.position(id).map(|at| self.entries[at].1)
    }

    pub fn insert(&mut self, id: Id<T>, value: V) {
        if let Some(at) = self.position(id) {
            self.entries[at].1 = value;
        } else {
            self.entries.push((id, value));
            self.slots[id.slot()] = index::from_usize(self.entries.len());
        }
    }

    /// Takes a row's value out, and says whether it had one.
    pub fn remove(&mut self, id: Id<T>) -> bool {
        let Some(at) = self.position(id) else {
            return false;
        };
        self.entries.swap_remove(at);
        self.slots[id.slot()] = 0;
        if let Some(&(moved, _)) = self.entries.get(at) {
            self.slots[moved.slot()] = index::from_usize(at + 1);
        }
        true
    }

    /// Takes out each row that `keeps` says no to.
    pub fn retain(&mut self, mut keeps: impl FnMut(Id<T>) -> bool) {
        // The last entry takes the place of one that goes, and was asked about before.
        for at in (0..self.entries.len()).rev() {
            let id = self.entries[at].0;
            if !keeps(id) {
                self.remove(id);
            }
        }
    }

    pub fn clear(&mut self) {
        for &(id, _) in &self.entries {
            self.slots[id.slot()] = 0;
        }
        self.entries.clear();
    }

    /// Makes the map hold `entries`, which name no row twice.
    pub fn set(&mut self, entries: &[(Id<T>, V)]) {
        self.clear();
        for &(id, value) in entries {
            debug_assert!(!self.contains(id), "a row has one value");
            self.insert(id, value);
        }
    }

    pub fn entries(&self) -> &[(Id<T>, V)] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(map: &SparseMap<u8, char>) -> Vec<(u32, char)> {
        for (at, &(id, _)) in map.entries().iter().enumerate() {
            assert_eq!(map.position(id), Some(at));
        }
        let mut rows: Vec<_> = map
            .entries()
            .iter()
            .map(|&(id, v)| (id.index(), v))
            .collect();
        rows.sort_unstable();
        rows
    }

    #[test]
    fn a_row_has_the_value_last_given_until_it_is_taken_out() {
        let mut map: SparseMap<u8, char> = SparseMap::new(5);
        assert!(map.is_empty());
        for (row, value) in [(4, 'a'), (0, 'b'), (2, 'c'), (0, 'd')] {
            map.insert(Id::new(row), value);
        }
        assert_eq!(map.len(), 3);
        assert_eq!(sorted(&map), [(0, 'd'), (2, 'c'), (4, 'a')]);
        assert_eq!([0, 1].map(|row| map.get(Id::new(row))), [Some('d'), None]);

        // The first of the entries goes, and the last one.
        assert!(map.remove(Id::new(4)));
        assert!(!map.remove(Id::new(4)));
        assert_eq!(sorted(&map), [(0, 'd'), (2, 'c')]);
        assert!(map.remove(Id::new(0)));
        assert_eq!(sorted(&map), [(2, 'c')]);

        map.set(&[(Id::new(1), 'x'), (Id::new(3), 'y')]);
        assert_eq!(sorted(&map), [(1, 'x'), (3, 'y')]);
        assert!(!map.contains(Id::new(2)));
        map.clear();
        assert_eq!(sorted(&map), []);
        assert!(!map.contains(Id::new(1)));
    }

    #[test]
    fn each_row_is_asked_about_once() {
        let mut map: SparseMap<u8, char> = SparseMap::new(6);
        for row in 0..6 {
            map.insert(Id::new(row), 'a');
        }
        let mut asked = Vec::new();
        map.retain(|id| {
            asked.push(id.index());
            id.index() % 3 == 1
        });
        asked.sort_unstable();
        assert_eq!(asked, [0, 1, 2, 3, 4, 5]);
        assert_eq!(sorted(&map), [(1, 'a'), (4, 'a')]);
    }
}
