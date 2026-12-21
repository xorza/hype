use alloc::vec;
use alloc::vec::Vec;
use core::mem;

use crate::fx_hasher;
use crate::index;

/// A hash table of row indices alone, for a container that keeps its rows in a buffer of its own:
/// the caller hashes and compares through the index, so no key is stored twice.
///
/// Open addressing with linear probing over a power of two of slots, doubled when an insert would
/// pass 7/8 full. Nothing is removed, so there is no tombstone.
#[derive(Debug, Clone, Default)]
pub(crate) struct IdTable {
    /// Zero for an empty slot, else an index + 1.
    slots: Vec<u32>,
    len: u32,
}

impl IdTable {
    const SLOTS_MIN: usize = 8;

    pub(crate) const fn new() -> Self {
        Self {
            slots: Vec::new(),
            len: 0,
        }
    }

    /// The index among those of `hash` that `is_match` accepts.
    pub(crate) fn find(&self, hash: u64, mut is_match: impl FnMut(u32) -> bool) -> Option<u32> {
        if self.slots.is_empty() {
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut slot = fx_hasher::home(hash, self.slots.len());
        for _ in 0..self.slots.len() {
            let index = self.slots[slot].checked_sub(1)?;
            if is_match(index) {
                return Some(index);
            }
            slot = (slot + 1) & mask;
        }
        unreachable!("a table under 7/8 full has an empty slot")
    }

    /// Adds `index`, which must not be in the table. `hash_of` gives the hash of an index that is.
    pub(crate) fn insert(&mut self, hash: u64, index: u32, hash_of: impl Fn(u32) -> u64) {
        debug_assert!(self.find(hash, |found| found == index).is_none());
        if (index::to_usize(self.len) + 1) * 8 > self.slots.len() * 7 {
            self.grow(&hash_of);
        }
        self.place(hash, index);
        self.len += 1;
    }

    fn grow(&mut self, hash_of: &impl Fn(u32) -> u64) {
        let slots_new = (self.slots.len() * 2).max(Self::SLOTS_MIN);
        let slots_old = mem::replace(&mut self.slots, vec![0; slots_new]);
        for index in slots_old.into_iter().filter_map(|slot| slot.checked_sub(1)) {
            self.place(hash_of(index), index);
        }
    }

    fn place(&mut self, hash: u64, index: u32) {
        let mask = self.slots.len() - 1;
        let mut slot = fx_hasher::home(hash, self.slots.len());
        for _ in 0..self.slots.len() {
            if self.slots[slot] == 0 {
                self.slots[slot] = index
                    .checked_add(1)
                    .expect("a table holds fewer than u32::MAX rows");
                return;
            }
            slot = (slot + 1) & mask;
        }
        unreachable!("a table under 7/8 full has an empty slot")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every index hashes to slot 0's home, so the whole table is one probe chain.
    fn colliding(_: u32) -> u64 {
        0
    }

    #[test]
    fn an_empty_table_finds_nothing() {
        assert_eq!(IdTable::new().find(123, |_| true), None);
    }

    #[test]
    fn a_probe_chain_holds_every_index_across_growth() {
        let mut table = IdTable::new();
        // 7 of 8 slots is the most the first size holds: the eighth insert doubles it.
        for index in 0..7 {
            table.insert(0, index, colliding);
        }
        assert_eq!(table.slots.len(), 8);
        table.insert(0, 7, colliding);
        assert_eq!(table.slots.len(), 16);
        // 14 of 16 is 7/8; the fifteenth doubles again.
        for index in 8..14 {
            table.insert(0, index, colliding);
        }
        assert_eq!(table.slots.len(), 16);
        table.insert(0, 14, colliding);
        assert_eq!(table.slots.len(), 32);

        for index in 0..15 {
            assert_eq!(table.find(0, |found| found == index), Some(index));
        }
        assert_eq!(table.find(0, |found| found == 15), None);
        assert_eq!(table.len, 15);
    }

    #[test]
    fn a_probe_wraps_past_the_last_slot() {
        let mut table = IdTable::new();
        // Home is the top three bits: both start at slot 7, and the second wraps to slot 0.
        let last = u64::MAX;
        table.insert(last, 0, |_| last);
        table.insert(last, 1, |_| last);
        assert_eq!((table.slots[7], table.slots[0]), (1, 2));
        assert_eq!(table.find(last, |found| found == 1), Some(1));
    }
}
