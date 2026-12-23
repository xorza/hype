use alloc::format;
use alloc::string::{String, ToString};

use collections::index;

use crate::program::Program;
use crate::program::package::Symbol;
use crate::program::ty::TyId;

/// What has the fields that a program reads of a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldsIn {
    /// A struct or a tuple.
    Type(TyId),
    /// The variant at the position `nth` of the enum `of`.
    Variant { of: TyId, nth: u32 },
}

/// What a program reads of a type as it is compiled, as `T.fields` or the `f` of a
/// `comptime for`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reflected {
    /// `T`, `Self` or `f.type`: a type.
    Type(TyId),
    /// `T.fields` or `v.fields`.
    Fields(FieldsIn),
    /// The field at the position `nth` of `of`.
    Field { of: FieldsIn, nth: u32 },
    /// `T.variants`, of the type.
    Variants(TyId),
    /// The variant at the position `nth` of the enum `of`.
    Variant { of: TyId, nth: u32 },
    /// `T.name`: a value, the text.
    Text(Symbol),
    /// `T.is_copy` or `T.is_enum`: a value too.
    Bool(bool),
    /// `v.index`: a value, a `usize`.
    Index(u32),
}

impl FieldsIn {
    /// The type that has them: a variant's enum.
    pub(crate) const fn ty(self) -> TyId {
        match self {
            Self::Type(ty) | Self::Variant { of: ty, .. } => ty,
        }
    }

    /// What has the fields as a message names it: `Shape.Circle` for a variant.
    pub(crate) fn name(self, program: &Program) -> String {
        match self {
            Self::Type(ty) => program.ty_name(ty).to_string(),
            Self::Variant { of, nth } => {
                format!("{}.{}", program.ty_name(of), program.variant_name(of, nth))
            }
        }
    }
}

impl Program {
    /// The name of the field at the position `nth` of `of`, whose fields are read.
    pub(crate) fn reflected_symbol(&self, of: FieldsIn, nth: u32) -> Symbol {
        match of {
            FieldsIn::Type(ty) => self.field_symbol(ty, nth),
            FieldsIn::Variant { of, nth: variant } => {
                self.variant_fields(of, variant)[index::to_usize(nth)].name
            }
        }
    }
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
    pub(crate) const OF_TYPE: [&'static str; 6] = [
        "name",
        "fields",
        "variants",
        "is_copy",
        "is_enum",
        "is_number",
    ];

    /// The functions that read the markers of a type, a variant or a field.
    pub(crate) const MARKER_READS: [&'static str; 2] = ["has", "attr"];
}
