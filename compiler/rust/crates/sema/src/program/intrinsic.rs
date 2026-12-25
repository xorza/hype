//! The functions the compiler supplies, which the library declares with `@intrinsic`.

use crate::program::lang::LangItem;
use syntax::Mutability;

use crate::program::impl_block::Owner;

/// A function the compiler supplies: the library declares it, with no body, and a call of it
/// is lowered to what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intrinsic {
    /// `fn target_os() -> Os`: the system the program is compiled for, of the library's `Os`.
    TargetOs,
    /// `fn target_arch() -> Arch`: the architecture likewise.
    TargetArch,
    /// `fn size_of[T]() -> usize`
    SizeOf,
    /// `fn align_of[T]() -> usize`
    AlignOf,
    /// `unsafe fn add(self: Self, count: usize) -> *T` of `*T` and of `*mut T`, which moves the
    /// pointer `count` values forward, to a place of its value or the one past its end.
    Add,
    /// `unsafe fn sub(self: Self, count: usize) -> *T`, as `add` backward.
    Sub,
    /// `fn cast[U](self: Self) -> *U` of `*T` and of `*mut T`: the pointer, to a `U`.
    Cast,
    /// `fn cast_mut(self: Self) -> *mut T` of `*T`: the pointer, to be written through.
    CastMut,
    /// `unsafe fn offset_from(self: Self, origin: Self) -> isize` of `*T` and of `*mut T`:
    /// how many values of `T` `self` is past `origin`, both in one value, a whole number of
    /// them apart, and `T` of some size.
    OffsetFrom,
    /// `fn address(self: Self) -> usize` of `*T` and of `*mut T`: the number a system takes
    /// for the pointer. A run of the interpreter has none to give.
    Address,
    /// `unsafe fn read(self: Self) -> T` of `*T` and of `*mut T`: the bytes of the value it
    /// points to as a value, which the place keeps too: the caller ends one of the two.
    Read,
    /// `unsafe fn write(self: Self, value: T)` of `*mut T`: `value` goes to where it points,
    /// and what was there does not end.
    Write,
    /// `unsafe fn drop_in_place(self: Self)` of `*mut T`: the value it points to ends, as one a
    /// place holds does.
    DropInPlace,
    /// `unsafe fn size_of_value(self: Self) -> usize` of `*mut T`: the bytes the value it
    /// points to takes, whose type may state no size.
    SizeOfValue,
    /// `unsafe fn align_of_value(self: Self) -> usize` of `*mut T`, as `size_of_value`.
    AlignOfValue,
    /// `fn len(self: &Self) -> usize` of `[T]`, its values, and of `Str`, its bytes.
    Len,
    /// `fn as_ptr(self: &Self) -> *T` of `[T]`: where its first value is.
    AsPtr,
    /// `fn as_mut_ptr(self: &mut Self) -> *mut T` of `[T]`, as `as_ptr`.
    AsMutPtr,
    /// `fn as_bytes(self: &Self) -> &[u8]` of `Str`.
    AsBytes,
    /// `unsafe fn from_bytes_unchecked(bytes: &[u8]) -> &Str` of `Str`: bytes that are UTF-8
    /// as their text.
    FromBytes,
    /// `unsafe fn from_parts[T](pointer: *T, len: usize) -> &[T]`: the `len` values from
    /// `pointer` on.
    FromParts,
    /// `unsafe fn from_parts_mut[T](pointer: *mut T, len: usize) -> &mut [T]`, as
    /// `from_parts`.
    FromPartsMut,
    /// `fn from_address[T](address: usize) -> Option[*mut T]`: the pointer a system gave as a
    /// number, which reaches nothing in the interpreter.
    FromAddress,
    /// `unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize,
    /// f: usize) -> isize`: Linux's system call `number`.
    Syscall,
    /// `unsafe fn atomic_load(from: *mut u64) -> u64`: the number there, read at once. It and the
    /// three after it run in one order for every thread, C++'s sequentially consistent one.
    AtomicLoad,
    /// `unsafe fn atomic_store(to: *mut u64, value: u64)`: `value` goes there at once.
    AtomicStore,
    /// `unsafe fn atomic_swap(at: *mut u64, new: u64) -> u64`: what is there, and `new` in its place.
    AtomicSwap,
    /// `unsafe fn atomic_compare_swap(at: *mut u64, expected: u64, new: u64) -> u64`: what is
    /// there, and `new` in its place where that is `expected`, with nothing between the two.
    AtomicCompareSwap,
    /// `unsafe fn lock(word: *mut u64)`: waits until no thread holds the lock, and holds it. A
    /// `word` of zeros is a lock nobody holds, and what else one holds is the system's.
    Lock,
    /// `unsafe fn unlock(word: *mut u64)`: gives up the lock its thread holds.
    Unlock,
    /// `unsafe fn start_thread(thread: *mut u64, argument: *mut u8) -> bool`: starts a thread that
    /// runs the library's `@lang(runtime_thread)`, given `argument`, and fills the two words at
    /// `thread` with what waits for its end. `false` where there is none to have, which a run of
    /// the interpreter always says.
    StartThread,
    /// `unsafe fn clone(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize)
    /// -> isize`: as `syscall`, for Linux's call that starts a thread. The new one, which the call
    /// gives 0, runs `@lang(runtime_thread)`, given the word its stack starts with, and ends.
    Clone,
    /// `unsafe fn clone_child(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize,
    /// f: usize) -> isize`: as `clone`, for a child of the program, which runs
    /// `@lang(runtime_child)`.
    CloneChild,
    /// `fn thread_entry() -> usize`: the address of a function that macOS or Windows starts a
    /// thread with: it is given a word by the system's convention, and runs
    /// `@lang(runtime_thread)` with it.
    ThreadEntry,
    /// `fn fault_entry() -> usize`: the address of a function that the system calls where an address is
    /// read or written that the program has no memory at. It runs `@lang(runtime_fault)` with what the
    /// system says of it. 0 in a program this compiler builds, which has no such function.
    FaultEntry,
    /// `fn signal_return() -> usize`: the address of what the handler of a signal returns to on Linux, which
    /// has the program go on where it was. 0 in a program this compiler builds, which has no handler.
    SignalReturn,
    /// `unsafe fn heap_alloc(size: usize, align: usize) -> Option[*mut u8]`: `size` bytes
    /// of the heap at a multiple of `align`, or `None` where it has no more or `align` is no
    /// power of two of 4096 at most.
    HeapAlloc,
    /// `unsafe fn heap_free(pointer: *mut u8, size: usize, align: usize)`: gives back what
    /// `heap_alloc` gave, of the size and alignment it was asked.
    HeapFree,
    /// `unsafe fn copy_bytes(from: *u8, to: *mut u8, size: usize)`: `size` bytes go from one place to
    /// another that shares none with it, whatever values they are of.
    CopyBytes,
    /// `fn random_word() -> u64`: a number nobody can guess, by the system. A run of the interpreter
    /// gives one and the same, and so does a program this compiler builds: what the library asks
    /// Windows by names its `.dll`, which this one leaves out.
    RandomWord,
    /// `fn filled(value: T) -> Self` of `Array[T, N]`, `T` `Copy`: an array whose every value is
    /// `value`.
    Filled,
    /// `fn forget[T](value: T)`: takes `value`, whose destructor does not run.
    Forget,
    /// `unsafe fn start_data() -> *mut Array[usize, 9]`: the words a program starts with, each zero but
    /// those the system gave: how many arguments, where their pointers are, and where the
    /// environment's are. The rest are the library's own, whose declaration says how many it uses: one
    /// that counts on another number than [`Intrinsic::START_WORDS`] is an error, and writes past none.
    StartData,
    /// `fn out_of_memory() -> Never`: panics, where the heap has no more memory to give.
    OutOfMemory,
    /// `fn unreachable() -> Never`: panics where it is called.
    Unreachable,
    /// `fn not_implemented() -> Never`: panics where it is called, and each call of it in what is
    /// being built is a warning.
    NotImplemented,
    /// `fn panic(message: Fmt) -> Never`: panics where it is called. The library's
    /// `@lang(panic_at)`, given the place, writes the message.
    Panic,
    /// `fn assert(holds: bool)`: panics where it is called and `holds` is false. The library's
    /// `@lang(assert_failed_at)`, given the place, prints the sides of a comparison.
    Assert,
    /// `fn core_files() -> &[&Str]`: the files of the `core` the program is compiled with, each one's
    /// path in the package before its text, the manifest first.
    CoreFiles,
    /// `fn panic_text(text: &Str)`: a part of what a panic prints, on the standard error.
    PanicText,
    /// `fn panic_end() -> Never`: ends the line `panic_text` wrote, and the program.
    PanicEnd,
}

impl Intrinsic {
    /// The words `start_data` gives.
    pub const START_WORDS: u64 = 9;

    /// What `random_word` gives where no system is asked: the first digits of pi.
    pub const FIXED_WORD: u64 = 0x243f_6a88_85a3_08d3;

    /// The intrinsic of the name `name` declared in a module, `owner` `None`, or in the
    /// `@lang` block of `owner`.
    pub(crate) fn find(owner: Option<Owner>, name: &str) -> Option<Self> {
        Some(match (owner, name) {
            (None, "target_os") => Self::TargetOs,
            (None, "target_arch") => Self::TargetArch,
            (None, "size_of") => Self::SizeOf,
            (None, "align_of") => Self::AlignOf,
            (None, "syscall") => Self::Syscall,
            (None, "atomic_load") => Self::AtomicLoad,
            (None, "atomic_store") => Self::AtomicStore,
            (None, "atomic_swap") => Self::AtomicSwap,
            (None, "atomic_compare_swap") => Self::AtomicCompareSwap,
            (None, "lock") => Self::Lock,
            (None, "unlock") => Self::Unlock,
            (None, "start_thread") => Self::StartThread,
            (None, "clone") => Self::Clone,
            (None, "clone_child") => Self::CloneChild,
            (None, "thread_entry") => Self::ThreadEntry,
            (None, "fault_entry") => Self::FaultEntry,
            (None, "signal_return") => Self::SignalReturn,
            (None, "heap_alloc") => Self::HeapAlloc,
            (None, "heap_free") => Self::HeapFree,
            (None, "copy_bytes") => Self::CopyBytes,
            (None, "random_word") => Self::RandomWord,
            (None, "forget") => Self::Forget,
            (None, "start_data") => Self::StartData,
            (None, "out_of_memory") => Self::OutOfMemory,
            (None, "unreachable") => Self::Unreachable,
            (None, "not_implemented") => Self::NotImplemented,
            (None, "panic") => Self::Panic,
            (None, "assert") => Self::Assert,
            (None, "core_files") => Self::CoreFiles,
            (None, "panic_text") => Self::PanicText,
            (None, "panic_end") => Self::PanicEnd,
            (None, "from_address") => Self::FromAddress,
            (None, "from_parts") => Self::FromParts,
            (None, "from_parts_mut") => Self::FromPartsMut,
            (Some(Owner::Slice | Owner::Str), "len") => Self::Len,
            (Some(Owner::Slice), "as_ptr") => Self::AsPtr,
            (Some(Owner::Slice), "as_mut_ptr") => Self::AsMutPtr,
            (Some(Owner::Str), "as_bytes") => Self::AsBytes,
            (Some(Owner::Str), "from_bytes_unchecked") => Self::FromBytes,
            (Some(Owner::Ptr(_)), "read") => Self::Read,
            (Some(Owner::Ptr(Mutability::Mutable)), "write") => Self::Write,
            (Some(Owner::Array), "filled") => Self::Filled,
            (Some(Owner::Ptr(Mutability::Mutable)), "drop_in_place") => Self::DropInPlace,
            (Some(Owner::Ptr(Mutability::Mutable)), "size_of_value") => Self::SizeOfValue,
            (Some(Owner::Ptr(Mutability::Mutable)), "align_of_value") => Self::AlignOfValue,
            (Some(Owner::Ptr(_)), "add") => Self::Add,
            (Some(Owner::Ptr(_)), "sub") => Self::Sub,
            (Some(Owner::Ptr(_)), "cast") => Self::Cast,
            (Some(Owner::Ptr(Mutability::Shared)), "cast_mut") => Self::CastMut,
            (Some(Owner::Ptr(_)), "offset_from") => Self::OffsetFrom,
            (Some(Owner::Ptr(_)), "address") => Self::Address,
            _ => return None,
        })
    }

    /// Its declaration as the compiler takes it, for a message: a pointer's functions as
    /// those of `*T`, which `*mut T` declares with `*mut` for `*`.
    pub(crate) const fn form(self) -> &'static str {
        match self {
            Self::TargetOs => "fn target_os() -> Os",
            Self::TargetArch => "fn target_arch() -> Arch",
            Self::SizeOf => "fn size_of[T]() -> usize",
            Self::AlignOf => "fn align_of[T]() -> usize",
            Self::Add => "unsafe fn add(self: Self, count: usize) -> *T",
            Self::Sub => "unsafe fn sub(self: Self, count: usize) -> *T",
            Self::Cast => "fn cast[U](self: Self) -> *U",
            Self::CastMut => "fn cast_mut(self: Self) -> *mut T",
            Self::OffsetFrom => "unsafe fn offset_from(self: Self, origin: Self) -> isize",
            Self::Address => "fn address(self: Self) -> usize",
            Self::Read => "unsafe fn read(self: Self) -> T",
            Self::Write => "unsafe fn write(self: Self, value: T)",
            Self::DropInPlace => "unsafe fn drop_in_place(self: Self)",
            Self::SizeOfValue => "unsafe fn size_of_value(self: Self) -> usize",
            Self::AlignOfValue => "unsafe fn align_of_value(self: Self) -> usize",
            Self::Len => "fn len(self: &Self) -> usize",
            Self::AsPtr => "fn as_ptr(self: &Self) -> *T",
            Self::AsMutPtr => "fn as_mut_ptr(self: &mut Self) -> *mut T",
            Self::AsBytes => "fn as_bytes(self: &Self) -> &[u8]",
            Self::FromBytes => "unsafe fn from_bytes_unchecked(bytes: &[u8]) -> &Str",
            Self::FromParts => "unsafe fn from_parts[T](pointer: *T, len: usize) -> &[T]",
            Self::FromPartsMut => {
                "unsafe fn from_parts_mut[T](pointer: *mut T, len: usize) -> &mut [T]"
            }
            Self::FromAddress => "fn from_address[T](address: usize) -> Option[*mut T]",
            Self::Syscall => {
                "unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize, \
                 e: usize, f: usize) -> isize"
            }
            Self::AtomicLoad => "unsafe fn atomic_load(from: *mut u64) -> u64",
            Self::AtomicStore => "unsafe fn atomic_store(to: *mut u64, value: u64)",
            Self::AtomicSwap => "unsafe fn atomic_swap(at: *mut u64, new: u64) -> u64",
            Self::AtomicCompareSwap => {
                "unsafe fn atomic_compare_swap(at: *mut u64, expected: u64, new: u64) -> u64"
            }
            Self::Lock => "unsafe fn lock(word: *mut u64)",
            Self::Unlock => "unsafe fn unlock(word: *mut u64)",
            Self::StartThread => {
                "unsafe fn start_thread(thread: *mut u64, argument: *mut u8) -> bool"
            }
            Self::Clone => {
                "unsafe fn clone(number: usize, a: usize, b: usize, c: usize, d: usize, \
                 e: usize, f: usize) -> isize"
            }
            Self::CloneChild => {
                "unsafe fn clone_child(number: usize, a: usize, b: usize, c: usize, d: usize, \
                 e: usize, f: usize) -> isize"
            }
            Self::ThreadEntry => "fn thread_entry() -> usize",
            Self::FaultEntry => "fn fault_entry() -> usize",
            Self::SignalReturn => "fn signal_return() -> usize",
            Self::HeapAlloc => "unsafe fn heap_alloc(size: usize, align: usize) -> Option[*mut u8]",
            Self::HeapFree => "unsafe fn heap_free(pointer: *mut u8, size: usize, align: usize)",
            Self::CopyBytes => "unsafe fn copy_bytes(from: *u8, to: *mut u8, size: usize)",
            Self::RandomWord => "fn random_word() -> u64",
            Self::Filled => "fn filled(value: T) -> Array[T, N]",
            Self::Forget => "fn forget[T](value: T)",
            Self::StartData => "unsafe fn start_data() -> *mut Array[usize, 9]",
            Self::OutOfMemory => "fn out_of_memory() -> Never",
            Self::Unreachable => "fn unreachable() -> Never",
            Self::NotImplemented => "fn not_implemented() -> Never",
            Self::Panic => "fn panic(message: Fmt) -> Never",
            Self::Assert => "fn assert(holds: bool)",
            Self::CoreFiles => "fn core_files() -> &[&Str]",
            Self::PanicText => "fn panic_text(text: &Str)",
            Self::PanicEnd => "fn panic_end() -> Never",
        }
    }

    /// The library's function an executable's call of it runs, for one the system has a part in: of
    /// `clone`, `clone_child` and `thread_entry`, in what starts.
    pub(crate) const fn runtime(self) -> Option<LangItem> {
        match self {
            Self::StartThread => Some(LangItem::RuntimeStartThread),
            Self::Clone | Self::ThreadEntry => Some(LangItem::RuntimeThread),
            Self::CloneChild => Some(LangItem::RuntimeChild),
            Self::Lock => Some(LangItem::RuntimeLock),
            Self::Unlock => Some(LangItem::RuntimeUnlock),
            Self::HeapAlloc => Some(LangItem::RuntimeAlloc),
            Self::HeapFree => Some(LangItem::RuntimeFree),
            Self::CopyBytes => Some(LangItem::RuntimeCopy),
            Self::PanicText => Some(LangItem::RuntimePanic),
            _ => None,
        }
    }

    /// Whether a call of it stays a call, one the interpreter and the backend each answer in their
    /// own way. The others are lowered to what they compute where they are called.
    pub(crate) const fn is_call(self) -> bool {
        matches!(
            self,
            Self::Syscall
                | Self::AtomicLoad
                | Self::AtomicStore
                | Self::AtomicSwap
                | Self::AtomicCompareSwap
                | Self::Lock
                | Self::Unlock
                | Self::StartThread
                | Self::Clone
                | Self::CloneChild
                | Self::ThreadEntry
                | Self::FaultEntry
                | Self::SignalReturn
                | Self::HeapAlloc
                | Self::HeapFree
                | Self::CopyBytes
                | Self::RandomWord
                | Self::StartData
                | Self::PanicText
        )
    }
}

#[cfg(test)]
mod tests {
    use alloc::format;

    use super::*;

    #[test]
    fn an_intrinsic_is_found_by_its_name_where_it_is_declared() {
        let pointer = Some(Owner::Ptr(Mutability::Shared));
        let mutable = Some(Owner::Ptr(Mutability::Mutable));
        assert_eq!(
            Intrinsic::find(None, "target_os"),
            Some(Intrinsic::TargetOs)
        );
        assert_eq!(
            Intrinsic::find(None, "target_arch"),
            Some(Intrinsic::TargetArch)
        );
        assert_eq!(Intrinsic::find(None, "size_of"), Some(Intrinsic::SizeOf));
        assert_eq!(Intrinsic::find(None, "align_of"), Some(Intrinsic::AlignOf));
        assert_eq!(
            Intrinsic::find(None, "start_data"),
            Some(Intrinsic::StartData)
        );
        let words = format!("Array[usize, {}]", Intrinsic::START_WORDS);
        assert!(Intrinsic::StartData.form().ends_with(&words));
        assert_eq!(Intrinsic::find(pointer, "add"), Some(Intrinsic::Add));
        assert_eq!(Intrinsic::find(mutable, "add"), Some(Intrinsic::Add));
        assert_eq!(Intrinsic::find(mutable, "sub"), Some(Intrinsic::Sub));
        assert_eq!(Intrinsic::find(pointer, "cast"), Some(Intrinsic::Cast));
        assert_eq!(
            Intrinsic::find(mutable, "offset_from"),
            Some(Intrinsic::OffsetFrom)
        );
        assert_eq!(
            Intrinsic::find(pointer, "address"),
            Some(Intrinsic::Address)
        );
        assert_eq!(
            Intrinsic::find(None, "from_address"),
            Some(Intrinsic::FromAddress)
        );
        assert_eq!(Intrinsic::find(mutable, "from_address"), None);
        assert_eq!(Intrinsic::find(None, "syscall"), Some(Intrinsic::Syscall));
        // A `*T` is not written through, and a text's length is its own as a slice's is.
        assert_eq!(Intrinsic::find(pointer, "read"), Some(Intrinsic::Read));
        assert_eq!(Intrinsic::find(mutable, "write"), Some(Intrinsic::Write));
        assert_eq!(
            Intrinsic::find(pointer, "cast_mut"),
            Some(Intrinsic::CastMut)
        );
        assert_eq!(Intrinsic::find(mutable, "cast_mut"), None);
        assert_eq!(Intrinsic::find(pointer, "write"), None);
        // Nor does it end or measure what it points to.
        for (name, intrinsic) in [
            ("drop_in_place", Intrinsic::DropInPlace),
            ("size_of_value", Intrinsic::SizeOfValue),
            ("align_of_value", Intrinsic::AlignOfValue),
        ] {
            assert_eq!(Intrinsic::find(mutable, name), Some(intrinsic));
            assert_eq!(Intrinsic::find(pointer, name), None);
        }
        // An array is filled, and a slice of it only written to.
        assert_eq!(
            Intrinsic::find(Some(Owner::Array), "filled"),
            Some(Intrinsic::Filled)
        );
        let (slice, text) = (Some(Owner::Slice), Some(Owner::Str));
        assert_eq!(Intrinsic::find(slice, "filled"), None);
        assert_eq!(Intrinsic::find(slice, "len"), Some(Intrinsic::Len));
        assert_eq!(Intrinsic::find(text, "len"), Some(Intrinsic::Len));
        assert_eq!(Intrinsic::find(slice, "as_bytes"), None);
        assert_eq!(Intrinsic::find(text, "as_ptr"), None);
        assert_eq!(
            Intrinsic::find(None, "heap_alloc"),
            Some(Intrinsic::HeapAlloc)
        );
        assert_eq!(
            Intrinsic::find(None, "heap_free"),
            Some(Intrinsic::HeapFree)
        );
        assert_eq!(Intrinsic::find(None, "forget"), Some(Intrinsic::Forget));
        assert_eq!(
            Intrinsic::find(None, "out_of_memory"),
            Some(Intrinsic::OutOfMemory)
        );
        for (name, intrinsic) in [
            ("unreachable", Intrinsic::Unreachable),
            ("not_implemented", Intrinsic::NotImplemented),
            ("panic", Intrinsic::Panic),
            ("assert", Intrinsic::Assert),
            ("panic_text", Intrinsic::PanicText),
            ("panic_end", Intrinsic::PanicEnd),
            ("atomic_load", Intrinsic::AtomicLoad),
            ("atomic_store", Intrinsic::AtomicStore),
            ("atomic_swap", Intrinsic::AtomicSwap),
            ("atomic_compare_swap", Intrinsic::AtomicCompareSwap),
            ("lock", Intrinsic::Lock),
            ("copy_bytes", Intrinsic::CopyBytes),
            ("random_word", Intrinsic::RandomWord),
            ("unlock", Intrinsic::Unlock),
            ("start_thread", Intrinsic::StartThread),
            ("clone", Intrinsic::Clone),
            ("clone_child", Intrinsic::CloneChild),
            ("thread_entry", Intrinsic::ThreadEntry),
            ("fault_entry", Intrinsic::FaultEntry),
            ("signal_return", Intrinsic::SignalReturn),
        ] {
            assert_eq!(Intrinsic::find(None, name), Some(intrinsic));
        }
        assert_eq!(Intrinsic::find(pointer, "syscall"), None);
        assert_eq!(Intrinsic::find(None, "address"), None);
        // A pointer's function is not a module's, nor the other way.
        assert_eq!(Intrinsic::find(None, "add"), None);
        assert_eq!(Intrinsic::find(pointer, "size_of"), None);
        assert_eq!(Intrinsic::find(Some(Owner::Array), "add"), None);
        assert_eq!(Intrinsic::find(None, "offset"), None);
    }
}
