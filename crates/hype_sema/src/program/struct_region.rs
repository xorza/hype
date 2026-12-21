/// The one region of a struct that holds a reference, in a field or in a struct it holds by
/// value: `DESIGN.md` gives a struct one lifetime for all its references.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StructRegion {
    /// Whether it holds a `&mut`: a struct of `&` references and plain values alone is a
    /// view, and a method's result depends on what it refers to and not on `self`.
    pub(crate) holds_mut: bool,
    pub(crate) variance: Variance,
}

/// How a region of a type relates where a value of the type is given to a place of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Variance {
    /// The value's region outlives the place's: it may refer to what lives longer.
    Covariant,
    /// The two regions are one: a `&mut` could write through it what lives shorter.
    Invariant,
}

impl StructRegion {
    /// What a struct holds of both.
    pub(crate) fn join(self, other: Self) -> Self {
        Self {
            holds_mut: self.holds_mut || other.holds_mut,
            variance: self.variance.max(other.variance),
        }
    }
}
