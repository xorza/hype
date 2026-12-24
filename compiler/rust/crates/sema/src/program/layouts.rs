//! Where each value lies in memory: the size of a type, and where its parts start.

use core::ops::Range;

use collections::index;
use syntax::{BitWidth, IntType, Node, Signedness};

use crate::mir::{Mir, Projection, Slot};
use crate::program::Program;
use crate::program::def::{DefId, DefKind};
use crate::program::error::SemaError;
use crate::program::error::instance_error::InstanceError;
use crate::program::lang::LangItem;
use crate::program::layout_marker::LayoutMarker;
use crate::program::reported::Reported;
use crate::program::second_word::SecondWord;
use crate::program::ty::{TyId, TyKind};
use crate::value::Value;
use crate::value::layout::Layout;
use crate::value::scalar::{Repr, Scalar};
use crate::value::spare::Spare;
use crate::value::tag::{HiddenTag, Tag};

impl Program {
    /// How a value of a type in a checked body is held.
    pub fn repr(&self, ty: TyId) -> Repr {
        match self.types[ty] {
            TyKind::Bool => Repr::Scalar(Scalar::Bool),
            TyKind::Char => Repr::Scalar(Scalar::Char),
            TyKind::Int(ty) => Repr::Scalar(Scalar::Int(ty)),
            TyKind::Float(ty) => Repr::Scalar(Scalar::Float(ty)),
            TyKind::Unit | TyKind::Never => Repr::Scalar(Scalar::Unit),
            // One that is an address, or 0 for its other variant, as C has a pointer that may be null.
            TyKind::Adt { .. } if self.laid(ty).is_address() => Repr::Scalar(Scalar::Pointer),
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
        let field = index::to_usize(field);
        let of = |nth: usize| {
            let layout = self.layout(fields[nth].ty);
            layout.expect("a tuple of a checked body has its layout")
        };
        let align = of(field).align;
        // Those that lie before it, as a struct's fields do.
        let before = (0..fields.len())
            .map(|nth| (nth, of(nth)))
            .filter(|(nth, other)| other.align > align || (other.align == align && *nth < field));
        Slot {
            offset: before.map(|(_, other)| other.size).sum(),
            ty: fields[field].ty,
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
        self.field_offsets[index::to_usize(self.laid(ty).field_offsets.start + field)]
    }

    fn laid(&self, ty: TyId) -> &Laid {
        let laid = self.laid.get(&ty);
        laid.expect("a type of a body that runs is laid out")
    }

    /// How an enum, `ty`, says which variant it holds.
    pub fn tag(&self, ty: TyId) -> Tag {
        self.laid(ty).tag.expect("an enum has a tag")
    }

    /// The type of the integer a body reads the position of the variant of an enum, `ty`, as.
    pub(crate) fn position_ty(&self, ty: TyId) -> TyId {
        let position = TyKind::Int(self.position(ty));
        let position = self.types.get(&position);
        position.expect("each such type is interned as the check starts")
    }

    /// The integer that numbers the variants of an enum, `ty`: the narrowest of 8, 16 and 32
    /// bits.
    pub fn position(&self, ty: TyId) -> IntType {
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
            TyKind::Adt { .. } => self.laid.get(&ty).map(|laid| laid.layout),
            TyKind::Param(_) | TyKind::Assoc(_) => None,
            TyKind::Tuple(fields) => {
                let mut layout = Layout::EMPTY;
                for field in &self.types.tuples[fields] {
                    layout = layout.join(self.layout(field.ty)?)?;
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

    /// What the values of a type, which has a layout, never are, or `None` where the compiler knows of
    /// nothing such. A closure has none, as one that waits writes over what it captured, nor has a
    /// `Shared`, where another thread may write while a tag is read.
    pub(crate) fn spare(&self, ty: TyId) -> Option<Spare> {
        match self.types[ty] {
            TyKind::Adt { .. } => self.laid(ty).spare,
            TyKind::Tuple(fields) => {
                let count = index::from_usize(self.types.tuples[fields].len());
                let slots = (0..count).map(|field| self.field_slot(ty, field));
                Spare::most(slots.filter_map(|slot| Some(self.spare(slot.ty)?.moved(slot.offset))))
            }
            TyKind::Array { elem, .. } if self.array_len(ty) != Some(0) => self.spare(elem),
            TyKind::Bool | TyKind::Char | TyKind::Int(_) => match self.repr(ty) {
                Repr::Scalar(scalar) => Spare::of(scalar),
                _ => unreachable!("it is one scalar"),
            },
            // The first word of one of two is an address too.
            TyKind::Ref { .. } | TyKind::Ptr { .. } | TyKind::Fn(_) => Some(Spare::of_address()),
            _ => None,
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
    /// is too large to lay out, which no struct holds, is reported at the function, `def`. An error
    /// where a local holds one, as what an impl gives for an associated type may be, so the body
    /// does not run.
    pub(crate) fn prepare(&mut self, mir: &Mir, def: DefId) -> Result<(), Reported> {
        let errors = self.errors.len();
        let locals = mir.locals.ids().map(|local| mir.locals[local].ty);
        for ty in locals.chain(mir.measured()) {
            self.fill(ty);
            if self.types.facts(ty).holds_error || self.is_broken(ty) {
                return Err(Reported(()));
            }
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
        Ok(())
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
    /// too large. An enum is each variant's fields as a struct's, all from its start, and its tag
    /// after the largest of them, or in it where that alone has bytes and never holds a number for
    /// each of the others. One with a field of no layout, as its type is an error, has none either.
    pub(crate) fn lay_out(&mut self, ty: TyId) {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("a struct or an enum is laid out");
        };
        let start = index::from_usize(self.field_offsets.len());
        let layout = match self.defs[def].kind {
            DefKind::Struct if self.has_c_layout(def) => self.lay_out_as_c(ty),
            DefKind::Struct => self.lay_out_fields(ty, 0..self.field_count(ty)),
            _ => self.lay_out_enum(ty),
        };
        let padded = layout.map(|parts| {
            let layout = parts.layout.pad_to_align()?;
            Some(Parts { layout, ..parts })
        });
        match padded {
            Ok(Some(Parts { layout, spare, tag })) => {
                let is_shared = self.lang.get(LangItem::Shared) == Some(def);
                let laid = Laid {
                    layout,
                    field_offsets: start..index::from_usize(self.field_offsets.len()),
                    spare: spare.filter(|_| !is_shared),
                    tag,
                };
                self.laid.insert(ty, laid);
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

    /// Lays out the fields at the positions `fields` of the run of a struct's or an enum's, `ty`,
    /// one after another from the largest alignment to the smallest, those of one in the order
    /// declared, their offsets pushed: the struct, not padded at its end, and what it never is.
    fn lay_out_fields(&mut self, ty: TyId, fields: Range<u32>) -> Result<Parts, Unlaid> {
        let start = self.field_offsets.len();
        let mut layout = Layout::EMPTY;
        for field in fields.clone() {
            let of_field = self.adt_field_layout(ty, field)?;
            layout = layout.join(of_field).ok_or(Unlaid::TooLarge)?;
            // Each is known once all are.
            self.field_offsets.push(0);
        }
        let mut next = 0;
        let mut align = layout.align;
        while align > 0 {
            for (nth, field) in (start..).zip(fields.clone()) {
                let of_field = self.adt_field_layout(ty, field)?;
                if of_field.align == align {
                    self.field_offsets[nth] = next;
                    next += of_field.size;
                }
            }
            align /= 2;
        }
        Ok(Parts {
            layout,
            spare: self.fields_spare(ty, fields, start),
            tag: None,
        })
    }

    /// Lays out the fields of a struct marked `@layout(c)`, `ty`, as `lay_out_fields` does others: each at
    /// the next multiple of its alignment, in the order declared.
    fn lay_out_as_c(&mut self, ty: TyId) -> Result<Parts, Unlaid> {
        let start = self.field_offsets.len();
        let fields = 0..self.field_count(ty);
        let mut layout = Layout::EMPTY;
        for field in fields.clone() {
            let of_field = self.adt_field_layout(ty, field)?;
            let (extended, offset) = layout.extend(of_field).ok_or(Unlaid::TooLarge)?;
            self.field_offsets.push(offset);
            layout = extended;
        }
        Ok(Parts {
            layout,
            spare: self.fields_spare(ty, fields, start),
            tag: None,
        })
    }

    fn adt_field_layout(&self, ty: TyId, field: u32) -> Result<Layout, Unlaid> {
        let field_ty = self.adt_field_ty(ty, field);
        self.layout(field_ty).ok_or_else(|| {
            if self.has_reported(field_ty) {
                Unlaid::Reported
            } else {
                Unlaid::TooLarge
            }
        })
    }

    /// What a value with the fields at the positions `fields` never is, whose offsets were pushed from
    /// `start` on.
    fn fields_spare(&self, ty: TyId, fields: Range<u32>, start: usize) -> Option<Spare> {
        let offsets = &self.field_offsets[start..];
        let spares = fields.zip(offsets).filter_map(|(field, &offset)| {
            let spare = self.spare(self.adt_field_ty(ty, field))?;
            Some(spare.moved(offset))
        });
        Spare::most(spares)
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

    fn lay_out_enum(&mut self, ty: TyId) -> Result<Parts, Unlaid> {
        let variant_count = index::from_usize(self.variants_of(ty).len());
        let mut payload = Layout::EMPTY;
        let mut with_bytes = 0_u32;
        let mut hidden = None;
        for variant in 0..variant_count {
            let own = self.lay_out_fields(ty, self.own_fields(ty, variant))?;
            payload = Layout {
                size: payload.size.max(own.layout.size),
                align: payload.align.max(own.layout.align),
            };
            if own.layout.size > 0 {
                with_bytes += 1;
                hidden = own.spare.map(|spare| HiddenTag {
                    spare,
                    holder: variant,
                    variant_count,
                });
            }
        }
        let others = u64::from(variant_count.saturating_sub(1));
        if let Some(tag) = hidden
            && with_bytes == 1
            && (1..=tag.spare.count).contains(&others)
        {
            return Ok(Parts {
                layout: payload,
                spare: tag.spare.past(others),
                tag: Some(Tag::Hidden(tag)),
            });
        }
        let position = self.position(ty);
        let (layout, offset) = payload
            .extend(Layout::int(position))
            .ok_or(Unlaid::TooLarge)?;
        let spare = Spare::of_position(Scalar::Int(position), u64::from(variant_count));
        Ok(Parts {
            layout,
            spare: spare.map(|spare| spare.moved(offset)),
            tag: Some(Tag::Stated {
                ty: position,
                offset,
            }),
        })
    }

    /// The fields of a variant of an enum, `ty`, by their positions in the run of all of its.
    fn own_fields(&self, ty: TyId, variant: u32) -> Range<u32> {
        let TyKind::Adt { def, .. } = self.types[ty] else {
            unreachable!("an enum is laid out");
        };
        let all = self.adt_fields(def);
        let all = all.expect("an enum whose variants are read");
        let fields = &self.variants_of(ty)[index::to_usize(variant)].fields;
        fields.start - all.start..fields.end - all.start
    }

    /// Whether a value of a type is a pointer as C has one: a raw pointer of one word, or an
    /// `Option` of one, whose `None` is C's null.
    pub(crate) fn is_c_pointer(&self, ty: TyId) -> bool {
        let pointer = self.option_inner(ty).unwrap_or(ty);
        matches!(self.types[pointer], TyKind::Ptr { pointee, .. } if !self.is_unsized(pointee))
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

/// How a struct or an enum lies in memory.
#[derive(Debug)]
pub(crate) struct Laid {
    layout: Layout,
    /// Where each field starts, a run of [`Program::field_offsets`] in the order of the fields'
    /// run.
    field_offsets: Range<u32>,
    /// What a value of it never is.
    spare: Option<Spare>,
    /// An enum's.
    tag: Option<Tag>,
}

impl Laid {
    /// Whether an enum is one address, a number of which is its other variant.
    fn is_address(&self) -> bool {
        matches!(self.tag, Some(Tag::Hidden(tag)) if tag.spare.scalar == Scalar::Pointer)
            && self.layout == Layout::POINTER
    }
}

/// What a struct or an enum is found to be, its fields' offsets apart.
struct Parts {
    layout: Layout,
    spare: Option<Spare>,
    tag: Option<Tag>,
}

/// Why a struct or an enum has no layout.
enum Unlaid {
    /// A field's type has none, for what is reported where it is.
    Reported,
    /// It is larger than any value may be.
    TooLarge,
}
