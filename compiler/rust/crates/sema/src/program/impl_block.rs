use collections::Id;
use syntax::{Mutability, NodeId, Safety};

use crate::program::def::DefId;
use crate::program::lazy::Lazy;
use crate::program::module::ModuleId;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, ArgsId, TyId, TyKind};
use crate::program::types::Types;

pub(crate) type ImplId = Id<ImplBlock>;

/// An `impl` block: the functions of a type, or a type's impl of a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImplBlock {
    pub(crate) module: ModuleId,
    /// The block in the tree of the module's file; for an impl `@derive` stands for, the
    /// trait the marker names.
    pub(crate) node: NodeId,
    pub(crate) of: ImplOf,
}

/// What an `impl` block gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImplOf {
    /// The functions of a type or of an effect, with no trait.
    Type {
        mark: ImplMark,
        /// The type, read once every module's names are known.
        target: Lazy<OwnerRef>,
    },
    /// An impl of a trait: written, or what `@derive(Trait)` on the struct or the enum
    /// `derived` stands for.
    Trait {
        derived: Option<DefId>,
        /// Whether it is an `unsafe impl`.
        safety: Safety,
        /// The trait and its arguments, the type first, read once every module's names are
        /// known.
        header: Lazy<TraitRef>,
    },
}

/// What an `impl` block of a type's functions is marked with, which says what type it may be
/// for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImplMark {
    /// No marker: a struct or an enum of its own module.
    Own,
    /// `@lang`: a built-in type, whose functions are the library's.
    Lang,
    /// `@lang(integer)`: every type of integers, which the block's one parameter stands for.
    Integer,
}

/// The type a block of functions is for, as its header writes it: `Grid[u8]`, or `Grid[T]` with a
/// parameter of the block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OwnerRef {
    pub(crate) owner: Owner,
    /// What the header writes for each parameter of the type: an array's are that of its values and
    /// their number, a slice's and a pointer's the one type, and an integer's itself.
    pub(crate) args: ArgsId,
}

/// The type whose functions a block holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Owner {
    /// A struct or an enum.
    Adt(DefId),
    /// A built-in type with no parameter, as `f32`, under `@lang`.
    Builtin(TyId),
    /// Any type of integers, its one argument, under `@lang(integer)`.
    Integer,
    /// `Str`, under `@lang`.
    Str,
    /// `[T]`, under `@lang`, for every type of its values.
    Slice,
    /// `Array[T, N]`, under `@lang`, for every element type and length.
    Array,
    /// `*T` or `*mut T`, under `@lang`, for every type it points to.
    Ptr(Mutability),
    /// An effect, which is no type: its functions are called by its name, and have no `Self`.
    Effect(DefId),
}

impl OwnerRef {
    /// Whose blocks hold the functions of the type `ty` itself, and the arguments it has for their
    /// parameters: `None` of one that has functions of traits alone.
    pub(crate) fn of(ty: TyId, types: &mut Types) -> Option<Self> {
        let (owner, args) = match types[ty] {
            TyKind::Adt { def, args } => {
                let owner = Owner::Adt(def);
                return Some(Self { owner, args });
            }
            TyKind::Bool | TyKind::Char | TyKind::Float(_) => {
                (Owner::Builtin(ty), types.args.intern(&[]))
            }
            TyKind::Int(_) => (Owner::Integer, types.args.intern(&[Arg::Ty(ty)])),
            TyKind::Array { elem, len } => (
                Owner::Array,
                types.args.intern(&[Arg::Ty(elem), Arg::Value(len)]),
            ),
            TyKind::Slice(elem) => (Owner::Slice, types.args.intern(&[Arg::Ty(elem)])),
            TyKind::Str => (Owner::Str, types.args.intern(&[])),
            TyKind::Ptr {
                mutability,
                pointee,
            } => (
                Owner::Ptr(mutability),
                types.args.intern(&[Arg::Ty(pointee)]),
            ),
            _ => return None,
        };
        Some(Self { owner, args })
    }

    pub(crate) fn ty(self, types: &mut Types) -> TyId {
        let kind = match (self.owner, &types.args[self.args]) {
            (Owner::Adt(def), _) => TyKind::Adt {
                def,
                args: self.args,
            },
            (Owner::Builtin(ty), _) | (Owner::Integer, &[Arg::Ty(ty)]) => return ty,
            (Owner::Str, _) => TyKind::Str,
            (Owner::Slice, &[Arg::Ty(elem)]) => TyKind::Slice(elem),
            (Owner::Array, &[Arg::Ty(elem), Arg::Value(len)]) => TyKind::Array { elem, len },
            (Owner::Ptr(mutability), &[Arg::Ty(pointee)]) => TyKind::Ptr {
                mutability,
                pointee,
            },
            (Owner::Integer | Owner::Slice | Owner::Array | Owner::Ptr(_), _) => {
                unreachable!("a type of the language's own has its arguments")
            }
            (Owner::Effect(_), _) => unreachable!("an effect is no type"),
        };
        types.intern(kind)
    }
}

impl ImplBlock {
    /// The header of an impl of a trait, read and without an error.
    pub(crate) const fn header(&self) -> Option<TraitRef> {
        match self.of {
            ImplOf::Trait {
                header: Lazy::Done(Ok(header)),
                ..
            } => Some(header),
            _ => None,
        }
    }
}
