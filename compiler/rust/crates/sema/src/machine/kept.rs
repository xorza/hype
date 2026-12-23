//! What a result refers to, as comptime keeps it.

use alloc::vec;
use alloc::vec::Vec;

use collections::{IndexMap, index};
use syntax::{IntType, Mutability};

use crate::machine::memory::{Memory, Pointer};
use crate::machine::{BlockData, Machine, Unkept};
use crate::mir::Slot;
use crate::program::Program;
use crate::program::comptime_value::{Constant, GlobalId, GlobalLink, LinkTarget};

use crate::program::ty::{TyId, TyKind};
use crate::value::scalar::{Repr, Scalar};
use crate::value::undefined::Undefined;

/// The result of a run and each block of the heap that it refers to, through however many others: as
/// much of one as the references to it say.
#[derive(Debug)]
pub(super) struct Kept<'a> {
    memory: &'a Memory,
    /// What each of the memory's data is in the program.
    held: &'a [Option<LinkTarget>],
    program: &'a Program,
    /// The result, and then the blocks as they were found.
    parts: Vec<Part>,
    /// The position of each block in `parts`, by its start.
    places: IndexMap<Pointer, u32>,
    /// The positions of the blocks, each after those it refers to: the order they become the
    /// program's globals in.
    order: Vec<u32>,
    /// Where each of `parts` stands in `order`. The result, the first, stands nowhere.
    nths: Vec<u32>,
}

/// What is kept of one allocation, from its start on.
#[derive(Debug)]
struct Part {
    start: Pointer,
    size: u64,
    /// The references that the result reaches in it, each at its offset.
    links: Vec<(u64, Pointer)>,
}

/// `count` values of the type `ty`, one after another from `at` on, in the part at the position `of`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Reached {
    of: u32,
    at: Pointer,
    ty: TyId,
    count: u64,
}

impl<'a> Kept<'a> {
    /// The widest alignment of a value.
    const ALIGN_MAX: u64 = 8;

    /// Finds what the value of the type `ty` at `at` refers to.
    pub(super) fn new(
        memory: &'a Memory,
        held: &'a [Option<LinkTarget>],
        program: &'a Program,
        at: Pointer,
        ty: TyId,
    ) -> Result<Self, Unkept> {
        let mut kept = Self {
            memory,
            held,
            program,
            parts: vec![Part {
                start: at.start(),
                size: Machine::size(program, ty),
                links: Vec::new(),
            }],
            places: IndexMap::new(),
            order: Vec::new(),
            nths: Vec::new(),
        };
        let mut seen = IndexMap::new();
        let mut open = vec![Reached {
            of: 0,
            at,
            ty,
            count: 1,
        }];
        while let Some(reached) = open.pop() {
            if let Some(next) = kept.reach(reached, &mut open)?
                && seen.insert(next, ()).is_none()
            {
                open.push(next);
            }
        }
        // Two references to one place find what it refers to twice.
        for part in &mut kept.parts {
            part.links.sort_unstable_by_key(|&(at, _)| at);
            part.links.dedup();
        }
        kept.put_in_order()?;
        Ok(kept)
    }

    /// The result.
    pub(super) fn value(&self) -> Result<Constant, Unkept> {
        self.constant(&self.parts[0])
    }

    /// The blocks, in their order.
    pub(super) fn blocks(&self) -> Result<Vec<BlockData>, Unkept> {
        let blocks = self.order.iter().map(|&place| {
            let part = &self.parts[index::to_usize(place)];
            let align = self.memory.align(part.start);
            if align > Self::ALIGN_MAX {
                return Err(Unkept::Reference);
            }
            let mut data = self.constant(part)?;
            let whole = part.size.next_multiple_of(align);
            let whole = usize::try_from(whole).expect("no more than the heap holds");
            data.bytes.resize(whole, 0);
            Ok(BlockData { align, data })
        });
        blocks.collect()
    }

    /// Looks for the references in `reached`: puts the values inside them in `open`, and gives what
    /// one refers to in a block of the heap.
    fn reach(
        &mut self,
        reached: Reached,
        open: &mut Vec<Reached>,
    ) -> Result<Option<Reached>, Unkept> {
        let program = self.program;
        let memory = self.memory;
        let Reached { of, at, ty, count } = reached;
        let size = Machine::size(program, ty);
        // Values of no size refer to nothing, and there may be any number of them.
        if size == 0 {
            return Ok(None);
        }
        let part = |slot: Slot| Reached {
            at: at.moved(slot.offset),
            ty: slot.ty,
            ..reached
        };
        let (mutability, pointee) = match program.types[ty] {
            TyKind::Array { elem, .. } => {
                let len = program
                    .array_len(ty)
                    .expect("a type of a run states a length");
                open.push(Reached {
                    ty: elem,
                    count: len * count,
                    ..reached
                });
                return Ok(None);
            }
            TyKind::Adt { .. }
            | TyKind::Tuple(_)
            | TyKind::Closure(_)
            | TyKind::Ref { .. }
            | TyKind::Ptr { .. }
                if count != 1 =>
            {
                open.extend((0..count).map(|nth| Reached {
                    at: at.moved(size * nth),
                    count: 1,
                    ..reached
                }));
                return Ok(None);
            }
            TyKind::Adt { .. } if program.is_enum(ty) => {
                let tag = Scalar::Int(program.tag(ty));
                let variant = memory.read(at, tag.size())?;
                let variant = u32::try_from(variant).expect("a tag is of 32 bits at most");
                let variants = program.variants_of(ty);
                let fields = variants.get(index::to_usize(variant));
                let fields = &fields.ok_or(Undefined::Invalid)?.fields;
                open.extend(
                    (0..fields.end - fields.start)
                        .map(|field| part(program.variant_field_slot(ty, variant, field))),
                );
                return Ok(None);
            }
            TyKind::Adt { .. } | TyKind::Tuple(_) | TyKind::Closure(_) => {
                let fields = 0..program.field_count(ty);
                open.extend(fields.map(|field| part(program.field_slot(ty, field))));
                return Ok(None);
            }
            TyKind::Ref {
                mutability,
                pointee,
            } => (Some(mutability), pointee),
            TyKind::Ptr { pointee, .. } => (None, pointee),
            TyKind::Fn(_) => return Err(Unkept::Reference),
            _ => return Ok(None),
        };
        let (elem, count) = match program.types[pointee] {
            TyKind::Dyn(_) | TyKind::Fn(_) => return Err(Unkept::Reference),
            TyKind::Str | TyKind::Slice(_) => {
                let len = at.moved(Repr::PAIR_SECOND);
                let len = memory.read(len, Scalar::Int(IntType::Usize).size())?;
                (program.elem(pointee), len)
            }
            _ => (pointee, 1),
        };
        let to = memory.read_pointer(at)?;
        if to.is_number() {
            return Ok(None);
        }
        self.parts[index::to_usize(of)].links.push((at.offset, to));
        if memory.data_at(to)?.is_some() {
            return Ok(None);
        }
        if mutability != Some(Mutability::Shared) {
            return Err(Unkept::Held);
        }
        // More than a `u64` holds is past the block's end as well.
        let size = Machine::size(program, elem).saturating_mul(count);
        memory.check(to, size)?;
        let of = self.place(to.start());
        let block = &mut self.parts[index::to_usize(of)];
        block.size = block.size.max(to.offset + size);
        Ok(Some(Reached {
            of,
            at: to,
            ty: elem,
            count,
        }))
    }

    /// The position of the block that starts at `start`, which is kept from here on.
    fn place(&mut self, start: Pointer) -> u32 {
        if let Some(&place) = self.places.get(&start) {
            return place;
        }
        let place = index::from_usize(self.parts.len());
        self.parts.push(Part {
            start,
            size: 0,
            links: Vec::new(),
        });
        self.places.insert(start, place);
        place
    }

    /// Puts every block after those it refers to. Two that refer to each other are made by `unsafe`
    /// code alone, and are no data.
    fn put_in_order(&mut self) -> Result<(), Unkept> {
        #[derive(Debug, Clone, Copy)]
        enum State {
            New,
            Open,
            Done,
        }
        self.nths = vec![0; self.parts.len()];
        let mut states = vec![State::New; self.parts.len()];
        // Each with the next of its links to follow.
        let mut open = vec![(0, 0)];
        while let Some(&mut (place, ref mut link)) = open.last_mut() {
            let at = index::to_usize(place);
            states[at] = State::Open;
            let Some(&(_, to)) = self.parts[at].links.get(*link) else {
                states[at] = State::Done;
                open.pop();
                if place != 0 {
                    self.nths[at] = index::from_usize(self.order.len());
                    self.order.push(place);
                }
                continue;
            };
            *link += 1;
            let Some(&to) = self.places.get(&to.start()) else {
                continue;
            };
            match states[index::to_usize(to)] {
                State::New => open.push((to, 0)),
                State::Open => return Err(Unkept::Reference),
                State::Done => {}
            }
        }
        Ok(())
    }

    /// A part as data, whose references are to what the program has as data and to its next globals.
    fn constant(&self, part: &Part) -> Result<Constant, Unkept> {
        let links = part.links.iter().map(|&(at, to)| {
            let target = if let Some(nth) = self.memory.data_at(to)? {
                self.held[nth].ok_or(Unkept::Reference)?
            } else {
                let place = self.places.get(&to.start()).expect("it was reached");
                let nth = self.nths[index::to_usize(*place)];
                LinkTarget::Global(GlobalId::new(self.program.globals.len() + nth))
            };
            Ok(GlobalLink {
                at,
                target,
                offset: to.offset,
            })
        });
        Ok(Constant {
            links: links.collect::<Result<_, Unkept>>()?,
            bytes: self.memory.copied_out(part.start, part.size)?,
        })
    }
}
