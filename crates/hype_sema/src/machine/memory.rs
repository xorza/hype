use alloc::vec::Vec;
use core::ops::Range;

use hype_collections::{Id, index};

use crate::machine::undefined::Undefined;

pub(crate) type AllocationId = Id<Allocation>;

/// The interpreter's memory: the bytes of every local of the calls that run, the innermost
/// call's last, and which of them are set. As rustc's interpreter, a value is its bytes and
/// a place an allocation and an offset in it, so each local is bounded apart from the next.
#[derive(Debug, Default)]
pub(crate) struct Memory {
    /// The live allocations first. One that ended keeps its buffers for the next to begin, so
    /// a call allocates nothing once the stack has been as deep.
    allocations: Vec<Allocation>,
    live_count: u32,
    /// The bytes of the live allocations together, and [`Memory::CALL_BYTES`] for each call
    /// that runs.
    live_bytes: u64,
}

/// The bytes of one local.
#[derive(Debug, Default)]
pub(crate) struct Allocation {
    bytes: Vec<u8>,
    /// Whether each byte is set. A byte a byte, so a run of them is filled, tested and copied
    /// as a slice.
    is_set: Vec<bool>,
}

/// A place in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pointer {
    pub(crate) allocation: AllocationId,
    pub(crate) offset: u64,
}

/// More bytes than the memory holds: [`Memory::BYTES_MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Full;

impl Allocation {
    /// How many bytes it has: no more than the memory's bound.
    const fn size(&self) -> u64 {
        self.bytes.len() as u64
    }
}

impl Memory {
    /// The bytes the calls that run take together: the stack of a thread on Linux, so a
    /// program that fits there fits here. Past it a call is refused.
    pub(crate) const BYTES_MAX: u64 = 8 * 1024 * 1024;
    /// What a call takes beside its locals: the two registers an aarch64 frame saves at the
    /// least. So calls that hold no local are bounded too, and a program recurses about as
    /// deep here as its executable does.
    pub(crate) const CALL_BYTES: u64 = 16;

    /// Begins a call: an allocation of each of `sizes` bytes, none of them set, after every
    /// live one, the first of them the one returned. Where the call does not fit, none
    /// begins.
    pub(crate) fn enter(&mut self, sizes: impl IntoIterator<Item = u64>) -> Result<u32, Full> {
        let first = self.live_count;
        // Both are within the bound, far below a `u64`'s end.
        let live_bytes = self.live_bytes + Self::CALL_BYTES;
        if live_bytes > Self::BYTES_MAX {
            return Err(Full);
        }
        self.live_bytes = live_bytes;
        for size in sizes {
            if self.push(size).is_err() {
                self.leave(first);
                return Err(Full);
            }
        }
        Ok(first)
    }

    /// Ends the innermost call, whose allocations are those from `first` on.
    pub(crate) fn leave(&mut self, first: u32) {
        assert!(first <= self.live_count);
        let ended = index::to_usize(first)..index::to_usize(self.live_count);
        for allocation in &self.allocations[ended] {
            self.live_bytes -= allocation.size();
        }
        self.live_bytes -= Self::CALL_BYTES;
        self.live_count = first;
    }

    /// Begins an allocation of `size` bytes, none of them set, after every live one.
    fn push(&mut self, size: u64) -> Result<AllocationId, Full> {
        let live_bytes = self.live_bytes.checked_add(size).ok_or(Full)?;
        if live_bytes > Self::BYTES_MAX {
            return Err(Full);
        }
        self.live_bytes = live_bytes;
        let id = AllocationId::new(self.live_count);
        let slot = index::to_usize(self.live_count);
        if slot == self.allocations.len() {
            self.allocations.push(Allocation::default());
        }
        let size = usize::try_from(size).expect("under the bound, which a `usize` holds");
        let Allocation { bytes, is_set } = &mut self.allocations[slot];
        bytes.clear();
        bytes.resize(size, 0);
        is_set.clear();
        is_set.resize(size, false);
        self.live_count += 1;
        Ok(id)
    }

    /// Ends what a live allocation holds: none of its bytes is set.
    pub(crate) fn unset(&mut self, allocation: AllocationId) {
        assert!(allocation.index() < self.live_count, "the allocation ended");
        self.allocations[index::to_usize(allocation.index())]
            .is_set
            .fill(false);
    }

    /// The bytes of a live allocation from `at` on, `size` of them, as a range of its buffers.
    fn range(&self, at: Pointer, size: u64) -> Result<Range<usize>, Undefined> {
        assert!(
            at.allocation.index() < self.live_count,
            "the allocation ended"
        );
        let len = self.allocations[index::to_usize(at.allocation.index())].size();
        let end = at.offset.checked_add(size).filter(|&end| end <= len);
        let end = end.ok_or(Undefined::OutOfBounds)?;
        // Both are inside a buffer, whose length is a `usize`.
        Ok(at.offset as usize..end as usize)
    }

    /// Reads a value of 1, 2, 4 or 8 bytes, the low byte first, into the low bits.
    pub(crate) fn read(&self, at: Pointer, size: u64) -> Result<u64, Undefined> {
        let range = self.range(at, size)?;
        let allocation = &self.allocations[index::to_usize(at.allocation.index())];
        if !allocation.is_set[range.clone()]
            .iter()
            .all(|&is_set| is_set)
        {
            return Err(Undefined::Unset);
        }
        let mut bytes = [0; 8];
        bytes[..range.len()].copy_from_slice(&allocation.bytes[range]);
        Ok(u64::from_le_bytes(bytes))
    }

    /// Writes the low `size` bytes of `bits`, the low byte first: 1, 2, 4 or 8 of them.
    pub(crate) fn write(&mut self, at: Pointer, size: u64, bits: u64) -> Result<(), Undefined> {
        let range = self.range(at, size)?;
        let allocation = &mut self.allocations[index::to_usize(at.allocation.index())];
        allocation.bytes[range.clone()].copy_from_slice(&bits.to_le_bytes()[..range.len()]);
        allocation.is_set[range].fill(true);
        Ok(())
    }

    /// Copies `size` bytes, and whether each is set: a byte that is not, as the padding of a
    /// struct, is copied as not set.
    pub(crate) fn copy(&mut self, from: Pointer, to: Pointer, size: u64) -> Result<(), Undefined> {
        let (source, dest) = (self.range(from, size)?, self.range(to, size)?);
        let (from, to) = (
            index::to_usize(from.allocation.index()),
            index::to_usize(to.allocation.index()),
        );
        if from == to {
            let allocation = &mut self.allocations[from];
            allocation.bytes.copy_within(source.clone(), dest.start);
            allocation.is_set.copy_within(source, dest.start);
        } else {
            let [from, to] = self
                .allocations
                .get_disjoint_mut([from, to])
                .expect("two live allocations");
            to.bytes[dest.clone()].copy_from_slice(&from.bytes[source.clone()]);
            to.is_set[dest].copy_from_slice(&from.is_set[source]);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(allocation: AllocationId, offset: u64) -> Pointer {
        Pointer { allocation, offset }
    }

    #[test]
    fn a_value_is_read_as_written_low_byte_first() {
        let mut memory = Memory::default();
        let a = memory.push(16).unwrap();
        assert_eq!(memory.write(at(a, 0), 8, 0x0102_0304_0506_0708), Ok(()));
        assert_eq!(memory.read(at(a, 0), 8), Ok(0x0102_0304_0506_0708));
        assert_eq!(memory.read(at(a, 0), 1), Ok(0x08));
        assert_eq!(memory.read(at(a, 1), 2), Ok(0x0607));
        assert_eq!(memory.read(at(a, 4), 4), Ok(0x0102_0304));
        // Only the low bytes asked for are written.
        assert_eq!(memory.write(at(a, 8), 2, 0xaabb_ccdd), Ok(()));
        assert_eq!(memory.read(at(a, 8), 2), Ok(0xccdd));
        assert_eq!(memory.read(at(a, 0), 0), Ok(0));
        assert_eq!(memory.read(at(a, 16), 0), Ok(0));
    }

    #[test]
    fn a_byte_never_written_is_not_read() {
        let mut memory = Memory::default();
        let a = memory.push(8).unwrap();
        assert_eq!(memory.read(at(a, 0), 1), Err(Undefined::Unset));
        memory.write(at(a, 0), 4, 7).unwrap();
        assert_eq!(memory.read(at(a, 0), 4), Ok(7));
        // One byte of the eight is enough.
        assert_eq!(memory.read(at(a, 3), 2), Err(Undefined::Unset));
        assert_eq!(memory.read(at(a, 0), 8), Err(Undefined::Unset));
        // What ended is not read either, and the allocation beside it is as it was.
        let b = memory.push(4).unwrap();
        memory.write(at(b, 0), 4, 9).unwrap();
        memory.unset(a);
        assert_eq!(memory.read(at(a, 0), 4), Err(Undefined::Unset));
        assert_eq!(memory.read(at(a, 0), 1), Err(Undefined::Unset));
        assert_eq!(memory.read(at(b, 0), 4), Ok(9));
        memory.write(at(a, 0), 1, 5).unwrap();
        assert_eq!(memory.read(at(a, 0), 1), Ok(5));
        assert_eq!(memory.read(at(a, 1), 1), Err(Undefined::Unset));
    }

    #[test]
    fn a_place_past_its_allocation_is_refused() {
        let mut memory = Memory::default();
        let a = memory.push(4).unwrap();
        let b = memory.push(4).unwrap();
        memory.write(at(b, 0), 4, 1).unwrap();
        assert_eq!(memory.read(at(a, 1), 4), Err(Undefined::OutOfBounds));
        assert_eq!(memory.write(at(a, 4), 1, 0), Err(Undefined::OutOfBounds));
        assert_eq!(memory.read(at(a, 5), 0), Err(Undefined::OutOfBounds));
        assert_eq!(memory.read(at(a, u64::MAX), 2), Err(Undefined::OutOfBounds));
        assert_eq!(
            memory.copy(at(b, 0), at(a, 1), 4),
            Err(Undefined::OutOfBounds)
        );
        assert_eq!(
            memory.copy(at(b, 2), at(a, 0), 4),
            Err(Undefined::OutOfBounds)
        );
    }

    #[test]
    fn a_copy_keeps_which_bytes_are_set() {
        let mut memory = Memory::default();
        let a = memory.push(8).unwrap();
        let b = memory.push(8).unwrap();
        // As a struct of a `u8`, a byte of padding and a `u16`.
        memory.write(at(a, 0), 1, 0x11).unwrap();
        memory.write(at(a, 2), 2, 0x3322).unwrap();
        memory.write(at(b, 0), 4, u64::MAX).unwrap();
        assert_eq!(memory.copy(at(a, 0), at(b, 0), 4), Ok(()));
        assert_eq!(memory.read(at(b, 0), 1), Ok(0x11));
        assert_eq!(memory.read(at(b, 2), 2), Ok(0x3322));
        assert_eq!(memory.read(at(b, 1), 1), Err(Undefined::Unset));
        // Inside one allocation, over itself.
        assert_eq!(memory.copy(at(a, 0), at(a, 2), 4), Ok(()));
        assert_eq!(memory.read(at(a, 2), 1), Ok(0x11));
        assert_eq!(memory.read(at(a, 3), 1), Err(Undefined::Unset));
        assert_eq!(memory.read(at(a, 4), 2), Ok(0x3322));
        assert_eq!(memory.read(at(a, 0), 1), Ok(0x11));
    }

    #[test]
    fn an_allocation_begins_unset_and_within_the_bound() {
        let mut memory = Memory::default();
        assert_eq!(memory.enter([4]), Ok(0));
        let a = AllocationId::new(0);
        memory.write(at(a, 0), 4, 9).unwrap();
        memory.leave(0);
        assert_eq!(memory.live_count, 0);
        // The same slot again, longer: nothing of the last use is left.
        assert_eq!(memory.enter([8]), Ok(0));
        assert_eq!(memory.read(at(a, 0), 4), Err(Undefined::Unset));
        assert_eq!(memory.read(at(a, 7), 1), Err(Undefined::Unset));

        // The call and its 8 bytes took 24. Exactly the rest fits, in one allocation or in
        // several, and one byte more does not.
        assert_eq!(memory.push(Memory::BYTES_MAX - 24).map(Id::index), Ok(1));
        assert_eq!(memory.push(0).map(Id::index), Ok(2));
        assert_eq!(memory.push(1), Err(Full));
        assert_eq!(memory.push(u64::MAX), Err(Full));
        assert_eq!(memory.live_count, 3);
        memory.leave(0);
        assert_eq!(memory.live_count, 0);
        assert_eq!(memory.enter([8, Memory::BYTES_MAX - 24]), Ok(0));
    }

    #[test]
    fn a_call_takes_its_bytes_beside_its_locals() {
        // A call with no local: 8 MiB / 16 = 524 288 of them fit inside one another.
        let mut memory = Memory::default();
        for _ in 0..524_288 {
            assert_eq!(memory.enter([]), Ok(0));
        }
        assert_eq!(memory.enter([]), Err(Full));
        memory.leave(0);
        assert_eq!(memory.enter([]), Ok(0));
        assert_eq!(memory.enter([]), Err(Full));

        // One call holds the bound less its own 16 bytes, and not a byte more.
        let mut memory = Memory::default();
        assert_eq!(memory.enter([Memory::BYTES_MAX - 15]), Err(Full));
        // A call that does not fit took nothing: neither the 16 bytes nor the local before
        // the one too many.
        assert_eq!(memory.enter([8, Memory::BYTES_MAX]), Err(Full));
        assert_eq!(memory.live_count, 0);
        assert_eq!(memory.enter([Memory::BYTES_MAX - 16]), Ok(0));
        assert_eq!(memory.live_count, 1);
        assert_eq!(memory.enter([]), Err(Full));
        // The next call's locals follow the first's.
        memory.leave(0);
        assert_eq!(memory.enter([1, 2]), Ok(0));
        assert_eq!(memory.enter([3]), Ok(2));
        assert_eq!(memory.live_count, 3);
        memory.leave(2);
        assert_eq!(memory.live_count, 2);
    }
}
