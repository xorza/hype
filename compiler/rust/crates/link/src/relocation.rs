use crate::error::LinkError;
use crate::object::{DatumId, FunctionId, ImportId};

/// A place in the code that holds an address the linker fills in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relocation {
    /// Where the four bytes are, in the object's code: on aarch64 the whole instruction.
    pub offset: u32,
    pub kind: RelocationKind,
    pub target: SymbolRef,
}

/// A place in a datum that the linker fills in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataRelocation {
    pub datum: DatumId,
    /// Where the bytes are in the datum.
    pub offset: u32,
    pub target: DataTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataTarget {
    /// Four bytes: the distance from the datum's start to a function, with a sign. So a table of
    /// functions holds no address, and nothing is moved as it is loaded, as Swift's metadata
    /// holds relative pointers
    /// ([Swift ABI: type metadata](https://github.com/swiftlang/swift/blob/main/docs/ABI/TypeMetadata.rst)).
    Distance(FunctionId),
    /// Four bytes: the distance from the datum's start to another's, with a sign.
    DatumDistance(DatumId),
    /// Eight bytes, at a multiple of 8 of a datum of [`DatumKind::Addresses`]: the address
    /// `offset` bytes into a datum, which a program reads as a pointer of its own.
    ///
    /// [`DatumKind::Addresses`]: crate::DatumKind::Addresses
    Address { datum: DatumId, offset: u32 },
}

impl DataTarget {
    /// How many bytes are filled in.
    pub(crate) const fn size(self) -> u32 {
        match self {
            Self::Distance(_) | Self::DatumDistance(_) => 4,
            Self::Address { .. } => 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolRef {
    Function(FunctionId),
    Datum(DatumId),
    /// The eight bytes that hold the address of a function of the system's library.
    Import(ImportId),
}

/// How an instruction holds an address, in four of its bytes: aarch64's named as its ELF
/// relocation is, x86-64's as its COFF one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelocationKind {
    /// `bl` and `b`: the distance in instructions, 26 bits with a sign, so 128 MiB each way.
    /// `R_AARCH64_CALL26`.
    Call26,
    /// `adrp`: the distance between the 4 KiB pages of the two, 21 bits with a sign, so
    /// 4 GiB each way. `R_AARCH64_ADR_PREL_PG_HI21`.
    AdrPage21,
    /// `add` with an immediate: the address's place in its 4 KiB page, which always fits.
    /// `R_AARCH64_ADD_ABS_LO12_NC`.
    AddLo12,
    /// The last four bytes of an x86-64 instruction: the distance from the instruction after
    /// it, 32 bits with a sign, so 2 GiB each way. `IMAGE_REL_AMD64_REL32`, which ELF writes
    /// as `R_X86_64_PC32` with an addend of -4.
    Rel32,
}

impl RelocationKind {
    /// The four bytes, as a number low byte first, with the address in them. `place` is where
    /// they are as the program runs and `target` the address they name.
    pub(crate) fn patch(self, instruction: u32, place: u64, target: u64) -> Result<u32, LinkError> {
        if self != Self::Rel32 {
            assert_eq!(place % 4, 0, "an instruction is at a multiple of 4");
        }
        let low = |value: u64, bits: u32| {
            let low = u32::try_from(value & ((1 << bits) - 1));
            low.expect("32 bits at most")
        };
        // The low `bits` of the distance `to - from`, where it fits them with a sign. Both
        // are addresses of one executable, far below 2^63.
        let distance = |to: u64, from: u64, bits: u32| {
            let distance = to.cast_signed() - from.cast_signed();
            let limit = 1_i64 << (bits - 1);
            let fits = (-limit..limit).contains(&distance);
            fits.then(|| low(distance.cast_unsigned(), bits))
                .ok_or(LinkError::TooLarge)
        };
        Ok(match self {
            Self::Call26 => {
                assert_eq!(target % 4, 0, "a call lands on an instruction");
                debug_assert_eq!(instruction & 0x03ff_ffff, 0);
                instruction | distance(target / 4, place / 4, 26)?
            }
            Self::AdrPage21 => {
                let pages = distance(target >> 12, place >> 12, 21)?;
                debug_assert_eq!(instruction & 0x60ff_ffe0, 0);
                // The low two bits stand at bit 29, the other 19 at bit 5.
                instruction | ((pages & 3) << 29) | ((pages >> 2) << 5)
            }
            Self::AddLo12 => {
                debug_assert_eq!(instruction & 0x003f_fc00, 0);
                instruction | (low(target, 12) << 10)
            }
            Self::Rel32 => {
                debug_assert_eq!(instruction, 0);
                distance(target, place + 4, 32)?
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `bl`, `adrp x0` and `add x0, x0, #0` with no address in them.
    const BL: u32 = 0x9400_0000;
    const ADRP: u32 = 0x9000_0000;
    const ADD: u32 = 0x9100_0000;

    #[test]
    fn a_call_reaches_128_mib_each_way() {
        let place = 0x1000_0000;
        let patch = |target| RelocationKind::Call26.patch(BL, place, target);
        assert_eq!(patch(place), Ok(BL));
        assert_eq!(patch(place + 4), Ok(BL | 1));
        // Minus one instruction is 26 bits of ones.
        assert_eq!(patch(place - 4), Ok(BL | 0x03ff_ffff));
        // 2^27 bytes is 2^25 instructions: the last ahead is 2^25 - 1, the last back -2^25.
        assert_eq!(patch(place + 0x0800_0000 - 4), Ok(BL | 0x01ff_ffff));
        assert_eq!(patch(place + 0x0800_0000), Err(LinkError::TooLarge));
        assert_eq!(patch(place - 0x0800_0000), Ok(BL | 0x0200_0000));
        assert_eq!(patch(place - 0x0800_0000 - 4), Err(LinkError::TooLarge));
    }

    #[test]
    fn a_page_address_reaches_4_gib_each_way() {
        let place = 0x2_0000_0abc;
        let patch = |target| RelocationKind::AdrPage21.patch(ADRP, place, target);
        // Inside the page of the instruction the distance is no page.
        assert_eq!(patch(0x2_0000_0000), Ok(ADRP));
        assert_eq!(patch(0x2_0000_0fff), Ok(ADRP));
        // One page ahead: the low two bits of 1 at bit 29. Five: 0b101, so 1 at 29 and 1 at 5.
        assert_eq!(patch(0x2_0000_1000), Ok(ADRP | (1 << 29)));
        assert_eq!(patch(0x2_0000_5fff), Ok(ADRP | (1 << 29) | (1 << 5)));
        // One page back is 21 bits of ones.
        assert_eq!(patch(0x1_ffff_f000), Ok(ADRP | (3 << 29) | (0x7_ffff << 5)));
        // 2^20 - 1 pages ahead is the last, and 2^20 back.
        assert_eq!(patch(0x2_ffff_f000), Ok(ADRP | (3 << 29) | (0x3_ffff << 5)));
        assert_eq!(patch(0x3_0000_0000), Err(LinkError::TooLarge));
        assert_eq!(patch(0x1_0000_0000), Ok(ADRP | (0x4_0000 << 5)));
        assert_eq!(patch(0x0_ffff_ffff), Err(LinkError::TooLarge));
    }

    #[test]
    fn the_place_in_a_page_always_fits() {
        let patch = |target| RelocationKind::AddLo12.patch(ADD, 0x40_0000, target);
        assert_eq!(patch(0x41_0000), Ok(ADD));
        assert_eq!(patch(0x41_0001), Ok(ADD | (1 << 10)));
        assert_eq!(patch(0xffff_ffff_ffff), Ok(ADD | (0xfff << 10)));
    }

    #[test]
    fn a_distance_from_the_next_instruction_reaches_2_gib_each_way() {
        // At an odd place, as an instruction of x86-64 may be.
        let place = 0x1_0000_0001;
        let next = place + 4;
        let patch = |target| RelocationKind::Rel32.patch(0, place, target);
        assert_eq!(patch(next), Ok(0));
        assert_eq!(patch(next + 1), Ok(1));
        assert_eq!(patch(place), Ok(0xffff_fffc));
        assert_eq!(patch(next + 0x7fff_ffff), Ok(0x7fff_ffff));
        assert_eq!(patch(next + 0x8000_0000), Err(LinkError::TooLarge));
        assert_eq!(patch(next - 0x8000_0000), Ok(0x8000_0000));
        assert_eq!(patch(next - 0x8000_0001), Err(LinkError::TooLarge));
    }

    #[test]
    #[should_panic(expected = "an instruction is at a multiple of 4")]
    fn an_aarch64_instruction_is_at_a_multiple_of_4() {
        let _ = RelocationKind::AddLo12.patch(ADD, 0x40_0002, 0x41_0000);
    }
}
