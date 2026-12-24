use alloc::vec;
use alloc::vec::Vec;
use core::mem;

use collections::{BitSet, SparseMap, index};
use syntax::NodeId;

use crate::mir::entry_states::EntryStates;
use crate::mir::lower::Lowered;
use crate::mir::move_paths::{Effect, Found, MovePath, MovePathId, MovePaths};
use crate::mir::{Block, BlockId, LocalName, Mir, Place, Point, Projection, Statement};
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
    entry: EntryStates<MovePath, Holding>,
}

/// What a path holds on the ways to a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holding {
    /// A value.
    Value,
    /// None: it was moved out of, or ended.
    Nothing,
    /// A value on some way and none on another.
    Either,
}

/// What the paths of a body may hold at one point, of the locals in scope there that some statement
/// moves out of or ends: every other one holds its value wherever it is read. What happens to a path
/// happens to every path inside it.
pub(crate) type State = SparseMap<MovePath, Holding>;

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

impl Holding {
    /// What a path holds that holds these on two ways to one point: one it has not come into scope
    /// on gives it nothing.
    fn join(a: Option<Self>, b: Option<Self>) -> Self {
        let [a, b] = [a, b].map(|holding| holding.unwrap_or(Self::Nothing));
        if a == b { a } else { Self::Either }
    }

    pub(crate) fn may_hold(self) -> bool {
        self != Self::Nothing
    }

    pub(crate) fn may_lack(self) -> bool {
        self != Self::Value
    }
}

impl Dataflow {
    pub(crate) fn run(mir: &Mir) -> Self {
        let paths = MovePaths::new(mir);
        // The parameters hold their values where the function starts.
        let mut state = State::new(paths.len());
        for param in (0..mir.param_count).map(Mir::param) {
            Self::give(&paths, Place::whole(param), mir, Holding::Value, &mut state);
        }
        let entry = EntryStates::run(
            mir,
            paths.len(),
            &mut state,
            Holding::join,
            |block, state| {
                for at in mir.points_of(block) {
                    Self::step_with(&paths, mir, at, state, |_, _, _, _| {});
                }
            },
        );
        Self { paths, entry }
    }

    /// Runs every block once from what holds where it starts: `each` sees every effect in its order,
    /// with its point, its position among the point's effects, and what holds before it.
    pub(crate) fn walk(&self, mir: &Mir, mut each: impl FnMut(Point, usize, Effect, &State)) {
        self.visit(mir.blocks.len(), |block, state| {
            for at in mir.points_of(block) {
                Self::step_with(&self.paths, mir, at, state, &mut each);
            }
        });
    }

    /// Goes to each of the body's `block_count` blocks in turn with what holds where it starts, which
    /// `pass` has to make what holds where it ends, by [`step`](Self::step) at each of its points.
    pub(crate) fn visit(&self, block_count: u32, pass: impl FnMut(BlockId, &mut State)) {
        let mut state = State::new(self.paths.len());
        self.entry.visit(block_count, &mut state, pass);
    }

    /// Makes what holds before a point, in `state`, what holds after it.
    pub(crate) fn step(&self, mir: &Mir, at: Point, state: &mut State) {
        Self::step_with(&self.paths, mir, at, state, |_, _, _, _| {});
    }

    fn step_with(
        paths: &MovePaths,
        mir: &Mir,
        at: Point,
        state: &mut State,
        mut each: impl FnMut(Point, usize, Effect, &State),
    ) {
        let mut nth = 0;
        MovePaths::effects(mir, at, |effect| {
            each(at, nth, effect, state);
            match effect {
                Effect::Read(_) => {}
                Effect::Move(place) | Effect::Drop(place) | Effect::Deinit(place) => {
                    Self::give(paths, place, mir, Holding::Nothing, state);
                }
                Effect::Write(place) => {
                    Self::give(paths, place, mir, Holding::Value, state);
                }
            }
            nth += 1;
        });
        let statement = mir.statements(at.block).get(index::to_usize(at.statement));
        if let Some(&Statement::StorageDead(local)) = statement {
            for path in paths.with_inner(paths.of_local(local)) {
                state.remove(path);
            }
        }
    }

    /// Makes a place, and what is inside it, hold `holding`, where it is a path: a field nothing
    /// moves, or what a reference refers to, is never without its value by itself.
    fn give(paths: &MovePaths, place: Place, mir: &Mir, holding: Holding, state: &mut State) {
        let found = paths.find(mir, place);
        if found.is_exact && paths.is_emptied(place.local) {
            for path in paths.with_inner(found.path) {
                state.insert(path, holding);
            }
        }
    }

    /// Each block whose end is a drop that may run a destructor to `found`: of a value whose
    /// type may have one, where its place may hold the value. A destructor reads what the
    /// value refers to, so the drop uses it, as rustc's drop-liveness does where the place
    /// may be initialized.
    pub(crate) fn destroying_drops(&self, program: &Program, mir: &Mir, found: &mut BitSet<Block>) {
        self.walk(mir, |at, _, effect, state| {
            let Effect::Drop(place) = effect else {
                return;
            };
            if !program.may_destroy(mir.place_ty(program, place)) {
                return;
            }
            // A place no statement moves is what its nearest path holds.
            let path = self.paths.find(mir, place).path;
            let mut inner = self.paths.with_inner(path);
            if inner.any(|inner| state.get(inner).is_some_and(Holding::may_hold)) {
                found.insert(at.block);
            }
        });
    }

    /// The path that keeps a statement or a block's end from what it does with a place, where
    /// one may hold no value: the place itself, a part of it, or what it is a part of.
    fn missing(&self, mir: &Mir, effect: Effect, state: &State) -> Option<MovePathId> {
        let is_missing = |&path: &MovePathId| state.get(path).is_some_and(Holding::may_lack);
        match effect {
            Effect::Read(place) | Effect::Move(place) | Effect::Drop(place) => {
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
            // A pattern has already moved the parts it binds. The enclosing place itself
            // must still exist, even for a wildcard that binds nothing.
            Effect::Deinit(place) => Some(self.paths.find(mir, place).path).filter(is_missing),
        }
    }

    /// The body's uses of a place that may hold no value, to `found`, which holds none of
    /// another body: the first after each move, as rustc reports a move's uses once.
    pub(crate) fn uses_after_moves(&self, lowered: &Lowered, found: &mut Vec<MovedUse>) {
        debug_assert!(found.is_empty());
        let mir = &lowered.mir;
        self.walk(mir, |at, nth, effect, state| {
            if let Some(path) = self.missing(mir, effect, state) {
                let Some(used) = Self::written(lowered, at, effect) else {
                    return;
                };
                let moved = self.mover(lowered, at, nth, path);
                if found.iter().all(|earlier| earlier.moved != moved) {
                    found.push(MovedUse { used, moved });
                }
            }
        });
    }

    /// The body's ends of a must-close value that may hold one, to `found`, which holds none
    /// of another body: as `DESIGN.md` has it, such a value is closed, taken apart or passed
    /// on, and never dropped.
    pub(crate) fn unclosed(&self, program: &Program, mir: &Mir, found: &mut Vec<Unclosed>) {
        debug_assert!(found.is_empty());
        self.walk(mir, |at, _, effect, state| {
            let Effect::Drop(place) = effect else {
                return;
            };
            let ty = mir.place_ty(program, place);
            let found_at = self.paths.find(mir, place);
            if self.is_open(program, found_at, ty, state) {
                found.push(Unclosed {
                    name: mir.locals[place.local].name.map(LocalName::text),
                    ended: mir.node_of(at),
                });
            }
        });
    }

    /// Whether a place of the type `ty`, at `at`, may hold a must-close value where `state`
    /// holds: one marked, or an enum that holds one, while any part of it may hold a value;
    /// a struct or a tuple that holds one where a field of such a type may.
    fn is_open(&self, program: &Program, at: Found, ty: TyId, state: &State) -> bool {
        let is_held = |path| state.get(path).is_some_and(Holding::may_hold);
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
    fn written(lowered: &Lowered, at: Point, effect: Effect) -> Option<NodeId> {
        let mir = &lowered.mir;
        match effect {
            // Only a place the body names is read where it may hold no value.
            Effect::Read(place) | Effect::Move(place) => Some(lowered.read(at, place)),
            // A part is written by a statement that is the assignment, and a call gives its
            // result to a whole local.
            Effect::Write(_) => {
                let run = &mir.blocks[at.block].statements;
                debug_assert!(at.statement < run.end - run.start);
                Some(mir.nodes[index::to_usize(run.start + at.statement)])
            }
            // An implicit cleanup is conditional. A pattern taking a value names the read.
            Effect::Drop(place) | Effect::Deinit(place) => lowered.find_read(at, place),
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
