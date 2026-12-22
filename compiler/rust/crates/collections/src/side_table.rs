use alloc::vec::Vec;
use core::fmt;
use core::marker::PhantomData;
use core::ops::{Index, IndexMut};
use core::slice;

use crate::id::Id;
use crate::index;

/// One `V` for each row of a `Table<T>`, under the row's own id: a type beside each expression, a
/// tree beside each file. Filled in the table's order, a value a row.
pub struct SideTable<T, V> {
    values: Vec<V>,
    marker: PhantomData<fn() -> T>,
}

impl<T, V> SideTable<T, V> {
    pub const fn new() -> Self {
        Self {
            values: Vec::new(),
            marker: PhantomData,
        }
    }

    /// Adds the value of the next row and returns that row's id.
    pub fn push(&mut self, value: V) -> Id<T> {
        let id = Id::new(index::from_usize(self.values.len()));
        self.values.push(value);
        id
    }

    pub fn len(&self) -> u32 {
        index::from_usize(self.values.len())
    }

    pub const fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn iter(&self) -> slice::Iter<'_, V> {
        self.values.iter()
    }
}

impl<T, V> Default for SideTable<T, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, V: fmt::Debug> fmt::Debug for SideTable<T, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.values).finish()
    }
}

impl<T, V> Index<Id<T>> for SideTable<T, V> {
    type Output = V;

    fn index(&self, id: Id<T>) -> &V {
        &self.values[id.slot()]
    }
}

impl<T, V> IndexMut<Id<T>> for SideTable<T, V> {
    fn index_mut(&mut self, id: Id<T>) -> &mut V {
        &mut self.values[id.slot()]
    }
}

impl<'a, T, V> IntoIterator for &'a SideTable<T, V> {
    type Item = &'a V;
    type IntoIter = slice::Iter<'a, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::Table;

    #[test]
    fn a_value_sits_under_its_row_id() {
        let mut rows = Table::new();
        let mut lens: SideTable<&str, usize> = SideTable::new();
        assert!(lens.is_empty());
        for row in ["a", "bcd"] {
            let id = rows.push(row);
            assert_eq!(lens.push(row.len()), id);
        }
        let ids: Vec<_> = rows.ids().collect();
        assert_eq!(lens.len(), 2);
        assert_eq!((lens[ids[0]], lens[ids[1]]), (1, 3));

        lens[ids[0]] = 7;
        assert_eq!(lens.iter().copied().collect::<Vec<_>>(), [7, 3]);
        assert_eq!(std::format!("{lens:?}"), "[7, 3]");
    }
}
