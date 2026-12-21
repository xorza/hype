use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::marker::PhantomData;
use core::slice;

use crate::id::Id;
use crate::index;

const WORD_BITS: u32 = u64::BITS;

/// One bit for each row of a table: the set of the rows whose bit is on.
pub struct BitSet<T> {
    words: Vec<u64>,
    /// The count of rows the set covers.
    len: u32,
    marker: PhantomData<fn() -> T>,
}

impl<T> BitSet<T> {
    /// The empty set over a table of `len` rows.
    pub fn new(len: u32) -> Self {
        Self {
            words: vec![0; index::to_usize(len.div_ceil(WORD_BITS))],
            len,
            marker: PhantomData,
        }
    }

    /// Whether `id` was not in the set.
    pub fn insert(&mut self, id: Id<T>) -> bool {
        let (word, bit) = self.position(id);
        let was_off = self.words[word] & bit == 0;
        self.words[word] |= bit;
        was_off
    }

    /// Whether `id` was in the set.
    pub fn remove(&mut self, id: Id<T>) -> bool {
        let (word, bit) = self.position(id);
        let was_on = self.words[word] & bit != 0;
        self.words[word] &= !bit;
        was_on
    }

    pub fn contains(&self, id: Id<T>) -> bool {
        let (word, bit) = self.position(id);
        self.words[word] & bit != 0
    }

    /// The members, in the order of their ids.
    pub fn iter(&self) -> impl Iterator<Item = Id<T>> + '_ {
        Members {
            rest: self.words.iter(),
            word: 0,
            end: 0,
            marker: PhantomData,
        }
    }

    fn position(&self, id: Id<T>) -> (usize, u64) {
        let index = id.index();
        assert!(index < self.len, "the id is of a row past the set");
        (index::to_usize(index / WORD_BITS), 1 << (index % WORD_BITS))
    }
}

impl<T> Clone for BitSet<T> {
    fn clone(&self) -> Self {
        Self {
            words: self.words.clone(),
            len: self.len,
            marker: PhantomData,
        }
    }
}

impl<T> fmt::Debug for BitSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

/// Walks the words, taking the lowest bit of the current one each step.
struct Members<'a, T> {
    rest: slice::Iter<'a, u64>,
    word: u64,
    /// The index one past the last bit of `word`.
    end: u32,
    marker: PhantomData<fn() -> T>,
}

impl<T> Iterator for Members<'_, T> {
    type Item = Id<T>;

    fn next(&mut self) -> Option<Id<T>> {
        while self.word == 0 {
            self.word = *self.rest.next()?;
            self.end += WORD_BITS;
        }
        let bit = self.word.trailing_zeros();
        self.word &= self.word - 1;
        Some(Id::new(self.end - WORD_BITS + bit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn members(set: &BitSet<u8>) -> Vec<u32> {
        set.iter().map(Id::index).collect()
    }

    #[test]
    fn bits_at_word_boundaries() {
        // 130 rows take three words: bits 0..64, 64..128, 128..130.
        let mut set = BitSet::<u8>::new(130);
        assert_eq!(set.words.len(), 3);
        assert_eq!(members(&set), []);

        for index in [129, 0, 64, 63, 127, 128] {
            assert!(set.insert(Id::new(index)));
        }
        assert!(!set.insert(Id::new(64)));
        assert_eq!(members(&set), [0, 63, 64, 127, 128, 129]);
        assert!(set.contains(Id::new(63)));
        assert!(!set.contains(Id::new(1)));
        assert!(!set.contains(Id::new(65)));

        assert!(set.remove(Id::new(63)));
        assert!(!set.remove(Id::new(63)));
        assert!(!set.remove(Id::new(1)));
        assert_eq!(members(&set), [0, 64, 127, 128, 129]);
        assert_eq!(members(&set.clone()), members(&set));
        assert_eq!(
            std::format!("{set:?}"),
            "{Id(0), Id(64), Id(127), Id(128), Id(129)}"
        );
    }

    #[test]
    fn sizes_round_up_to_whole_words() {
        assert_eq!(BitSet::<u8>::new(0).words.len(), 0);
        assert_eq!(BitSet::<u8>::new(1).words.len(), 1);
        assert_eq!(BitSet::<u8>::new(64).words.len(), 1);
        assert_eq!(BitSet::<u8>::new(65).words.len(), 2);
        assert_eq!(members(&BitSet::new(0)), []);
    }

    #[test]
    #[should_panic(expected = "the id is of a row past the set")]
    fn a_row_past_the_set_is_refused() {
        // Inside the last word, past the length.
        BitSet::<u8>::new(65).insert(Id::new(65));
    }
}
