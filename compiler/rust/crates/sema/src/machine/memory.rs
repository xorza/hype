use alloc::vec;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use collections::{Id, index};

use crate::mir::Step;
use crate::program::Program;
use crate::program::ty::TyId;
use crate::value::layout::Layout;
use crate::value::scalar::Scalar;
use crate::value::tag::Tag;
use crate::value::undefined::Undefined;

pub(crate) type AllocationId = Id<Allocation>;

/// The interpreter's memory: the program's data, then the bytes of every local of the calls
/// that run, the innermost call's last, and apart from them the blocks of the heap, which of
/// their bytes are set, and where pointers stand among them. As rustc's
/// interpreter, a value is its bytes and a place an allocation and an offset in it, so each
/// local is bounded apart from the next, and a pointer is kept beside the bytes it is written
/// to, so what it points to is known wherever it is copied.
#[derive(Debug, Default)]
pub(crate) struct Memory {
    /// The program's data: the texts of its literals and its values known at compile time.
    data: Vec<Allocation>,
    /// The live allocations first. One that ended keeps its
    /// buffers for the next to begin, so a call allocates nothing once the stack has been as
    /// deep.
    allocations: Vec<Allocation>,
    live_count: u32,
    /// The bytes of the live allocations together, and [`Memory::CALL_BYTES`] for each call
    /// that runs.
    live_bytes: u64,
    /// How many lives have begun, the next one's number.
    lives: u64,
    /// The heap's blocks, live and freed, which a block begins in again.
    heap: Vec<Allocation>,
    /// The blocks of `heap` that were freed.
    heap_free: Vec<AllocationId>,
    /// The bytes of the live blocks of the heap together, and [`Memory::BLOCK_BYTES`] for
    /// each.
    heap_bytes: u64,
    /// The pointers a copy carries, gathered before any is written: a buffer.
    carried: Vec<(u64, Pointer)>,
    /// What a number points into: no byte.
    nowhere: Allocation,
}

/// The bytes of one local.
#[derive(Debug, Default)]
pub(crate) struct Allocation {
    bytes: Vec<u8>,
    /// What its start is aligned to: its type's alignment, which a value at an offset in it
    /// has where the offset is a multiple of the value's. As Miri's symbolic alignment
    /// check, so whether a read is aligned does not depend on where the run put the local.
    align: u64,
    /// Whether each byte is set. A byte a byte, so a run of them is filled, tested and copied
    /// as a slice.
    is_set: Vec<bool>,
    /// The life it is in. A slot holds one local after another, and a local's storage may end
    /// and begin again, so a pointer names the life it points into, and one whose life ended
    /// reaches nothing, though the slot holds another.
    life: u64,
    /// Each pointer written to it, at its offset: its 8 bytes hold the offset, and what it
    /// points into stands here. Sorted by the offset, and no two overlap, so those of a range are
    /// found by binary search, as rustc's `ProvenanceMap`.
    pointers: Vec<(u64, Pointer)>,
}

/// A place in memory: in an allocation, during one of its lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Pointer {
    base: Base,
    life: u64,
    pub(crate) offset: u64,
}

/// The allocation a pointer points into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Base {
    /// The program's data, which is not written to.
    Data(AllocationId),
    /// A call's local.
    Stack(AllocationId),
    /// A block of the heap.
    Heap(AllocationId),
    /// None: a number read as a pointer, its offset the number, which points to values of no
    /// byte alone, as Rust's
    /// [`without_provenance`](https://doc.rust-lang.org/std/ptr/fn.without_provenance.html).
    Number,
}

impl Pointer {
    /// Where the allocation it points into starts, in the same life.
    pub(crate) const fn start(self) -> Self {
        Self { offset: 0, ..self }
    }

    /// The place `size` bytes further on, inside the same value.
    pub(crate) const fn moved(self, size: u64) -> Self {
        Self {
            offset: self.offset + size,
            ..self
        }
    }

    /// Whether the `size` bytes from it on share one with those from `other` on.
    pub(crate) fn overlaps(self, other: Self, size: u64) -> bool {
        self.base == other.base && self.offset.abs_diff(other.offset) < size
    }

    /// Whether it is made of a number, and so points into nothing.
    pub(crate) const fn is_number(self) -> bool {
        matches!(self.base, Base::Number)
    }
}

/// More bytes than the memory holds: [`Memory::BYTES_MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Full;

impl Allocation {
    /// How many bytes it has: no more than the memory's bound.
    const fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    /// Copies the bytes `source` of `from` to `dest` of `to`, and whether each is set.
    fn copy_between(from: &Self, source: Range<usize>, to: &mut Self, dest: Range<usize>) {
        to.bytes[dest.clone()].copy_from_slice(&from.bytes[source.clone()]);
        to.is_set[dest].copy_from_slice(&from.is_set[source]);
    }

    /// The pointers of which a byte is in `range`.
    fn pointers_in(&self, range: Range<u64>) -> Range<usize> {
        let first = self
            .pointers
            .partition_point(|&(at, _)| at + Memory::POINTER_SIZE <= range.start);
        if range.is_empty() {
            return first..first;
        }
        first..self.pointers.partition_point(|&(at, _)| at < range.end)
    }

    /// Has `carried` stand in `range`, sorted and whole in it, instead of each pointer that had a
    /// byte there.
    fn replace_pointers(&mut self, range: Range<u64>, carried: &[(u64, Pointer)]) {
        let gone = self.pointers_in(range);
        self.pointers.splice(gone, carried.iter().copied());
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
    const POINTER_SIZE: u64 = Layout::POINTER.size;
    /// The bytes the heap's blocks take together. An executable's heap may take as many
    /// more as the system gives; here each byte is a byte of the host, and one more that
    /// says whether it is set.
    pub(crate) const HEAP_BYTES_MAX: u64 = 1024 * 1024 * 1024;
    /// What a block of the heap takes beside its bytes, as an allocator keeps its size: so
    /// blocks of no byte are bounded too.
    const BLOCK_BYTES: u64 = 16;
    /// The largest alignment a block of the heap is given: a page's.
    pub(crate) const HEAP_ALIGN_MAX: u64 = 4096;

    /// Begins a call: an allocation of each of `layouts`, none of its bytes set, after every
    /// live one, the first of them the one returned. Where the call does not fit, none
    /// begins.
    pub(crate) fn enter(&mut self, layouts: impl IntoIterator<Item = Layout>) -> Result<u32, Full> {
        let first = self.live_count;
        // Both are within the bound, far below a `u64`'s end.
        let live_bytes = self.live_bytes + Self::CALL_BYTES;
        if live_bytes > Self::BYTES_MAX {
            return Err(Full);
        }
        self.live_bytes = live_bytes;
        for layout in layouts {
            if self.push(layout).is_err() {
                self.leave(first);
                return Err(Full);
            }
        }
        Ok(first)
    }

    /// Ends the innermost call, whose allocations are those from `first` on. A pointer to
    /// one of them reaches nothing from here.
    pub(crate) fn leave(&mut self, first: u32) {
        assert!(first <= self.live_count);
        let ended = index::to_usize(first)..index::to_usize(self.live_count);
        for allocation in &self.allocations[ended] {
            self.live_bytes -= allocation.size();
        }
        self.live_bytes -= Self::CALL_BYTES;
        self.live_count = first;
    }

    /// Whether nothing is held: no data, and no call runs.
    pub(crate) const fn is_empty(&self) -> bool {
        self.live_count == 0 && self.data.is_empty()
    }

    /// Holds `bytes`, every one set, aligned to `align`, for as long as the memory is, as an
    /// executable holds its data: outside the calls' bound, as that is outside its stack.
    /// `pointers` are those among the bytes, each at its offset, sorted by it.
    pub(crate) fn data(
        &mut self,
        bytes: &[u8],
        align: u64,
        pointers: Vec<(u64, Pointer)>,
    ) -> Pointer {
        assert!(
            pointers.is_sorted_by(|&(first, _), &(next, _)| first + Self::POINTER_SIZE <= next)
        );
        let mut bytes = bytes.to_vec();
        for &(at, pointer) in &pointers {
            let at = usize::try_from(at).expect("inside the bytes");
            bytes[at..at + Self::POINTER_SIZE as usize]
                .copy_from_slice(&pointer.offset.to_le_bytes());
        }
        let id = AllocationId::new(index::from_usize(self.data.len()));
        let life = self.begin_life();
        self.data.push(Allocation {
            align,
            is_set: vec![true; bytes.len()],
            bytes,
            life,
            pointers,
        });
        Pointer {
            base: Base::Data(id),
            life,
            offset: 0,
        }
    }

    /// Begins an allocation of `layout`, none of its bytes set, after every live one.
    fn push(&mut self, layout: Layout) -> Result<AllocationId, Full> {
        let size = layout.size;
        let live_bytes = self.live_bytes.checked_add(size).ok_or(Full)?;
        if live_bytes > Self::BYTES_MAX {
            return Err(Full);
        }
        self.live_bytes = live_bytes;
        let size = usize::try_from(size).expect("under the bound, which a `usize` holds");
        let id = self.begin();
        let allocation = &mut self.allocations[index::to_usize(id.index())];
        allocation.bytes.resize(size, 0);
        allocation.is_set.resize(size, false);
        allocation.align = layout.align;
        Ok(id)
    }

    /// Begins an allocation of no bytes yet after every live one, in a life of its own.
    fn begin(&mut self) -> AllocationId {
        let id = AllocationId::new(self.live_count);
        let slot = index::to_usize(self.live_count);
        if slot == self.allocations.len() {
            self.allocations.push(Allocation::default());
        }
        let life = self.begin_life();
        let allocation = &mut self.allocations[slot];
        allocation.bytes.clear();
        allocation.is_set.clear();
        allocation.pointers.clear();
        allocation.life = life;
        self.live_count += 1;
        id
    }

    /// A number no life of the run had. A life begins with a call's local or with a step that
    /// ends one, so a run would take 2^64 steps, centuries, to wrap it.
    const fn begin_life(&mut self) -> u64 {
        let life = self.lives;
        self.lives += 1;
        life
    }

    /// Where a live allocation starts, in its life now.
    pub(crate) fn start(&self, allocation: AllocationId) -> Pointer {
        assert!(allocation.index() < self.live_count, "the allocation ended");
        let life = self.allocations[index::to_usize(allocation.index())].life;
        Pointer {
            base: Base::Stack(allocation),
            life,
            offset: 0,
        }
    }

    /// Begins a block of the heap of `layout`, none of its bytes set, where the heap has
    /// room for it, and its alignment is a power of two of [`HEAP_ALIGN_MAX`] at most.
    ///
    /// [`HEAP_ALIGN_MAX`]: Self::HEAP_ALIGN_MAX
    pub(crate) fn heap_alloc(&mut self, layout: Layout) -> Result<Pointer, Full> {
        if !layout.align.is_power_of_two() || layout.align > Self::HEAP_ALIGN_MAX {
            return Err(Full);
        }
        let heap_bytes = layout
            .size
            .checked_add(Self::BLOCK_BYTES)
            .and_then(|size| self.heap_bytes.checked_add(size))
            .filter(|&bytes| bytes <= Self::HEAP_BYTES_MAX)
            .ok_or(Full)?;
        self.heap_bytes = heap_bytes;
        let id = self.heap_free.pop().unwrap_or_else(|| {
            self.heap.push(Allocation::default());
            AllocationId::new(index::from_usize(self.heap.len() - 1))
        });
        let life = self.begin_life();
        let size = usize::try_from(layout.size).expect("under the bound, which a `usize` holds");
        let block = &mut self.heap[index::to_usize(id.index())];
        block.bytes.clear();
        block.bytes.resize(size, 0);
        block.is_set.clear();
        block.is_set.resize(size, false);
        block.pointers.clear();
        block.align = layout.align;
        block.life = life;
        Ok(Pointer {
            base: Base::Heap(id),
            life,
            offset: 0,
        })
    }

    /// Ends the block of the heap `at` is the start of, which [`heap_alloc`] began with
    /// `layout`: a pointer to it reaches nothing from here.
    ///
    /// [`heap_alloc`]: Self::heap_alloc
    pub(crate) fn heap_free(&mut self, at: Pointer, layout: Layout) -> Result<(), Undefined> {
        self.range(at, 0)?;
        let Base::Heap(id) = at.base else {
            return Err(Undefined::FreeMismatch);
        };
        let block = &self.heap[index::to_usize(id.index())];
        if at.offset != 0 || block.size() != layout.size || block.align != layout.align {
            return Err(Undefined::FreeMismatch);
        }
        self.heap_bytes -= layout.size + Self::BLOCK_BYTES;
        let life = self.begin_life();
        let block = &mut self.heap[index::to_usize(id.index())];
        block.life = life;
        // Its buffers go: a block freed may be the largest the run had.
        block.bytes = Vec::new();
        block.is_set = Vec::new();
        block.pointers.clear();
        self.heap_free.push(id);
        Ok(())
    }

    /// The allocation `base` names, live or not.
    fn allocation(&self, base: Base) -> &Allocation {
        match base {
            Base::Data(id) => &self.data[index::to_usize(id.index())],
            Base::Stack(id) => &self.allocations[index::to_usize(id.index())],
            Base::Heap(id) => &self.heap[index::to_usize(id.index())],
            Base::Number => &self.nowhere,
        }
    }

    fn allocation_mut(&mut self, base: Base) -> &mut Allocation {
        match base {
            Base::Data(id) => &mut self.data[index::to_usize(id.index())],
            Base::Stack(id) => &mut self.allocations[index::to_usize(id.index())],
            Base::Heap(id) => &mut self.heap[index::to_usize(id.index())],
            Base::Number => &mut self.nowhere,
        }
    }

    /// Ends what a live allocation holds, and begins its next life: none of its bytes is
    /// set, and a pointer to it reaches nothing.
    pub(crate) fn renew(&mut self, allocation: AllocationId) {
        assert!(allocation.index() < self.live_count, "the allocation ended");
        let life = self.begin_life();
        let allocation = &mut self.allocations[index::to_usize(allocation.index())];
        allocation.is_set.fill(false);
        allocation.pointers.clear();
        allocation.life = life;
    }

    /// The bytes of an allocation from `at` on, `size` of them, as a range of its buffers,
    /// where `at`'s life has not ended.
    fn range(&self, at: Pointer, size: u64) -> Result<Range<usize>, Undefined> {
        // A stack's allocation past the live ones keeps the life it ended in.
        let is_live = match at.base {
            Base::Stack(id) => id.index() < self.live_count,
            Base::Data(_) | Base::Heap(_) => true,
            Base::Number if size == 0 => return Ok(0..0),
            Base::Number => return Err(Undefined::NoPointer),
        };
        let allocation = is_live.then(|| self.allocation(at.base));
        let allocation = allocation.filter(|allocation| allocation.life == at.life);
        let len = allocation.ok_or(Undefined::Dead)?.size();
        let end = at.offset.checked_add(size).filter(|&end| end <= len);
        let end = end.ok_or(Undefined::OutOfBounds)?;
        // Both are inside a buffer, whose length is a `usize`.
        Ok(at.offset as usize..end as usize)
    }

    /// Whether the `size` bytes from `at` on are there, or what is wrong with them.
    pub(crate) fn check(&self, at: Pointer, size: u64) -> Result<(), Undefined> {
        self.range(at, size).map(|_| ())
    }

    /// What the start of the allocation `at` points into is aligned to.
    pub(crate) fn align(&self, at: Pointer) -> u64 {
        self.allocation(at.base).align
    }

    /// [`range`](Self::range) of the bytes that are to be written: none of the program's data.
    fn written(&self, at: Pointer, size: u64) -> Result<Range<usize>, Undefined> {
        let range = self.range(at, size)?;
        if size > 0 && matches!(at.base, Base::Data(_)) {
            return Err(Undefined::ReadOnly);
        }
        Ok(range)
    }

    /// The `size` bytes from `at` on, each of them set, as a number or a text: no byte of a
    /// pointer among them, whose address the run has not.
    pub(crate) fn bytes(&self, at: Pointer, size: u64) -> Result<&[u8], Undefined> {
        let range = self.set_range(at, size)?;
        if self.has_pointers(at, size) {
            return Err(Undefined::PointerRead);
        }
        let allocation = self.allocation(at.base);
        Ok(&allocation.bytes[range])
    }

    /// The bytes from `at` on that stand before the first zero of `unit` bytes, as
    /// [`Memory::bytes`] gives them.
    pub(crate) fn text(&self, at: Pointer, unit: usize) -> Result<&[u8], Undefined> {
        let start = self.range(at, 0)?.start;
        let rest = &self.allocation(at.base).bytes[start..];
        let mut units = rest.chunks_exact(unit);
        let len = units.position(|bytes| bytes.iter().all(|&byte| byte == 0));
        let len = len.map_or(rest.len(), |units| units * unit);
        // With the zero: one that is not set is none.
        let size = u64::try_from(len + unit).expect("a `usize` is 64 bits at most");
        let bytes = self.bytes(at, size)?;
        Ok(&bytes[..len])
    }

    /// The bytes of an allocation from `at` on, `size` of them, each of them set.
    fn set_range(&self, at: Pointer, size: u64) -> Result<Range<usize>, Undefined> {
        let range = self.range(at, size)?;
        let allocation = self.allocation(at.base);
        if !allocation.is_set[range.clone()]
            .iter()
            .all(|&is_set| is_set)
        {
            return Err(Undefined::Unset);
        }
        Ok(range)
    }

    /// Whether a value of an alignment `align` may be at `at`: its offset is a multiple of
    /// it, and the allocation's start is aligned to it at the least.
    pub(crate) fn aligned(&self, at: Pointer, align: u64) -> Result<(), Undefined> {
        self.range(at, 0)?;
        let allocation = self.allocation(at.base);
        let is_aligned = at.base == Base::Number || allocation.align >= align;
        if !is_aligned || !at.offset.is_multiple_of(align) {
            return Err(Undefined::Misaligned);
        }
        Ok(())
    }

    /// `at` moved by `bytes`, forward or back as `step` says: a place of its allocation or
    /// the one past its end. One moved by nothing is `at` wherever it is, as Rust's `add`
    /// asks nothing of a pointer it moves by no byte.
    pub(crate) fn moved(
        &self,
        at: Pointer,
        bytes: Option<u64>,
        step: Step,
    ) -> Result<Pointer, Undefined> {
        if bytes == Some(0) {
            return Ok(at);
        }
        self.range(at, 0)?;
        if at.base == Base::Number {
            return Err(Undefined::NoPointer);
        }
        let allocation = self.allocation(at.base);
        let offset = bytes.and_then(|bytes| match step {
            Step::Forward => at.offset.checked_add(bytes),
            Step::Back => at.offset.checked_sub(bytes),
        });
        let offset = offset.filter(|&offset| offset <= allocation.size());
        let offset = offset.ok_or(Undefined::OutOfBounds)?;
        Ok(Pointer { offset, ..at })
    }

    /// How many bytes `pointer` is past `origin`, both in one live allocation's life.
    pub(crate) fn distance(&self, pointer: Pointer, origin: Pointer) -> Result<i64, Undefined> {
        self.range(pointer, 0)?;
        self.range(origin, 0)?;
        if pointer.base != origin.base
            || pointer.base == Base::Number && pointer.offset != origin.offset
        {
            return Err(Undefined::Apart);
        }
        // Both are inside one allocation, below the memory's bound.
        Ok(pointer.offset.cast_signed() - origin.offset.cast_signed())
    }

    /// Reads a value of 1, 2, 4 or 8 bytes, the low byte first, into the low bits.
    pub(crate) fn read(&self, at: Pointer, size: u64) -> Result<u64, Undefined> {
        let read = self.bytes(at, size)?;
        let mut bytes = [0; 8];
        bytes[..read.len()].copy_from_slice(read);
        Ok(u64::from_le_bytes(bytes))
    }

    /// Writes the low `size` bytes of `bits`, the low byte first: 1, 2, 4 or 8 of them.
    pub(crate) fn write(&mut self, at: Pointer, size: u64, bits: u64) -> Result<(), Undefined> {
        let range = self.written(at, size)?;
        let allocation = self.allocation_mut(at.base);
        allocation.bytes[range.clone()].copy_from_slice(&bits.to_le_bytes()[..range.len()]);
        allocation.is_set[range].fill(true);
        allocation.replace_pointers(at.offset..at.offset + size, &[]);
        Ok(())
    }

    /// The position of the variant the enum at `at`, of the type `ty`, holds.
    pub(crate) fn variant(
        &self,
        at: Pointer,
        program: &Program,
        ty: TyId,
    ) -> Result<u32, Undefined> {
        match program.tag(ty) {
            Tag::Stated(tag) => {
                let variant = self.read(at, Scalar::Int(tag).size())?;
                let variant = u32::try_from(variant).expect("a tag is of 32 bits at most");
                let is_one = index::to_usize(variant) < program.variants_of(ty).len();
                is_one.then_some(variant).ok_or(Undefined::Invalid)
            }
            Tag::Hidden(tag) => {
                let at = at.moved(tag.spare.offset);
                if tag.spare.scalar == Scalar::Pointer && !self.read_pointer(at)?.is_number() {
                    return Ok(tag.holder);
                }
                Ok(tag.variant(self.read(at, tag.spare.scalar.size())?))
            }
        }
    }

    /// Has the enum at `at` hold `variant`, whose fields are written apart: where one has the tag
    /// in it, that says the variant.
    pub(crate) fn write_variant(
        &mut self,
        at: Pointer,
        tag: Tag,
        variant: u32,
    ) -> Result<(), Undefined> {
        match tag {
            Tag::Stated(tag) => self.write(at, Scalar::Int(tag).size(), u64::from(variant)),
            Tag::Hidden(tag) => match tag.number(variant) {
                Some(number) => {
                    let at = at.moved(tag.spare.offset);
                    self.write(at, tag.spare.scalar.size(), number)
                }
                None => Ok(()),
            },
        }
    }

    /// Writes `bytes` from `at` on, every one set, over any pointer there.
    pub(crate) fn write_bytes(&mut self, at: Pointer, bytes: &[u8]) -> Result<(), Undefined> {
        let size = u64::try_from(bytes.len()).expect("a `usize` is 64 bits at most");
        let range = self.written(at, size)?;
        let allocation = self.allocation_mut(at.base);
        allocation.bytes[range.clone()].copy_from_slice(bytes);
        allocation.is_set[range].fill(true);
        allocation.replace_pointers(at.offset..at.offset + size, &[]);
        Ok(())
    }

    /// The `size` bytes from `at` on, one that is not set, as the padding of a struct, as zero,
    /// and one of a pointer too.
    pub(crate) fn copied_out(&self, at: Pointer, size: u64) -> Result<Vec<u8>, Undefined> {
        let range = self.range(at, size)?;
        let allocation = self.allocation(at.base);
        let bytes = allocation.bytes[range.clone()].iter();
        let set = allocation.is_set[range].iter();
        let mut out: Vec<u8> = bytes
            .zip(set)
            .map(|(&byte, &is_set)| if is_set { byte } else { 0 })
            .collect();
        for (at, _) in self.pointers(at, size) {
            let at = usize::try_from(at).expect("inside the bytes");
            out[at..at + Self::POINTER_SIZE as usize].fill(0);
        }
        Ok(out)
    }

    /// The pointers whole among the `size` bytes from `at` on, each at its offset from there.
    pub(crate) fn pointers(&self, at: Pointer, size: u64) -> impl Iterator<Item = (u64, Pointer)> {
        let end = at.offset + size;
        let allocation = self.allocation(at.base);
        allocation.pointers[allocation.pointers_in(at.offset..end)]
            .iter()
            .filter(move |&&(offset, _)| offset >= at.offset && offset + Self::POINTER_SIZE <= end)
            .map(move |&(offset, pointer)| (offset - at.offset, pointer))
    }

    /// Which of the memory's data `at` points into, by the order it was held in, or `None` for
    /// another place, whose life has not ended.
    pub(crate) fn data_at(&self, at: Pointer) -> Result<Option<usize>, Undefined> {
        self.range(at, 0)?;
        Ok(match at.base {
            Base::Data(id) => Some(index::to_usize(id.index())),
            _ => None,
        })
    }

    /// Whether a byte of a pointer is among the `size` bytes from `at` on.
    pub(crate) fn has_pointers(&self, at: Pointer, size: u64) -> bool {
        let allocation = self.allocation(at.base);
        !allocation
            .pointers_in(at.offset..at.offset + size)
            .is_empty()
    }

    /// Reads the pointer written at `at`: bytes that hold a number point nowhere, and part of
    /// a pointer is none.
    pub(crate) fn read_pointer(&self, at: Pointer) -> Result<Pointer, Undefined> {
        self.set_range(at, Self::POINTER_SIZE)?;
        let allocation = self.allocation(at.base);
        let found = allocation.pointers_in(at.offset..at.offset + Self::POINTER_SIZE);
        match allocation.pointers[found].first() {
            Some(&(offset, pointer)) if offset == at.offset => Ok(pointer),
            Some(_) => Err(Undefined::NoPointer),
            None => Ok(Pointer {
                base: Base::Number,
                life: 0,
                offset: self.read(at, Self::POINTER_SIZE)?,
            }),
        }
    }

    /// Writes `pointer` at `at`.
    pub(crate) fn write_pointer(&mut self, at: Pointer, pointer: Pointer) -> Result<(), Undefined> {
        self.write(at, Self::POINTER_SIZE, pointer.offset)?;
        if pointer.base != Base::Number {
            let range = at.offset..at.offset + Self::POINTER_SIZE;
            self.allocation_mut(at.base)
                .replace_pointers(range, &[(at.offset, pointer)]);
        }
        Ok(())
    }

    /// Copies `size` bytes, whether each is set, and the pointers among them: a byte that is
    /// not set, as the padding of a struct, is copied as not set.
    pub(crate) fn copy(&mut self, from: Pointer, to: Pointer, size: u64) -> Result<(), Undefined> {
        let (source, dest) = (self.range(from, size)?, self.written(to, size)?);
        if size == 0 {
            return Ok(());
        }
        let end = from.offset + size;
        let mut carried = mem::take(&mut self.carried);
        carried.clear();
        let allocation = self.allocation(from.base);
        let inside = allocation.pointers[allocation.pointers_in(from.offset..end)]
            .iter()
            .filter(|&&(at, _)| at >= from.offset && at + Self::POINTER_SIZE <= end);
        carried.extend(inside.map(|&(at, pointer)| (at - from.offset + to.offset, pointer)));
        match (from.base, to.base) {
            (from_base, to_base) if from_base == to_base => {
                let allocation = self.allocation_mut(from_base);
                allocation.bytes.copy_within(source.clone(), dest.start);
                allocation.is_set.copy_within(source, dest.start);
            }
            (Base::Stack(from_id), Base::Stack(to_id)) => {
                let slots = [from_id, to_id].map(|id| index::to_usize(id.index()));
                let [from, to] = self
                    .allocations
                    .get_disjoint_mut(slots)
                    .expect("two live allocations");
                Allocation::copy_between(from, source, to, dest);
            }
            (Base::Heap(from_id), Base::Heap(to_id)) => {
                let slots = [from_id, to_id].map(|id| index::to_usize(id.index()));
                let [from, to] = self.heap.get_disjoint_mut(slots).expect("two live blocks");
                Allocation::copy_between(from, source, to, dest);
            }
            (Base::Stack(from_id), Base::Heap(to_id)) => {
                let from = &self.allocations[index::to_usize(from_id.index())];
                let to = &mut self.heap[index::to_usize(to_id.index())];
                Allocation::copy_between(from, source, to, dest);
            }
            (Base::Heap(from_id), Base::Stack(to_id)) => {
                let from = &self.heap[index::to_usize(from_id.index())];
                let to = &mut self.allocations[index::to_usize(to_id.index())];
                Allocation::copy_between(from, source, to, dest);
            }
            (Base::Data(from_id), Base::Stack(to_id)) => {
                let from = &self.data[index::to_usize(from_id.index())];
                let to = &mut self.allocations[index::to_usize(to_id.index())];
                Allocation::copy_between(from, source, to, dest);
            }
            (Base::Data(from_id), Base::Heap(to_id)) => {
                let from = &self.data[index::to_usize(from_id.index())];
                let to = &mut self.heap[index::to_usize(to_id.index())];
                Allocation::copy_between(from, source, to, dest);
            }
            (_, Base::Data(_)) => unreachable!("data is not written to"),
            (Base::Number, _) | (_, Base::Number) => {
                unreachable!("no byte is copied where a number points")
            }
        }
        self.allocation_mut(to.base)
            .replace_pointers(to.offset..to.offset + size, &carried);
        self.carried = carried;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of a value of `size` bytes aligned to one.
    const fn bytes(size: u64) -> Layout {
        Layout { size, align: 1 }
    }

    /// Of values of `sizes` bytes, each aligned to one.
    fn sized<const N: usize>(sizes: [u64; N]) -> [Layout; N] {
        sizes.map(bytes)
    }

    /// A place in a live allocation, in its life now.
    fn at(memory: &Memory, allocation: AllocationId, offset: u64) -> Pointer {
        Pointer {
            offset,
            ..memory.start(allocation)
        }
    }

    #[test]
    fn a_value_is_read_as_written_low_byte_first() {
        let mut memory = Memory::default();
        let a = memory.push(bytes(16)).unwrap();
        assert_eq!(
            memory.write(at(&memory, a, 0), 8, 0x0102_0304_0506_0708),
            Ok(())
        );
        assert_eq!(memory.read(at(&memory, a, 0), 8), Ok(0x0102_0304_0506_0708));
        assert_eq!(memory.read(at(&memory, a, 0), 1), Ok(0x08));
        assert_eq!(memory.read(at(&memory, a, 1), 2), Ok(0x0607));
        assert_eq!(memory.read(at(&memory, a, 4), 4), Ok(0x0102_0304));
        // Only the low bytes asked for are written.
        assert_eq!(memory.write(at(&memory, a, 8), 2, 0xaabb_ccdd), Ok(()));
        assert_eq!(memory.read(at(&memory, a, 8), 2), Ok(0xccdd));
        assert_eq!(memory.read(at(&memory, a, 0), 0), Ok(0));
        assert_eq!(memory.read(at(&memory, a, 16), 0), Ok(0));
    }

    #[test]
    fn a_byte_never_written_is_not_read() {
        let mut memory = Memory::default();
        let a = memory.push(bytes(8)).unwrap();
        assert_eq!(memory.read(at(&memory, a, 0), 1), Err(Undefined::Unset));
        memory.write(at(&memory, a, 0), 4, 7).unwrap();
        assert_eq!(memory.read(at(&memory, a, 0), 4), Ok(7));
        // One byte of the eight is enough.
        assert_eq!(memory.read(at(&memory, a, 3), 2), Err(Undefined::Unset));
        assert_eq!(memory.read(at(&memory, a, 0), 8), Err(Undefined::Unset));
        // What ended is not read either, and the allocation beside it is as it was.
        let b = memory.push(bytes(4)).unwrap();
        memory.write(at(&memory, b, 0), 4, 9).unwrap();
        memory.renew(a);
        assert_eq!(memory.read(at(&memory, a, 0), 4), Err(Undefined::Unset));
        assert_eq!(memory.read(at(&memory, a, 0), 1), Err(Undefined::Unset));
        assert_eq!(memory.read(at(&memory, b, 0), 4), Ok(9));
        memory.write(at(&memory, a, 0), 1, 5).unwrap();
        assert_eq!(memory.read(at(&memory, a, 0), 1), Ok(5));
        assert_eq!(memory.read(at(&memory, a, 1), 1), Err(Undefined::Unset));
    }

    #[test]
    fn a_place_past_its_allocation_is_refused() {
        let mut memory = Memory::default();
        let a = memory.push(bytes(4)).unwrap();
        let b = memory.push(bytes(4)).unwrap();
        memory.write(at(&memory, b, 0), 4, 1).unwrap();
        assert_eq!(
            memory.read(at(&memory, a, 1), 4),
            Err(Undefined::OutOfBounds)
        );
        assert_eq!(
            memory.write(at(&memory, a, 4), 1, 0),
            Err(Undefined::OutOfBounds)
        );
        assert_eq!(
            memory.read(at(&memory, a, 5), 0),
            Err(Undefined::OutOfBounds)
        );
        assert_eq!(
            memory.read(at(&memory, a, u64::MAX), 2),
            Err(Undefined::OutOfBounds)
        );
        assert_eq!(
            memory.copy(at(&memory, b, 0), at(&memory, a, 1), 4),
            Err(Undefined::OutOfBounds)
        );
        assert_eq!(
            memory.copy(at(&memory, b, 2), at(&memory, a, 0), 4),
            Err(Undefined::OutOfBounds)
        );
    }

    #[test]
    fn a_copy_keeps_which_bytes_are_set() {
        let mut memory = Memory::default();
        let a = memory.push(bytes(8)).unwrap();
        let b = memory.push(bytes(8)).unwrap();
        // As a struct of a `u8`, a byte of padding and a `u16`.
        memory.write(at(&memory, a, 0), 1, 0x11).unwrap();
        memory.write(at(&memory, a, 2), 2, 0x3322).unwrap();
        memory.write(at(&memory, b, 0), 4, u64::MAX).unwrap();
        assert_eq!(memory.copy(at(&memory, a, 0), at(&memory, b, 0), 4), Ok(()));
        assert_eq!(memory.read(at(&memory, b, 0), 1), Ok(0x11));
        assert_eq!(memory.read(at(&memory, b, 2), 2), Ok(0x3322));
        assert_eq!(memory.read(at(&memory, b, 1), 1), Err(Undefined::Unset));
        // Inside one allocation, over itself.
        assert_eq!(memory.copy(at(&memory, a, 0), at(&memory, a, 2), 4), Ok(()));
        assert_eq!(memory.read(at(&memory, a, 2), 1), Ok(0x11));
        assert_eq!(memory.read(at(&memory, a, 3), 1), Err(Undefined::Unset));
        assert_eq!(memory.read(at(&memory, a, 4), 2), Ok(0x3322));
        assert_eq!(memory.read(at(&memory, a, 0), 1), Ok(0x11));
    }

    #[test]
    fn a_pointer_is_copied_with_its_bytes_and_reaches_nothing_past_its_life() {
        let mut memory = Memory::default();
        assert_eq!(memory.enter(sized([8, 24, 8])), Ok(0));
        let [a, b, c] = [0, 1, 2].map(AllocationId::new);
        let target = at(&memory, a, 4);
        memory.write(target, 4, 7).unwrap();
        // As a struct of a `u32`, 4 bytes of padding and a reference.
        memory.write(at(&memory, b, 0), 4, 1).unwrap();
        assert_eq!(memory.write_pointer(at(&memory, b, 8), target), Ok(()));
        assert_eq!(memory.read_pointer(at(&memory, b, 8)), Ok(target));
        // Its bytes are no number, whole or in part.
        assert_eq!(
            memory.read(at(&memory, b, 8), 8),
            Err(Undefined::PointerRead)
        );
        assert_eq!(
            memory.read(at(&memory, b, 15), 1),
            Err(Undefined::PointerRead)
        );

        // The struct 8 bytes on, over itself: the pointer goes with it, and the padding
        // copied over the one it had leaves no pointer there.
        assert_eq!(
            memory.copy(at(&memory, b, 0), at(&memory, b, 8), 16),
            Ok(())
        );
        assert_eq!(memory.read_pointer(at(&memory, b, 16)), Ok(target));
        assert_eq!(
            memory.read_pointer(at(&memory, b, 8)),
            Err(Undefined::Unset)
        );
        assert_eq!(memory.allocations[1].pointers, [(16, target)]);
        // Into another allocation, and a pointer copied in part is not carried.
        assert_eq!(
            memory.copy(at(&memory, b, 16), at(&memory, c, 0), 8),
            Ok(())
        );
        assert_eq!(memory.read_pointer(at(&memory, c, 0)), Ok(target));
        assert_eq!(
            memory.copy(at(&memory, b, 12), at(&memory, c, 0), 8),
            Ok(())
        );
        assert!(memory.allocations[2].pointers.is_empty());
        // A write beside a pointer leaves it, one of no byte too, and one over its last byte
        // forgets it.
        assert_eq!(memory.write(at(&memory, b, 12), 4, 0), Ok(()));
        assert_eq!(memory.write(at(&memory, b, 20), 0, 0), Ok(()));
        assert_eq!(memory.allocations[1].pointers, [(16, target)]);
        assert_eq!(memory.write(at(&memory, b, 23), 1, 0), Ok(()));
        assert!(memory.allocations[1].pointers.is_empty());

        // Written in any order they stand sorted, and one over parts of two takes the place of
        // both.
        let d = memory.push(bytes(40)).unwrap();
        let start = at(&memory, d, 0);
        for offset in [24, 0, 8, 32] {
            let place = at(&memory, d, offset);
            assert_eq!(memory.write_pointer(place, target), Ok(()));
        }
        let four = [0, 8, 24, 32].map(|offset| (offset, target));
        assert_eq!(memory.allocations[3].pointers, four);
        assert_eq!(memory.write_pointer(at(&memory, d, 28), start), Ok(()));
        assert_eq!(
            memory.allocations[3].pointers,
            [(0, target), (8, target), (28, start)]
        );
        // One carried before one that stays, over one.
        assert_eq!(memory.write(start, 8, 0), Ok(()));
        assert_eq!(memory.copy(at(&memory, d, 8), start, 8), Ok(()));
        assert_eq!(
            memory.copy(at(&memory, d, 28), at(&memory, d, 8), 8),
            Ok(())
        );
        assert_eq!(
            memory.allocations[3].pointers,
            [(0, target), (8, start), (28, start)]
        );
        // No byte is none of a pointer, inside of it too.
        assert_eq!(memory.bytes(at(&memory, d, 4), 0), Ok(&[][..]));

        // Where the target's storage ends, the pointer reaches nothing, and the storage that
        // begins in its slot is reached from its start.
        memory.renew(a);
        assert_eq!(memory.read(target, 4), Err(Undefined::Dead));
        assert_eq!(memory.write(target, 4, 1), Err(Undefined::Dead));
        assert_eq!(memory.read_pointer(target), Err(Undefined::Dead));
        assert_eq!(memory.read(at(&memory, a, 4), 4), Err(Undefined::Unset));
        // So too where the call ends, and where another call's local is in its slot.
        let target = at(&memory, a, 0);
        memory.leave(0);
        assert_eq!(memory.read(target, 0), Err(Undefined::Dead));
        assert_eq!(memory.enter(sized([8])), Ok(0));
        memory.write(at(&memory, a, 0), 8, 1).unwrap();
        assert_eq!(memory.read(target, 8), Err(Undefined::Dead));
        assert_eq!(
            memory.copy(target, at(&memory, a, 0), 8),
            Err(Undefined::Dead)
        );
    }

    #[test]
    fn a_number_is_no_pointer_and_a_pointer_no_number() {
        let mut memory = Memory::default();
        let a = memory.push(bytes(16)).unwrap();
        let target = at(&memory, a, 0);
        memory.write(at(&memory, a, 0), 8, 1).unwrap();
        memory.write_pointer(at(&memory, a, 8), target).unwrap();
        // Bytes that hold a number are a pointer to that address, which reaches no byte.
        let number = memory.read_pointer(at(&memory, a, 0)).unwrap();
        assert_eq!(memory.bytes(number, 1), Err(Undefined::NoPointer));
        assert_eq!(memory.bytes(number, 0), Ok(&[][..]));
        // The start of a pointer past their own is none.
        assert_eq!(
            memory.read_pointer(at(&memory, a, 4)),
            Err(Undefined::NoPointer)
        );
        assert_eq!(memory.read_pointer(at(&memory, a, 8)), Ok(target));
        // A read that ends in the pointer, or starts in it, reaches its bytes.
        assert_eq!(
            memory.bytes(at(&memory, a, 0), 8),
            Ok(&[1, 0, 0, 0, 0, 0, 0, 0][..])
        );
        assert_eq!(
            memory.bytes(at(&memory, a, 4), 5),
            Err(Undefined::PointerRead)
        );
        assert_eq!(
            memory.read(at(&memory, a, 12), 4),
            Err(Undefined::PointerRead)
        );
    }

    #[test]
    fn a_place_is_aligned_by_its_allocation_and_its_offset() {
        let mut memory = Memory::default();
        let wide = memory.push(Layout { size: 16, align: 8 }).unwrap();
        let narrow = memory.push(Layout { size: 16, align: 2 }).unwrap();
        // 8 is a multiple of 1, 2, 4 and 8, and 4 of no more than 4.
        for align in [1, 2, 4, 8] {
            assert_eq!(memory.aligned(at(&memory, wide, 8), align), Ok(()));
        }
        assert_eq!(memory.aligned(at(&memory, wide, 4), 4), Ok(()));
        assert_eq!(
            memory.aligned(at(&memory, wide, 4), 8),
            Err(Undefined::Misaligned)
        );
        assert_eq!(
            memory.aligned(at(&memory, wide, 1), 2),
            Err(Undefined::Misaligned)
        );
        // An offset of 8 into an allocation aligned to 2 is no more than 2 aligned.
        assert_eq!(memory.aligned(at(&memory, narrow, 8), 2), Ok(()));
        assert_eq!(
            memory.aligned(at(&memory, narrow, 8), 4),
            Err(Undefined::Misaligned)
        );
        let place = at(&memory, wide, 0);
        memory.renew(wide);
        assert_eq!(memory.aligned(place, 1), Err(Undefined::Dead));
    }

    #[test]
    fn a_pointer_moves_inside_its_allocation_and_to_its_end() {
        let mut memory = Memory::default();
        let a = memory.push(bytes(16)).unwrap();
        let start = at(&memory, a, 0);
        let moved = |memory: &Memory, from, bytes, step| {
            memory
                .moved(at(memory, a, from), bytes, step)
                .map(|at| at.offset)
        };
        assert_eq!(moved(&memory, 0, Some(8), Step::Forward), Ok(8));
        assert_eq!(moved(&memory, 8, Some(8), Step::Forward), Ok(16));
        assert_eq!(
            moved(&memory, 8, Some(9), Step::Forward),
            Err(Undefined::OutOfBounds)
        );
        assert_eq!(moved(&memory, 16, Some(16), Step::Back), Ok(0));
        assert_eq!(
            moved(&memory, 4, Some(5), Step::Back),
            Err(Undefined::OutOfBounds)
        );
        // A count whose bytes overflow is past every end.
        assert_eq!(
            moved(&memory, 4, None, Step::Forward),
            Err(Undefined::OutOfBounds)
        );
        assert_eq!(
            moved(&memory, 4, Some(u64::MAX), Step::Forward),
            Err(Undefined::OutOfBounds)
        );
        // By nothing, a pointer stays wherever it is, one to what ended too.
        memory.renew(a);
        assert_eq!(memory.moved(start, Some(0), Step::Forward), Ok(start));
        assert_eq!(
            memory.moved(start, Some(1), Step::Forward),
            Err(Undefined::Dead)
        );
    }

    #[test]
    fn an_allocation_begins_unset_and_within_the_bound() {
        let mut memory = Memory::default();
        assert_eq!(memory.enter(sized([4])), Ok(0));
        let a = AllocationId::new(0);
        memory.write(at(&memory, a, 0), 4, 9).unwrap();
        memory.leave(0);
        assert_eq!(memory.live_count, 0);
        // The same slot again, longer: nothing of the last use is left.
        assert_eq!(memory.enter(sized([8])), Ok(0));
        assert_eq!(memory.read(at(&memory, a, 0), 4), Err(Undefined::Unset));
        assert_eq!(memory.read(at(&memory, a, 7), 1), Err(Undefined::Unset));

        // The call and its 8 bytes took 24. Exactly the rest fits, in one allocation or in
        // several, and one byte more does not.
        assert_eq!(
            memory.push(bytes(Memory::BYTES_MAX - 24)).map(Id::index),
            Ok(1)
        );
        assert_eq!(memory.push(bytes(0)).map(Id::index), Ok(2));
        assert_eq!(memory.push(bytes(1)), Err(Full));
        assert_eq!(memory.push(bytes(u64::MAX)), Err(Full));
        assert_eq!(memory.live_count, 3);
        memory.leave(0);
        assert_eq!(memory.live_count, 0);
        assert_eq!(memory.enter(sized([8, Memory::BYTES_MAX - 24])), Ok(0));
    }

    /// `at`, moved on by `offset`.
    fn at_offset(at: Pointer, offset: u64) -> Pointer {
        Pointer {
            offset: at.offset + offset,
            ..at
        }
    }

    #[test]
    fn data_is_read_and_never_written_outside_the_bound_of_the_calls() {
        let mut memory = Memory::default();
        assert!(memory.is_empty());
        let text = memory.data(b"hi!", 1, Vec::new());
        let empty = memory.data(b"", 1, Vec::new());
        assert!(!memory.is_empty());
        assert_eq!(memory.bytes(text, 3), Ok(&b"hi!"[..]));
        let rest = Pointer { offset: 1, ..text };
        assert_eq!(memory.bytes(rest, 2), Ok(&b"i!"[..]));
        assert_eq!(memory.bytes(empty, 0), Ok(&b""[..]));
        assert_eq!(memory.bytes(text, 4), Err(Undefined::OutOfBounds));
        assert_eq!(memory.bytes(empty, 1), Err(Undefined::OutOfBounds));
        // The whole bound is a call's, and data is held while it runs too.
        assert_eq!(memory.enter(sized([Memory::BYTES_MAX - 16])), Ok(0));
        let words = memory.data(&[1, 0, 0, 0, 2, 0, 0, 0], 4, Vec::new());
        assert_eq!(memory.aligned(words, 4), Ok(()));
        assert_eq!(memory.aligned(words, 8), Err(Undefined::Misaligned));
        let local = at(&memory, AllocationId::new(0), 0);
        assert_eq!(memory.copy(words, local, 8), Ok(()));
        assert_eq!(memory.read(local, 8), Ok(0x2_0000_0001));
        for written in [
            memory.write(words, 1, 1),
            memory.write_bytes(rest, b"o"),
            memory.write_pointer(words, local),
            memory.copy(local, words, 8),
            memory.copy(words, words, 8),
        ] {
            assert_eq!(written, Err(Undefined::ReadOnly));
        }
        // A pointer in it is read as any other, and taken out as zeros.
        let table = memory.data(&[7; 12], 8, Vec::from([(4, rest)]));
        assert_eq!(memory.read_pointer(at_offset(table, 4)), Ok(rest));
        let taken = [7, 7, 7, 7, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(memory.copied_out(table, 12), Ok(Vec::from(taken)));
        let found: Vec<_> = memory.pointers(at_offset(table, 2), 10).collect();
        assert_eq!(found, [(2, rest)]);
        assert_eq!(memory.pointers(table, 11).count(), 0);
        assert_eq!(memory.pointers(at_offset(table, 5), 7).count(), 0);
        // The text is the first held, and the table the fourth.
        assert_eq!(memory.data_at(rest), Ok(Some(0)));
        assert_eq!(memory.data_at(table), Ok(Some(3)));
        assert_eq!(memory.data_at(local), Ok(None));
        // Past its end is said first, and no byte is none of it.
        assert_eq!(memory.write(rest, 4, 1), Err(Undefined::OutOfBounds));
        assert_eq!(memory.write_bytes(text, b""), Ok(()));
        memory.leave(0);
        assert_eq!(memory.data_at(local), Err(Undefined::Dead));
        assert_eq!(memory.bytes(text, 3), Ok(&b"hi!"[..]));
    }

    #[test]
    fn a_call_takes_its_bytes_beside_its_locals() {
        // A call with no local: 8 MiB / 16 = 524 288 of them fit inside one another.
        let mut memory = Memory::default();
        for _ in 0..524_288 {
            assert_eq!(memory.enter(sized([])), Ok(0));
        }
        assert_eq!(memory.enter(sized([])), Err(Full));
        memory.leave(0);
        assert_eq!(memory.enter(sized([])), Ok(0));
        assert_eq!(memory.enter(sized([])), Err(Full));

        // One call holds the bound less its own 16 bytes, and not a byte more.
        let mut memory = Memory::default();
        assert_eq!(memory.enter(sized([Memory::BYTES_MAX - 15])), Err(Full));
        // A call that does not fit took nothing: neither the 16 bytes nor the local before
        // the one too many.
        assert_eq!(memory.enter(sized([8, Memory::BYTES_MAX])), Err(Full));
        assert_eq!(memory.live_count, 0);
        assert_eq!(memory.enter(sized([Memory::BYTES_MAX - 16])), Ok(0));
        assert_eq!(memory.live_count, 1);
        assert_eq!(memory.enter(sized([])), Err(Full));
        // The next call's locals follow the first's.
        memory.leave(0);
        assert_eq!(memory.enter(sized([1, 2])), Ok(0));
        assert_eq!(memory.enter(sized([3])), Ok(2));
        assert_eq!(memory.live_count, 3);
        memory.leave(2);
        assert_eq!(memory.live_count, 2);
    }
}
