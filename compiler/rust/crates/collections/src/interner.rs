use core::hash::Hash;
use core::ops::Index;
use core::slice;

use crate::fx_hasher;
use crate::id::Id;
use crate::id_table::IdTable;
use crate::table::Table;

/// Each distinct value once: equal values get one id, so two ids are equal exactly when their
/// values are. It is also the set of its values, which iterates in the order they first came.
#[derive(Debug)]
pub struct Interner<T> {
    rows: Table<T>,
    index: IdTable,
}

impl<T> Interner<T> {
    pub const fn new() -> Self {
        Self {
            rows: Table::new(),
            index: IdTable::new(),
        }
    }

    pub fn len(&self) -> u32 {
        self.rows.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn iter(&self) -> slice::Iter<'_, T> {
        self.rows.iter()
    }
}

impl<T: Hash + Eq> Interner<T> {
    /// The id of a value interned, or `None` where it is not.
    pub fn get(&self, value: &T) -> Option<Id<T>> {
        let hash = fx_hasher::hash(value);
        let rows = &self.rows;
        let index = self
            .index
            .find(hash, |index| rows[Id::new(index)] == *value)?;
        Some(Id::new(index))
    }

    pub fn intern(&mut self, value: T) -> Id<T> {
        let hash = fx_hasher::hash(&value);
        let rows = &self.rows;
        if let Some(index) = self.index.find(hash, |index| rows[Id::new(index)] == value) {
            return Id::new(index);
        }
        let id = self.rows.push(value);
        let rows = &self.rows;
        self.index.insert(hash, id.index(), |index| {
            fx_hasher::hash(&rows[Id::new(index)])
        });
        id
    }
}

impl<T> Default for Interner<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Index<Id<T>> for Interner<T> {
    type Output = T;

    fn index(&self, id: Id<T>) -> &T {
        &self.rows[id]
    }
}

impl<'a, T> IntoIterator for &'a Interner<T> {
    type Item = &'a T;
    type IntoIter = slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    #[test]
    fn equal_values_are_one_id() {
        let mut interner = Interner::new();
        assert!(interner.is_empty());

        let a = interner.intern((1, "a"));
        let b = interner.intern((2, "a"));
        assert_ne!(a, b);
        assert_eq!(interner.intern((1, "a")), a);
        assert_eq!(interner.intern((2, "a")), b);
        assert_eq!((a.index(), b.index()), (0, 1));

        assert_eq!(interner.len(), 2);
        assert_eq!(interner.get(&(1, "a")), Some(a));
        assert_eq!(interner.get(&(2, "a")), Some(b));
        assert_eq!(interner.get(&(1, "b")), None);
        assert_eq!((interner[a], interner[b]), ((1, "a"), (2, "a")));
        assert_eq!(
            interner.iter().copied().collect::<Vec<_>>(),
            [(1, "a"), (2, "a")]
        );
        assert_eq!((&interner).into_iter().count(), 2);
    }

    #[test]
    fn ids_stay_across_growth() {
        let mut interner = Interner::new();
        let ids: Vec<_> = (0..1000_u32).map(|n| interner.intern(n * 3)).collect();
        for (n, &id) in (0..1000_u32).zip(&ids) {
            assert_eq!(id.index(), n);
            assert_eq!(interner[id], n * 3);
            assert_eq!(interner.intern(n * 3), id);
        }
        assert_eq!(interner.len(), 1000);
    }
}
