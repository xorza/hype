use alloc::vec;
use alloc::vec::Vec;
use core::mem;

use collections::{BitSet, index};
use syntax::NodeId;

use crate::mir::lower::Lowered;
use crate::mir::move_paths::{Effect, Found, MovePath, MovePathId, MovePaths};
use crate::mir::{Block, BlockId, LocalName, Mir, Point, Projection, Terminator};
use crate::program::Program;
use crate::program::def::DefKind;
use crate::program::must_close::MustClose;
use crate::program::package::Symbol;
use crate::program::ty::{TyId, TyKind};

/// Which places of a body may hold a value and which may hold none, where each of its blocks
/// starts. Rustc's two analyses of the places that may be initialized and that may not be,
/// over its move paths.
#[derive(Debug)]
pub(crate) struct Dataflow {
    pub(crate) paths: MovePaths,
    /// By the block's index.
    entry: Vec<State>,
}

/// What the paths of a body may hold at one point. A path is in both sets where the ways to
/// the point differ, and what happens to a path happens to every path inside it.
#[derive(Debug)]
pub(crate) struct State {
    /// The paths that hold a value on some way here.
    pub(crate) maybe_init: BitSet<MovePath>,
    /// The paths that hold none on some way here: never given one, moved out of, or ended.
    pub(crate) maybe_uninit: BitSet<MovePath>,
}

/// A must-close value that may still be held where it ends with no close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unclosed {
    /// The binding it is, or is a part of, where it is of one.
    pub(crate) name: Option<Symbol>,
    /// What ends it: the scope it ends with, the pattern that leaves it, or the assignment
    /// that writes over it.
    pub(crate) ended: NodeId,
}

/// A place used where it may hold no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MovedUse {
    /// Where the use is written.
    pub(crate) used: NodeId,
    /// Where the place whose move emptied it is written.
    pub(crate) moved: NodeId,
}

impl State {
    pub(crate) fn new(path_count: u32) -> Self {
        Self {
            maybe_init: BitSet::new(path_count),
            maybe_uninit: BitSet::new(path_count),
        }
    }

    fn set(&mut self, other: &Self) {
        self.maybe_init.clone_from(&other.maybe_init);
        self.maybe_uninit.clone_from(&other.maybe_uninit);
    }

    /// Adds what holds on another way here, and says whether that changed anything.
    fn join(&mut self, other: &Self) -> bool {
        let is_more_init = self.maybe_init.union(&other.maybe_init);
        let is_more_uninit = self.maybe_uninit.union(&other.maybe_uninit);
        is_more_init || is_more_uninit
    }
}

impl Dataflow {
    /// Runs every block until nothing more may hold where one starts. A block runs again
    /// only when a path joined one of the two sets at its start, so it runs once more than
    /// twice as often as there are paths at most.
    pub(crate) fn run(program: &Program, mir: &Mir) -> Self {
        let paths = MovePaths::new(mir);
        let block_count = index::to_usize(mir.blocks.len());
        let mut entry = Vec::with_capacity(block_count);
        entry.resize_with(block_count, || State::new(paths.len()));
        let mut flow = Self { paths, entry };

        // The parameters hold their values where the function starts, and no other local
        // holds one. A `()` is there without being written: it has no bytes, and lowering
        // writes none.
        let start = &mut flow.entry[0];
        for local in mir.locals.ids() {
            let is_param = (1..=mir.param_count).contains(&local.index());
            let is_unit = program.types[mir.locals[local].ty] == TyKind::Unit;
            let set = if is_param || is_unit {
                &mut start.maybe_init
            } else {
                &mut start.maybe_uninit
            };
            let local = flow.paths.of_local(local);
            flow.paths
                .with_inner(local)
                .for_each(|path| set.insert(path));
        }

        let mut is_reached = vec![false; block_count];
        let mut is_queued = vec![false; block_count];
        let mut queue = vec![Mir::ENTRY];
        (is_reached[0], is_queued[0]) = (true, true);
        let mut state = State::new(flow.paths.len());
        while let Some(block) = queue.pop() {
            is_queued[index::to_usize(block.index())] = false;
            flow.walk(mir, block, &mut state, |_, _, _, _| {});
            mir.successors(block, |next| {
                let slot = index::to_usize(next.index());
                let is_new = !mem::replace(&mut is_reached[slot], true);
                let is_grown = flow.entry[slot].join(&state);
                if (is_new || is_grown) && !mem::replace(&mut is_queued[slot], true) {
                    queue.push(next);
                }
            });
        }
        flow
    }

    /// Runs a block from what holds where it starts, in `state`: `each` sees every effect in
    /// its order, with its point, its position among the point's effects, and what holds
    /// before it.
    pub(crate) fn walk(
        &self,
        mir: &Mir,
        block: BlockId,
        state: &mut State,
        mut each: impl FnMut(Point, usize, Effect, &State),
    ) {
        state.set(&self.entry[index::to_usize(block.index())]);
        for at in mir.points_of(block) {
            let mut nth = 0;
            MovePaths::effects(mir, at, |effect| {
                each(at, nth, effect, state);
                self.apply(mir, effect, state);
                nth += 1;
            });
        }
    }

    /// Each block whose end is a drop that may run a destructor to `found`: of a value whose
    /// type may have one, where its place may hold the value. A destructor reads what the
    /// value refers to, so the drop uses it, as rustc's drop-liveness does where the place
    /// may be initialized.
    pub(crate) fn destroying_drops(&self, program: &Program, mir: &Mir, found: &mut BitSet<Block>) {
        let mut state = State::new(self.paths.len());
        for block in mir.blocks.ids() {
            let Terminator::Drop { place, .. } = mir.blocks[block].terminator else {
                continue;
            };
            if !program.may_destroy(mir.place_ty(program, place)) {
                continue;
            }
            self.at_end(mir, block, &mut state);
            // A place no statement moves is what its nearest path holds.
            let path = self.paths.find(mir, place).path;
            if self
                .paths
                .with_inner(path)
                .any(|inner| state.maybe_init.contains(inner))
            {
                found.insert(block);
            }
        }
    }

    /// What holds where a block's end starts, after its statements, to `state`.
    pub(crate) fn at_end(&self, mir: &Mir, block: BlockId, state: &mut State) {
        state.set(&self.entry[index::to_usize(block.index())]);
        let run = &mir.blocks[block].statements;
        for statement in 0..run.end - run.start {
            let at = Point { block, statement };
            MovePaths::effects(mir, at, |effect| self.apply(mir, effect, state));
        }
    }

    /// What a statement or a block's end does to what the paths hold.
    fn apply(&self, mir: &Mir, effect: Effect, state: &mut State) {
        match effect {
            Effect::Read(_) => {}
            Effect::Move(place) | Effect::Drop(place) | Effect::Deinit(place) => {
                let found = self.paths.find(mir, place);
                debug_assert!(found.is_exact || matches!(effect, Effect::Drop(_)));
                // What an assignment ends in a place that is no path, it gives a value next.
                if found.is_exact {
                    for path in self.paths.with_inner(found.path) {
                        state.maybe_init.remove(path);
                        state.maybe_uninit.insert(path);
                    }
                }
            }
            Effect::Write(place) => {
                let found = self.paths.find(mir, place);
                // A field nothing moves, or what a reference refers to, is never without
                // its value by itself.
                if found.is_exact {
                    for path in self.paths.with_inner(found.path) {
                        state.maybe_init.insert(path);
                        state.maybe_uninit.remove(path);
                    }
                }
            }
        }
    }

    /// The path that keeps a statement or a block's end from what it does with a place, where
    /// one may hold no value: the place itself, a part of it, or what it is a part of.
    fn missing(&self, mir: &Mir, effect: Effect, state: &State) -> Option<MovePathId> {
        let is_missing = |path: &MovePathId| state.maybe_uninit.contains(*path);
        match effect {
            Effect::Read(place) | Effect::Move(place) => {
                let found = self.paths.find(mir, place);
                if found.is_exact {
                    // The whole of it is read, so every part has to be there.
                    self.paths.with_inner(found.path).find(is_missing)
                } else {
                    Some(found.path).filter(is_missing)
                }
            }
            // A part is written only into a whole that is there: what it is inside of.
            Effect::Write(place) => {
                let found = self.paths.find(mir, place);
                if found.is_exact {
                    self.paths.parent(found.path).filter(is_missing)
                } else {
                    Some(found.path).filter(is_missing)
                }
            }
            // What holds no value where it would end is not ended, and what is taken apart
            // was read as its parts.
            Effect::Drop(_) | Effect::Deinit(_) => None,
        }
    }

    /// The body's uses of a place that may hold no value, to `found`, which holds none of
    /// another body: the first after each move, as rustc reports a move's uses once.
    pub(crate) fn uses_after_moves(&self, lowered: &Lowered, found: &mut Vec<MovedUse>) {
        debug_assert!(found.is_empty());
        let mir = &lowered.mir;
        let mut state = State::new(self.paths.len());
        for block in mir.blocks.ids() {
            self.walk(mir, block, &mut state, |at, nth, effect, state| {
                if let Some(path) = self.missing(mir, effect, state) {
                    let moved = self.mover(lowered, at, nth, path);
                    if found.iter().all(|earlier| earlier.moved != moved) {
                        let used = Self::written(lowered, at, effect);
                        found.push(MovedUse { used, moved });
                    }
                }
            });
        }
    }

    /// The body's ends of a must-close value that may hold one, to `found`, which holds none
    /// of another body: as `DESIGN.md` has it, such a value is closed, taken apart or passed
    /// on, and never dropped.
    pub(crate) fn unclosed(&self, program: &Program, mir: &Mir, found: &mut Vec<Unclosed>) {
        debug_assert!(found.is_empty());
        let mut state = State::new(self.paths.len());
        for block in mir.blocks.ids() {
            self.walk(mir, block, &mut state, |_, _, effect, state| {
                let Effect::Drop(place) = effect else {
                    return;
                };
                let ty = mir.place_ty(program, place);
                let at = self.paths.find(mir, place);
                if self.is_open(program, at, ty, state) {
                    let ended = mir.blocks[block].node;
                    found.push(Unclosed {
                        name: mir.locals[place.local].name.map(LocalName::text),
                        ended,
                    });
                }
            });
        }
    }

    /// Whether a place of the type `ty`, at `at`, may hold a must-close value where `state`
    /// holds: one marked, or an enum that holds one, while any part of it may hold a value;
    /// a struct or a tuple that holds one where a field of such a type may.
    fn is_open(&self, program: &Program, at: Found, ty: TyId, state: &State) -> bool {
        let is_held = |path| state.maybe_init.contains(path);
        // Open while any part of it may hold a value.
        let is_whole_open = || {
            if at.is_exact {
                self.paths.with_inner(at.path).any(is_held)
            } else {
                is_held(at.path)
            }
        };
        let fields = match program.types[ty] {
            TyKind::Adt { def, .. } if program.is_must_close(ty) => {
                // A struct that holds one, by a field or by an argument, is open where a
                // field is.
                if program.defs[def].kind == DefKind::Struct
                    && program.must_close.get(&def) != Some(&MustClose::Marked)
                {
                    program.field_count(ty)
                } else {
                    return is_whole_open();
                }
            }
            TyKind::Tuple(_) if program.is_must_close(ty) => program.field_count(ty),
            // A parameter marked `@must_close` is whole, as a marked struct is.
            TyKind::Param(_) if program.is_must_close(ty) => return is_whole_open(),
            _ => return false,
        };
        (0..fields).any(|field| {
            let inner = at
                .is_exact
                .then(|| self.paths.field(at.path, Projection::Field(field)))
                .flatten();
            let at = match inner {
                Some(path) => Found {
                    path,
                    is_exact: true,
                },
                // A part that is no path holds what the path it is in does.
                None => Found {
                    path: at.path,
                    is_exact: false,
                },
            };
            self.is_open(program, at, program.field_ty(ty, field), state)
        })
    }

    /// Where what a statement or a block's end does with a place is written.
    fn written(lowered: &Lowered, at: Point, effect: Effect) -> NodeId {
        let mir = &lowered.mir;
        match effect {
            // Only a place the body names is read where it may hold no value.
            Effect::Read(place) | Effect::Move(place) => lowered.read(at, place),
            // A part is written by a statement that is the assignment, and a call gives its
            // result to a whole local.
            Effect::Write(_) => {
                let run = &mir.blocks[at.block].statements;
                debug_assert!(at.statement < run.end - run.start);
                mir.nodes[index::to_usize(run.start + at.statement)]
            }
            Effect::Drop(_) | Effect::Deinit(_) => {
                unreachable!("the end of a value is no use of it")
            }
        }
    }

    /// Where the place is written whose move left `path` without a value for the effect at
    /// position `nth` of the point `at`: the nearest on a way back from there on which
    /// nothing gave the path a value again. A way back that reaches where the path's scope
    /// ended, or where the function starts, has no move: a local is given its value before
    /// anything in its scope uses it.
    fn mover(&self, lowered: &Lowered, at: Point, nth: usize, path: MovePathId) -> NodeId {
        let mir = &lowered.mir;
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
                    let (Effect::Move(place)
                    | Effect::Write(place)
                    | Effect::Drop(place)
                    | Effect::Deinit(place)) = effect
                    else {
                        continue;
                    };
                    let found = self.paths.find(mir, place);
                    if !found.is_exact || !self.paths.holds(found.path, path) {
                        continue;
                    }
                    // A place taken apart is moved out of where the scrutinee is written.
                    return match effect {
                        Effect::Move(_) | Effect::Deinit(_) => Ok(lowered.read(at, place)),
                        // The end of what a pattern leaves of a value is of the value it took.
                        Effect::Drop(_) => lowered.find_read(at, place).ok_or(false),
                        Effect::Write(_) | Effect::Read(_) => Err(false),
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
                .expect("a use after a move has the move on a way to it");
            next += 1;
            let run = &mir.blocks[block].statements;
            before = scan(block, run.end - run.start, usize::MAX);
        }
    }
}
