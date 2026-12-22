use alloc::vec::Vec;
use core::fmt;
use core::hash::Hash;
use core::iter::Map;
use core::mem;
use core::slice;

use crate::fx_hasher;
use crate::id_table::IdTable;
use crate::index;

/// A map that iterates in the order its keys were first inserted, so nothing it feeds depends on a
/// hash.
pub struct IndexMap<K, V> {
    entries: Vec<(K, V)>,
    index: IdTable,
}

impl<K, V> IndexMap<K, V> {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
            index: IdTable::new(),
        }
    }

    pub fn len(&self) -> u32 {
        index::from_usize(self.entries.len())
    }

    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> Iter<'_, K, V> {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.entries.iter().map(|(key, _)| key)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, value)| value)
    }
}

impl<K: Hash + Eq, V> IndexMap<K, V> {
    /// The value the key had. A key already in the map keeps its place in the order.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let hash = fx_hasher::hash(&key);
        if let Some(slot) = self.slot(hash, &key) {
            return Some(mem::replace(&mut self.entries[slot].1, value));
        }
        let index = index::from_usize(self.entries.len());
        self.entries.push((key, value));
        let entries = &self.entries;
        self.index.insert(hash, index, |index| {
            fx_hasher::hash(&entries[index::to_usize(index)].0)
        });
        None
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        let slot = self.slot(fx_hasher::hash(key), key)?;
        Some(&self.entries[slot].1)
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let slot = self.slot(fx_hasher::hash(key), key)?;
        Some(&mut self.entries[slot].1)
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.slot(fx_hasher::hash(key), key).is_some()
    }

    fn slot(&self, hash: u64, key: &K) -> Option<usize> {
        self.index
            .find(hash, |index| self.entries[index::to_usize(index)].0 == *key)
            .map(index::to_usize)
    }
}

type Iter<'a, K, V> = Map<slice::Iter<'a, (K, V)>, fn(&'a (K, V)) -> (&'a K, &'a V)>;

impl<K, V> Default for IndexMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for IndexMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<'a, K, V> IntoIterator for &'a IndexMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<K: Hash + Eq, V> Extend<(K, V)> for IndexMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, entries: I) {
        for (key, value) in entries {
            self.insert(key, value);
        }
    }
}

impl<K: Hash + Eq, V> FromIterator<(K, V)> for IndexMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut map = Self::new();
        map.extend(entries);
        map
    }
}

impl<K: Hash + Eq, V, const N: usize> From<[(K, V); N]> for IndexMap<K, V> {
    fn from(entries: [(K, V); N]) -> Self {
        Self::from_iter(entries)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn a_key_keeps_its_first_place() {
        let mut map = IndexMap::from([("b", 1), ("a", 2)]);
        assert_eq!(map.insert("c", 3), None);
        assert_eq!(map.insert("b", 4), Some(1));

        assert_eq!(map.len(), 3);
        assert_eq!(
            map.iter().collect::<Vec<_>>(),
            [(&"b", &4), (&"a", &2), (&"c", &3)]
        );
        assert_eq!(map.keys().copied().collect::<Vec<_>>(), ["b", "a", "c"]);
        assert_eq!(map.values().copied().collect::<Vec<_>>(), [4, 2, 3]);
        assert_eq!((&map).into_iter().count(), 3);
        assert_eq!(std::format!("{map:?}"), r#"{"b": 4, "a": 2, "c": 3}"#);

        assert_eq!(map.get(&"a"), Some(&2));
        assert_eq!(map.get(&"d"), None);
        assert!(map.contains_key(&"c"));
        assert!(!map.contains_key(&"d"));
        *map.get_mut(&"a").unwrap() = 9;
        assert_eq!(map.get(&"a"), Some(&9));
        assert_eq!(map.get_mut(&"d"), None);
    }

    #[test]
    fn an_empty_map() {
        let map = IndexMap::<u32, u32>::new();
        assert!(map.is_empty());
        assert_eq!(map.len(), 0);
        assert_eq!(map.get(&0), None);
        assert_eq!(map.iter().count(), 0);
    }

    /// Holds the map to `BTreeMap` for the contents and to a list for the order, over a fixed
    /// sequence that revisits keys and grows the table from 8 slots to 4096.
    #[test]
    fn agrees_with_a_model() {
        // A linear congruential generator, Knuth's MMIX constants: a fixed sequence on every host.
        let mut state: u64 = 1;
        let mut next = move || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            state >> 33
        };

        let mut map = IndexMap::new();
        let mut model = BTreeMap::new();
        let mut order = Vec::new();
        for step in 0..20_000_u64 {
            let key = next() % 3000;
            assert_eq!(map.get(&key), model.get(&key), "step {step}");
            let old = model.insert(key, step);
            assert_eq!(map.insert(key, step), old, "step {step}");
            if old.is_none() {
                order.push(key);
            }
        }

        // 20 000 draws from 3000 keys reach all but about 3000 / e^6.7 of them, so the table grew
        // past 7/8 of 2048 slots.
        assert!(order.len() > 1792, "{} keys", order.len());
        assert_eq!(index::to_usize(map.len()), model.len());
        assert_eq!(map.keys().copied().collect::<Vec<_>>(), order);
        for (key, value) in &model {
            assert_eq!(map.get(key), Some(value));
        }
        assert_eq!(map.get(&3000), None);
    }
}
