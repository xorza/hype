//! The functions the compiler supplies, which the library declares with `@intrinsic`.

use crate::program::impl_block::Owner;

/// A function the compiler supplies: the library declares it, with no body, and a call of it
/// is lowered to what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intrinsic {
    /// `fn target() -> Target`: what the program is compiled for, of the library's `Target`.
    Target,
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
    /// `unsafe fn offset_from(self: Self, origin: Self) -> isize` of `*T` and of `*mut T`:
    /// how many values of `T` `self` is past `origin`, both in one value, a whole number of
    /// them apart, and `T` of some size.
    OffsetFrom,
    /// `fn address(self: Self) -> usize` of `*T` and of `*mut T`: the number a system takes
    /// for the pointer. A run of the interpreter has none to give.
    Address,
    /// `fn from_address[T](address: usize) -> *mut T`: the pointer a system gave as a
    /// number, which reaches nothing in the interpreter.
    FromAddress,
    /// `unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize,
    /// f: usize) -> isize`: Linux's system call `number`.
    Syscall,
    /// `unsafe fn heap_alloc(size: usize, align: usize) -> Option[*mut u8]`: `size` bytes
    /// of the heap at a multiple of `align`, or `None` where it has no more or `align` is no
    /// power of two of 4096 at most.
    HeapAlloc,
    /// `unsafe fn heap_free(pointer: *mut u8, size: usize, align: usize)`: gives back what
    /// `heap_alloc` gave, of the size and alignment it was asked.
    HeapFree,
    /// `fn out_of_memory() -> Never`: panics, where the heap has no more memory to give.
    OutOfMemory,
}

impl Intrinsic {
    /// The intrinsic of the name `name` declared in a module, `owner` `None`, or in the
    /// `@lang` block of `owner`.
    pub(crate) fn find(owner: Option<Owner>, name: &str) -> Option<Self> {
        Some(match (owner, name) {
            (None, "target") => Self::Target,
            (None, "size_of") => Self::SizeOf,
            (None, "align_of") => Self::AlignOf,
            (None, "syscall") => Self::Syscall,
            (None, "heap_alloc") => Self::HeapAlloc,
            (None, "heap_free") => Self::HeapFree,
            (None, "out_of_memory") => Self::OutOfMemory,
            (None, "from_address") => Self::FromAddress,
            (Some(Owner::Ptr(_)), "add") => Self::Add,
            (Some(Owner::Ptr(_)), "sub") => Self::Sub,
            (Some(Owner::Ptr(_)), "cast") => Self::Cast,
            (Some(Owner::Ptr(_)), "offset_from") => Self::OffsetFrom,
            (Some(Owner::Ptr(_)), "address") => Self::Address,
            _ => return None,
        })
    }

    /// Its declaration as the compiler takes it, for a message: a pointer's functions as
    /// those of `*T`, which `*mut T` declares with `*mut` for `*`.
    pub(crate) const fn form(self) -> &'static str {
        match self {
            Self::Target => "fn target() -> Target",
            Self::SizeOf => "fn size_of[T]() -> usize",
            Self::AlignOf => "fn align_of[T]() -> usize",
            Self::Add => "unsafe fn add(self: Self, count: usize) -> *T",
            Self::Sub => "unsafe fn sub(self: Self, count: usize) -> *T",
            Self::Cast => "fn cast[U](self: Self) -> *U",
            Self::OffsetFrom => "unsafe fn offset_from(self: Self, origin: Self) -> isize",
            Self::Address => "fn address(self: Self) -> usize",
            Self::FromAddress => "fn from_address[T](address: usize) -> *mut T",
            Self::Syscall => {
                "unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize, \
                 e: usize, f: usize) -> isize"
            }
            Self::HeapAlloc => "unsafe fn heap_alloc(size: usize, align: usize) -> Option[*mut u8]",
            Self::HeapFree => "unsafe fn heap_free(pointer: *mut u8, size: usize, align: usize)",
            Self::OutOfMemory => "fn out_of_memory() -> Never",
        }
    }

    /// Whether a call of it stays a call, which the interpreter and the backend each answer
    /// in their own way: the others are lowered to what they compute where they are called.
    pub(crate) const fn is_call(self) -> bool {
        matches!(self, Self::Syscall | Self::HeapAlloc | Self::HeapFree)
    }
}

#[cfg(test)]
mod tests {
    use hype_syntax::Mutability;

    use super::*;

    #[test]
    fn an_intrinsic_is_found_by_its_name_where_it_is_declared() {
        let pointer = Some(Owner::Ptr(Mutability::Shared));
        let mutable = Some(Owner::Ptr(Mutability::Mutable));
        assert_eq!(Intrinsic::find(None, "target"), Some(Intrinsic::Target));
        assert_eq!(Intrinsic::find(None, "size_of"), Some(Intrinsic::SizeOf));
        assert_eq!(Intrinsic::find(None, "align_of"), Some(Intrinsic::AlignOf));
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
        assert_eq!(
            Intrinsic::find(None, "heap_alloc"),
            Some(Intrinsic::HeapAlloc)
        );
        assert_eq!(
            Intrinsic::find(None, "heap_free"),
            Some(Intrinsic::HeapFree)
        );
        assert_eq!(
            Intrinsic::find(None, "out_of_memory"),
            Some(Intrinsic::OutOfMemory)
        );
        assert_eq!(Intrinsic::find(pointer, "syscall"), None);
        assert_eq!(Intrinsic::find(None, "address"), None);
        // A pointer's function is not a module's, nor the other way.
        assert_eq!(Intrinsic::find(None, "add"), None);
        assert_eq!(Intrinsic::find(pointer, "size_of"), None);
        assert_eq!(Intrinsic::find(Some(Owner::Array), "add"), None);
        assert_eq!(Intrinsic::find(None, "offset"), None);
    }
}
