//! Where each value lies in memory: the size of a type, and where its parts start.

use core::ops::Range;

use collections::index;
use syntax::{BitWidth, IntType, Node, Signedness};

use crate::mir::{Mir, Projection, Slot};
use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::error::instance_error::InstanceError;
use crate::program::layout_marker::LayoutMarker;
use crate::program::second_word::SecondWord;
use crate::program::ty::{TyId, TyKind};
use crate::value::Value;
use crate::value::layout::Layout;
use crate::value::scalar::{Repr, Scalar};

impl Program {
    /// How a value of a type in a checked body is held.
    pub fn repr(&self, ty: TyId) -> Repr {
        match self.types[ty] {
            TyKind::Bool => Repr::Scalar(Scalar::Bool),
            TyKind::Char => Repr::Scalar(Scalar::Char),
            TyKind::Int(ty) => Repr::Scalar(Scalar::Int(ty)),
            TyKind::Float(ty) => Repr::Scalar(Scalar::Float(ty)),
            TyKind::Unit | TyKind::Never => Repr::Scalar(Scalar::Unit),
            // A closure's value is held in memory however small, so a function called
            // through a table is given where it is.
            TyKind::Adt { .. } | TyKind::Tuple(_) | TyKind::Array { .. } | TyKind::Closure(_) => {
                Repr::Aggregate
            }
            // The second word of an address of a `dyn` or a `fn`, and of a `fn` held by
            // value, is its table: in the interpreter the table's id, and its address in an
            // executable.
            TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } => {
                if self.is_unsized(pointee) {
                    Repr::Pair(Scalar::Pointer, Scalar::Int(IntType::Usize))
                } else {
                    Repr::Scalar(Scalar::Pointer)
                }
            }
            TyKind::Fn(_) => Repr::Pair(Scalar::Pointer, Scalar::Int(IntType::Usize)),
            TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_) => {
                unreachable!("a `Str`, a slice and a `dyn` are reached through an address alone")
            }
            kind @ (TyKind::Param(_) | TyKind::Assoc(_) | TyKind::Infer(_) | TyKind::Error) => {
                unreachable!("{kind:?} is the type of nothing in a body that runs")
            }
        }
    }

    /// Where the field at a position starts in a struct, a tuple or an array, `ty`, and its
    /// type: an array's at the position is its element there.
    pub fn field_slot(&self, ty: TyId, field: u32) -> Slot {
        let fields = match self.types[ty] {
            TyKind::Tuple(fields) => fields,
            TyKind::Closure(_) => return self.field_slot(self.captures(ty), field),
            TyKind::Array { elem, .. } => {
                return Slot {
                    offset: u64::from(field) * self.stride(elem),
                    ty: elem,
                };
            }
            _ => {
                return Slot {
                    offset: self.field_offset(ty, field),
                    ty: self.field_ty(ty, field),
                };
            }
        };
        let fields = &self.types.tuples[fields];
        let mut layout = Layout::EMPTY;
        let mut offset = 0;
        for field in &fields[..=index::to_usize(field)] {
            let of_field = self.layout(field.ty);
            let of_field = of_field.expect("a tuple of a checked body has its layout");
            (layout, offset) = layout
                .extend(of_field)
                .expect("a tuple of a checked body has its layout");
        }
        Slot {
            offset,
            ty: fields[index::to_usize(field)].ty,
        }
    }

    /// Where the field at a position of a variant of an enum, `ty`, starts in the enum, and
    /// its type.
    pub fn variant_field_slot(&self, ty: TyId, variant: u32, field: u32) -> Slot {
        let nth = self.variant_field_index(ty, variant, field);
        Slot {
            offset: self.field_offset(ty, nth),
            ty: self.variant_field_ty(ty, variant, field),
        }
    }

    /// Where the field at a position of the run of a struct's or an enum's fields, `ty`,
    /// which has a layout, starts in it.
    fn field_offset(&self, ty: TyId, field: u32) -> u64 {
        let run = self
            .offsets
            .get(&ty)
            .expect("a type of a body that runs is laid out");
        self.field_offsets[index::to_usize(run.start + field)]
    }

    /// The type of the integer an enum, `ty`, holds the position of its variant in.
    pub(crate) fn tag_ty(&self, ty: TyId) -> TyId {
        let tag = TyKind::Int(self.tag(ty));
        self.types
            .get(&tag)
            .expect("each tag's type is interned as the check starts")
    }

    /// The integer an enum, `ty`, holds the position of its variant in, at its start: the
    /// narrowest of 8, 16 and 32 bits that numbers every variant.
    pub fn tag(&self, ty: TyId) -> IntType {
        let count = self.variants_of(ty).len();
        let bits = if count <= 1 << 8 {
            8
        } else if count <= 1 << 16 {
            16
        } else {
            32
        };
        IntType::Bits {
            signedness: Signedness::Unsigned,
            width: BitWidth::new(bits).expect("8, 16 and 32 bits are widths"),
        }
    }

    /// How a type's values lie in memory, or `None` for a type that is an error or holds
    /// one.
    pub fn layout(&self, ty: TyId) -> Option<Layout> {
        match self.types[ty] {
            TyKind::Bool => Some(Layout::BOOL),
            TyKind::Char => Some(Layout::CHAR),
            TyKind::Int(ty) => Some(Layout::int(ty)),
            TyKind::Float(ty) => Some(Layout::float(ty)),
            TyKind::Unit | TyKind::Never => Some(Layout::EMPTY),
            TyKind::Adt { .. } => self.layouts.get(&ty).copied(),
            TyKind::Param(_) | TyKind::Assoc(_) => None,
            TyKind::Tuple(fields) => {
                let mut layout = Layout::EMPTY;
                for field in &self.types.tuples[fields] {
                    (layout, _) = layout.extend(self.layout(field.ty)?)?;
                }
                layout.pad_to_align()
            }
            TyKind::Array { elem, len } => match self.types.values[len] {
                Value::Int { bits, .. } => self.layout(elem)?.repeat(bits),
                _ => None,
            },
            TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } => {
                Some(if self.is_unsized(pointee) {
                    Layout::WIDE_POINTER
                } else {
                    Layout::POINTER
                })
            }
            TyKind::Fn(_) => Some(Layout::WIDE_POINTER),
            TyKind::Closure(_) => self.layout(self.captures(ty)),
            // One held as a value, `Option[Str]`, is reported where it is written.
            TyKind::Str | TyKind::Slice(_) | TyKind::Dyn(_) => None,
            TyKind::Infer(_) | TyKind::Error => None,
        }
    }

    /// How far apart the values of a type, which has a layout, lie in an array.
    pub fn stride(&self, ty: TyId) -> u64 {
        let layout = self.layout(ty);
        layout
            .expect("an element of a body that runs is laid out")
            .size
    }

    /// The number of values of an array or a slice type, `ty`, that the type states: an
    /// array's, and none for a slice or the bytes of a `Str`, whose number its reference holds.
    pub fn array_len(&self, ty: TyId) -> Option<u64> {
        match self.types[ty] {
            TyKind::Array { len, .. } => {
                let Value::Int { bits, .. } = self.types.values[len] else {
                    unreachable!("an array of a body that runs has a number of values");
                };
                Some(bits)
            }
            TyKind::Slice(_) | TyKind::Str => None,
            _ => unreachable!("only an array, a slice or a `Str` has a number of values"),
        }
    }

    /// Finds what [`fill`](Self::fill) does for every type a body reads the layout of: its
    /// locals', what each reference on the way to a place refers to, what a pointer it reads
    /// points to, which it may move by, and what it measures. One of a local or measured that
    /// is too large to lay out, which no struct holds, is reported at the function, `def`.
    pub(crate) fn prepare(&mut self, mir: &Mir, def: DefId) {
        let errors = self.errors.len();
        let locals = mir.locals.ids().map(|local| mir.locals[local].ty);
        for ty in locals.chain(mir.measured()) {
            self.fill(ty);
            if self.is_concrete(ty) && self.layout(ty).is_none() && !self.has_reported(ty) {
                let is_new = self.errors[errors..].iter().all(
                    |error| !matches!(*error, SemaError::Instance(InstanceError::ValueTooLarge { ty: found, .. }) if found == ty),
                );
                if is_new {
                    let at = self.def_location(def);
                    self.errors
                        .push(SemaError::Instance(InstanceError::ValueTooLarge { ty, at }));
                }
            }
        }
        mir.places(|place| {
            let mut ty = mir.locals[place.local].ty;
            for &step in mir.projection(place) {
                ty = match step {
                    Projection::Deref => {
                        let pointee = self.pointee(ty);
                        self.fill(pointee);
                        pointee
                    }
                    Projection::Field(field) => self.field_ty(ty, field),
                    Projection::VariantField { variant, field } => {
                        self.variant_field_ty(ty, variant, field)
                    }
                    Projection::Index(_) => self.elem(ty),
                    Projection::Range { .. } => {
                        if self.types[ty] != TyKind::Str {
                            let elem = self.elem(ty);
                            self.types.intern(TyKind::Slice(elem));
                        }
                        self.range_ty(ty)
                    }
                };
            }
            if let TyKind::Ptr { pointee, .. } = self.types[ty] {
                self.fill(pointee);
            }
        });
    }

    /// Whether a value of the type, whose fields' types are known, holds the table of a `dyn` or
    /// of a `fn`: itself, and not behind a reference.
    pub(crate) fn holds_table(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Ref { pointee, .. } | TyKind::Ptr { pointee, .. } => {
                matches!(self.types[pointee], TyKind::Dyn(_) | TyKind::Fn(_))
            }
            TyKind::Fn(_) => true,
            TyKind::Adt { .. } => self.field_tys.get(&ty).is_some_and(|fields| {
                self.substituted[index::to_usize(fields.start)..index::to_usize(fields.end)]
                    .iter()
                    .any(|&field| self.holds_table(field))
            }),
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.holds_table(field.ty)),
            TyKind::Array { elem, .. } => self.holds_table(elem),
            TyKind::Closure(_) => self.holds_table(self.captures(ty)),
            _ => false,
        }
    }

    /// What the second word of a pointer to a value of `ty`, a type that states no size, is.
    pub fn second_word(&self, ty: TyId) -> SecondWord {
        match self.types[ty] {
            TyKind::Str => SecondWord::Count(Layout { size: 1, align: 1 }),
            TyKind::Slice(elem) => {
                let layout = self.layout(elem);
                SecondWord::Count(
                    layout.expect("a value of a slice of a body that runs is laid out"),
                )
            }
            TyKind::Dyn(_) | TyKind::Fn(_) => SecondWord::Table,
            _ => unreachable!("a pointer to a value of a size is one word"),
        }
    }

    /// The type of the values of an array or a slice.
    pub fn elem(&self, ty: TyId) -> TyId {
        match self.types[ty] {
            TyKind::Array { elem, .. } | TyKind::Slice(elem) => elem,
            // The body of a range of a text reads a byte of it.
            TyKind::Str => {
                let byte = self.types.get(&TyKind::Int(IntType::U8));
                byte.expect("the check of a program interns it first")
            }
            _ => unreachable!("only an array, a slice or a `Str` is indexed"),
        }
    }

    /// The type of a range of an array, a slice or a `Str`, `ty`, once a place that ranges over
    /// it is interned.
    pub fn range_ty(&self, ty: TyId) -> TyId {
        if self.types[ty] == TyKind::Str {
            return ty;
        }
        let slice = self.types.get(&TyKind::Slice(self.elem(ty)));
        slice.expect("a slice a place ranges over is interned")
    }

    /// Lays out a struct or an enum, `ty`, whose fields' types have layouts, or reports it
    /// too large: a struct's fields lie at their alignment, in the order declared; an enum
    /// is its tag, then each variant's fields so, all from one offset, the tag's end at the
    /// largest alignment of them. One with a field of no layout, as its type is an error,
    /// has none either.
    pub(crate) fn lay_out(&mut self, ty: TyId) {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a struct or an enum is laid out");
        };
        let start = index::from_usize(self.field_offsets.len());
        let layout = match self.defs[def].kind {
            DefKind::Struct => self.lay_out_fields(ty, 0..self.field_count(ty), 0),
            _ => self.lay_out_enum(ty),
        };
        match layout.map(Layout::pad_to_align) {
            Ok(Some(layout)) => {
                self.layouts.insert(ty, layout);
                let end = index::from_usize(self.field_offsets.len());
                self.offsets.insert(ty, start..end);
            }
            Ok(None) | Err(Unlaid::TooLarge) => {
                self.field_offsets.truncate(index::to_usize(start));
                let at = self.def_location(def);
                self.errors
                    .push(SemaError::Instance(InstanceError::TooLarge { at }));
            }
            Err(Unlaid::Reported) => {
                self.assert_reported();
                self.field_offsets.truncate(index::to_usize(start));
            }
        }
    }

    /// Lays out the fields at the positions `fields` of the run of a struct's or an enum's,
    /// `ty`, one after another as a struct's, each at `base` and its offset in the run, its
    /// offset pushed: the struct, not padded at its end.
    fn lay_out_fields(
        &mut self,
        ty: TyId,
        fields: Range<u32>,
        base: u64,
    ) -> Result<Layout, Unlaid> {
        let mut layout = Layout::EMPTY;
        for field in fields {
            let field_ty = self.adt_field_ty(ty, field);
            let Some(of_field) = self.layout(field_ty) else {
                return Err(if self.has_reported(field_ty) {
                    Unlaid::Reported
                } else {
                    Unlaid::TooLarge
                });
            };
            let (extended, offset) = layout.extend(of_field).ok_or(Unlaid::TooLarge)?;
            self.field_offsets.push(base + offset);
            layout = extended;
        }
        Ok(layout)
    }

    /// Whether a type with no layout has none for what is reported: an error, one of no size of its own,
    /// or a struct or an enum with none, each of which reports why. A tuple of them has none as its
    /// fields do, or as it is too large.
    fn has_reported(&self, ty: TyId) -> bool {
        match self.types[ty] {
            TyKind::Error
            | TyKind::Adt { .. }
            | TyKind::Str
            | TyKind::Slice(_)
            | TyKind::Dyn(_) => true,
            TyKind::Tuple(fields) => self.types.tuples[fields]
                .iter()
                .any(|field| self.layout(field.ty).is_none() && self.has_reported(field.ty)),
            TyKind::Array { elem, .. } => self.layout(elem).is_none() && self.has_reported(elem),
            _ => false,
        }
    }

    fn lay_out_enum(&mut self, ty: TyId) -> Result<Layout, Unlaid> {
        let tag = Layout::int(self.tag(ty));
        let variants = self.variants_of(ty).len();
        let runs = |program: &Self, nth: usize| {
            let TyKind::Adt { def, .. } = program.types[ty] else {
                unreachable!("an enum is laid out");
            };
            let all = program
                .adt_fields(def)
                .expect("an enum whose variants are read");
            let fields = &program.variants_of(ty)[nth].fields;
            fields.start - all.start..fields.end - all.start
        };
        // Each payload apart first, for the alignment they share: their offsets are pushed
        // again below, from where the payload starts.
        let start = self.field_offsets.len();
        let mut payload = Layout::EMPTY;
        for nth in 0..variants {
            let of_variant = self.lay_out_fields(ty, runs(self, nth), 0)?;
            payload = Layout {
                size: payload.size.max(of_variant.size),
                align: payload.align.max(of_variant.align),
            };
        }
        self.field_offsets.truncate(start);
        let (layout, base) = tag.extend(payload).ok_or(Unlaid::TooLarge)?;
        for nth in 0..variants {
            self.lay_out_fields(ty, runs(self, nth), base)?;
        }
        Ok(layout)
    }

    /// Whether the struct `def` is marked `@layout(c)`, read from its declaration: a struct
    /// is asked of the structs it holds before their fields are read.
    pub(crate) fn has_c_layout(&self, def: DefId) -> bool {
        let file = self.def_file(def);
        let (ast, text) = (&self.asts[file], self.files[file].text());
        let Node::Struct { attributes, .. } = ast.node(self.defs[def].node) else {
            return false;
        };
        let attributes = ast.list(attributes);
        attributes
            .iter()
            .any(|&attribute| LayoutMarker::read(ast, text, attribute) == LayoutMarker::C)
    }
}

/// Why a struct or an enum has no layout.
enum Unlaid {
    /// A field's type has none, for what is reported where it is.
    Reported,
    /// It is larger than any value may be.
    TooLarge,
}
