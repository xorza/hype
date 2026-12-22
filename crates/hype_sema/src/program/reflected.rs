use crate::program::package::Symbol;
use crate::program::ty::TyId;

/// What a program reads of a type as it is compiled, as `T.fields` or the `f` of a
/// `comptime for`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reflected {
    /// `T`, `Self` or `f.type`: a type.
    Type(TyId),
    /// `T.fields`, of the type.
    Fields(TyId),
    /// The field at the position `nth` of `of`, a struct or a tuple.
    Field { of: TyId, nth: u32 },
    /// `T.variants`, of the type.
    Variants(TyId),
    /// The variant at the position `nth` of the enum `of`.
    Variant { of: TyId, nth: u32 },
    /// `T.name`: a value, the text.
    Text(Symbol),
    /// `T.is_copy`: a value too.
    Bool(bool),
}

impl Reflected {
    /// The field or the variant at the position `turn`, where `self` is one of the same type:
    /// what the name of a `comptime for` stands for at a turn.
    pub(crate) fn at_turn(self, turn: u32) -> Self {
        match self {
            Self::Field { of, .. } => Self::Field { of, nth: turn },
            Self::Variant { of, .. } => Self::Variant { of, nth: turn },
            _ => unreachable!("a `comptime for` goes through fields or variants"),
        }
    }

    /// The names read of a type after its dot.
    pub(crate) const OF_TYPE: [&'static str; 5] =
        ["name", "fields", "variants", "is_copy", "is_number"];

    /// The functions that read the markers of a type or a field.
    pub(crate) const MARKER_READS: [&'static str; 2] = ["has", "attr"];
}
