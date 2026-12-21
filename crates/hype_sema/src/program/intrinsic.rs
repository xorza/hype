//! The functions the compiler supplies, which the library declares with `@intrinsic`.

use crate::program::impl_block::Owner;

/// A function the compiler supplies: the library declares it, with no body, and a call of it
/// is lowered to what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Intrinsic {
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
}

impl Intrinsic {
    /// The intrinsic of the name `name` declared in a module, `owner` `None`, or in the
    /// `@lang` block of `owner`.
    pub(crate) fn find(owner: Option<Owner>, name: &str) -> Option<Self> {
        Some(match (owner, name) {
            (None, "target") => Self::Target,
            (None, "size_of") => Self::SizeOf,
            (None, "align_of") => Self::AlignOf,
            (Some(Owner::Ptr(_)), "add") => Self::Add,
            (Some(Owner::Ptr(_)), "sub") => Self::Sub,
            (Some(Owner::Ptr(_)), "cast") => Self::Cast,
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
        }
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
        // A pointer's function is not a module's, nor the other way.
        assert_eq!(Intrinsic::find(None, "add"), None);
        assert_eq!(Intrinsic::find(pointer, "size_of"), None);
        assert_eq!(Intrinsic::find(Some(Owner::Array), "add"), None);
        assert_eq!(Intrinsic::find(None, "offset"), None);
    }
}
