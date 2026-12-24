use syntax::{FloatType, IntType};

/// How a type's values lie in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// A multiple of `align`, but of a struct whose end is not padded yet.
    pub size: u64,
    /// A power of two.
    pub align: u64,
}

impl Layout {
    /// The largest a type is: what an `isize` counts, so the distance between two bytes of a
    /// value is one, as Rust bounds a `Layout`
    /// ([`std::alloc::Layout`](https://doc.rust-lang.org/std/alloc/struct.Layout.html)).
    pub(crate) const SIZE_MAX: u64 = i64::MAX.cast_unsigned();

    /// Of a type with no bytes: `()`, `Never`, a struct with no field.
    pub(crate) const EMPTY: Self = Self { size: 0, align: 1 };
    pub(crate) const BOOL: Self = Self::scalar(1);
    pub(crate) const CHAR: Self = Self::scalar(4);
    /// Of a reference: an address, which is 64 bits on every target there is.
    pub(crate) const POINTER: Self = Self::scalar(8);
    /// Of a reference to a `Str`: its address, then its length in bytes, a `usize`.
    pub(crate) const WIDE_POINTER: Self = Self {
        size: 2 * Self::POINTER.size,
        align: Self::POINTER.align,
    };

    /// Of a value held in `size` bytes, at a multiple of them.
    const fn scalar(size: u64) -> Self {
        Self { size, align: size }
    }

    /// An integer is held in 1, 2, 4 or 8 bytes, the next that hold its bits, so every
    /// operation on it is one on a register.
    pub(crate) const fn int(ty: IntType) -> Self {
        Self::scalar((ty.bits() as u64).div_ceil(8).next_power_of_two())
    }

    pub(crate) const fn float(ty: FloatType) -> Self {
        Self::scalar(match ty {
            FloatType::F32 => 4,
            FloatType::F64 => 8,
        })
    }

    /// A struct of this one's fields and then a field of the layout `field`: the struct, not
    /// yet padded at its end, and where the field starts in it. `None` past
    /// [`SIZE_MAX`](Self::SIZE_MAX). As
    /// [`std::alloc::Layout::extend`](https://doc.rust-lang.org/std/alloc/struct.Layout.html#method.extend)
    /// lays out a C struct.
    pub(crate) fn extend(self, field: Self) -> Option<(Self, u64)> {
        let offset = self.size.checked_next_multiple_of(field.align)?;
        let size = offset.checked_add(field.size)?;
        let extended = Self {
            size,
            align: self.align.max(field.align),
        };
        (size <= Self::SIZE_MAX).then_some((extended, offset))
    }

    /// These fields and one of the layout `field`, where those of a larger alignment lie before: each is a
    /// multiple of its alignment long, so nothing is between them. `None` past
    /// [`SIZE_MAX`](Self::SIZE_MAX).
    pub(crate) fn join(self, field: Self) -> Option<Self> {
        let size = self.size.checked_add(field.size)?;
        (size <= Self::SIZE_MAX).then_some(Self {
            size,
            align: self.align.max(field.align),
        })
    }

    /// Of `count` values of this layout, one after another, as an array lays them out:
    /// `None` past [`SIZE_MAX`](Self::SIZE_MAX). As
    /// [`std::alloc::Layout::repeat`](https://doc.rust-lang.org/std/alloc/struct.Layout.html#method.repeat).
    pub(crate) fn repeat(self, count: u64) -> Option<Self> {
        let stride = self.pad_to_align()?.size;
        let size = stride.checked_mul(count)?;
        (size <= Self::SIZE_MAX).then_some(Self {
            size,
            align: self.align,
        })
    }

    /// With the size rounded up to the alignment, so values stand one after another.
    pub(crate) fn pad_to_align(self) -> Option<Self> {
        let size = self.size.checked_next_multiple_of(self.align)?;
        (size <= Self::SIZE_MAX).then_some(Self { size, ..self })
    }
}

#[cfg(test)]
mod tests {
    use syntax::{BitWidth, Signedness};

    use super::*;

    #[test]
    fn an_integer_is_held_in_the_next_power_of_two_bytes() {
        // (bits, bytes)
        let cases = [
            (1, 1),
            (8, 1),
            (9, 2),
            (16, 2),
            (17, 4),
            (32, 4),
            (33, 8),
            (64, 8),
        ];
        for (bits, bytes) in cases {
            for signedness in [Signedness::Signed, Signedness::Unsigned] {
                let ty = IntType::Bits {
                    signedness,
                    width: BitWidth::new(bits).unwrap(),
                };
                let layout = Layout::int(ty);
                assert_eq!((layout.size, layout.align), (bytes, bytes), "{ty}");
            }
        }
        assert_eq!(Layout::int(IntType::Isize), Layout { size: 8, align: 8 });
        assert_eq!(Layout::int(IntType::Usize), Layout { size: 8, align: 8 });
        assert_eq!(Layout::float(FloatType::F32), Layout { size: 4, align: 4 });
        assert_eq!(Layout::float(FloatType::F64), Layout { size: 8, align: 8 });
        assert_eq!(Layout::BOOL, Layout { size: 1, align: 1 });
        assert_eq!(Layout::CHAR, Layout { size: 4, align: 4 });
    }

    #[test]
    fn a_field_starts_at_its_alignment() {
        let (u8, u16, u64) = (Layout::scalar(1), Layout::scalar(2), Layout::scalar(8));
        // `{ a: u8, b: u64, c: u16 }`: 0, then 8 after 7 bytes of padding, then 16; 18 bytes
        // round up to 24.
        let (layout, a) = Layout::EMPTY.extend(u8).unwrap();
        let (layout, b) = layout.extend(u64).unwrap();
        let (layout, c) = layout.extend(u16).unwrap();
        assert_eq!((a, b, c), (0, 8, 16));
        assert_eq!(layout, Layout { size: 18, align: 8 });
        assert_eq!(layout.pad_to_align(), Some(Layout { size: 24, align: 8 }));
        // A field with no bytes takes none, at any place.
        assert_eq!(layout.extend(Layout::EMPTY), Some((layout, 18)));
        assert_eq!(Layout::EMPTY.pad_to_align(), Some(Layout::EMPTY));
    }

    #[test]
    fn a_struct_past_the_largest_size_has_no_layout() {
        let largest = Layout {
            size: Layout::SIZE_MAX,
            align: 1,
        };
        assert_eq!(Layout::EMPTY.extend(largest), Some((largest, 0)));
        assert_eq!(
            largest.extend(Layout::EMPTY),
            Some((largest, Layout::SIZE_MAX))
        );
        assert_eq!(largest.extend(Layout::scalar(1)), None);
        // 2^63 - 8 bytes are aligned to 8, and one byte more pads past the bound.
        let aligned = Layout {
            size: Layout::SIZE_MAX - 7,
            align: 8,
        };
        assert_eq!(aligned.pad_to_align(), Some(aligned));
        let (odd, at) = aligned.extend(Layout::scalar(1)).unwrap();
        assert_eq!(at, Layout::SIZE_MAX - 7);
        assert_eq!(odd.pad_to_align(), None);
        let whole = Layout {
            size: u64::MAX,
            align: 2,
        };
        assert_eq!(whole.pad_to_align(), None);
        assert_eq!(whole.extend(Layout::scalar(2)), None);
        assert_eq!(whole.join(Layout::scalar(2)), None);
        assert_eq!(largest.join(Layout::scalar(1)), None);
        assert_eq!(largest.join(Layout::EMPTY), Some(largest));
        // 1 and 8 with nothing between them, whichever is given first.
        let both = Layout { size: 9, align: 8 };
        assert_eq!(Layout::BOOL.join(Layout::POINTER), Some(both));
        assert_eq!(Layout::POINTER.join(Layout::BOOL), Some(both));
    }
}
