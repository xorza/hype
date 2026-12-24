use alloc::vec;
use alloc::vec::Vec;
use core::mem;
use core::ops::Range;

use collections::{BitSet, SliceInterner, Table, index};
use syntax::NodeId;

use crate::mir::dataflow::{Dataflow, Holding, State};
use crate::mir::move_paths::{Effect, MovePath, MovePathId, MovePaths};
use crate::mir::{
    Block, BlockId, Case, Local, LocalId, Mir, Operand, Place, Projection, Rvalue, Statement,
    Terminator,
};
use crate::program::Program;
use crate::program::ty::{TyId, TyKind};
use crate::value::{Value, ValueId};

/// Decides each drop lowering wrote, where a scope ends and where a place is assigned to, from
/// what the place may hold there, as rustc elaborates drops: the drop stays where the place
/// holds a value on every way there, goes where it holds none on any, and otherwise runs
/// behind a flag, a `bool` local that says whether the place holds a value. A struct that
/// holds only some of its parts is ended a field at a time, in the order declared.
///
/// A flag is `false` where the function starts, a parameter's `true`; `true` from where its
/// place is given a value; `false` from where the value is moved out or ended.
///
/// A drop that goes leaves no end of a block: lowering enters the block that follows a drop
/// right after it and leads nothing else there, so the two are one.
pub(crate) struct Elaborator<'a> {
    program: &'a Program,
    flow: &'a Dataflow,
    /// The body as lowered, until the one written from it takes its place.
    mir: Mir,
    /// The drops each `Drop` of the body becomes, one after another, in one buffer.
    steps: Vec<Step>,
    /// The steps of each block's `Drop`, by the block's index: none for a block that ends in
    /// no `Drop`, and for one whose place holds no value there.
    runs: Vec<Range<usize>>,
    /// The paths that have a flag.
    flagged: BitSet<MovePath>,
    /// The flag of each path that has one, by the path's index.
    flags: Vec<Option<LocalId>>,
    /// The number each block of the body as lowered gets, by its index: one whose drop goes
    /// has the number of the block it goes on into.
    numbers: Vec<BlockId>,
    /// How many blocks the body's own become. The blocks the drops add follow them.
    kept_count: u32,
    added: Vec<Added>,
    statements: Vec<Statement>,
    nodes: Vec<NodeId>,
    /// By the blocks' new numbers.
    cases: SliceInterner<Case>,
    /// The cases of a switch, while they are numbered again.
    case_list: Vec<Case>,
    /// A place's way in from its local, while the place is built.
    projection: Vec<Projection>,
    on: ValueId,
    off: ValueId,
}

/// One drop of a `Drop` that is decided.
#[derive(Debug, Clone, Copy)]
struct Step {
    place: Place,
    /// The path whose flag says whether the drop runs, where the ways there differ.
    flag: Option<MovePathId>,
}

/// A block the drops add.
#[derive(Debug, Clone, Copy)]
struct Added {
    /// The path whose flags are `false` from here: its own and those of the paths inside it.
    cleared: Option<MovePathId>,
    terminator: Terminator,
    node: NodeId,
}

impl<'a> Elaborator<'a> {
    /// The body with every drop decided.
    pub(crate) fn run(program: &'a mut Program, mir: Mir, flow: &'a Dataflow) -> Mir {
        let on = program.types.values.intern(Value::Bool(true));
        let off = program.types.values.intern(Value::Bool(false));
        let bool = program.types.intern(TyKind::Bool);
        let block_count = index::to_usize(mir.blocks.len());
        let mut elaborator = Self {
            program,
            flow,
            mir,
            steps: Vec::new(),
            runs: vec![0..0; block_count],
            flagged: BitSet::new(flow.paths.len()),
            flags: vec![None; index::to_usize(flow.paths.len())],
            numbers: Vec::with_capacity(block_count),
            kept_count: 0,
            added: Vec::new(),
            statements: Vec::new(),
            nodes: Vec::new(),
            cases: SliceInterner::new(),
            case_list: Vec::new(),
            projection: Vec::new(),
            on,
            off,
        };
        elaborator.decide();
        for path in (0..flow.paths.len()).map(MovePathId::new) {
            if elaborator.flagged.contains(path) {
                let flag = elaborator.mir.locals.push(Local {
                    ty: bool,
                    name: None,
                });
                elaborator.flags[index::to_usize(path.index())] = Some(flag);
            }
        }
        elaborator.rewrite();
        elaborator.mir
    }

    /// Decides every `Drop`: its steps, and the paths whose flags they read. And numbers the
    /// blocks that stay.
    fn decide(&mut self) {
        let Self { flow, .. } = *self;
        flow.visit(self.mir.blocks.len(), |block, state| {
            let end = self.mir.end_of(block);
            for at in self.mir.points_of(block).filter(|&at| at != end) {
                flow.step(&self.mir, at, state);
            }
            self.numbers.push(BlockId::new(self.kept_count));
            if self.decide_end(block, state) {
                self.kept_count += 1;
            }
            flow.step(&self.mir, end, state);
        });
    }

    /// Decides the `Drop` a block may end in, where `state` holds, and says whether the block stays.
    fn decide_end(&mut self, block: BlockId, state: &State) -> bool {
        let Self { flow, .. } = *self;
        let Terminator::Drop { place, next } = self.mir.blocks[block].terminator else {
            return true;
        };
        debug_assert_eq!(next.index(), block.index() + 1);
        let start = self.steps.len();
        let found = flow.paths.find(&self.mir, place);
        if found.is_exact {
            let ty = self.mir.place_ty(self.program, place);
            self.decide_path(found.path, place, ty, state);
        } else {
            // A field nothing moves, or what a reference refers to, holds its value
            // wherever the place it is in is written to.
            self.steps.push(Step { place, flag: None });
        }
        let run = start..self.steps.len();
        let is_kept = !run.is_empty();
        self.runs[index::to_usize(block.index())] = run;
        is_kept
    }

    /// The steps that end what a path holds, the place `place` of the type `ty`, by what
    /// `state` says it may hold. One call inside another for each struct a struct holds,
    /// which is as deep as a type of the program is.
    fn decide_path(&mut self, path: MovePathId, place: Place, ty: TyId, state: &State) {
        let Self { flow, program, .. } = *self;
        let paths = &flow.paths;
        let some = |is: fn(Holding) -> bool| {
            let mut inner = paths.with_inner(path);
            inner.any(|inner| state.get(inner).is_some_and(is))
        };
        if !some(Holding::may_hold) {
            return;
        }
        if !some(Holding::may_lack) {
            self.steps.push(Step { place, flag: None });
            return;
        }
        // An enum is ended whole: what a pattern takes out of it, it takes apart before
        // anything ends, so its parts lack their values together.
        if paths.with_inner(path).count() == 1 || program.is_enum(ty) {
            self.flagged.insert(path);
            let flag = Some(path);
            self.steps.push(Step { place, flag });
            return;
        }
        // Some of its parts may hold a value and some none: each field for itself. One that
        // is no path holds what the path was last given or lost as a whole.
        let holds = state.get(path).is_some_and(Holding::may_hold);
        let lacks = state.get(path).is_some_and(Holding::may_lack);
        for field in 0..program.field_count(ty) {
            let field_ty = program.field_ty(ty, field);
            if !program.needs_drop(field_ty) {
                continue;
            }
            let place = self.field(place, field);
            if let Some(inner) = paths.field(path, Projection::Field(field)) {
                self.decide_path(inner, place, field_ty, state);
            } else if holds {
                if lacks {
                    self.flagged.insert(path);
                }
                let flag = lacks.then_some(path);
                self.steps.push(Step { place, flag });
            }
        }
    }

    /// A field of a place.
    fn field(&mut self, of: Place, field: u32) -> Place {
        self.projection.clear();
        self.projection.extend(self.mir.projection(of));
        self.projection.push(Projection::Field(field));
        Place {
            local: of.local,
            projection: self.mir.projections.intern(&self.projection),
        }
    }

    fn flag(&self, path: MovePathId) -> Option<LocalId> {
        self.flags[index::to_usize(path.index())]
    }

    /// The number a block of the body as lowered gets.
    fn number(&self, block: BlockId) -> BlockId {
        self.numbers[index::to_usize(block.index())]
    }

    /// Writes `value` to the flag of a path and of each path inside it that has one.
    fn set_flags(&mut self, path: MovePathId, value: bool, node: NodeId) {
        let value = if value { self.on } else { self.off };
        for inner in self.flow.paths.with_inner(path) {
            if let Some(flag) = self.flag(inner) {
                let flag = Place::whole(flag);
                let value = Rvalue::Use(Operand::Const(value));
                self.statements.push(Statement::Assign(flag, value));
                self.nodes.push(node);
            }
        }
    }

    /// Writes what an effect does to the flags.
    fn follow(&mut self, effect: Effect, node: NodeId) {
        let paths = &self.flow.paths;
        match effect {
            Effect::Move(place) | Effect::Deinit(place) => {
                let moved = paths.find(&self.mir, place).path;
                self.set_flags(moved, false, node);
            }
            Effect::Write(place) => {
                let found = paths.find(&self.mir, place);
                if found.is_exact {
                    self.set_flags(found.path, true, node);
                }
            }
            // A drop's flags are `false` after every step of it.
            Effect::Read(_) | Effect::Drop(_) => {}
        }
    }

    /// A block the drops add: its number.
    fn add(&mut self, added: Added) -> BlockId {
        let block = self.kept_count + index::from_usize(self.added.len());
        self.added.push(added);
        BlockId::new(block)
    }

    /// Writes the body again: each statement, then what it does to the flags, and each
    /// `Drop` as its steps.
    fn rewrite(&mut self) {
        let block_count = index::to_usize(self.mir.blocks.len());
        // The block a call returns to, which is where the call's result is there from. Only
        // the call leads to it.
        let mut results = vec![None; block_count];
        for block in &self.mir.blocks {
            if let Terminator::Call { dest, next, .. } = block.terminator {
                let slot = &mut results[index::to_usize(next.index())];
                debug_assert!(slot.is_none());
                *slot = Some(dest);
            }
        }

        let mut blocks = Table::new();
        let mut start = 0;
        let mut effects = Vec::new();
        for id in self.mir.blocks.ids() {
            let slot = index::to_usize(id.index());
            let Block {
                statements: ref run,
                terminator,
                node,
            } = self.mir.blocks[id];
            let run = run.clone();
            if id == Mir::ENTRY {
                // The flags are locals too, after the ones the paths are of.
                for local in (0..self.flow.paths.local_count()).map(LocalId::new) {
                    let is_param = (1..=self.mir.param_count).contains(&local.index());
                    self.set_flags(self.flow.paths.of_local(local), is_param, node);
                }
            }
            if let Some(dest) = results[slot] {
                self.follow(Effect::Write(dest), node);
            }
            for at in self.mir.points_of(id) {
                effects.clear();
                MovePaths::effects(&self.mir, at, |effect| effects.push(effect));
                if at.statement == run.end - run.start {
                    // A call's arguments have left their places when it runs, and its result
                    // is there when it returns.
                    for &effect in &effects {
                        if matches!(effect, Effect::Move(_)) {
                            self.follow(effect, node);
                        }
                    }
                    break;
                }
                let nth = index::to_usize(run.start + at.statement);
                let node = self.mir.nodes[nth];
                self.statements.push(self.mir.statements[nth]);
                self.nodes.push(node);
                for &effect in &effects {
                    self.follow(effect, node);
                }
            }
            let terminator = match terminator {
                Terminator::Goto(target) => Terminator::Goto(self.number(target)),
                Terminator::Switch {
                    value,
                    cases,
                    otherwise,
                } => {
                    self.case_list.clear();
                    for case in self.mir.cases(cases) {
                        self.case_list.push(Case {
                            value: case.value,
                            target: self.numbers[index::to_usize(case.target.index())],
                        });
                    }
                    Terminator::Switch {
                        value,
                        cases: self.cases.intern(&self.case_list),
                        otherwise: self.number(otherwise),
                    }
                }
                Terminator::Call {
                    callee,
                    args,
                    dest,
                    next,
                } => Terminator::Call {
                    callee,
                    args,
                    dest,
                    next: self.number(next),
                },
                Terminator::Drop { place, next } => {
                    let steps = self.runs[slot].clone();
                    if steps.is_empty() {
                        continue;
                    }
                    let found = self.flow.paths.find(&self.mir, place);
                    let path = found.is_exact.then_some(found.path);
                    self.steps_to(steps, path, self.number(next), node)
                }
                Terminator::Assert { cond, kind, next } => Terminator::Assert {
                    cond,
                    kind,
                    next: self.number(next),
                },
                Terminator::Return => Terminator::Return,
            };
            let end = index::from_usize(self.statements.len());
            blocks.push(Block {
                statements: start..end,
                terminator,
                node,
            });
            start = end;
        }
        debug_assert_eq!(blocks.len(), self.kept_count);

        for nth in 0..self.added.len() {
            let Added {
                cleared,
                terminator,
                node,
            } = self.added[nth];
            if let Some(path) = cleared {
                self.set_flags(path, false, node);
            }
            let end = index::from_usize(self.statements.len());
            blocks.push(Block {
                statements: start..end,
                terminator,
                node,
            });
            start = end;
        }
        self.mir.blocks = blocks;
        self.mir.statements = mem::take(&mut self.statements);
        self.mir.nodes = mem::take(&mut self.nodes);
        self.mir.cases = mem::take(&mut self.cases);
    }

    /// The end of a block whose `Drop` became `steps`, on the way to `next`: of the path
    /// `path`, or of a place that is none. Each step after the first is a block of its own,
    /// and so is the drop a flag guards; where the path has flags, a last block writes
    /// `false` to them.
    fn steps_to(
        &mut self,
        steps: Range<usize>,
        path: Option<MovePathId>,
        next: BlockId,
        node: NodeId,
    ) -> Terminator {
        let has_flag = |path| self.flag(path).is_some();
        let cleared = path.filter(|&path| self.flow.paths.with_inner(path).any(has_flag));
        let mut after = if cleared.is_some() {
            self.add(Added {
                cleared,
                terminator: Terminator::Goto(next),
                node,
            })
        } else {
            next
        };
        // From the last step back: each goes on to the one after it.
        for nth in steps.clone().rev() {
            let Step { place, flag } = self.steps[nth];
            let drop = Terminator::Drop { place, next: after };
            let terminator = match flag {
                None => drop,
                Some(flag) => {
                    let flag = self.flag(flag);
                    let flag = flag.expect("a path a step reads the flag of has one");
                    let dropped = self.add(Added {
                        cleared: None,
                        terminator: drop,
                        node,
                    });
                    let cases = self.cases.intern(&[Case {
                        value: 0,
                        target: after,
                    }]);
                    Terminator::Switch {
                        value: Operand::Copy(Place::whole(flag)),
                        cases,
                        otherwise: dropped,
                    }
                }
            };
            if nth == steps.start {
                return terminator;
            }
            after = self.add(Added {
                cleared: None,
                terminator,
                node,
            });
        }
        unreachable!("a `Drop` that stays has a first step")
    }
}
