use alloc::vec;
use alloc::vec::Vec;
use core::mem;

use hype_collections::{BitSet, index};
use hype_syntax::NodeId;

use crate::mir::lower::Lowered;
use crate::mir::move_paths::{Effect, MovePath, MovePathId, MovePaths};
use crate::mir::{BlockId, Mir, Point};

/// Which places of a body may hold no value where each of its blocks starts: those moved
/// out of on some way there and given no value since. Rustc's analysis of the places that may
/// be uninitialized, over its move paths.
#[derive(Debug)]
pub(crate) struct Dataflow<'a> {
    lowered: &'a Lowered,
    paths: MovePaths,
    /// By the block's index. A path that holds no value has every path inside it with it.
    entry: Vec<BitSet<MovePath>>,
}

/// A place used where it may hold no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MovedUse {
    /// Where the use is written.
    pub(crate) used: NodeId,
    /// Where the place whose move emptied it is written.
    pub(crate) moved: NodeId,
}

impl<'a> Dataflow<'a> {
    /// Runs every block until nothing more may be moved where one starts. A block runs again
    /// only when a path joined the ones moved at its start, so it runs once more than there
    /// are paths at most.
    pub(crate) fn run(lowered: &'a Lowered) -> Self {
        let mir = &lowered.mir;
        let paths = MovePaths::new(mir);
        let block_count = index::to_usize(mir.blocks.len());
        let mut flow = Self {
            lowered,
            entry: vec![BitSet::new(paths.len()); block_count],
            paths,
        };
        let mut is_reached = vec![false; block_count];
        let mut is_queued = vec![false; block_count];
        let mut queue = vec![Mir::ENTRY];
        (is_reached[0], is_queued[0]) = (true, true);
        let mut state = BitSet::new(flow.paths.len());
        while let Some(block) = queue.pop() {
            is_queued[index::to_usize(block.index())] = false;
            state.clone_from(&flow.entry[index::to_usize(block.index())]);
            for at in mir.points_of(block) {
                MovePaths::effects(mir, at, |effect| flow.apply(effect, &mut state));
            }
            mir.successors(block, |next| {
                let slot = index::to_usize(next.index());
                let is_new = !mem::replace(&mut is_reached[slot], true);
                let is_grown = flow.entry[slot].union(&state);
                if (is_new || is_grown) && !mem::replace(&mut is_queued[slot], true) {
                    queue.push(next);
                }
            });
        }
        flow
    }

    /// What a statement or a block's end does to which paths hold no value.
    fn apply(&self, effect: Effect, moved: &mut BitSet<MovePath>) {
        let mir = &self.lowered.mir;
        match effect {
            Effect::Read(_) => {}
            Effect::Move(place) => {
                let found = self.paths.find(mir, place);
                debug_assert!(found.is_exact, "what is moved is a path");
                self.paths
                    .with_inner(found.path)
                    .for_each(|path| moved.insert(path));
            }
            Effect::Write(place) => {
                let found = self.paths.find(mir, place);
                // A field nothing moves, or what a reference refers to, is never without
                // its value by itself.
                if found.is_exact {
                    self.paths
                        .with_inner(found.path)
                        .for_each(|path| moved.remove(path));
                }
            }
        }
    }

    /// The path that keeps a statement or a block's end from what it does with a place, where
    /// one holds no value: the place itself, a part of it, or what it is a part of.
    fn missing(&self, effect: Effect, moved: &BitSet<MovePath>) -> Option<MovePathId> {
        let mir = &self.lowered.mir;
        let is_moved = |path: &MovePathId| moved.contains(*path);
        match effect {
            Effect::Read(place) | Effect::Move(place) => {
                let found = self.paths.find(mir, place);
                if found.is_exact {
                    // The whole of it is read, so every part has to be there.
                    self.paths.with_inner(found.path).find(is_moved)
                } else {
                    Some(found.path).filter(is_moved)
                }
            }
            // A part is written only into a whole that is there: what it is inside of.
            Effect::Write(place) => {
                let found = self.paths.find(mir, place);
                if found.is_exact {
                    self.paths.parent(found.path).filter(is_moved)
                } else {
                    Some(found.path).filter(is_moved)
                }
            }
        }
    }

    /// The body's uses of a place that may hold no value, to `found`, which holds none of
    /// another body: the first after each move, as rustc reports a move's uses once.
    pub(crate) fn uses_after_moves(&self, found: &mut Vec<MovedUse>) {
        debug_assert!(found.is_empty());
        let mir = &self.lowered.mir;
        let mut state = BitSet::new(self.paths.len());
        for block in mir.blocks.ids() {
            state.clone_from(&self.entry[index::to_usize(block.index())]);
            for at in mir.points_of(block) {
                let mut nth = 0;
                MovePaths::effects(mir, at, |effect| {
                    if let Some(path) = self.missing(effect, &state) {
                        let moved = self.mover(at, nth, path);
                        if found.iter().all(|earlier| earlier.moved != moved) {
                            let used = self.written(at, effect);
                            found.push(MovedUse { used, moved });
                        }
                    }
                    self.apply(effect, &mut state);
                    nth += 1;
                });
            }
        }
    }

    /// Where what a statement or a block's end does with a place is written.
    fn written(&self, at: Point, effect: Effect) -> NodeId {
        let mir = &self.lowered.mir;
        match effect {
            // Only a place the body names is read where it may hold no value.
            Effect::Read(place) | Effect::Move(place) => self.lowered.read(at, place),
            // A part is written by a statement that is the assignment, and a call gives its
            // result to a whole local.
            Effect::Write(_) => {
                let run = &mir.blocks[at.block].statements;
                debug_assert!(at.statement < run.end - run.start);
                mir.nodes[index::to_usize(run.start + at.statement)]
            }
        }
    }

    /// Where the place is written whose move left `path` without a value for the effect at
    /// position `nth` of the point `at`: the nearest on a way back from there on which
    /// nothing gave the path a value again.
    fn mover(&self, at: Point, nth: usize, path: MovePathId) -> NodeId {
        let mir = &self.lowered.mir;
        let block_count = index::to_usize(mir.blocks.len());
        let mut effects = Vec::new();
        // The effects of `block` before the position `end` of the point `last`, the latest
        // first: the move, or whether the way back goes on past the block's start.
        let mut scan = |block: BlockId, last: u32, end: usize| -> Result<NodeId, bool> {
            for statement in (0..=last).rev() {
                let at = Point { block, statement };
                effects.clear();
                MovePaths::effects(mir, at, |effect| effects.push(effect));
                let end = if statement == last {
                    end.min(effects.len())
                } else {
                    effects.len()
                };
                for &effect in effects[..end].iter().rev() {
                    let (Effect::Move(place) | Effect::Write(place)) = effect else {
                        continue;
                    };
                    let found = self.paths.find(mir, place);
                    if !found.is_exact || !self.paths.holds(found.path, path) {
                        continue;
                    }
                    return match effect {
                        Effect::Move(_) => Ok(self.lowered.read(at, place)),
                        _ => Err(false),
                    };
                }
            }
            Err(true)
        };
        let mut is_scanned = vec![false; block_count];
        // The blocks whose every effect is still to scan, the nearest first.
        let mut queue = Vec::new();
        let mut next = 0;
        let mut before = scan(at.block, at.statement, nth);
        let mut block = at.block;
        loop {
            match before {
                Ok(node) => return node,
                Err(false) => {}
                Err(true) => {
                    for from in mir.blocks.ids() {
                        mir.successors(from, |to| {
                            let slot = index::to_usize(from.index());
                            if to == block && !mem::replace(&mut is_scanned[slot], true) {
                                queue.push(from);
                            }
                        });
                    }
                }
            }
            block = *queue
                .get(next)
                .expect("a path that holds no value was moved on a way here");
            next += 1;
            let run = &mir.blocks[block].statements;
            before = scan(block, run.end - run.start, usize::MAX);
        }
    }
}
