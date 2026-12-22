//! What a struct, an enum and a tuple are made of.

use core::ops::Range;

use hype_collections::index;

use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::field::Field;
use crate::program::lang::LangItem;
use crate::program::lazy::Lazy;
use crate::program::package::Symbol;
use crate::program::ty::{Arg, TyId, TyKind};
use crate::program::variant::Variant;

impl Program {
    /// The positions of `Option`'s variants: `Some`'s, then `None`'s.
    pub(crate) fn option_variants(&self) -> (u32, u32) {
        let position = |name| LangItem::Option.variant_position(name);
        (position("Some"), position("None"))
    }

    /// The positions of `Result`'s variants: `Ok`'s, then `Err`'s.
    pub(crate) fn result_variants(&self) -> (u32, u32) {
        let position = |name| LangItem::Result.variant_position(name);
        (position("Ok"), position("Err"))
    }

    /// The fields of a struct or of an enum's every variant, one run, where they are read.
    pub(crate) fn adt_fields(&self, def: DefId) -> Option<Range<u32>> {
        match self.defs[def].kind {
            DefKind::Struct => match &self.struct_fields[def] {
                Lazy::Done(Ok(fields)) => Some(fields.clone()),
                _ => None,
            },
            DefKind::Enum => match &self.enum_variants[def] {
                Lazy::Done(Ok(variants)) => {
                    let variants = &self.variants
                        [index::to_usize(variants.start)..index::to_usize(variants.end)];
                    Some(match (variants.first(), variants.last()) {
                        (Some(first), Some(last)) => first.fields.start..last.fields.end,
                        _ => 0..0,
                    })
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// How many fields a struct whose fields are read, or a tuple, `ty`, has.
    pub(crate) fn field_count(&self, ty: TyId) -> u32 {
        match self.types[ty] {
            TyKind::Tuple(fields) => index::from_usize(self.tuples[fields].len()),
            TyKind::Closure(_) => match self.types[self.captures(ty)] {
                TyKind::Tuple(fields) => index::from_usize(self.tuples[fields].len()),
                _ => 0,
            },
            _ => {
                let fields = self.struct_run(ty);
                fields.end - fields.start
            }
        }
    }

    /// The type of the field at a position in a struct whose fields are read, or a tuple:
    /// a struct's with its arguments put in, for a type a body holds.
    pub(crate) fn field_ty(&self, ty: TyId, field: u32) -> TyId {
        match self.types[ty] {
            TyKind::Tuple(fields) => self.tuples[fields][index::to_usize(field)].ty,
            TyKind::Closure(_) => self.field_ty(self.captures(ty), field),
            _ => self.adt_field_ty(ty, field),
        }
    }

    /// The type of the field at a position of a variant of an enum, `ty`, whose variants
    /// are read: with its arguments put in, for a type a body holds.
    pub(crate) fn variant_field_ty(&self, ty: TyId, variant: u32, field: u32) -> TyId {
        self.adt_field_ty(ty, self.variant_field_index(ty, variant, field))
    }

    /// The position of a variant's field among the fields of every variant of its enum.
    pub(crate) fn variant_field_index(&self, ty: TyId, variant: u32, field: u32) -> u32 {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a variant is an enum's");
        };
        let all = self
            .adt_fields(def)
            .expect("an enum whose variants are read");
        self.variants_of(ty)[index::to_usize(variant)].fields.start + field - all.start
    }

    /// The type of the field at a position of the run of a struct's or an enum's fields.
    pub(super) fn adt_field_ty(&self, ty: TyId, field: u32) -> TyId {
        let TyKind::Adt { args, .. } = self.types[ty] else {
            unreachable!("a field is a struct's, an enum's or a tuple's");
        };
        if self.args[args].is_empty() {
            return self.declared_field_ty(ty, field);
        }
        let run = self
            .field_tys
            .get(&ty)
            .expect("a type with arguments that a body holds has its fields' types");
        self.substituted[index::to_usize(run.start + field)]
    }

    /// The type of the field at a position of the run of a struct's or an enum's fields, `ty`'s,
    /// as declared.
    pub(crate) fn declared_field_ty(&self, ty: TyId, field: u32) -> TyId {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a field is a struct's, an enum's or a tuple's");
        };
        let fields = self
            .adt_fields(def)
            .expect("a field of a type whose fields are read");
        self.fields[index::to_usize(fields.start + field)].ty
    }

    /// The run of `fields` of a struct, `ty`, whose fields are read.
    fn struct_run(&self, ty: TyId) -> Range<u32> {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a field is a struct's or a tuple's");
        };
        let Lazy::Done(Ok(fields)) = &self.struct_fields[def] else {
            unreachable!("a field is of a struct whose fields are read");
        };
        fields.clone()
    }

    /// The variants of an enum, `ty`, whose variants are read.
    pub(crate) fn variants_of(&self, ty: TyId) -> &[Variant] {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a variant is an enum's");
        };
        self.variants(def)
    }

    /// The variants of the enum `def`, whose variants are read.
    pub(crate) fn variants(&self, def: DefId) -> &[Variant] {
        let Lazy::Done(Ok(variants)) = &self.enum_variants[def] else {
            unreachable!("a variant is of an enum whose variants are read");
        };
        &self.variants[index::to_usize(variants.start)..index::to_usize(variants.end)]
    }

    /// The fields of a variant of an enum, `ty`, whose variants are read, as declared: their
    /// types are [`variant_field_ty`](Self::variant_field_ty)'s.
    pub(crate) fn variant_fields(&self, ty: TyId, variant: u32) -> &[Field] {
        let fields = self.variants_of(ty)[index::to_usize(variant)]
            .fields
            .clone();
        self.fields(fields)
    }

    pub(crate) fn variant_name(&self, ty: TyId, variant: u32) -> &str {
        &self.symbols[self.variant_symbol(ty, variant)]
    }

    pub(crate) fn variant_symbol(&self, ty: TyId, variant: u32) -> Symbol {
        self.variants_of(ty)[index::to_usize(variant)].name
    }

    /// Whether a type is an enum.
    pub(crate) fn is_enum(&self, ty: TyId) -> bool {
        matches!(self.types[ty], TyKind::Adt { def, .. } if self.defs[def].kind == DefKind::Enum)
    }

    /// Whether `ty` is `Option[inner]`.
    pub(crate) fn is_option_of(&self, ty: TyId, inner: TyId) -> bool {
        match self.types[ty] {
            TyKind::Adt { def, args } => {
                self.lang.get(LangItem::Option) == Some(def) && self.args[args] == [Arg::Ty(inner)]
            }
            _ => false,
        }
    }

    /// The fields of a struct whose fields are read.
    pub(crate) fn fields(&self, fields: Range<u32>) -> &[Field] {
        &self.fields[index::to_usize(fields.start)..index::to_usize(fields.end)]
    }

    /// The field at a position in a struct, `ty`, whose fields are read.
    pub(crate) fn field(&self, ty: TyId, field: u32) -> Field {
        self.fields(self.struct_run(ty))[index::to_usize(field)]
    }

    pub(crate) fn field_name(&self, ty: TyId, field: u32) -> &str {
        &self.symbols[self.field_symbol(ty, field)]
    }

    /// The name of the field at a position in a struct whose fields are read, a tuple, or a
    /// closure: the name of what it captures there.
    pub(crate) fn field_symbol(&self, ty: TyId, field: u32) -> Symbol {
        match self.types[ty] {
            TyKind::Tuple(fields) => self.tuples[fields][index::to_usize(field)].name,
            TyKind::Closure(_) => self.field_symbol(self.captures(ty), field),
            _ => self.field(ty, field).name,
        }
    }
}
