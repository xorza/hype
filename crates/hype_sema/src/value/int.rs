//! An integer of any width as the compiler holds one: 64 bits, the value extended by zero or
//! by its sign, as its type says.

use hype_syntax::{IntType, Signedness};

/// The number the bits stand for.
pub(crate) fn value(ty: IntType, bits: u64) -> i128 {
    match ty.signedness() {
        Signedness::Signed => i128::from(bits.cast_signed()),
        Signedness::Unsigned => i128::from(bits),
    }
}

/// The smallest and the largest number of the type.
pub(crate) fn range(ty: IntType) -> (i128, i128) {
    let width = u32::from(ty.bits());
    match ty.signedness() {
        Signedness::Signed => (-(1_i128 << (width - 1)), (1_i128 << (width - 1)) - 1),
        Signedness::Unsigned => (0, (1_i128 << width) - 1),
    }
}

/// The bits of a number, or `None` where the type does not hold it.
pub(crate) fn bits(ty: IntType, value: i128) -> Option<u64> {
    let (min, max) = range(ty);
    if !(min..=max).contains(&value) {
        return None;
    }
    // In range, so one of the two holds it.
    Some(match ty.signedness() {
        Signedness::Signed => i64::try_from(value).expect("in range").cast_unsigned(),
        Signedness::Unsigned => u64::try_from(value).expect("in range"),
    })
}

/// The low bits of `raw` that the type has, extended to 64 again: what is left of a result
/// whose high bits are dropped.
pub(crate) const fn extend(ty: IntType, raw: u64) -> u64 {
    let unused = u64::BITS - ty.bits() as u32;
    match ty.signedness() {
        Signedness::Signed => ((raw << unused).cast_signed() >> unused).cast_unsigned(),
        Signedness::Unsigned => (raw << unused) >> unused,
    }
}

/// The integer type of a name, as `i7`, for a test.
#[cfg(test)]
pub(crate) fn named(name: &str) -> IntType {
    match hype_syntax::NumberType::from_name(name) {
        Some(hype_syntax::NumberType::Int(ty)) => ty,
        _ => panic!("`{name}` is no integer type"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_and_value_are_each_other_at_the_ends_of_a_type() {
        // (type, smallest, largest)
        let cases = [
            ("i1", -1, 0),
            ("u1", 0, 1),
            ("i7", -64, 63),
            ("u7", 0, 127),
            ("i9", -256, 255),
            ("u9", 0, 511),
            ("i63", -(1 << 62), (1 << 62) - 1),
            ("u63", 0, (1 << 63) - 1),
            ("i64", i128::from(i64::MIN), i128::from(i64::MAX)),
            ("u64", 0, i128::from(u64::MAX)),
            ("isize", i128::from(i64::MIN), i128::from(i64::MAX)),
            ("usize", 0, i128::from(u64::MAX)),
        ];
        for (name, min, max) in cases {
            let ty = named(name);
            assert_eq!(range(ty), (min, max), "{name}");
            for number in [min, max, 0] {
                let held = bits(ty, number).unwrap();
                assert_eq!(value(ty, held), number, "{name}");
                assert_eq!(extend(ty, held), held, "{name}");
            }
            assert_eq!(bits(ty, min - 1), None, "{name}");
            assert_eq!(bits(ty, max + 1), None, "{name}");
        }
        // A number below zero is held with every high bit on.
        assert_eq!(bits(named("i7"), -64), Some(u64::MAX - 63));
        assert_eq!(bits(named("i7"), -1), Some(u64::MAX));
        assert_eq!(bits(named("u7"), 127), Some(127));
    }

    #[test]
    fn extending_keeps_the_bits_a_type_has() {
        // 0b1100_0000: bit 6 is the sign of an `i7`, and bit 7 is past it.
        assert_eq!(extend(named("i7"), 0xc0), u64::MAX - 63);
        assert_eq!(extend(named("u7"), 0xc0), 0x40);
        assert_eq!(extend(named("i8"), 0x1_7f), 0x7f);
        assert_eq!(extend(named("u8"), 0x1_ff), 0xff);
        assert_eq!(extend(named("i1"), 1), u64::MAX);
        assert_eq!(extend(named("i64"), u64::MAX), u64::MAX);
        assert_eq!(extend(named("u64"), u64::MAX), u64::MAX);
    }
}
