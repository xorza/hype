use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::marker::PhantomData;

use crate::id::Id;
use crate::index;

/// A set of the rows of a `Table<T>`: one bit for each, under the row's own id.
pub struct BitSet<T> {
    words: Vec<u64>,
    /// How many rows there are, each in the set or not.
    row_count: u32,
    marker: PhantomData<fn() -> T>,
}

impl<T> BitSet<T> {
    /// The empty set over a table of `row_count` rows.
    pub fn new(row_count: u32) -> Self {
        Self {
            words: vec![0; index::to_usize(row_count.div_ceil(u64::BITS))],
            row_count,
            marker: PhantomData,
        }
    }

    /// The word a row's bit is in, and the bit in it.
    fn bit(&self, id: Id<T>) -> (usize, u64) {
        assert!(id.index() < self.row_count, "a row of the set's table");
        (id.slot() / 64, 1 << (id.index() % u64::BITS))
    }

    pub fn contains(&self, id: Id<T>) -> bool {
        let (word, bit) = self.bit(id);
        self.words[word] & bit != 0
    }

    pub fn insert(&mut self, id: Id<T>) {
        let (word, bit) = self.bit(id);
        self.words[word] |= bit;
    }

    pub fn remove(&mut self, id: Id<T>) {
        let (word, bit) = self.bit(id);
        self.words[word] &= !bit;
    }

    /// Takes out each row that `keeps` says no to.
    pub fn retain(&mut self, mut keeps: impl FnMut(Id<T>) -> bool) {
        for (nth, word) in (0_u32..).zip(&mut self.words) {
            let mut left = *word;
            while left != 0 {
                let bit = left.trailing_zeros();
                left &= left - 1;
                if !keeps(Id::new(nth * u64::BITS + bit)) {
                    *word &= !(1 << bit);
                }
            }
        }
    }

    /// Takes every row out.
    pub fn clear(&mut self) {
        self.words.fill(0);
    }

    /// The rows in the set, in the order of the table.
    pub fn iter(&self) -> impl Iterator<Item = Id<T>> + '_ {
        self.words.iter().zip(0_u32..).flat_map(|(&word, nth)| {
            let mut left = word;
            core::iter::from_fn(move || {
                let bit = (left != 0).then(|| left.trailing_zeros())?;
                left &= left - 1;
                Some(Id::new(nth * u64::BITS + bit))
            })
        })
    }

    /// Adds every row of `other`, a set over a table as long, and says whether one was new.
    pub fn union(&mut self, other: &Self) -> bool {
        assert_eq!(self.row_count, other.row_count, "sets over one table");
        let mut is_changed = false;
        for (word, &added) in self.words.iter_mut().zip(&other.words) {
            is_changed |= added & !*word != 0;
            *word |= added;
        }
        is_changed
    }
}

impl<T> Clone for BitSet<T> {
    fn clone(&self) -> Self {
        Self {
            words: self.words.clone(),
            row_count: self.row_count,
            marker: PhantomData,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.words.clone_from(&source.words);
        self.row_count = source.row_count;
    }
}

impl<T> fmt::Debug for BitSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rows = (0..self.row_count).filter(|&row| self.contains(Id::new(row)));
        f.debug_set().entries(rows).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(set: &BitSet<u8>) -> Vec<u32> {
        let all = 0..set.row_count;
        let rows: Vec<u32> = all.filter(|&row| set.contains(Id::new(row))).collect();
        assert!(set.iter().map(Id::index).eq(rows.iter().copied()));
        rows
    }

    #[test]
    fn a_row_is_in_the_set_from_its_insert_to_its_remove() {
        // 130 rows are two whole words and two bits of a third.
        let mut set: BitSet<u8> = BitSet::new(130);
        assert_eq!(set.words.len(), 3);
        assert_eq!(rows(&set), []);
        for row in [0, 63, 64, 129] {
            set.insert(Id::new(row));
        }
        set.insert(Id::new(63));
        assert_eq!(rows(&set), [0, 63, 64, 129]);
        assert_eq!(set.words, [1 | (1 << 63), 1, 2]);

        set.remove(Id::new(63));
        set.remove(Id::new(5));
        assert_eq!(rows(&set), [0, 64, 129]);
        assert_eq!(std::format!("{set:?}"), "{0, 64, 129}");

        let mut asked = Vec::new();
        set.retain(|row| {
            asked.push(row.index());
            row.index() != 64
        });
        assert_eq!(asked, [0, 64, 129]);
        assert_eq!(rows(&set), [0, 129]);

        set.clear();
        assert_eq!(rows(&set), []);
        assert_eq!(set.words, [0, 0, 0]);
    }

    #[test]
    fn a_set_over_no_row_holds_no_word() {
        let set: BitSet<u8> = BitSet::new(0);
        assert_eq!(set.words, []);
        assert_eq!(BitSet::<u8>::new(64).words, [0]);
        assert_eq!(BitSet::<u8>::new(65).words, [0, 0]);
    }

    #[test]
    #[should_panic(expected = "a row of the set's table")]
    fn a_row_past_the_table_is_none_of_the_set() {
        // Its word exists: the bound is the table's, not the buffer's.
        BitSet::<u8>::new(3).contains(Id::new(3));
    }

    #[test]
    fn a_union_says_whether_it_added_a_row() {
        let mut set: BitSet<u8> = BitSet::new(70);
        let mut other = BitSet::new(70);
        set.insert(Id::new(1));
        other.insert(Id::new(1));
        assert!(!set.union(&other));
        other.insert(Id::new(69));
        assert!(set.union(&other));
        assert_eq!(rows(&set), [1, 69]);
        // A row of the first alone stays, and the second is not changed.
        set.insert(Id::new(2));
        assert!(!set.union(&other));
        assert_eq!(rows(&set), [1, 2, 69]);
        assert_eq!(rows(&other), [1, 69]);

        let mut copy = BitSet::new(70);
        copy.clone_from(&set);
        assert_eq!(rows(&copy), [1, 2, 69]);
        assert_eq!(rows(&set.clone()), [1, 2, 69]);
    }

    #[test]
    #[should_panic(expected = "sets over one table")]
    fn sets_over_tables_of_two_lengths_do_not_join() {
        BitSet::<u8>::new(3).union(&BitSet::new(4));
    }
}
