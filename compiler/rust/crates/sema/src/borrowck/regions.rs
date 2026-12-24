use alloc::vec;
use alloc::vec::Vec;
use core::mem;

use collections::{BitSet, Id, index};
use syntax::Mutability;

use crate::mir::{
    Block, BlockId, Local, LocalId, Mir, Operand, Place, Point, Projection, Rvalue, Statement,
    Terminator,
};
use crate::program::Program;
use crate::program::adt_region::Variance;
use crate::program::assoc_regions::OfRegion;
use crate::program::ty::{TyId, TyKind};

/// What a region holds: a point of the body, or the end of one of the signature's regions,
/// where what outlives it lives on after the call.
pub(crate) struct Element;

/// A set of points of one body, where a reference is used: one a reference in a local's
/// type, one a loan, as RFC 2094's regions
/// ([RFC 2094](https://rust-lang.github.io/rfcs/2094-nll.html)).
pub(crate) struct Region;

pub(crate) type RegionId = Id<Region>;

/// The points of a body, numbered block after block: each block's statements, then its end.
#[derive(Debug)]
pub(crate) struct Points {
    /// The number of each block's first point, by the block's index, then how many there are.
    starts: Vec<u32>,
}

/// The regions of one body: that of the program's constant data, those of each local's type, the
/// result's and the parameters' first, which are the signature's, then one each loan, and those of what a call's generic
/// arguments are. A type has them in the order of [`Program::region_variances`].
#[derive(Debug)]
pub(crate) struct Regions {
    /// The first region of each local's type, by the local's index, then how many the locals
    /// have.
    local_starts: Vec<u32>,
    /// How many outlive the body, the first of all: the constant data's, and those of the
    /// result's and the parameters' types. Each holds every point and its own end.
    universal_count: u32,
    /// The locals', the loans' and the calls'.
    count: u32,
    /// The regions of the places read, each one's a run: the locals' first, each at its own
    /// position.
    lists: Vec<RegionId>,
    /// What each region of the part being read is of.
    found: Vec<OfRegion<u32>>,
    pub(crate) constraints: Vec<Outlives>,
    /// What each region holds, once [`solve`](Self::solve) has found it.
    pub(crate) values: Vec<BitSet<Element>>,
}

/// A region that lives at least as long as another, where a value of one goes to a place of
/// the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Outlives {
    pub(crate) long: RegionId,
    pub(crate) short: RegionId,
    /// What gives the value to the place.
    pub(crate) at: Point,
}

/// The regions of the type of a place, in their order: a run of [`Regions`]' `lists`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlaceRegions {
    start: u32,
    len: u32,
}

impl Points {
    pub(crate) fn new(mir: &Mir) -> Self {
        let mut starts = Vec::with_capacity(index::to_usize(mir.blocks.len()) + 1);
        let mut count = 0;
        for block in &mir.blocks {
            starts.push(count);
            count += block.statements.end - block.statements.start + 1;
        }
        starts.push(count);
        Self { starts }
    }

    pub(crate) fn count(&self) -> u32 {
        *self.starts.last().expect("it ends with the count")
    }

    pub(crate) fn index(&self, at: Point) -> u32 {
        let start = self.starts[index::to_usize(at.block.index())];
        debug_assert!(start + at.statement < self.starts[index::to_usize(at.block.index()) + 1]);
        start + at.statement
    }

    pub(crate) fn element(&self, at: Point) -> Id<Element> {
        Id::new(self.index(at))
    }

    /// The element of the end of one of the signature's regions.
    pub(crate) fn end(&self, region: RegionId) -> Id<Element> {
        Id::new(self.count() + region.index())
    }
}

impl PlaceRegions {
    pub(crate) const fn len(self) -> u32 {
        self.len
    }

    /// Those from the one at `start` on, `len` of them.
    pub(crate) fn run(self, start: u32, len: u32) -> Self {
        assert!(start + len <= self.len, "regions of the type");
        Self {
            start: self.start + start,
            len,
        }
    }

    /// A reference's own.
    pub(crate) fn first(self) -> Self {
        self.run(0, 1)
    }

    /// Those of what a reference refers to, after its own.
    pub(crate) fn inner(self) -> Self {
        self.run(1, self.len - 1)
    }
}

impl Regions {
    /// The region of the program's constant data, which outlives every other.
    pub(crate) const CONSTANT: RegionId = RegionId::new(0);

    /// The regions of the locals' types, with no constraint.
    pub(crate) fn new(program: &Program, mir: &Mir) -> Self {
        let mut local_starts = Vec::with_capacity(index::to_usize(mir.locals.len()) + 1);
        let mut count = Self::CONSTANT.index() + 1;
        for local in &mir.locals {
            local_starts.push(count);
            count += program.region_count(local.ty);
        }
        local_starts.push(count);
        let universal_count = local_starts[index::to_usize(mir.param_count) + 1];
        Self {
            local_starts,
            universal_count,
            count,
            constraints: Vec::new(),
            found: Vec::new(),
            lists: (0..count).map(RegionId::new).collect(),
            values: Vec::new(),
        }
    }

    pub(crate) const fn universal_count(&self) -> u32 {
        self.universal_count
    }

    /// A region of its own, for a loan or a generic argument of a call.
    pub(crate) fn add(&mut self) -> RegionId {
        debug_assert!(
            self.values.is_empty(),
            "the regions are solved once all are added"
        );
        self.count += 1;
        RegionId::new(self.count - 1)
    }

    pub(crate) fn of_local(&self, local: LocalId) -> PlaceRegions {
        let slot = index::to_usize(local.index());
        let start = self.local_starts[slot];
        PlaceRegions {
            start,
            len: self.local_starts[slot + 1] - start,
        }
    }

    pub(crate) fn nth(&self, regions: PlaceRegions, nth: u32) -> RegionId {
        assert!(nth < regions.len, "a region of the type");
        self.lists[index::to_usize(regions.start + nth)]
    }

    pub(crate) fn iter(&self, regions: PlaceRegions) -> impl Iterator<Item = RegionId> + '_ {
        let start = index::to_usize(regions.start);
        self.lists[start..start + index::to_usize(regions.len)]
            .iter()
            .copied()
    }

    /// The type of a part of a value of the type `ty`, whose regions are `regions`, and the
    /// part's regions, which are among them, or the constant data's. Those that one of the part's
    /// is of are one, `at` which the part is read or written.
    pub(crate) fn part(
        &mut self,
        program: &Program,
        ty: TyId,
        regions: PlaceRegions,
        step: Projection,
        at: Point,
    ) -> (TyId, PlaceRegions) {
        // A value an array is made of, at its position.
        if let (TyKind::Array { elem, .. }, Projection::Field(_)) = (program.types[ty], step) {
            return (elem, regions);
        }
        let part = Projection::ty_of(program, ty, &[step]);
        let position = match step {
            Projection::Field(field) => field,
            Projection::VariantField { variant, field } => {
                program.variant_field_index(ty, variant, field)
            }
            // A value of an array, and a slice of it, has the array's.
            Projection::Index(_) | Projection::Range { .. } => return (part, regions),
            Projection::Deref => unreachable!("what a reference refers to is no part of it"),
        };
        let captured = match program.types[ty] {
            TyKind::Closure(_) => program.captures(ty),
            _ => ty,
        };
        let start = index::from_usize(self.lists.len());
        let mut found = mem::take(&mut self.found);
        found.clear();
        program.field_regions(captured, position, part, &mut found);
        for of in &found {
            let region = of
                .region
                .map_or(Self::CONSTANT, |nth| self.nth(regions, nth));
            let slot = index::to_usize(start + of.position);
            if let Some(&first) = self.lists.get(slot) {
                self.outlives(first, region, at);
                self.outlives(region, first, at);
            } else {
                debug_assert_eq!(slot, self.lists.len());
                self.lists.push(region);
            }
        }
        self.found = found;
        let len = index::from_usize(self.lists.len()) - start;
        debug_assert_eq!(len, program.region_count(part));
        (part, PlaceRegions { start, len })
    }

    /// The local a region of a local's type is of.
    pub(crate) fn local_of(&self, region: RegionId) -> LocalId {
        let after = self
            .local_starts
            .partition_point(|&start| start <= region.index());
        debug_assert!(after < self.local_starts.len(), "a region of a local");
        LocalId::new(index::from_usize(after - 1))
    }

    /// The type of a place and its regions. Each reference the place is reached through goes
    /// to `derefs`, with its region and whether it is a `&mut`, the outermost first.
    pub(crate) fn place(
        &mut self,
        program: &Program,
        mir: &Mir,
        place: Place,
        derefs: &mut Vec<(RegionId, Mutability)>,
        at: Point,
    ) -> (TyId, PlaceRegions) {
        let mut ty = mir.locals[place.local].ty;
        let mut regions = self.of_local(place.local);
        for &step in mir.projection(place) {
            match step {
                Projection::Field(_)
                | Projection::VariantField { .. }
                | Projection::Index(_)
                | Projection::Range { .. } => {
                    (ty, regions) = self.part(program, ty, regions, step, at);
                }
                Projection::Deref => match program.types[ty] {
                    TyKind::Ref {
                        mutability,
                        pointee,
                    } => {
                        derefs.push((self.nth(regions, 0), mutability));
                        regions = regions.inner();
                        ty = pointee;
                    }
                    // A pointer has no region of its own, and what is reached through it is
                    // lent for as long as the code that does so says: no reference before
                    // it bounds the loan, as rustc's supporting prefixes end at a raw
                    // pointer's deref.
                    TyKind::Ptr { pointee, .. } => {
                        derefs.clear();
                        ty = pointee;
                    }
                    _ => unreachable!("only a reference and a pointer are read through"),
                },
            }
        }
        (ty, regions)
    }

    pub(crate) fn outlives(&mut self, long: RegionId, short: RegionId, at: Point) {
        if long != short && long != Self::CONSTANT {
            self.constraints.push(Outlives { long, short, at });
        }
    }

    /// A region of a value, `long`, goes to that of its place, `short`, as `variance` has it.
    pub(crate) fn relate_one(
        &mut self,
        long: RegionId,
        short: RegionId,
        variance: Variance,
        at: Point,
    ) {
        self.outlives(long, short, at);
        if variance == Variance::Invariant {
            self.outlives(short, long, at);
        }
    }

    /// A value of the type `ty`, with the regions `value`, goes to a place of the type with
    /// the regions `place`, as a subtype under `outer`.
    pub(crate) fn relate(
        &mut self,
        program: &Program,
        ty: TyId,
        value: PlaceRegions,
        place: PlaceRegions,
        outer: Variance,
        at: Point,
    ) {
        let mut nth = 0;
        program.region_variances(ty, outer, &mut |variance| {
            self.relate_one(self.nth(value, nth), self.nth(place, nth), variance, at);
            nth += 1;
        });
        debug_assert_eq!(nth, value.len);
        debug_assert_eq!(nth, place.len);
    }

    /// Finds what each region holds: one that outlives the body every point and its own end, a local's
    /// the points where the local is live, and each also what every region it outlives holds.
    pub(crate) fn solve(&mut self, mir: &Mir, destroying: &BitSet<Block>, points: &Points) {
        debug_assert!(self.values.is_empty());
        let element_count = points.count() + self.universal_count;
        self.values = vec![BitSet::new(element_count); index::to_usize(self.count)];
        for (nth, value) in (0..self.universal_count).zip(&mut self.values) {
            for point in 0..points.count() {
                value.insert(Id::new(point));
            }
            value.insert(points.end(RegionId::new(nth)));
        }
        self.add_liveness(mir, destroying, points);

        // Each region's value goes to every region that outlives it, until none grows. A
        // region is queued again only when its value grew, which it does at most once an
        // element.
        let region_count = index::to_usize(self.count);
        let mut by_short: Vec<u32> = (0..index::from_usize(self.constraints.len())).collect();
        by_short.sort_unstable_by_key(|&nth| self.constraints[index::to_usize(nth)].short);
        let mut starts = vec![0_u32; region_count + 1];
        for constraint in &self.constraints {
            starts[index::to_usize(constraint.short.index()) + 1] += 1;
        }
        for slot in 1..=region_count {
            starts[slot] += starts[slot - 1];
        }
        let mut queue: Vec<RegionId> = (0..self.count).map(RegionId::new).collect();
        let mut is_queued = vec![true; region_count];
        let mut short_value = BitSet::new(element_count);
        while let Some(short) = queue.pop() {
            let slot = index::to_usize(short.index());
            is_queued[slot] = false;
            short_value.clone_from(&self.values[slot]);
            let run = index::to_usize(starts[slot])..index::to_usize(starts[slot + 1]);
            for &nth in &by_short[run] {
                let long = self.constraints[index::to_usize(nth)].long;
                let long_slot = index::to_usize(long.index());
                if self.values[long_slot].union(&short_value)
                    && !mem::replace(&mut is_queued[long_slot], true)
                {
                    queue.push(long);
                }
            }
        }
    }

    /// Adds to the regions of each local's type the points where the local is live: where
    /// what it holds is used later, with no assignment of the whole local before. A drop uses
    /// its local where its block is one of `destroying`.
    fn add_liveness(&mut self, mir: &Mir, destroying: &BitSet<Block>, points: &Points) {
        let local_count = mir.locals.len();
        let block_count = index::to_usize(mir.blocks.len());
        let mut entry: Vec<BitSet<Local>> = vec![BitSet::new(local_count); block_count];
        let mut state = BitSet::new(local_count);
        // Each round but the last adds a local to some block's set, and a block's set holds
        // each local once.
        let round_count = block_count * index::to_usize(local_count) + 1;
        let mut is_done = false;
        for _ in 0..=round_count {
            let mut is_changed = false;
            for block in (0..mir.blocks.len()).rev().map(BlockId::new) {
                Self::live_out(mir, block, &entry, &mut state);
                for at in Self::points_back(mir, block) {
                    Self::transfer(mir, at, destroying, &mut state);
                }
                is_changed |= entry[index::to_usize(block.index())].union(&state);
            }
            if !is_changed {
                is_done = true;
                break;
            }
        }
        assert!(
            is_done,
            "each round but the last adds a local to a block's set"
        );

        for block in mir.blocks.ids() {
            Self::live_out(mir, block, &entry, &mut state);
            for at in Self::points_back(mir, block) {
                Self::transfer(mir, at, destroying, &mut state);
                let element = points.element(at);
                for local in state.iter() {
                    if local.index() <= mir.param_count {
                        continue;
                    }
                    // A local's regions are listed at their own positions.
                    let PlaceRegions { start, len } = self.of_local(local);
                    for region in start..start + len {
                        self.values[index::to_usize(region)].insert(element);
                    }
                }
            }
        }
    }

    /// A block's end, then its statements, the last first.
    fn points_back(mir: &Mir, block: BlockId) -> impl Iterator<Item = Point> + use<> {
        let run = &mir.blocks[block].statements;
        (0..=run.end - run.start)
            .rev()
            .map(move |statement| Point { block, statement })
    }

    /// The locals live where a block's end leaves it: those live where a block after it starts.
    fn live_out(mir: &Mir, block: BlockId, entry: &[BitSet<Local>], state: &mut BitSet<Local>) {
        state.clear();
        mir.successors(block, |next| {
            state.union(&entry[index::to_usize(next.index())]);
        });
    }

    /// The locals live before a point, from those live after it: a drop uses its local where
    /// its block is one of `destroying`.
    fn transfer(mir: &Mir, at: Point, destroying: &BitSet<Block>, state: &mut BitSet<Local>) {
        // A place assigned whole gives its local a value; one assigned through a reference
        // uses the local that holds the reference.
        let write = |state: &mut BitSet<Local>, place: Place| {
            let projection = mir.projection(place);
            if projection.is_empty() {
                state.remove(place.local);
            } else if projection.contains(&Projection::Deref) {
                state.insert(place.local);
            }
        };
        // A place reads the positions of its indexes.
        let indexes = |state: &mut BitSet<Local>, place: Place| {
            for local in mir.index_locals(place) {
                state.insert(local);
            }
        };
        let read = |state: &mut BitSet<Local>, operand: Operand| {
            if let Operand::Copy(place) | Operand::Move(place) = operand {
                state.insert(place.local);
                indexes(state, place);
            }
        };
        if let Some(&statement) = mir.statements(at.block).get(index::to_usize(at.statement)) {
            match statement {
                Statement::Assign(place, value) => {
                    write(state, place);
                    indexes(state, place);
                    match value {
                        Rvalue::Use(operand)
                        | Rvalue::Unary { operand, .. }
                        | Rvalue::Convert { operand, .. }
                        | Rvalue::Unsize(operand)
                        | Rvalue::Pointer(operand)
                        | Rvalue::Cast(operand)
                        | Rvalue::Address(operand)
                        | Rvalue::FromAddress(operand)
                        | Rvalue::MeasureOf {
                            pointer: operand, ..
                        }
                        | Rvalue::Repeat { value: operand, .. }
                        | Rvalue::Erase { operand, .. } => {
                            read(state, operand);
                        }
                        Rvalue::MulAdd(floats) => {
                            for float in floats {
                                read(state, float);
                            }
                        }
                        Rvalue::Binary { lhs, rhs, .. }
                        | Rvalue::Offset {
                            pointer: lhs,
                            count: rhs,
                            ..
                        }
                        | Rvalue::Parts {
                            pointer: lhs,
                            len: rhs,
                        }
                        | Rvalue::Distance {
                            pointer: lhs,
                            origin: rhs,
                        } => {
                            read(state, lhs);
                            read(state, rhs);
                        }
                        Rvalue::Measure { .. } | Rvalue::Lend(_) | Rvalue::LendConstant { .. } => {}
                        Rvalue::Ref { place, .. }
                        | Rvalue::Own { place, .. }
                        | Rvalue::Discriminant(place)
                        | Rvalue::Len(place) => {
                            state.insert(place.local);
                            indexes(state, place);
                        }
                        Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
                            for &operand in mir.operands(fields) {
                                read(state, operand);
                            }
                        }
                    }
                }
                Statement::StorageLive(local) | Statement::StorageDead(local) => {
                    state.remove(local);
                }
                // Ends what the local holds, as a drop does, and reads nothing.
                Statement::Deinit(_) => {}
            }
            return;
        }
        match mir.blocks[at.block].terminator {
            Terminator::Switch { value, .. } | Terminator::Assert { cond: value, .. } => {
                read(state, value);
            }
            Terminator::Call { args, dest, .. } => {
                write(state, dest);
                indexes(state, dest);
                for &operand in mir.operands(args) {
                    read(state, operand);
                }
            }
            Terminator::Return => state.insert(Mir::RESULT),
            Terminator::Drop { place, .. } if destroying.contains(at.block) => {
                state.insert(place.local);
            }
            Terminator::Goto(_) | Terminator::Drop { .. } => {}
        }
    }
}
