use core::ops::Range;

use collections::Id;

use crate::program::def::DefId;
use crate::program::ty::TyId;
use crate::value::ValueId;

pub type GlobalId = Id<Global>;

/// What a `comptime` binding, the condition of a `comptime if`, or a `comptime match`, which
/// picks an arm, computes, of the type `ty`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Comptime {
    pub(crate) ty: TyId,
    pub(crate) value: ComptimeValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComptimeValue {
    /// A number, a `bool`, `()` or a string literal's `&Str`: a value a type can name.
    Value(ValueId),
    /// A struct, a tuple, an enum or an array: bytes the executable holds as data.
    Global(GlobalId),
}

/// The bytes of a value a `comptime` binding computed, which a body copies where it names
/// the binding: a struct, a tuple, an enum or an array that holds no reference, so its
/// bytes are all there is of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Global {
    /// The binding.
    pub(crate) def: DefId,
    pub(crate) ty: TyId,
    /// Its run of the program's `global_bytes`, padding as zeros.
    pub(crate) bytes: Range<u32>,
}
