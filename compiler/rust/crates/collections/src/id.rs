use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;
use core::num::NonZero;

use crate::index;

/// The index of one `T` in the table that holds it.
///
/// Stored as index + 1, so an `Option<Id<T>>` is no larger than the id.
pub struct Id<T: ?Sized> {
    raw: NonZero<u32>,
    marker: PhantomData<fn() -> T>,
}

impl<T: ?Sized> Id<T> {
    pub const fn new(index: u32) -> Self {
        assert!(index < u32::MAX, "a table holds fewer than u32::MAX rows");
        Self {
            raw: NonZero::new(index + 1).expect("index + 1 is above zero"),
            marker: PhantomData,
        }
    }

    pub const fn index(self) -> u32 {
        self.raw.get() - 1
    }

    pub(crate) const fn slot(self) -> usize {
        index::to_usize(self.index())
    }
}

impl<T: ?Sized> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for Id<T> {}

impl<T: ?Sized> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T: ?Sized> Eq for Id<T> {}

impl<T: ?Sized> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: ?Sized> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T: ?Sized> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T: ?Sized> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.index())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_round_trips_at_both_ends() {
        assert_eq!(Id::<u8>::new(0).index(), 0);
        assert_eq!(Id::<u8>::new(1).index(), 1);
        assert_eq!(Id::<u8>::new(u32::MAX - 1).index(), u32::MAX - 1);
    }

    #[test]
    #[should_panic(expected = "a table holds fewer than u32::MAX rows")]
    fn the_last_u32_is_no_index() {
        let _ = Id::<u8>::new(u32::MAX);
    }

    #[test]
    fn an_optional_id_is_four_bytes() {
        assert_eq!(size_of::<Id<u8>>(), 4);
        assert_eq!(size_of::<Option<Id<u8>>>(), 4);
        assert_eq!(size_of::<Option<Id<str>>>(), 4);
    }

    #[test]
    fn ids_compare_by_index() {
        let (a, b) = (Id::<u8>::new(3), Id::<u8>::new(4));
        assert_eq!(a, Id::new(3));
        assert_ne!(a, b);
        assert!(a < b);
        assert_eq!(std::format!("{a:?}"), "Id(3)");
    }
}
