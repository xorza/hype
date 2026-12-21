use alloc::vec::Vec;
use core::fmt;
use core::marker::PhantomData;
use core::ops::Index;

use crate::id::Id;
use crate::index;

/// A run of a [`ListPool`]: the children of one node, the arguments of one call.
pub struct IdList<T> {
    start: u32,
    len: u32,
    marker: PhantomData<fn() -> T>,
}

impl<T> IdList<T> {
    pub const EMPTY: Self = Self {
        start: 0,
        len: 0,
        marker: PhantomData,
    };

    /// The run that starts at `start` in its pool and holds `len` ids: a list read back from
    /// where its two numbers were stored.
    pub const fn from_run(start: u32, len: u32) -> Self {
        Self {
            start,
            len,
            marker: PhantomData,
        }
    }

    /// Where the run starts in its pool.
    pub const fn start(self) -> u32 {
        self.start
    }

    pub const fn len(self) -> u32 {
        self.len
    }

    pub const fn is_empty(self) -> bool {
        self.len == 0
    }
}

impl<T> Clone for IdList<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for IdList<T> {}

impl<T> Default for IdList<T> {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<T> PartialEq for IdList<T> {
    fn eq(&self, other: &Self) -> bool {
        (self.start, self.len) == (other.start, other.len)
    }
}

impl<T> Eq for IdList<T> {}

impl<T> fmt::Debug for IdList<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IdList({}..{})", self.start, self.start + self.len)
    }
}

/// Every list of ids of one kind in one buffer, so a list costs no allocation of its own.
#[derive(Debug)]
pub struct ListPool<T> {
    ids: Vec<Id<T>>,
}

impl<T> ListPool<T> {
    pub const fn new() -> Self {
        Self { ids: Vec::new() }
    }

    pub fn push(&mut self, ids: &[Id<T>]) -> IdList<T> {
        let start = index::from_usize(self.ids.len());
        self.ids.extend_from_slice(ids);
        IdList {
            start,
            len: index::from_usize(self.ids.len()) - start,
            marker: PhantomData,
        }
    }
}

impl<T> Default for ListPool<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Index<IdList<T>> for ListPool<T> {
    type Output = [Id<T>];

    fn index(&self, list: IdList<T>) -> &[Id<T>] {
        let start = index::to_usize(list.start);
        &self.ids[start..start + index::to_usize(list.len)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_the_run_it_was_pushed_as() {
        let ids: [Id<u8>; 3] = [Id::new(7), Id::new(8), Id::new(9)];
        let mut pool = ListPool::new();
        let first = pool.push(&ids[..2]);
        let empty = pool.push(&[]);
        let second = pool.push(&ids[2..]);

        assert_eq!(pool[first], ids[..2]);
        assert_eq!(pool[second], ids[2..]);
        assert_eq!((first.len(), second.len(), empty.len()), (2, 1, 0));
        assert!(empty.is_empty());
        assert!(!first.is_empty());
        assert!(pool[empty].is_empty());
        assert!(pool[IdList::<u8>::EMPTY].is_empty());
        assert_eq!(IdList::<u8>::default(), IdList::EMPTY);
        assert_eq!(std::format!("{second:?}"), "IdList(2..3)");
        assert_eq!((second.start(), second.len()), (2, 1));
        assert_eq!(IdList::from_run(second.start(), second.len()), second);
        assert_eq!(pool[IdList::from_run(1, 2)], ids[1..]);
    }
}
