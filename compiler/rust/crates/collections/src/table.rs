use alloc::vec::Vec;
use core::ops::{Index, IndexMut};
use core::slice;

use crate::id::Id;
use crate::index;

/// Rows of `T`, in the order pushed. A row is never removed, so an id is never stale.
#[derive(Debug, Clone)]
pub struct Table<T> {
    rows: Vec<T>,
}

impl<T> Table<T> {
    pub const fn new() -> Self {
        Self { rows: Vec::new() }
    }

    pub fn push(&mut self, row: T) -> Id<T> {
        let id = Id::new(index::from_usize(self.rows.len()));
        self.rows.push(row);
        id
    }

    pub fn len(&self) -> u32 {
        index::from_usize(self.rows.len())
    }

    pub const fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The id of every row, in order. It does not borrow the table, so rows may be changed while
    /// it runs; a row pushed meanwhile is not visited.
    pub fn ids(&self) -> impl Iterator<Item = Id<T>> + use<T> {
        (0..self.len()).map(Id::new)
    }

    pub fn iter(&self) -> slice::Iter<'_, T> {
        self.rows.iter()
    }
}

impl<T> Default for Table<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Index<Id<T>> for Table<T> {
    type Output = T;

    fn index(&self, id: Id<T>) -> &T {
        &self.rows[id.slot()]
    }
}

impl<T> IndexMut<Id<T>> for Table<T> {
    fn index_mut(&mut self, id: Id<T>) -> &mut T {
        &mut self.rows[id.slot()]
    }
}

impl<'a, T> IntoIterator for &'a Table<T> {
    type Item = &'a T;
    type IntoIter = slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_keep_their_order_and_ids() {
        let mut table = Table::new();
        assert!(table.is_empty());
        assert_eq!(table.len(), 0);
        assert_eq!(table.ids().count(), 0);

        let a = table.push("a");
        let b = table.push("b");
        assert_eq!((a.index(), b.index()), (0, 1));
        assert_eq!(table.len(), 2);
        assert_eq!((table[a], table[b]), ("a", "b"));

        table[a] = "c";
        assert_eq!(table.iter().copied().collect::<Vec<_>>(), ["c", "b"]);
        assert_eq!((&table).into_iter().count(), 2);
        assert_eq!(table.ids().collect::<Vec<_>>(), [a, b]);
    }

    #[test]
    fn ids_does_not_borrow_the_table() {
        let mut table = Table::new();
        table.push(1);
        table.push(2);
        for id in table.ids() {
            table[id] *= 10;
        }
        assert_eq!(table.iter().copied().collect::<Vec<_>>(), [10, 20]);
    }
}
