use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use collections::{BitSet, SparseMap, SparseMaps, index};

use crate::borrowck::regions::{Points, Regions};
use crate::mir::{
    Block, BlockId, Local, LocalId, Mir, Operand, Place, Point, Projection, Rvalue, Statement,
    Terminator,
};

/// The points where each local is live whose regions hold them: where what it holds is used later,
/// with no assignment of the whole local before. A drop uses its local where its block is one of
/// `destroying`.
#[derive(Debug)]
pub(crate) struct Liveness<'a> {
    mir: &'a Mir,
    destroying: &'a BitSet<Block>,
    regions: &'a Regions,
    /// The locals live before the point the walk is at, which goes from a body's end to its start.
    state: SparseMap<Local, ()>,
    /// The number of the point the walk is at, or came from last: where the run starts that it is in.
    start: u32,
    /// One past the last point of the run each local live is in.
    ends: Vec<u32>,
    /// The runs that end the walk has seen the start of.
    found: Vec<(LocalId, Range<u32>)>,
}

/// The runs of points where each local is live, in their order.
#[derive(Debug)]
pub(crate) struct LiveRuns {
    runs: Vec<Range<u32>>,
    /// Where the runs of each local start, by the local's index, then how many there are.
    starts: Vec<u32>,
}

impl LiveRuns {
    pub(crate) fn of(&self, local: LocalId) -> &[Range<u32>] {
        let slot = index::to_usize(local.index());
        &self.runs[index::to_usize(self.starts[slot])..index::to_usize(self.starts[slot + 1])]
    }
}

impl<'a> Liveness<'a> {
    pub(crate) fn run(
        mir: &'a Mir,
        destroying: &'a BitSet<Block>,
        points: &Points,
        regions: &'a Regions,
    ) -> LiveRuns {
        let local_count = mir.locals.len();
        let mut liveness = Self {
            mir,
            destroying,
            regions,
            state: SparseMap::new(local_count),
            start: 0,
            ends: vec![0; index::to_usize(local_count)],
            found: Vec::new(),
        };
        // The locals live where each block starts.
        let mut entry = SparseMaps::new(mir.blocks.len(), local_count);
        let continued = mir.continued();
        let mut next_live = SparseMap::new(local_count);
        // Each round but the last adds a local to some block's set, and a block's set holds
        // each local once. What the last one finds is right, as no set changes under it.
        let round_count = index::to_usize(mir.blocks.len()) * index::to_usize(local_count) + 1;
        let mut is_done = false;
        for _ in 0..=round_count {
            let mut is_changed = false;
            liveness.found.clear();
            liveness.start = points.count();
            for block in (0..mir.blocks.len()).rev().map(BlockId::new) {
                liveness.start_after(block, &continued, &entry, &mut next_live);
                for at in Self::points_back(mir, block) {
                    liveness.start = points.index(at);
                    liveness.pass(at);
                }
                // The block before a continued one is next, and nothing else asks for its set. Any
                // other only grows, so one as long is the same.
                if !continued.contains(block)
                    && liveness.state.len() != entry.entries(block.index()).len()
                {
                    is_changed = true;
                    entry.set(block.index(), &liveness.state);
                }
            }
            liveness.end_runs(|_| false);
            if !is_changed {
                is_done = true;
                break;
            }
        }
        assert!(
            is_done,
            "each round but the last adds a local to a block's set"
        );
        liveness.into_runs()
    }

    /// Goes to a block's end from the start of the one after it: live there is what is live where a
    /// block starts that it leads to. `next_live` is of no use after.
    fn start_after(
        &mut self,
        block: BlockId,
        continued: &BitSet<Block>,
        entry: &SparseMaps<Local, ()>,
        next_live: &mut SparseMap<Local, ()>,
    ) {
        let mir = self.mir;
        let next = block.index() + 1;
        // What is live where a continued block starts is live here, and is no one's list.
        if next == mir.blocks.len() || !continued.contains(BlockId::new(next)) {
            next_live.clear();
            mir.successors(block, |next| {
                for &(local, ()) in entry.entries(next.index()) {
                    next_live.insert(local, ());
                }
            });
            self.end_runs(|local| next_live.contains(local));
        }
        mir.successors(block, |next| {
            for &(local, ()) in entry.entries(next.index()) {
                self.start_run(local, self.start);
            }
        });
    }

    /// Ends the runs of the locals that are not live before the point the walk came from last, all
    /// but those that `keeps` says yes to.
    fn end_runs(&mut self, keeps: impl Fn(LocalId) -> bool) {
        self.state.retain(|local| {
            let is_kept = keeps(local);
            if !is_kept {
                let end = self.ends[index::to_usize(local.index())];
                self.found.push((local, self.start..end));
            }
            is_kept
        });
    }

    /// The local is live before `end`, if not after it.
    fn start_run(&mut self, local: LocalId, end: u32) {
        if !self.state.contains(local) {
            self.ends[index::to_usize(local.index())] = end;
            self.state.insert(local, ());
        }
    }

    /// The local is live before the point the walk is at.
    fn start_use(&mut self, local: LocalId) {
        if self.regions.has_live_regions(self.mir, local) {
            self.start_run(local, self.start + 1);
        }
    }

    /// The local is not live before the point the walk is at.
    fn end_use(&mut self, local: LocalId) {
        if self.state.remove(local) {
            let run = self.start + 1..self.ends[index::to_usize(local.index())];
            debug_assert!(run.start <= run.end);
            if !run.is_empty() {
                self.found.push((local, run));
            }
        }
    }

    fn into_runs(mut self) -> LiveRuns {
        self.found
            .sort_unstable_by_key(|&(local, ref run)| (local, run.start));
        let mut live = LiveRuns {
            runs: Vec::new(),
            starts: Vec::with_capacity(index::to_usize(self.mir.locals.len()) + 1),
        };
        let mut found = self.found.into_iter().peekable();
        for local in self.mir.locals.ids() {
            let start = live.runs.len();
            live.starts.push(index::from_usize(start));
            while let Some((_, run)) = found.next_if(|&(of, _)| of == local) {
                match live.runs[start..].last_mut() {
                    Some(last) if last.end == run.start => last.end = run.end,
                    _ => live.runs.push(run),
                }
            }
        }
        live.starts.push(index::from_usize(live.runs.len()));
        live
    }

    /// The locals live before a point, from those live after it.
    fn pass(&mut self, at: Point) {
        let mir = self.mir;
        if let Some(&statement) = mir.statements(at.block).get(index::to_usize(at.statement)) {
            self.pass_statement(statement);
            return;
        }
        match mir.blocks[at.block].terminator {
            Terminator::Switch { value, .. } | Terminator::Assert { cond: value, .. } => {
                self.read(value);
            }
            Terminator::Call { args, dest, .. } => {
                self.write(dest);
                for &operand in mir.operands(args) {
                    self.read(operand);
                }
            }
            Terminator::Drop { place, .. } if self.destroying.contains(at.block) => {
                self.start_use(place.local);
            }
            // The result's regions hold every point.
            Terminator::Return | Terminator::Goto(_) | Terminator::Drop { .. } => {}
        }
    }

    fn pass_statement(&mut self, statement: Statement) {
        let (place, value) = match statement {
            Statement::Assign(place, value) => (place, value),
            Statement::StorageLive(local) | Statement::StorageDead(local) => {
                return self.end_use(local);
            }
            // Ends what the local holds, as a drop does, and reads nothing.
            Statement::Deinit(_) => return,
        };
        self.write(place);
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
            | Rvalue::Erase { operand, .. } => self.read(operand),
            Rvalue::MulAdd(floats) => floats.into_iter().for_each(|float| self.read(float)),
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
                self.read(lhs);
                self.read(rhs);
            }
            Rvalue::Measure { .. } | Rvalue::Lend(_) | Rvalue::LendConstant { .. } => {}
            Rvalue::Ref { place, .. }
            | Rvalue::Own { place, .. }
            | Rvalue::Discriminant(place)
            | Rvalue::Len(place) => self.use_place(place),
            Rvalue::Aggregate { fields, .. } | Rvalue::Variant { fields, .. } => {
                for &operand in self.mir.operands(fields) {
                    self.read(operand);
                }
            }
        }
    }

    /// A place assigned whole gives its local a value; one assigned through a reference uses the
    /// local that holds the reference. Either reads the positions of its indexes.
    fn write(&mut self, place: Place) {
        let mir = self.mir;
        let projection = mir.projection(place);
        if projection.is_empty() {
            self.end_use(place.local);
        } else if projection.contains(&Projection::Deref) {
            self.start_use(place.local);
        }
        mir.index_locals(place)
            .for_each(|local| self.start_use(local));
    }

    /// Uses the local of a place, and those that hold the positions of its indexes.
    fn use_place(&mut self, place: Place) {
        let mir = self.mir;
        self.start_use(place.local);
        mir.index_locals(place)
            .for_each(|local| self.start_use(local));
    }

    fn read(&mut self, operand: Operand) {
        if let Operand::Copy(place) | Operand::Move(place) = operand {
            self.use_place(place);
        }
    }

    /// A block's end, then its statements, the last first.
    fn points_back(mir: &Mir, block: BlockId) -> impl Iterator<Item = Point> + use<> {
        let run = &mir.blocks[block].statements;
        (0..=run.end - run.start)
            .rev()
            .map(move |statement| Point { block, statement })
    }
}
