use alloc::vec::Vec;
use core::hash::Hash;
use core::ops::Index;

use crate::fx_hasher;
use crate::id::Id;
use crate::id_table::IdTable;
use crate::runs::Runs;

/// Each distinct slice once, all of them in one buffer: equal slices get one id.
#[derive(Debug, Clone)]
pub struct SliceInterner<T> {
    items: Vec<T>,
    runs: Runs,
    index: IdTable,
}

impl<T> SliceInterner<T> {
    pub const fn new() -> Self {
        Self {
            items: Vec::new(),
            runs: Runs::new(),
            index: IdTable::new(),
        }
    }

    /// The count of distinct slices.
    pub fn len(&self) -> u32 {
        self.runs.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }
}

impl<T: Hash + Eq + Copy> SliceInterner<T> {
    pub fn intern(&mut self, slice: &[T]) -> Id<[T]> {
        let hash = fx_hasher::hash(slice);
        let (items, runs) = (&self.items, &self.runs);
        if let Some(index) = self
            .index
            .find(hash, |index| items[runs.range(index)] == *slice)
        {
            return Id::new(index);
        }
        self.items.extend_from_slice(slice);
        let index = self.runs.push(self.items.len());
        let (items, runs) = (&self.items, &self.runs);
        self.index.insert(hash, index, |index| {
            fx_hasher::hash(&items[runs.range(index)])
        });
        Id::new(index)
    }
}

impl<T> Default for SliceInterner<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Index<Id<[T]>> for SliceInterner<T> {
    type Output = [T];

    fn index(&self, id: Id<[T]>) -> &[T] {
        &self.items[self.runs.range(id.index())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_slices_are_one_id() {
        let mut interner = SliceInterner::new();
        assert!(interner.is_empty());

        let ab = interner.intern(&[1, 2]);
        let empty = interner.intern(&[]);
        let a = interner.intern(&[1]);
        let abc = interner.intern(&[1, 2, 3]);
        assert_eq!(
            [ab.index(), empty.index(), a.index(), abc.index()],
            [0, 1, 2, 3]
        );

        assert_eq!(interner.intern(&[1, 2]), ab);
        assert_eq!(interner.intern(&[]), empty);
        assert_eq!(interner.intern(&[1]), a);
        assert_eq!(interner.len(), 4);

        assert_eq!(interner[ab], [1, 2]);
        assert!(interner[empty].is_empty());
        assert_eq!(interner[a], [1]);
        assert_eq!(interner[abc], [1, 2, 3]);
        // Each slice is stored whole: a prefix shares nothing.
        assert_eq!(interner.items, [1, 2, 1, 1, 2, 3]);
    }

    #[test]
    fn ids_stay_across_growth() {
        let mut interner = SliceInterner::new();
        let slices: Vec<Vec<u32>> = (0..500)
            .map(|n| (0..n % 7).map(|i| n + i).collect())
            .collect();
        let ids: Vec<_> = slices.iter().map(|slice| interner.intern(slice)).collect();
        for (slice, &id) in slices.iter().zip(&ids) {
            assert_eq!(interner[id], slice[..]);
            assert_eq!(interner.intern(slice), id);
        }
        // The 72 multiples of 7 below 500 give the empty slice, which is one: 500 - 72 + 1.
        assert_eq!(interner.len(), 429);
    }
}
