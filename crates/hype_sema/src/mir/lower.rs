use alloc::vec;
use alloc::vec::Vec;
use core::mem;

use hype_collections::{SliceInterner, Table, index};
use hype_syntax::NodeId;

use crate::hir::{Binding, BindingId, Expr, ExprId, Hir, LogicOp};
use crate::mir::{
    Block, BlockId, Case, Local, LocalId, Mir, Operand, Place, Point, Projection, Rvalue,
    Statement, Terminator,
};
use crate::program::Program;
use crate::program::ty::{TyId, TyKind};

/// A body lowered, and what its checks say of it with.
#[derive(Debug)]
pub(crate) struct Lowered {
    pub(crate) mir: Mir,
    /// In the order of the blocks, and of the statements in each.
    pub(crate) reads: Vec<Read>,
}

/// Where a statement or a block's end reads, lends or moves a place the body names: what an
/// error about it points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) at: Point,
    pub(crate) place: Place,
    /// Where the place is written.
    pub(crate) node: NodeId,
}

impl Lowered {
    /// Where the read of `place` at a point is written: of a place the body names, which has
    /// one at every point that reads it.
    pub(crate) fn read(&self, at: Point, place: Place) -> NodeId {
        self.find_read(at, place)
            .expect("a place the body names is read where it is written")
    }

    /// Where the read of `place` at a point is written, where the body names the place.
    pub(crate) fn find_read(&self, at: Point, place: Place) -> Option<NodeId> {
        let mut reads = self.reads.iter();
        let read = reads.find(|read| read.at == at && read.place == place);
        read.map(|read| read.node)
    }
}

/// Builds the [`Mir`] of one checked body. The body has no error: every expression has its
/// type, and every name what it stands for.
///
/// What is evaluated first in the source runs first: an operand read from a binding is
/// copied out before a later operand that could assign to the binding runs.
///
/// A local that is no parameter has its storage from where it is declared to where its scope
/// ends, and one whose type needs it a drop there, at every way out of the scope: a binding
/// to its block's end, in reverse of the order declared; a temporary to the end of its
/// statement, of a block's last expression, of a condition or of an operand of `&&` and
/// `||`, as Rust ends one. A parameter has its drop where the function returns, and a place
/// that is assigned to before its new value is written.
pub(crate) struct Lowerer<'a> {
    program: &'a Program,
    hir: &'a Hir,
    /// Every block begun, those nothing reaches among them: a `return` ends one and what is
    /// written after it starts another, which [`finish`](Self::finish) leaves out.
    blocks: Vec<Pending>,
    /// The blocks in the order entered, which is the order their statements are in and the
    /// order the body's blocks get.
    entered: Vec<BlockId>,
    statements: Vec<Statement>,
    nodes: Vec<NodeId>,
    /// Each read of a place the body names, in the order made. Its point's statement counts
    /// from the body's first until [`finish`](Self::finish) counts it from its block's, and
    /// its block is the one whose run of the reads it is in.
    reads: Vec<Read>,
    /// The reads of the assignment or the end of a block that comes next, until it is
    /// written and they get its point.
    pending: Vec<(Place, NodeId)>,
    /// The locals whose storage is live where the lowering stands, in the order begun: the
    /// innermost scope's last.
    live: Vec<LocalId>,
    /// The temporaries of the conditions being branched on, which each way on ends for
    /// itself: the innermost condition's last.
    parked: Vec<LocalId>,
    locals: Table<Local>,
    projections: SliceInterner<Projection>,
    operands: SliceInterner<Operand>,
    /// By the blocks' numbers before the unreached are left out.
    cases: SliceInterner<Case>,
    /// The block statements go to.
    current: BlockId,
    /// The local of each binding declared so far, by the binding's index.
    binding_locals: Vec<Option<LocalId>>,
    /// The loops around the place being lowered, the innermost last.
    loops: Vec<Loop>,
    /// The operands of the lists being built, the innermost last.
    operand_stack: Vec<Operand>,
    /// The projection of a place being built.
    projection: Vec<Projection>,
}

/// A block while the body is lowered.
#[derive(Debug)]
struct Pending {
    /// Where its statements start: it takes every statement until it ends.
    start: u32,
    /// Where its reads start: it takes every read until it ends.
    reads_start: usize,
    end: Option<End>,
}

/// How a block ended.
#[derive(Debug, Clone, Copy)]
struct End {
    /// Where its statements end.
    statement: u32,
    reads_end: usize,
    terminator: Terminator,
    /// Where the terminator was written.
    node: NodeId,
}

#[derive(Debug, Clone, Copy)]
struct Loop {
    /// Where `continue` goes.
    next: BlockId,
    /// Where `break` goes.
    exit: BlockId,
    /// How many locals are live around the loop: a `break` and a `continue` end the rest.
    live: usize,
}

/// Where the value of an expression goes.
#[derive(Debug, Clone, Copy)]
enum Dest {
    /// Nowhere: the expression runs for what it does.
    Discard,
    /// To a place nothing in the expression reads, as it holds no value yet.
    Init(Place),
    /// To a place that holds a value, which the expression may read until it is done: one
    /// of a type whose values end with no drop.
    Assign(Place),
}

impl Dest {
    const fn place(self) -> Option<Place> {
        match self {
            Self::Discard => None,
            Self::Init(place) | Self::Assign(place) => Some(place),
        }
    }
}

impl<'a> Lowerer<'a> {
    /// A body that returns `ret`, lowered.
    pub(crate) fn run(program: &'a Program, hir: &'a Hir, ret: TyId) -> Lowered {
        let mut projections = SliceInterner::new();
        let whole = projections.intern(&[]);
        debug_assert_eq!(whole, Place::WHOLE);
        let mut lowerer = Self {
            program,
            hir,
            blocks: vec![Pending {
                start: 0,
                reads_start: 0,
                end: None,
            }],
            entered: vec![Mir::ENTRY],
            statements: Vec::new(),
            nodes: Vec::new(),
            reads: Vec::new(),
            pending: Vec::new(),
            live: Vec::new(),
            parked: Vec::new(),
            locals: Table::new(),
            projections,
            operands: SliceInterner::new(),
            cases: SliceInterner::new(),
            current: Mir::ENTRY,
            binding_locals: vec![None; index::to_usize(hir.bindings.len())],
            loops: Vec::new(),
            operand_stack: Vec::new(),
            projection: Vec::new(),
        };
        let result = lowerer.locals.push(Local {
            ty: ret,
            name: None,
        });
        debug_assert_eq!(result, Mir::RESULT);
        for (nth, binding) in (0..hir.param_count).zip(hir.bindings.ids()) {
            let local = lowerer.declare(binding);
            debug_assert_eq!(local, Mir::param(nth));
        }
        let result = Place::whole(Mir::RESULT);
        let node = hir.nodes[hir.root];
        lowerer.lower(hir.root, Dest::Init(result));
        debug_assert!(lowerer.live.is_empty());
        lowerer.end_params(node);
        lowerer.end(Terminator::Return, node);
        debug_assert!(lowerer.loops.is_empty());
        debug_assert!(lowerer.operand_stack.is_empty());
        debug_assert!(lowerer.parked.is_empty());
        lowerer.finish()
    }

    /// The local of a binding that is declared.
    fn local(&self, binding: BindingId) -> LocalId {
        let local = self.binding_locals[index::to_usize(binding.index())];
        local.expect("a binding is declared before it is read")
    }

    /// The local of a binding, which is declared here.
    fn declare(&mut self, binding: BindingId) -> LocalId {
        let Binding { name, ty, .. } = self.hir.bindings[binding];
        let local = self.locals.push(Local {
            ty,
            name: Some(name),
        });
        self.binding_locals[index::to_usize(binding.index())] = Some(local);
        local
    }

    /// A local of its own for a value in between, which lives to the end of the scope the
    /// lowering stands in. `node` is what needs it.
    fn temp(&mut self, ty: TyId, node: NodeId) -> Place {
        let local = self.locals.push(Local { ty, name: None });
        self.begin(local, node);
        Place::whole(local)
    }

    /// Where the value of `expr` goes: the place of `dest`, or a local of its own for a
    /// value that is discarded and still has to be made.
    fn place_of(&mut self, dest: Dest, expr: ExprId) -> Place {
        match dest.place() {
            Some(place) => place,
            None => self.temp(self.ty(expr), self.hir.nodes[expr]),
        }
    }

    /// The storage of a local begins, to end with the scope the lowering stands in.
    fn begin(&mut self, local: LocalId, node: NodeId) {
        self.statements.push(Statement::StorageLive(local));
        self.nodes.push(node);
        self.live.push(local);
    }

    /// A local ends: the value it holds, then its storage. `node` is what ends it.
    fn end_local(&mut self, local: LocalId, node: NodeId) {
        debug_assert!(self.pending.is_empty(), "a read is of what is written next");
        self.drop_local(local, node);
        self.statements.push(Statement::StorageDead(local));
        self.nodes.push(node);
    }

    /// The value a local holds ends, where its type has one that does.
    fn drop_local(&mut self, local: LocalId, node: NodeId) {
        if self.program.needs_drop(self.locals[local].ty) {
            self.drop_place(Place::whole(local), node);
        }
    }

    /// The value a place holds ends. Whether it holds one there is decided later, by
    /// [`Elaborator`](crate::mir::elaborate::Elaborator), which counts on the block entered
    /// here following the drop with no other way to it.
    fn drop_place(&mut self, place: Place, node: NodeId) {
        let next = self.block();
        self.end(Terminator::Drop { place, next }, node);
        self.enter(next);
    }

    /// Ends the locals that began after the first `mark` did, the last first, on a way out
    /// of their scopes that leaves what is written after it to them.
    fn end_above(&mut self, mark: usize, node: NodeId) {
        for nth in (mark..self.live.len()).rev() {
            self.end_local(self.live[nth], node);
        }
    }

    /// Ends the scope of the locals that began after the first `mark` did.
    fn exit(&mut self, mark: usize, node: NodeId) {
        self.end_above(mark, node);
        self.live.truncate(mark);
    }

    /// Sets the locals that began after the first `mark` did aside, for each way a branch
    /// goes on to end them: where the ones set aside start.
    fn park(&mut self, mark: usize) -> usize {
        let parked = self.parked.len();
        self.parked.extend(self.live.drain(mark..));
        parked
    }

    /// Ends the locals set aside from `parked` on, the last first, on one of the ways on.
    fn end_parked(&mut self, parked: usize, node: NodeId) {
        for nth in (parked..self.parked.len()).rev() {
            self.end_local(self.parked[nth], node);
        }
    }

    /// The parameters end, the last first, where the function returns: their values, as
    /// their storage is the call's.
    fn end_params(&mut self, node: NodeId) {
        for nth in (0..self.hir.param_count).rev() {
            self.drop_local(Mir::param(nth), node);
        }
    }

    /// The reads noted get the point of the assignment or the end of a block written next.
    fn settle_reads(&mut self) {
        let at = Point {
            block: self.current,
            statement: index::from_usize(self.statements.len()),
        };
        let reads = self.pending.drain(..);
        self.reads
            .extend(reads.map(|(place, node)| Read { at, place, node }));
    }

    fn push(&mut self, place: Place, value: Rvalue, node: NodeId) {
        self.settle_reads();
        self.statements.push(Statement::Assign(place, value));
        self.nodes.push(node);
    }

    /// A block that is entered later.
    fn block(&mut self) -> BlockId {
        let block = BlockId::new(index::from_usize(self.blocks.len()));
        // The starts are set when it is entered.
        self.blocks.push(Pending {
            start: 0,
            reads_start: 0,
            end: None,
        });
        block
    }

    /// Ends the block statements go to. One is entered before the next statement.
    fn end(&mut self, terminator: Terminator, node: NodeId) {
        self.settle_reads();
        let end = End {
            statement: index::from_usize(self.statements.len()),
            reads_end: self.reads.len(),
            terminator,
            node,
        };
        let block = &mut self.blocks[index::to_usize(self.current.index())];
        debug_assert!(block.end.is_none());
        block.end = Some(end);
    }

    /// Statements go to `block` from here: one that has none yet, after the last has ended.
    fn enter(&mut self, block: BlockId) {
        debug_assert!(
            self.blocks[index::to_usize(self.current.index())]
                .end
                .is_some()
        );
        let start = index::from_usize(self.statements.len());
        let entered = &mut self.blocks[index::to_usize(block.index())];
        debug_assert!(entered.end.is_none());
        entered.start = start;
        entered.reads_start = self.reads.len();
        self.current = block;
        self.entered.push(block);
    }

    /// Ends the block where control leaves for good, as at a `return`: what is written after
    /// it goes to a block nothing reaches.
    fn leave(&mut self, terminator: Terminator, node: NodeId) {
        self.end(terminator, node);
        let unreached = self.block();
        self.enter(unreached);
    }

    fn ty(&self, expr: ExprId) -> TyId {
        self.hir.tys[expr]
    }

    /// The operand that reads a place holding a value of the type `ty`: what is not copied
    /// leaves the place.
    fn read(&self, place: Place, ty: TyId) -> Operand {
        if self.program.is_copy(ty) {
            Operand::Copy(place)
        } else {
            Operand::Move(place)
        }
    }

    /// Notes that the assignment or the end of a block that comes next reads `place`, which
    /// is written at `node`.
    fn note_read(&mut self, place: Place, node: NodeId) {
        self.pending.push((place, node));
    }

    /// The operand that reads the place a place expression names, for the statement or the
    /// end of a block that comes next.
    fn read_named(&mut self, expr: ExprId) -> Operand {
        // What is moved is named by the place, not by the `.move()` after it, and leaves the
        // place whatever its type.
        if let Expr::Move(moved) = self.hir.exprs[expr] {
            let place = self.place(moved);
            self.note_read(place, self.hir.nodes[moved]);
            return Operand::Move(place);
        }
        let place = self.place(expr);
        self.note_read(place, self.hir.nodes[expr]);
        self.read(place, self.ty(expr))
    }

    /// Whether an expression reads a place where it stands: a binding, a part of one, what a
    /// reference refers to, or one of them moved.
    fn is_read(&self, expr: ExprId) -> bool {
        matches!(
            self.hir.exprs[expr],
            Expr::Binding(_) | Expr::Field { .. } | Expr::Deref(_) | Expr::Move(_)
        )
    }

    /// Lowers an expression, its value going to `dest`. A value with no bytes is written
    /// nowhere.
    fn lower(&mut self, expr: ExprId, dest: Dest) {
        let hir = self.hir;
        let node = hir.nodes[expr];
        match hir.exprs[expr] {
            Expr::Literal(value) => {
                if let Some(place) = dest.place()
                    && self.program.types[self.ty(expr)] != TyKind::Unit
                {
                    self.push(place, Rvalue::Use(Operand::Const(value)), node);
                }
            }
            // A place is read with nowhere for its value to go too: one that holds none is
            // not read, and one that is moved out of holds none after.
            Expr::Binding(_) | Expr::Field { .. } | Expr::Deref(_) | Expr::Move(_) => {
                let value = self.read_named(expr);
                debug_assert!(
                    dest.place().is_some()
                        || matches!(hir.exprs[expr], Expr::Move(_))
                        || matches!(value, Operand::Copy(_)),
                    "only what is copied is read to be discarded"
                );
                let dest = self.place_of(dest, expr);
                self.push(dest, Rvalue::Use(value), node);
            }
            Expr::Let { .. } => unreachable!("a `let` is a statement of a block"),
            Expr::Call { callee, args } => {
                let mark = self.operand_stack.len();
                let args = &hir.lists[args];
                self.push_operands(args.len(), |nth| args[nth]);
                let args = self.operands.intern(&self.operand_stack[mark..]);
                self.operand_stack.truncate(mark);
                let dest = self.place_of(dest, expr);
                let next = self.block();
                let call = Terminator::Call {
                    callee,
                    args,
                    dest,
                    next,
                };
                self.end(call, node);
                self.enter(next);
            }
            Expr::Struct { inits } => self.lower_struct(expr, &hir.lists[inits], dest),
            Expr::Init { .. } => unreachable!("an `Init` stands in a struct value alone"),
            // An operation runs with nowhere for its value to go too, as it may panic.
            Expr::Unary { op, operand } => {
                let operand = self.operand(operand);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::Unary { op, operand }, node);
            }
            Expr::Binary { op, lhs, rhs } => {
                let [lhs, rhs] = self.operand_pair(lhs, rhs);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::Binary { op, lhs, rhs }, node);
            }
            Expr::Logic { op, lhs, rhs } => match dest {
                Dest::Init(place) => self.lower_logic(op, lhs, rhs, place, node),
                // The right side may read the place, which the left side's value is in by
                // then.
                Dest::Assign(place) => {
                    let value = self.temp(self.ty(expr), node);
                    self.lower_logic(op, lhs, rhs, value, node);
                    self.push(place, Rvalue::Use(Operand::Copy(value)), node);
                }
                Dest::Discard => {
                    let value = self.temp(self.ty(expr), node);
                    self.lower_logic(op, lhs, rhs, value, node);
                }
            },
            Expr::Assign {
                op: None,
                place,
                value,
            } => {
                let ty = self.ty(place);
                let place = self.place(place);
                if self.program.needs_drop(ty) {
                    // As Rust: the new value is made, what the place holds ends, and the
                    // new value is written. One read where it is, from another local, is
                    // read as it is written: nothing in between runs to tell.
                    let is_apart = self.is_read(value)
                        && self.is_inert(value)
                        && self.local_of(value) != place.local;
                    let made = (!is_apart).then(|| self.operand_in_temp(value));
                    self.drop_place(place, node);
                    let value = made.unwrap_or_else(|| self.operand(value));
                    self.push(place, Rvalue::Use(value), node);
                } else if place.projection == Place::WHOLE {
                    self.lower(value, Dest::Assign(place));
                } else {
                    // A part is written by one statement, the assignment's: what is wrong
                    // with writing it is reported there.
                    let value = self.operand(value);
                    self.push(place, Rvalue::Use(value), node);
                }
            }
            Expr::Assign {
                op: Some(op),
                place,
                value,
            } => {
                // What the place is is found once, and it is read before the value runs, as
                // `place = place op value` reads.
                let ty = self.ty(place);
                let place_node = hir.nodes[place];
                let place = self.place(place);
                self.note_read(place, place_node);
                let mut lhs = self.read(place, ty);
                if !self.is_inert(value) {
                    let before = self.temp(ty, place_node);
                    self.push(before, Rvalue::Use(lhs), place_node);
                    lhs = self.read(before, ty);
                }
                let rhs = self.operand(value);
                self.push(place, Rvalue::Binary { op, lhs, rhs }, node);
            }
            Expr::Ref { borrow, place } => {
                let place_node = hir.nodes[place];
                let place = self.place(place);
                self.note_read(place, place_node);
                let dest = self.place_of(dest, expr);
                self.push(dest, Rvalue::Ref { borrow, place }, node);
            }
            Expr::Drop(value) => self.lower(value, Dest::Discard),
            Expr::Block { stmts, tail } => {
                let block = self.live.len();
                for &statement in &hir.lists[stmts] {
                    let node = hir.nodes[statement];
                    // A binding lives to the block's end, and what its value is made with
                    // to the statement's.
                    let (statement, dest) = match hir.exprs[statement] {
                        Expr::Let { binding, value } => {
                            let local = self.declare(binding);
                            self.begin(local, node);
                            (value, Dest::Init(Place::whole(local)))
                        }
                        _ => (statement, Dest::Discard),
                    };
                    let mark = self.live.len();
                    self.lower(statement, dest);
                    self.exit(mark, node);
                }
                // What the last expression is made with ends before the block's bindings.
                if let Some(tail) = tail {
                    let mark = self.live.len();
                    self.lower(tail, dest);
                    self.exit(mark, hir.nodes[tail]);
                }
                self.exit(block, node);
            }
            Expr::If {
                cond,
                then,
                otherwise,
            } => {
                let cond_node = hir.nodes[cond];
                let mark = self.live.len();
                let value = self.operand(cond);
                let has_temps = self.live.len() > mark;
                let then_block = self.block();
                // The way past the `then`: an `else`, or where what the condition was made
                // with ends for the way that takes none.
                let else_block = (otherwise.is_some() || has_temps).then(|| self.block());
                let join = self.block();
                let cases = self.cases.intern(&[Case {
                    value: 0,
                    target: else_block.unwrap_or(join),
                }]);
                let switch = Terminator::Switch {
                    value,
                    cases,
                    otherwise: then_block,
                };
                self.end(switch, cond_node);
                let parked = self.park(mark);
                self.enter(then_block);
                self.end_parked(parked, cond_node);
                // With no `else` the block gives no value.
                self.lower(
                    then,
                    if otherwise.is_some() {
                        dest
                    } else {
                        Dest::Discard
                    },
                );
                self.end(Terminator::Goto(join), node);
                if let Some(else_block) = else_block {
                    self.enter(else_block);
                    self.end_parked(parked, cond_node);
                    if let Some(otherwise) = otherwise {
                        self.lower(otherwise, dest);
                    }
                    self.end(Terminator::Goto(join), node);
                }
                self.parked.truncate(parked);
                self.enter(join);
            }
            Expr::While { cond, body } => {
                let (head, body_block, exit) = (self.block(), self.block(), self.block());
                self.end(Terminator::Goto(head), node);
                self.enter(head);
                let cond_node = hir.nodes[cond];
                let live = self.live.len();
                // Outside the loop: a `break` in the condition leaves the loop around this one.
                let value = self.operand(cond);
                // Where what the condition was made with ends for the way out: a `break`
                // comes from where it has ended.
                let done = if self.live.len() > live {
                    self.block()
                } else {
                    exit
                };
                let cases = self.cases.intern(&[Case {
                    value: 0,
                    target: done,
                }]);
                let switch = Terminator::Switch {
                    value,
                    cases,
                    otherwise: body_block,
                };
                self.end(switch, cond_node);
                let parked = self.park(live);
                if done != exit {
                    self.enter(done);
                    self.end_parked(parked, cond_node);
                    self.end(Terminator::Goto(exit), cond_node);
                }
                self.enter(body_block);
                self.end_parked(parked, cond_node);
                self.parked.truncate(parked);
                let around = Loop {
                    next: head,
                    exit,
                    live,
                };
                self.lower_loop_body(body, around, node);
            }
            Expr::Loop { body } => {
                let (body_block, exit) = (self.block(), self.block());
                self.end(Terminator::Goto(body_block), node);
                self.enter(body_block);
                let around = Loop {
                    next: body_block,
                    exit,
                    live: self.live.len(),
                };
                self.lower_loop_body(body, around, node);
            }
            Expr::Break => {
                let around = *self.loops.last().expect("a `break` is inside a loop");
                self.end_above(around.live, node);
                self.leave(Terminator::Goto(around.exit), node);
            }
            Expr::Continue => {
                let around = *self.loops.last().expect("a `continue` is inside a loop");
                self.end_above(around.live, node);
                self.leave(Terminator::Goto(around.next), node);
            }
            Expr::Return(value) => {
                if let Some(value) = value {
                    self.lower(value, Dest::Init(Place::whole(Mir::RESULT)));
                }
                self.end_above(0, node);
                self.end_params(node);
                self.leave(Terminator::Return, node);
            }
            Expr::Error => unreachable!("a body with an error is not lowered"),
        }
    }

    /// The body of a loop, in the block entered: it runs, then goes to `around.next`, and
    /// what follows the loop goes to `around.exit`.
    fn lower_loop_body(&mut self, body: ExprId, around: Loop, node: NodeId) {
        self.loops.push(around);
        self.lower(body, Dest::Discard);
        self.loops.pop();
        self.end(Terminator::Goto(around.next), node);
        self.enter(around.exit);
    }

    /// `&&` or `||` into a place neither side reads: the left side's value, and the right
    /// side's over it where the left does not decide.
    fn lower_logic(&mut self, op: LogicOp, lhs: ExprId, rhs: ExprId, place: Place, node: NodeId) {
        let mark = self.live.len();
        self.lower(lhs, Dest::Init(place));
        self.exit(mark, self.hir.nodes[lhs]);
        let (rhs_block, join) = (self.block(), self.block());
        // `false` decides an `&&`, and `true` an `||`.
        let (on_false, on_true) = match op {
            LogicOp::And => (join, rhs_block),
            LogicOp::Or => (rhs_block, join),
        };
        let cases = self.cases.intern(&[Case {
            value: 0,
            target: on_false,
        }]);
        let switch = Terminator::Switch {
            value: Operand::Copy(place),
            cases,
            otherwise: on_true,
        };
        self.end(switch, node);
        self.enter(rhs_block);
        self.lower(rhs, Dest::Init(place));
        self.exit(mark, self.hir.nodes[rhs]);
        self.end(Terminator::Goto(join), node);
        self.enter(join);
    }

    /// A struct value: its fields' values in the order written, then the struct from them in
    /// the order declared.
    fn lower_struct(&mut self, expr: ExprId, inits: &[ExprId], dest: Dest) {
        let hir = self.hir;
        let node = hir.nodes[expr];
        let init = |nth: usize| match hir.exprs[inits[nth]] {
            Expr::Init { field, value } => (field, value),
            other => unreachable!("{other:?} is no `Init`"),
        };
        let mark = self.operand_stack.len();
        self.push_operands(inits.len(), |nth| init(nth).1);
        // A struct nothing takes is made too: what is moved into it has left its place.
        let place = self.place_of(dest, expr);
        // Each field is set once, so every place of the second run is written.
        self.operand_stack.extend_from_within(mark..);
        for nth in 0..inits.len() {
            let declared = mark + inits.len() + index::to_usize(init(nth).0);
            self.operand_stack[declared] = self.operand_stack[mark + nth];
        }
        let fields = self
            .operands
            .intern(&self.operand_stack[mark + inits.len()..]);
        self.operand_stack.truncate(mark);
        let ty = self.ty(expr);
        // An assignment makes it in a local of its own, so no field reads the place the
        // fields before it are in by then.
        debug_assert!(!matches!(dest, Dest::Assign(_)));
        self.push(place, Rvalue::Aggregate { ty, fields }, node);
    }

    /// The value of an expression as an operand, read where it is or from a local of its own.
    fn operand(&mut self, expr: ExprId) -> Operand {
        match self.hir.exprs[expr] {
            Expr::Literal(value) => Operand::Const(value),
            _ if self.is_read(expr) => self.read_named(expr),
            _ => self.operand_in_temp(expr),
        }
    }

    fn operand_in_temp(&mut self, expr: ExprId) -> Operand {
        let ty = self.ty(expr);
        let value = self.temp(ty, self.hir.nodes[expr]);
        self.lower(expr, Dest::Init(value));
        self.read(value, ty)
    }

    /// Whether evaluating the expression writes to no place: a literal, a binding, a part of
    /// one or what a reference in one refers to, or one of these moved. A part of what is
    /// moved is none: the move goes to a local of its own first.
    fn is_inert(&self, expr: ExprId) -> bool {
        let mut expr = match self.hir.exprs[expr] {
            Expr::Move(place) => place,
            _ => expr,
        };
        loop {
            match self.hir.exprs[expr] {
                Expr::Literal(_) | Expr::Binding(_) => return true,
                Expr::Field { base, .. } => expr = base,
                Expr::Deref(reference) => expr = reference,
                _ => return false,
            }
        }
    }

    /// The local an expression that writes to no place reads, or reads a part of.
    fn local_of(&self, expr: ExprId) -> LocalId {
        let mut expr = expr;
        loop {
            expr = match self.hir.exprs[expr] {
                Expr::Binding(binding) => return self.local(binding),
                Expr::Move(place) => place,
                Expr::Field { base, .. } => base,
                Expr::Deref(reference) => reference,
                other => unreachable!("{other:?} names no place"),
            };
        }
    }

    /// Pushes the operands of `count` expressions that are evaluated one after another, on
    /// the operand stack. One that reads a place is copied to a local of its own where an
    /// expression after it may assign to the place.
    fn push_operands(&mut self, count: usize, expr: impl Fn(usize) -> ExprId) {
        let last_active = (0..count).rev().find(|&nth| !self.is_inert(expr(nth)));
        for nth in 0..count {
            let expr = expr(nth);
            let is_read = self.is_read(expr);
            let operand = if is_read && last_active.is_some_and(|active| nth < active) {
                self.operand_in_temp(expr)
            } else {
                self.operand(expr)
            };
            self.operand_stack.push(operand);
        }
    }

    fn operand_pair(&mut self, lhs: ExprId, rhs: ExprId) -> [Operand; 2] {
        let mark = self.operand_stack.len();
        self.push_operands(2, |nth| [lhs, rhs][nth]);
        let pair = [self.operand_stack[mark], self.operand_stack[mark + 1]];
        self.operand_stack.truncate(mark);
        pair
    }

    /// Where the value of an expression is: a binding's local, a field of a place, what a
    /// reference in a place refers to, or a local of its own the expression is evaluated
    /// into.
    fn place(&mut self, expr: ExprId) -> Place {
        match self.hir.exprs[expr] {
            Expr::Binding(binding) => Place::whole(self.local(binding)),
            Expr::Field { base, field } => {
                let base = self.place(base);
                self.part(base, Projection::Field(field))
            }
            Expr::Deref(reference) => {
                let reference = self.place(reference);
                self.part(reference, Projection::Deref)
            }
            _ => {
                let value = self.temp(self.ty(expr), self.hir.nodes[expr]);
                self.lower(expr, Dest::Init(value));
                value
            }
        }
    }

    /// What a place holds one step inwards.
    fn part(&mut self, of: Place, step: Projection) -> Place {
        self.projection.clear();
        self.projection.extend(&self.projections[of.projection]);
        self.projection.push(step);
        Place {
            local: of.local,
            projection: self.projections.intern(&self.projection),
        }
    }

    /// The body, without the blocks nothing reaches.
    fn finish(mut self) -> Lowered {
        let ended = "a block that is reached has its end";
        let mut is_reached = vec![false; self.blocks.len()];
        let mut found = vec![Mir::ENTRY];
        while let Some(block) = found.pop() {
            let slot = index::to_usize(block.index());
            if mem::replace(&mut is_reached[slot], true) {
                continue;
            }
            match self.blocks[slot].end.expect(ended).terminator {
                Terminator::Goto(target) => found.push(target),
                Terminator::Switch {
                    cases, otherwise, ..
                } => {
                    found.extend(self.cases[cases].iter().map(|case| case.target));
                    found.push(otherwise);
                }
                Terminator::Call { next, .. } | Terminator::Drop { next, .. } => found.push(next),
                Terminator::Return => {}
            }
        }
        // The number each reached block has among them, in the order entered.
        let mut numbers = vec![Mir::ENTRY; self.blocks.len()];
        let is_reached = |block: &&BlockId| is_reached[index::to_usize(block.index())];
        for (number, block) in (0..).zip(self.entered.iter().filter(is_reached)) {
            numbers[index::to_usize(block.index())] = BlockId::new(number);
        }
        let number = |block: BlockId| numbers[index::to_usize(block.index())];

        let mut blocks = Table::new();
        let mut statements = Vec::with_capacity(self.statements.len());
        let mut nodes = Vec::with_capacity(self.nodes.len());
        let mut cases = SliceInterner::new();
        let mut case_list = Vec::new();
        let mut reads = Vec::with_capacity(self.reads.len());
        for &id in self.entered.iter().filter(is_reached) {
            let block = &self.blocks[index::to_usize(id.index())];
            let End {
                statement: end,
                reads_end,
                terminator,
                node,
            } = block.end.expect(ended);
            let run = index::to_usize(block.start)..index::to_usize(end);
            let start = index::from_usize(statements.len());
            statements.extend_from_slice(&self.statements[run.clone()]);
            nodes.extend_from_slice(&self.nodes[run]);
            for read in &self.reads[block.reads_start..reads_end] {
                debug_assert_eq!(read.at.block, id);
                let at = Point {
                    block: number(id),
                    statement: read.at.statement - block.start,
                };
                reads.push(Read { at, ..*read });
            }
            let terminator = match terminator {
                Terminator::Goto(target) => Terminator::Goto(number(target)),
                Terminator::Switch {
                    value,
                    cases: old,
                    otherwise,
                } => {
                    case_list.clear();
                    case_list.extend(self.cases[old].iter().map(|case| Case {
                        value: case.value,
                        target: number(case.target),
                    }));
                    Terminator::Switch {
                        value,
                        cases: cases.intern(&case_list),
                        otherwise: number(otherwise),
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
                    next: number(next),
                },
                Terminator::Drop { place, next } => Terminator::Drop {
                    place,
                    next: number(next),
                },
                Terminator::Return => Terminator::Return,
            };
            blocks.push(Block {
                statements: start..index::from_usize(statements.len()),
                terminator,
                node,
            });
        }
        let mir = Mir {
            blocks,
            statements,
            nodes,
            locals: mem::take(&mut self.locals),
            projections: mem::take(&mut self.projections),
            operands: mem::take(&mut self.operands),
            cases,
            param_count: self.hir.param_count,
        };
        Lowered { mir, reads }
    }
}
