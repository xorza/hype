use crate::program::ty::{AssocTy, TyId};

/// The region of a struct whose declaration writes a reference, in a field or in a struct it
/// holds by value: `DESIGN.md` gives a struct one lifetime for all its references, and a type
/// argument its own beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AdtRegion {
    /// Whether it holds a `&mut`: a struct of `&` references and plain values alone is a
    /// view, and a method's result depends on what it refers to and not on `self`.
    pub(crate) holds_mut: bool,
    /// Whether it holds a `dyn` or a `fn`, which may hold a value of any type, so one a type
    /// parameter stands for.
    pub(crate) hides: bool,
    pub(crate) variance: Variance,
}

/// What a region of a type is by the type as a declaration writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclaredRegion {
    /// Of a reference, a struct with one, a `dyn` or a `fn` the declaration writes. `hides`
    /// where a value of any type may stand there.
    Written { hides: bool },
    /// Of the type the generic parameter at a position stands for.
    Param(u32),
    /// Of `ty`, the type an associated type, declared so, stands for.
    Assoc { declared: AssocTy, ty: TyId },
    /// Of what a body's inference found for a type it writes nothing of: no declaration has one.
    Inferred,
}

/// How a region of a type relates where a value of the type is given to a place of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Variance {
    /// The value's region outlives the place's: it may refer to what lives longer.
    Covariant,
    /// The two regions are one: a `&mut` could write through it what lives shorter.
    Invariant,
}

impl AdtRegion {
    /// What a struct holds of both.
    pub(crate) fn join(self, other: Self) -> Self {
        Self {
            holds_mut: self.holds_mut || other.holds_mut,
            hides: self.hides || other.hides,
            variance: self.variance.max(other.variance),
        }
    }
}
