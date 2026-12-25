use alloc::format;
use alloc::vec;
use alloc::vec::Vec;
use core::array;
use core::mem;
use core::ops::Range;

use collections::{SliceInterner, Table, index};
use source::FileId;
use syntax::{IntType, Mutability, NodeId, RangeLimits};
use target::{Arch, Os, Target};

use crate::hir::{
    Binding, BindingId, Borrow, CaptureBy, ClosureBody, Env, Expr, ExprId, Hir, LogicOp, Pat,
    PatId, Role,
};
use crate::mir::constant_writer::ConstantWriter;
use crate::mir::move_paths::{Effect, MovePaths};
use crate::mir::{
    Block, BlockId, Callee, Case, Local, LocalId, LocalName, Measure, Mir, Operand, Place, Point,
    Projection, Rvalue, Statement, Step, Terminator,
};
use crate::program::Program;
use crate::program::def::DefId;
use crate::program::intrinsic::Intrinsic;
use crate::program::lang::LangItem;
use crate::program::lang_operator::LangOperator;
use crate::program::package::Symbol;
use crate::program::trait_ref::TraitRef;
use crate::program::ty::{Arg, ArgsId, DynTy, ThreadMarks, TyId, TyKind};
use crate::value::bin_op::BinOp;
use crate::value::panic_kind::PanicKind;
use crate::value::{Value, ValueId};

/// A body lowered, and what its checks say of it with.
#[derive(Debug)]
pub(crate) struct Lowered {
    pub(crate) mir: Mir,
    /// In the order of the blocks, and of the statements in each.
    pub(crate) reads: Vec<Read>,
    /// What the body has of its caller, and for each effect.
    pub(crate) given: Vec<Given>,
    /// The values of the body's `with`s.
    pub(crate) implementations: Vec<Implementation>,
    /// The locals of constants a reference is taken to that end with their statement, as their
    /// types are not `Copy`.
    pub(crate) uncopied: Vec<LocalId>,
    /// Whether it holds a branch that a `comptime` does not choose, which is checked and not run.
    pub(crate) has_unchosen: bool,
}

/// Which branches of a `comptime if` and a `comptime match` are lowered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Branches {
    /// Each that is checked, as if any of them could run.
    All,
    Chosen,
}

/// A place that holds what the body was given, or what it passes for an effect.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Given {
    pub(crate) place: Place,
    pub(crate) given: GivenAs,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum GivenAs {
    /// What is passed for the effect: a parameter's, a capture's or a `with`'s.
    Effect(DefId),
    /// A parameter's value, or what a closure captured, of this name.
    Value(Symbol),
}

/// The value of a `with` of `effect`, written at `node`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Implementation {
    pub(crate) effect: DefId,
    pub(crate) local: LocalId,
    pub(crate) node: NodeId,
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
    /// Where the read of `place` at a point is written, or else what reads it there.
    pub(crate) fn read(&self, at: Point, place: Place) -> NodeId {
        self.find_read(at, place)
            .unwrap_or_else(|| self.mir.node_of(at))
    }

    /// Where the read of `place` at a point is written, where the body names the place.
    pub(crate) fn find_read(&self, at: Point, place: Place) -> Option<NodeId> {
        let mut reads = self.reads.iter();
        let read = reads.find(|read| read.at == at && read.place == place);
        read.map(|read| read.node)
    }

    /// Each part the body moves out of a value whose type has a destructor, or takes apart
    /// whole, to `found`, with where it is written and the type: the destructor runs on the
    /// whole value, as rustc refuses a move out of a type that implements `Drop`.
    pub(crate) fn moves_out_of_destroyed(
        &self,
        program: &Program,
        found: &mut Vec<(NodeId, TyId)>,
    ) {
        let mir = &self.mir;
        for at in mir.points() {
            MovePaths::effects(mir, at, |effect| {
                let (place, is_whole) = match effect {
                    Effect::Move(place) => (place, false),
                    // One the body does not name is a `Box` made one of a `dyn`, whose parts
                    // the new one holds.
                    Effect::Deinit(place) if self.find_read(at, place).is_none() => return,
                    Effect::Deinit(place) => (place, true),
                    Effect::Read(_) | Effect::Write(_) | Effect::Drop(_) => return,
                };
                let projection = mir.projection(place);
                let mut ty = mir.locals[place.local].ty;
                for depth in 0..=projection.len() {
                    if depth == projection.len() && !is_whole {
                        break;
                    }
                    if let TyKind::Adt { def, .. } = program.types[ty]
                        && program.has_destructor(def)
                    {
                        let node = self.read(at, place);
                        // A pattern takes each of its parts at one place.
                        if !found.contains(&(node, ty)) {
                            found.push((node, ty));
                        }
                        return;
                    }
                    if let Some(&step) = projection.get(depth) {
                        ty = Projection::ty_of(program, ty, &[step]);
                    }
                }
            });
        }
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
/// that is assigned to before its new value is written. At each way out of a block its
/// deferred calls run, the last written first, after what its statement was made with and
/// before its bindings end, as `DESIGN.md` orders them.
pub(crate) struct Lowerer<'a> {
    program: &'a mut Program,
    /// Where the body's nodes are.
    file: FileId,
    hir: &'a Hir,
    /// The bounds that hold in the body, a run of the program's `predicates`: a value of a
    /// parameter bounded by `Copy` is copied.
    env: Range<u32>,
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
    locals: Table<Local>,
    projections: SliceInterner<Projection>,
    operands: SliceInterner<Operand>,
    /// By the blocks' numbers before the unreached are left out.
    cases: SliceInterner<Case>,
    /// The block statements go to.
    current: BlockId,
    /// The local of each binding declared so far, by the binding's index from the first that the body
    /// has: a closure's lie together, and a function with many has none of them.
    binding_locals: Vec<Option<LocalId>>,
    first_binding: u32,
    /// The loops around the place being lowered, the innermost last.
    loops: Vec<Loop>,
    /// The blocks and the arms of a `match` around the place being lowered, the innermost
    /// last.
    scopes: Vec<Scope>,
    /// The calls deferred by the blocks of `scopes`, each one's a run in the order written.
    defers: Vec<ExprId>,
    /// The choice of a side of each `|` of the case of a pattern being lowered: the `|`
    /// and the side.
    choices: Vec<(PatId, PatId)>,
    /// The bindings of the pattern being lowered.
    pat_bindings: Vec<BindingId>,
    /// The operands of the lists being built, the innermost last.
    operand_stack: Vec<Operand>,
    /// The projection of a place being built.
    projection: Vec<Projection>,
    /// How many parameters the body has, a closure's captures among them.
    param_count: u32,
    /// Where each binding is that is in no local of its own: one of its function that a closure
    /// being lowered captures, in the captures its first parameter holds or refers to, and one of
    /// an arm whose guard is being lowered, in the scrutinee.
    elsewhere: Vec<(BindingId, Place)>,
    implementations: Vec<Implementation>,
    uncopied: Vec<LocalId>,
    branches: Branches,
    has_unchosen: bool,
}

/// Which body of a [`Hir`] is lowered.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Root {
    /// Its function's, which returns `ret`.
    Function { ret: TyId },
    /// The closure at a position of its closures.
    Closure(usize),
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
    /// How many scopes are around the loop: a `break` and a `continue` leave the rest.
    scopes: usize,
}

/// A block, or an arm of a `match`, whose locals end together where it is left.
#[derive(Debug, Clone, Copy)]
struct Scope {
    /// Where its locals start in `live`.
    live: usize,
    /// Where the temporaries of its statement being lowered start in `live`: its bindings
    /// are below them.
    temps: usize,
    /// Where its deferred calls start in `defers`.
    defers: usize,
}

/// What the patterns of a `let` or a `match` do to the place they match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taking {
    /// They read it, and copy what they bind.
    Read,
    /// They take it apart: what they bind is moved out, what they leave ends, and the place
    /// holds nothing after.
    Apart,
}

/// What a pattern matches.
#[derive(Debug, Clone, Copy)]
struct Subject {
    taking: Taking,
    place: Place,
    ty: TyId,
    /// Where the place is written.
    read_node: NodeId,
}

/// What a case that matches does with the bindings of its patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Binds {
    /// Writes them, in storage begun before the value was made, as a `let`'s.
    Begun,
    /// Begins their storage and writes them, as an arm's.
    PerCase,
    /// Lends what they are to be to the arm's guard, and takes nothing.
    Lent,
}

/// The comparison an `assert` holds, and its two sides.
#[derive(Debug, Clone, Copy)]
struct Comparison {
    op: BinOp,
    sides: [ExprId; 2],
    by: Compared,
}

/// How a comparison is made.
#[derive(Debug, Clone, Copy)]
enum Compared {
    /// By the operator, of two values that are copied.
    Operator,
    /// By a function that is lent both.
    Lent { callee: DefId, generics: ArgsId },
}

/// What the patterns of a `let` or a `match` do to the place they match.

#[derive(Debug, Clone, Copy)]
enum Dest {
    /// Nowhere: the expression runs for what it does.
    Discard,
    /// To a place nothing in the expression reads, as it holds no value yet, or that an
    /// expression that `is_written_once` writes when all of it is read.
    Init(Place),
}

impl Dest {
    const fn place(self) -> Option<Place> {
        match self {
            Self::Discard => None,
            Self::Init(place) => Some(place),
        }
    }
}

impl<'a> Lowerer<'a> {
    /// A body of `hir`, of a function of the file `file`, lowered.
    pub(crate) fn run(
        program: &'a mut Program,
        file: FileId,
        hir: &'a Hir,
        root: Root,
        env: Range<u32>,
        branches: Branches,
    ) -> Lowered {
        let mut projections = SliceInterner::new();
        let whole = projections.intern(&[]);
        debug_assert_eq!(whole, Place::WHOLE);
        let mut lowerer = Self {
            program,
            file,
            hir,
            env,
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
            locals: Table::new(),
            projections,
            operands: SliceInterner::new(),
            cases: SliceInterner::new(),
            current: Mir::ENTRY,
            binding_locals: Vec::new(),
            first_binding: match root {
                Root::Function { .. } => 0,
                Root::Closure(nth) => hir.closures[nth].params.start,
            },
            loops: Vec::new(),
            scopes: Vec::new(),
            defers: Vec::new(),
            choices: Vec::new(),
            pat_bindings: Vec::new(),
            operand_stack: Vec::new(),
            projection: Vec::new(),
            param_count: 0,
            elsewhere: Vec::new(),
            implementations: Vec::new(),
            uncopied: Vec::new(),
            branches,
            has_unchosen: false,
        };
        let body = match root {
            Root::Function { ret } => {
                lowerer.locals.push(Local {
                    ty: ret,
                    name: None,
                });
                for binding in (0..hir.param_count)
                    .zip(hir.bindings.ids())
                    .map(|(_, id)| id)
                {
                    lowerer.declare(binding);
                }
                lowerer.param_count = hir.param_count;
                hir.root
            }
            Root::Closure(nth) => lowerer.closure_params(&hir.closures[nth]),
        };
        debug_assert_eq!(lowerer.locals.len(), lowerer.param_count + 1);
        let result = Place::whole(Mir::RESULT);
        let node = hir.nodes[body];
        lowerer.lower(body, Dest::Init(result));
        // A function's body is a block, which ends its own; a comptime value's expression
        // ends the temporaries it is made with here.
        lowerer.exit(0, node);
        lowerer.end_params(node);
        lowerer.end(Terminator::Return, node);
        debug_assert!(lowerer.loops.is_empty());
        debug_assert!(lowerer.scopes.is_empty());
        debug_assert!(lowerer.defers.is_empty());
        debug_assert!(lowerer.operand_stack.is_empty());
        lowerer.finish()
    }

    /// The result and the parameters of a closure: what it captures, then its own, each
    /// binding it captures reached through the first. Its value.
    fn closure_params(&mut self, closure: &ClosureBody) -> ExprId {
        self.locals.push(Local {
            ty: closure.ret,
            name: None,
        });
        let signature = self.program.signature(closure.def);
        let env_ty = self.program.types.lists[signature.params][0];
        let captures_symbol = self.program.symbols.intern("captures");
        let env = self.locals.push(Local {
            ty: env_ty,
            name: Some(LocalName::Name(captures_symbol)),
        });
        for binding in closure.params.clone() {
            self.declare(BindingId::new(binding));
        }
        self.param_count = closure.params.end - closure.params.start + 1;
        let captures = &self.hir.captures
            [index::to_usize(closure.captures.start)..index::to_usize(closure.captures.end)];
        for (field, capture) in (0..).zip(captures) {
            self.projection.clear();
            if closure.env != Env::Owned {
                self.projection.push(Projection::Deref);
            }
            self.projection.push(Projection::Field(field));
            if capture.by != CaptureBy::Value {
                self.projection.push(Projection::Deref);
            }
            let projection = self.projections.intern(&self.projection);
            let place = Place {
                local: env,
                projection,
            };
            self.elsewhere.push((capture.binding, place));
        }
        closure.root
    }

    /// Where a binding is: its local, or where a closure being lowered holds it.
    fn binding_place(&self, binding: BindingId) -> Place {
        match self.elsewhere.iter().find(|&&(held, _)| held == binding) {
            Some(&(_, place)) => place,
            None => Place::whole(self.local(binding)),
        }
    }

    /// The local of a binding that is declared.
    fn local(&self, binding: BindingId) -> LocalId {
        let local = self.binding_locals[self.nth_binding(binding)];
        local.expect("a binding is declared before it is read")
    }

    /// The place of a binding in `binding_locals`.
    const fn nth_binding(&self, binding: BindingId) -> usize {
        index::to_usize(binding.index() - self.first_binding)
    }

    /// The local of a binding, which is declared here.
    fn declare(&mut self, binding: BindingId) -> LocalId {
        let Binding { name, ty, role, .. } = self.hir.bindings[binding];
        let name = match role {
            Role::Pattern => LocalName::Pattern(name),
            Role::Named | Role::Effect(_) | Role::Implementation(_) => LocalName::Name(name),
        };
        let local = self.locals.push(Local {
            ty,
            name: Some(name),
        });
        let nth = self.nth_binding(binding);
        if nth >= self.binding_locals.len() {
            self.binding_locals.resize(nth + 1, None);
        }
        self.binding_locals[nth] = Some(local);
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

    /// Moves `value`, of the type `ty`, to a local whose storage ends and whose value does not.
    fn forget(&mut self, ty: TyId, value: Operand, node: NodeId) {
        let local = self.locals.push(Local { ty, name: None });
        self.statements.push(Statement::StorageLive(local));
        self.nodes.push(node);
        self.push(Place::whole(local), Rvalue::Use(value), node);
        self.statements.push(Statement::StorageDead(local));
        self.nodes.push(node);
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
        self.end_run(mark..self.live.len(), node);
    }

    /// Ends a run of `live`, the last first.
    fn end_run(&mut self, run: Range<usize>, node: NodeId) {
        for nth in run.rev() {
            self.end_local(self.live[nth], node);
        }
    }

    /// Leaves the scopes from the `depth`th in, and ends the locals from the first `mark`
    /// on, on a way out that leaves what is written after it to them: in each scope, the
    /// innermost first, what its statement is made with, then its deferred calls, the last
    /// first, then its bindings.
    fn leave_scopes(&mut self, depth: usize, mark: usize, node: NodeId) {
        for nth in (depth..self.scopes.len()).rev() {
            let scope = self.scopes[nth];
            let (live_end, defers_end) = match self.scopes.get(nth + 1) {
                Some(inner) => (inner.live, inner.defers),
                None => (self.live.len(), self.defers.len()),
            };
            self.end_run(scope.temps..live_end, node);
            for defer in (scope.defers..defers_end).rev() {
                self.lower_deferred(self.defers[defer]);
            }
            self.end_run(scope.live..scope.temps, node);
        }
        let end = self
            .scopes
            .get(depth)
            .map_or(self.live.len(), |scope| scope.live);
        self.end_run(mark..end, node);
    }

    /// A deferred call, run where its block is left.
    fn lower_deferred(&mut self, call: ExprId) {
        let mark = self.live.len();
        self.lower(call, Dest::Discard);
        self.exit(mark, self.hir.nodes[call]);
    }

    /// A scope begins, its locals from here on.
    fn open_scope(&mut self) {
        self.scopes.push(Scope {
            live: self.live.len(),
            temps: self.live.len(),
            defers: self.defers.len(),
        });
    }

    /// The statement lowered next in the innermost scope makes its temporaries from here.
    fn start_statement(&mut self) -> usize {
        let mark = self.live.len();
        self.scopes
            .last_mut()
            .expect("a statement is in a scope")
            .temps = mark;
        mark
    }

    /// The innermost scope ends where its last statement did: its deferred calls, then its
    /// bindings.
    fn close_scope(&mut self, node: NodeId) {
        let scope = self.scopes.last().copied().expect("a scope is open");
        debug_assert_eq!(scope.temps, self.live.len(), "its temporaries have ended");
        for defer in (scope.defers..self.defers.len()).rev() {
            self.lower_deferred(self.defers[defer]);
        }
        self.defers.truncate(scope.defers);
        self.exit(scope.live, node);
        self.scopes.pop();
    }

    /// Ends the scope of the locals that began after the first `mark` did.
    fn exit(&mut self, mark: usize, node: NodeId) {
        self.end_above(mark, node);
        self.live.truncate(mark);
    }

    /// The parameters end, the last first, where the function returns: their values, as
    /// their storage is the call's.
    fn end_params(&mut self, node: NodeId) {
        for nth in (0..self.param_count).rev() {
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

    /// Leaves the block after `expr`, where it is a call that does not come back or a place of
    /// `Never`: what is written after it is reached no other way.
    fn stop_after_never(&mut self, expr: ExprId) {
        if self.program.types[self.ty(expr)] == TyKind::Never {
            self.leave(Terminator::Goto(self.current), self.hir.nodes[expr]);
        }
    }

    fn ty(&self, expr: ExprId) -> TyId {
        self.hir.tys[expr]
    }

    /// The operand that reads a place holding a value of the type `ty`: what is not copied
    /// leaves the place.
    fn read(&mut self, place: Place, ty: TyId) -> Operand {
        if self.is_copy(ty) {
            Operand::Copy(place)
        } else {
            Operand::Move(place)
        }
    }

    fn is_copy(&mut self, ty: TyId) -> bool {
        self.program.is_copy(ty, self.env.clone())
    }

    /// Whether `expr` is a closure where it is written, and no name of one.
    fn is_closure_written(&self, expr: ExprId) -> bool {
        matches!(self.hir.exprs[expr], Expr::Struct { .. })
            && matches!(self.program.types[self.ty(expr)], TyKind::Closure(_))
    }

    /// The place of the program's data that `expr` names.
    fn named_data(&mut self, expr: ExprId) -> Place {
        let lent = match self.hir.exprs[expr] {
            Expr::Global(global) => Rvalue::Lend(global),
            Expr::Constant { def, generics } => Rvalue::LendConstant {
                def,
                args: generics,
            },
            other => unreachable!("{other:?} is no name of data"),
        };
        self.data(lent, self.ty(expr), self.hir.nodes[expr])
    }

    /// The place of the program's data of the type `ty` that `lent` refers to.
    fn data(&mut self, lent: Rvalue, ty: TyId, node: NodeId) -> Place {
        let ty = self.lent_ty(ty);
        let place = self.temp(ty, node);
        self.push(place, lent, node);
        self.part(place, Projection::Deref)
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
            return if self.is_of_data(moved) {
                Operand::Copy(place)
            } else {
                Operand::Move(place)
            };
        }
        let place = self.place(expr);
        self.note_read(place, self.hir.nodes[expr]);
        self.read(place, self.ty(expr))
    }

    /// Whether an expression reads a place where it stands: a binding, a part of one, what a
    /// reference refers to, a value of an array, one of them moved, or the program's data, whose
    /// name is a copy of its own where its type is not `Copy`.
    fn is_read(&mut self, expr: ExprId) -> bool {
        match self.hir.exprs[expr] {
            Expr::Binding(_)
            | Expr::Field { .. }
            | Expr::Deref(_)
            | Expr::Index { .. }
            | Expr::Move(_) => true,
            Expr::Global(_) | Expr::Constant { .. } => self.is_copy(self.ty(expr)),
            _ => false,
        }
    }

    /// Whether one statement or call writes the expression's value, once all of the expression
    /// is read and each scope in it has ended.
    fn is_written_once(&self, expr: ExprId) -> bool {
        match self.hir.exprs[expr] {
            Expr::Literal(_)
            | Expr::Binding(_)
            | Expr::Call { .. }
            | Expr::CallFn { .. }
            | Expr::Own(_)
            | Expr::Field { .. }
            | Expr::Global(_)
            | Expr::Constant { .. }
            | Expr::Index { .. }
            | Expr::Len(_)
            | Expr::Unsize(_)
            | Expr::Unmark(_)
            | Expr::Implementation(_)
            | Expr::Pointer(_)
            | Expr::Unary { .. }
            | Expr::MulAdd(_)
            | Expr::Convert { .. }
            | Expr::Binary { .. }
            | Expr::Ref { .. }
            | Expr::Deref(_)
            | Expr::Move(_) => true,
            Expr::Let { .. }
            | Expr::Struct { .. }
            | Expr::Variant { .. }
            | Expr::Init { .. }
            | Expr::Array { .. }
            | Expr::Slice { .. }
            | Expr::Is { .. }
            | Expr::Logic { .. }
            | Expr::Assign { .. }
            | Expr::Drop(_)
            | Expr::Block { .. }
            | Expr::If { .. }
            | Expr::Chosen { .. }
            | Expr::While { .. }
            | Expr::Loop { .. }
            | Expr::Match { .. }
            | Expr::Arm { .. }
            | Expr::Defer(_)
            | Expr::Break
            | Expr::Continue
            | Expr::Return(_)
            | Expr::Error => false,
        }
    }

    /// Whether a place is a part of the program's data where that stands, which stays as it is.
    fn is_of_data(&mut self, expr: ExprId) -> bool {
        self.data_named(expr).is_some_and(|name| self.is_read(name))
    }

    /// Whether a place is a part of what a name of the program's data is a copy of.
    fn is_of_copied_name(&mut self, expr: ExprId) -> bool {
        self.data_named(expr)
            .is_some_and(|name| !self.is_read(name))
    }

    /// The name of the program's data that `expr` is, or that it is a part of.
    fn data_named(&self, mut expr: ExprId) -> Option<ExprId> {
        while let Expr::Field { base, .. } | Expr::Index { base, .. } | Expr::Slice { base, .. } =
            self.hir.exprs[expr]
        {
            expr = base;
        }
        let is_data = matches!(
            self.hir.exprs[expr],
            Expr::Global(_) | Expr::Constant { .. }
        );
        is_data.then_some(expr)
    }

    /// Whether reading an expression runs nothing: a literal, or a binding and steps from it.
    fn is_path(&self, expr: ExprId) -> bool {
        match self.hir.exprs[expr] {
            Expr::Binding(_) | Expr::Literal(_) | Expr::Global(_) | Expr::Constant { .. } => true,
            Expr::Field { base, .. } => self.is_path(base),
            Expr::Deref(of) | Expr::Move(of) => self.is_path(of),
            _ => false,
        }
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
            Expr::Global(_) | Expr::Constant { .. } => {
                if let Some(place) = dest.place() {
                    let data = self.named_data(expr);
                    self.push(place, Rvalue::Use(Operand::Copy(data)), node);
                }
            }
            // A place is read with nowhere for its value to go too: one that holds none is
            // not read, and one that is moved out of holds none after.
            Expr::Binding(_)
            | Expr::Field { .. }
            | Expr::Deref(_)
            | Expr::Index { .. }
            | Expr::Move(_) => {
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
            Expr::Let { .. } | Expr::Defer(_) => {
                unreachable!("a `let` and a `defer` are statements of a block")
            }
            Expr::Arm { .. } => unreachable!("an arm stands in a `match` alone"),
            Expr::Match { scrutinees, arms } => {
                self.lower_match(&hir.lists[scrutinees], &hir.lists[arms], dest, node);
            }
            Expr::Variant { inits, .. } => self.lower_struct(expr, &hir.lists[inits], dest),
            Expr::Call {
                callee,
                generics,
                args,
            } => {
                // What the compiler supplies is done where it is called, but for a call the
                // interpreter and the backend each answer.
                let intrinsic = match self.program.intrinsics.get(&callee) {
                    Some(&Ok(intrinsic)) => Some(intrinsic),
                    _ => None,
                };
                let args = &hir.lists[args];
                if intrinsic == Some(Intrinsic::Assert) {
                    self.lower_assert(args[0], expr);
                    return;
                }
                let mark = self.operand_stack.len();
                self.push_operands(args.len(), |nth| args[nth]);
                let ends = match intrinsic {
                    Some(Intrinsic::OutOfMemory) => Some(PanicKind::OutOfMemory),
                    Some(Intrinsic::Unreachable) => Some(PanicKind::Unreachable),
                    Some(Intrinsic::NotImplemented) => Some(PanicKind::NotImplemented),
                    Some(Intrinsic::PanicEnd) => Some(PanicKind::Message),
                    _ => None,
                };
                if let Some(kind) = ends {
                    self.operand_stack.truncate(mark);
                    let next = self.block();
                    let cond = Operand::Const(self.program.types.values.intern(Value::Bool(false)));
                    self.end(Terminator::Assert { cond, kind, next }, node);
                    self.enter(next);
                    // Nothing goes on after a panic, so nothing reads the value it is not.
                    self.leave(Terminator::Goto(next), node);
                } else if intrinsic == Some(Intrinsic::Panic) {
                    let message = self.operand_stack[mark];
                    self.operand_stack.truncate(mark);
                    let dest = self.place_of(dest, expr);
                    let next = self.block();
                    self.panic(message, expr, dest, next);
                    self.enter(next);
                    self.stop_after_never(expr);
                } else if intrinsic == Some(Intrinsic::Write) {
                    let &[pointer, value] = &self.operand_stack[mark..] else {
                        unreachable!("`write` takes a pointer and a value");
                    };
                    self.operand_stack.truncate(mark);
                    let to = self.behind(pointer, node);
                    self.push(to, Rvalue::Use(value), node);
                } else if intrinsic == Some(Intrinsic::Forget) {
                    let value = self.operand_stack[mark];
                    self.operand_stack.truncate(mark);
                    let Arg::Ty(ty) = self.program.types.args[generics][0] else {
                        unreachable!("what is forgotten is of a type");
                    };
                    self.forget(ty, value, node);
                } else if intrinsic == Some(Intrinsic::DropInPlace) {
                    let pointer = self.operand_stack[mark];
                    self.operand_stack.truncate(mark);
                    let ended = self.behind(pointer, node);
                    self.drop_place(ended, node);
                } else if let Some(intrinsic) = intrinsic.filter(|found| !found.is_call()) {
                    let value = self.intrinsic(intrinsic, generics, mark, expr);
                    self.operand_stack.truncate(mark);
                    let dest = self.place_of(dest, expr);
                    self.push(dest, value, node);
                } else {
                    let dest = self.place_of(dest, expr);
                    self.call_item(callee, generics, mark, dest, node);
                    self.stop_after_never(expr);
                }
            }
            Expr::CallFn { callee, args } => {
                let mark = self.operand_stack.len();
                let args = &hir.lists[args];
                self.push_operands(args.len() + 1, |nth| match nth {
                    0 => callee,
                    _ => args[nth - 1],
                });
                let args = self.operands.intern(&self.operand_stack[mark..]);
                self.operand_stack.truncate(mark);
                let dest = self.place_of(dest, expr);
                let next = self.block();
                let fn_ty = match self.program.types[self.ty(callee)] {
                    TyKind::Fn(fn_ty) => fn_ty,
                    TyKind::Ref { pointee, .. } => match self.program.types[pointee] {
                        TyKind::Fn(fn_ty) => fn_ty,
                        other => unreachable!("a `{other:?}` is called through no `fn`"),
                    },
                    other => unreachable!("a `{other:?}` is called through no `fn`"),
                };
                let call = Terminator::Call {
                    callee: Callee::Fn(fn_ty),
                    args,
                    dest,
                    next,
                };
                self.end(call, node);
                self.enter(next);
                self.stop_after_never(expr);
            }
            Expr::Struct { inits } => self.lower_struct(expr, &hir.lists[inits], dest),
            Expr::Init { .. } => unreachable!("an `Init` stands in a struct value alone"),
            Expr::Array { items } => {
                let items = &hir.lists[items];
                let mark = self.operand_stack.len();
                self.push_operands(items.len(), |nth| items[nth]);
                // An array nothing takes is made too: what is moved into it has left its
                // place.
                let place = self.place_of(dest, expr);
                let fields = self.operands.intern(&self.operand_stack[mark..]);
                self.operand_stack.truncate(mark);
                let ty = self.ty(expr);
                self.push(place, Rvalue::Aggregate { ty, fields }, node);
            }
            Expr::Slice { .. } => unreachable!("a slice is borrowed or indexed, and never read"),
            Expr::Unsize(of) => {
                let ty = self.ty(expr);
                if let TyKind::Adt { args, .. } = self.program.types[ty] {
                    self.lower_box_unsized(of, ty, args, dest, expr);
                } else {
                    let reference = self.operand(of);
                    let place = self.place_of(dest, expr);
                    let value = self.unsized_as(reference, self.program.pointee(ty));
                    self.push(place, value, node);
                }
            }
            Expr::Unmark(value) => {
                let value = self.operand(value);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::Use(value), node);
            }
            Expr::Implementation(passed) => {
                let passed = self.operand(passed);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::Cast(passed), node);
            }
            Expr::Pointer(reference) => {
                let reference = self.operand(reference);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::Pointer(reference), node);
            }
            // The closure is made in a local of its own, which the `fn` keeps, or is the program's
            // data where it holds nothing.
            Expr::Own(closure) => {
                let is_closure = self.is_closure_written(closure);
                let constant = is_closure
                    .then(|| ConstantWriter::write(self.program, hir, self.env.clone(), closure))
                    .flatten();
                let place = if let Some(global) = constant {
                    let ty = self.ty(closure);
                    let ty = self.program.types.intern(TyKind::Ref {
                        mutability: Mutability::Mutable,
                        pointee: ty,
                    });
                    let reference = self.temp(ty, node);
                    self.push(reference, Rvalue::Lend(global), node);
                    self.part(reference, Projection::Deref)
                } else {
                    let place = self.place(closure);
                    if is_closure {
                        self.uncopied.push(place.local);
                    }
                    place
                };
                let dest = self.place_of(dest, expr);
                let ty = self.ty(expr);
                self.push(dest, Rvalue::Own { place, ty }, node);
            }
            Expr::Len(of) => {
                let of = self.place(of);
                self.note_read(of, node);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::Len(of), node);
            }
            // An operation runs with nowhere for its value to go too, as it may panic.
            Expr::Unary { op, operand } => {
                let operand = self.operand(operand);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::Unary { op, operand }, node);
            }
            Expr::MulAdd(floats) => {
                let floats = self.operands(floats);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::MulAdd(floats), node);
            }
            Expr::Convert {
                conversion,
                value,
                to,
            } => {
                let operand = self.operand(value);
                let place = self.place_of(dest, expr);
                let value = Rvalue::Convert {
                    conversion,
                    operand,
                    to,
                };
                self.push(place, value, node);
            }
            Expr::Binary { op, lhs, rhs } => {
                let [lhs, rhs] = self.operands([lhs, rhs]);
                let place = self.place_of(dest, expr);
                self.push(place, Rvalue::Binary { op, lhs, rhs }, node);
            }
            Expr::Is { .. } => self.lower_condition(expr, dest),
            Expr::Logic { .. } if self.tests_pattern(expr) => self.lower_condition(expr, dest),
            Expr::Logic { op, lhs, rhs } => {
                let value = self.place_of(dest, expr);
                self.lower_logic(op, lhs, rhs, value, node);
            }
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
                        && self
                            .local_of(value)
                            .is_some_and(|local| local != place.local);
                    let made = (!is_apart).then(|| self.operand_in_temp(value));
                    if made.is_some() {
                        self.check_again(place, node);
                    }
                    self.drop_place(place, node);
                    let value = made.unwrap_or_else(|| self.operand(value));
                    self.push(place, Rvalue::Use(value), node);
                } else if place.projection == Place::WHOLE && self.is_written_once(value) {
                    self.lower(value, Dest::Init(place));
                } else {
                    // A part is written by one statement, the assignment's: what is wrong
                    // with writing it is reported there. So is a value written in more than one,
                    // or before what it is made in ends: it is made in a local of its own first.
                    let is_inert = self.is_inert(value);
                    let value = self.operand(value);
                    if !is_inert {
                        self.check_again(place, node);
                    }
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
                let is_inert = self.is_inert(value);
                let rhs = self.operand(value);
                if !is_inert {
                    self.check_again(place, node);
                }
                self.push(place, Rvalue::Binary { op, lhs, rhs }, node);
            }
            Expr::Ref { borrow, place: of } => {
                let is_closure = self.is_closure_written(of);
                // One that holds nothing has nothing that a `&mut` to it changes.
                let constant = if borrow == Borrow::Shared || is_closure {
                    ConstantWriter::write(self.program, hir, self.env.clone(), of)
                } else {
                    None
                };
                let is_lent = is_closure || constant.is_some() && self.is_copy(self.ty(of));
                if let Some(global) = constant.filter(|_| is_lent) {
                    let dest = self.place_of(dest, expr);
                    self.push(dest, Rvalue::Lend(global), node);
                    return;
                }
                let place = self.place(of);
                if constant.is_some() || is_closure || self.is_of_copied_name(of) {
                    self.uncopied.push(place.local);
                }
                self.note_read(place, hir.nodes[of]);
                let dest = self.place_of(dest, expr);
                self.push(dest, Rvalue::Ref { borrow, place }, node);
            }
            Expr::Drop(value) => self.lower(value, Dest::Discard),
            Expr::Block { stmts, tail } => {
                self.open_scope();
                for &statement in &hir.lists[stmts] {
                    let node = hir.nodes[statement];
                    // A binding lives to the block's end, and what its value is made with
                    // to the statement's.
                    match hir.exprs[statement] {
                        Expr::Let { pat, value } => self.lower_let(pat, value, node),
                        Expr::Defer(call) => self.defers.push(call),
                        _ => {
                            let mark = self.start_statement();
                            self.lower(statement, Dest::Discard);
                            self.exit(mark, node);
                        }
                    }
                }
                // What the last expression is made with ends before the block's bindings.
                if let Some(tail) = tail {
                    let mark = self.start_statement();
                    self.lower(tail, dest);
                    self.exit(mark, hir.nodes[tail]);
                }
                self.close_scope(node);
            }
            Expr::If {
                cond,
                then,
                otherwise,
            } => {
                let mark = self.live.len();
                let join = self.block();
                let else_block = otherwise.map(|_| self.block());
                self.condition(cond, mark, else_block.unwrap_or(join));
                // With no `else` the block gives no value.
                let then_dest = match otherwise {
                    Some(_) => dest,
                    None => Dest::Discard,
                };
                self.lower(then, then_dest);
                self.exit(mark, node);
                self.end(Terminator::Goto(join), node);
                if let (Some(else_block), Some(otherwise)) = (else_block, otherwise) {
                    self.enter(else_block);
                    self.lower(otherwise, dest);
                    self.end(Terminator::Goto(join), node);
                }
                self.enter(join);
            }
            Expr::Chosen { branches, nth } => {
                self.lower_chosen(&hir.lists[branches], nth, dest, node);
            }
            Expr::While { cond, body } => {
                let (head, exit) = (self.block(), self.block());
                self.end(Terminator::Goto(head), node);
                self.enter(head);
                let live = self.live.len();
                // Outside the loop: a `break` in the condition leaves the loop around this one.
                self.condition(cond, live, exit);
                let around = Loop {
                    next: head,
                    exit,
                    live,
                    scopes: self.scopes.len(),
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
                    scopes: self.scopes.len(),
                };
                self.lower_loop_body(body, around, node);
            }
            Expr::Break => {
                let around = *self.loops.last().expect("a `break` is inside a loop");
                self.leave_scopes(around.scopes, around.live, node);
                self.leave(Terminator::Goto(around.exit), node);
            }
            Expr::Continue => {
                let around = *self.loops.last().expect("a `continue` is inside a loop");
                self.leave_scopes(around.scopes, around.live, node);
                self.leave(Terminator::Goto(around.next), node);
            }
            Expr::Return(value) => {
                if let Some(value) = value {
                    self.lower(value, Dest::Init(Place::whole(Mir::RESULT)));
                }
                self.leave_scopes(0, 0, node);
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
        self.exit(around.live, node);
        self.end(Terminator::Goto(around.next), node);
        self.enter(around.exit);
    }

    /// The reference or the pointer `reference` as one to `pointee`, a type of no size.
    fn unsized_as(&mut self, reference: Operand, pointee: TyId) -> Rvalue {
        match self.program.types[pointee] {
            TyKind::Dyn(dyn_ty) => Rvalue::Erase {
                operand: reference,
                ty: self.program.types.intern(TyKind::Dyn(dyn_ty.unmarked())),
            },
            TyKind::Fn(_) => Rvalue::Erase {
                operand: reference,
                ty: pointee,
            },
            _ => Rvalue::Unsize(reference),
        }
    }

    /// The library's `Box`, `of`, as one of the type `ty`, a `Box` of `args`, whose value has
    /// no size its type states: taken apart, and made of its pointer and its allocator.
    fn lower_box_unsized(&mut self, of: ExprId, ty: TyId, args: ArgsId, dest: Dest, expr: ExprId) {
        let node = self.hir.nodes[expr];
        let [Arg::Ty(pointee), Arg::Ty(alloc_ty)] = self.program.types.args[args] else {
            unreachable!("a `Box` is of a value and an allocator");
        };
        let whole = self.operand(of);
        let held = self.temp(self.ty(of), node);
        self.push(held, Rvalue::Use(whole), node);
        let pointer_ty = self.program.types.intern(TyKind::Ptr {
            mutability: Mutability::Mutable,
            pointee,
        });
        let pointer = self.temp(pointer_ty, node);
        let from = self.part(held, Projection::Field(0));
        let value = self.unsized_as(Operand::Copy(from), pointee);
        self.push(pointer, value, node);
        let alloc = self.temp(alloc_ty, node);
        let from = self.part(held, Projection::Field(1));
        self.push(alloc, Rvalue::Use(Operand::Copy(from)), node);
        self.statements.push(Statement::Deinit(held));
        self.nodes.push(node);
        let fields = self
            .operands
            .intern(&[Operand::Copy(pointer), Operand::Move(alloc)]);
        let place = self.place_of(dest, expr);
        self.push(place, Rvalue::Aggregate { ty, fields }, node);
    }

    /// Goes on where the condition `cond` holds, with what its `is` bind and what those are of
    /// among the live, and to `fail` where it does not, the locals from the first `mark` on
    /// ended. What a part with no `is` is made with ends with it.
    fn condition(&mut self, cond: ExprId, mark: usize, fail: BlockId) {
        let hir = self.hir;
        let node = hir.nodes[cond];
        match hir.exprs[cond] {
            Expr::Logic {
                op: LogicOp::And,
                lhs,
                rhs,
            } => {
                self.condition(lhs, mark, fail);
                self.condition(rhs, mark, fail);
            }
            Expr::Is {
                scrutinee,
                pat,
                rest,
            } => {
                let subject = self.scrutinee(scrutinee);
                let mut locals = Vec::new();
                self.declare_bindings(pat, scrutinee, &mut locals);
                let matched = self.block();
                let binds = Binds::PerCase;
                let untested = self.lower_cases(&[pat], &[subject], binds, matched, false);
                self.enter(untested.expect("a case before the last arm's last is tested"));
                if subject.taking == Taking::Apart {
                    let ended = self.block();
                    self.lower_cases(&[rest], &[subject], binds, ended, true);
                    self.enter(ended);
                }
                self.end_above(mark, node);
                self.end(Terminator::Goto(fail), node);
                self.enter(matched);
                self.live.extend(locals);
            }
            _ => {
                let made = self.live.len();
                let value = self.operand(cond);
                let next = self.block();
                let out = if self.live.len() > mark {
                    self.block()
                } else {
                    fail
                };
                let cases = self.cases.intern(&[Case {
                    value: 0,
                    target: out,
                }]);
                let switch = Terminator::Switch {
                    value,
                    cases,
                    otherwise: next,
                };
                self.end(switch, node);
                if out != fail {
                    self.enter(out);
                    self.end_above(mark, node);
                    self.end(Terminator::Goto(fail), node);
                }
                self.enter(next);
                self.exit(made, node);
            }
        }
    }

    /// Whether a condition tests a pattern whose names what stands after it may read.
    fn tests_pattern(&self, cond: ExprId) -> bool {
        match self.hir.exprs[cond] {
            Expr::Is { .. } => true,
            Expr::Logic {
                op: LogicOp::And,
                lhs,
                rhs,
            } => self.tests_pattern(lhs) || self.tests_pattern(rhs),
            _ => false,
        }
    }

    /// A condition with an `is`, `cond`, as a value.
    fn lower_condition(&mut self, cond: ExprId, dest: Dest) {
        let node = self.hir.nodes[cond];
        let place = self.place_of(dest, cond);
        let mark = self.live.len();
        let (fail, join) = (self.block(), self.block());
        self.condition(cond, mark, fail);
        self.exit(mark, node);
        for holds in [true, false] {
            let value = self.program.types.values.intern(Value::Bool(holds));
            self.push(place, Rvalue::Use(Operand::Const(value)), node);
            self.end(Terminator::Goto(join), node);
            self.enter(if holds { fail } else { join });
        }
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

    /// The call of the item `def` with the generic arguments `args` on the operands on the stack
    /// from `mark` on, which leave it.
    fn call_item(&mut self, def: DefId, args: ArgsId, mark: usize, dest: Place, node: NodeId) {
        let operands = self.operands.intern(&self.operand_stack[mark..]);
        self.operand_stack.truncate(mark);
        let next = self.block();
        let call = Terminator::Call {
            callee: Callee::Item { def, args },
            args: operands,
            dest,
            next,
        };
        self.end(call, node);
        self.enter(next);
    }

    /// `assert(cond)`, which `call` is. The sides of a comparison are made once, and lent to the
    /// library's `assert_failed_at` where it does not hold.
    fn lower_assert(&mut self, cond: ExprId, call: ExprId) {
        let hir = self.hir;
        let (node, cond_node) = (hir.nodes[call], hir.nodes[cond]);
        let Some(Comparison { op, sides, by }) = self.comparison(cond) else {
            let cond = self.operand(cond);
            let next = self.block();
            let kind = PanicKind::Assertion;
            self.end(Terminator::Assert { cond, kind, next }, node);
            self.enter(next);
            return;
        };
        let bool_ty = self.program.types.intern(TyKind::Bool);
        let holds = self.temp(bool_ty, cond_node);
        let mark = self.operand_stack.len();
        // One given away is read again where the comparison does not hold.
        if sides
            .iter()
            .any(|&side| matches!(hir.exprs[side], Expr::Move(_)))
        {
            for side in sides {
                let kept = self.operand_in_temp(side);
                self.operand_stack.push(kept);
            }
        } else {
            self.push_operands(2, |nth| sides[nth]);
        }
        let [lhs, rhs] = [0, 1].map(|nth| self.operand_stack[mark + nth]);
        match by {
            Compared::Operator => {
                self.operand_stack.truncate(mark);
                self.push(holds, Rvalue::Binary { op, lhs, rhs }, cond_node);
            }
            Compared::Lent { callee, generics } => {
                self.call_item(callee, generics, mark, holds, cond_node);
            }
        }
        let (failed, next) = (self.block(), self.block());
        let cases = self.cases.intern(&[Case {
            value: 0,
            target: failed,
        }]);
        let switch = Terminator::Switch {
            value: Operand::Copy(holds),
            cases,
            otherwise: next,
        };
        self.end(switch, node);
        self.enter(failed);
        let made = self.live.len();
        let place = self.panic_place(call);
        let text = op.comparison().expect("the operator compares");
        let comparison = Value::Str(self.program.symbols.intern(text));
        let comparison = Operand::Const(self.program.types.values.intern(comparison));
        let mut shown = [lhs, rhs];
        for (side, expr) in shown.iter_mut().zip(sides) {
            *side = self.shown_side(*side, self.ty(expr), by, node);
        }
        let mark = self.operand_stack.len();
        self.operand_stack
            .extend([place, comparison, shown[0], shown[1]]);
        let failed_at = self.program.lang.get(LangItem::AssertFailedAt);
        let failed_at = failed_at.expect("a library's `assert` is declared with it");
        let never = self.program.types.intern(TyKind::Never);
        let dest = self.temp(never, node);
        self.call_item(failed_at, Program::NO_ARGS, mark, dest, node);
        self.exit(made, node);
        self.end(Terminator::Goto(next), node);
        self.enter(next);
    }

    /// The comparison that `cond` is, where it is one.
    fn comparison(&self, cond: ExprId) -> Option<Comparison> {
        let hir = self.hir;
        match hir.exprs[cond] {
            Expr::Binary { op, lhs, rhs } if op.is_comparison() => Some(Comparison {
                op,
                sides: [lhs, rhs],
                by: Compared::Operator,
            }),
            Expr::Call {
                callee,
                generics,
                args,
            } => {
                let LangOperator::Binary(op) = self.program.operator_of(callee)? else {
                    return None;
                };
                let args = &hir.lists[args];
                op.is_comparison().then(|| Comparison {
                    op,
                    sides: [args[0], args[1]],
                    by: Compared::Lent { callee, generics },
                })
            }
            _ => None,
        }
    }

    /// A side of a comparison, `side` of the type `ty`, as the `&dyn Show` it is printed through:
    /// its text, or one that says its type has none.
    fn shown_side(&mut self, side: Operand, ty: TyId, by: Compared, node: NodeId) -> Operand {
        let compared = match by {
            Compared::Operator => ty,
            Compared::Lent { .. } => self.program.pointee(ty),
        };
        // One of no size is shown as the reference to it is.
        let (reference, of) = match by {
            Compared::Lent { .. } if !self.program.is_unsized(compared) => (side, compared),
            _ => (self.lent_copy(side, ty, node), ty),
        };
        let show = self.program.lang.get(LangItem::Show);
        let show = show.expect("the library's `assert_failed_at` takes it");
        let goal = TraitRef {
            def: show,
            args: self.program.types.args.intern(&[Arg::Ty(of)]),
        };
        let reference = if self.program.solve(goal, self.env.clone()).is_ok() {
            reference
        } else {
            let text = format!("{}, which has no `Show`", self.program.ty_phrase(compared));
            let text = Value::Str(self.program.symbols.intern(&text));
            let text = Operand::Const(self.program.types.values.intern(text));
            let text_ty = self.program.types.intern(TyKind::Str);
            let text_ty = self.lent_ty(text_ty);
            self.lent_copy(text, text_ty, node)
        };
        let shown_ty = self.program.types.intern(TyKind::Dyn(DynTy {
            def: show,
            args: Program::NO_ARGS,
            threads: ThreadMarks::NONE,
        }));
        let reference_ty = self.lent_ty(shown_ty);
        let shown = self.temp(reference_ty, node);
        let erased = Rvalue::Erase {
            operand: reference,
            ty: shown_ty,
        };
        self.push(shown, erased, node);
        Operand::Copy(shown)
    }

    /// A reference to a local of its own that holds `value`, of the type `ty`, which is copied.
    fn lent_copy(&mut self, value: Operand, ty: TyId, node: NodeId) -> Operand {
        let copy = self.temp(ty, node);
        self.push(copy, Rvalue::Use(value), node);
        let lent_ty = self.lent_ty(ty);
        let lent = self.temp(lent_ty, node);
        self.lend_to(lent, copy, node, node);
        Operand::Copy(lent)
    }

    /// `&pointee`.
    fn lent_ty(&mut self, pointee: TyId) -> TyId {
        self.program.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee,
        })
    }

    /// Where `call` is, as a line a panic there prints starts with it.
    fn panic_place(&mut self, call: ExprId) -> Operand {
        let node = self.hir.nodes[call];
        let program = &mut *self.program;
        let place = program.node_location(self.file, node);
        let place = program.run_place(place).panicked();
        let place = Value::Str(program.symbols.intern(&place));
        Operand::Const(program.types.values.intern(place))
    }

    /// Ends the block with the panic that `call` is, with the `Fmt` `message`: a call of the
    /// library's `panic_at`, which does not go on to `next` and gives `dest` no value.
    fn panic(&mut self, message: Operand, call: ExprId, dest: Place, next: BlockId) {
        let node = self.hir.nodes[call];
        let place = self.panic_place(call);
        let program = &mut *self.program;
        let panic_at = program.lang.get(LangItem::PanicAt);
        let args = self.operands.intern(&[place, message]);
        let call = Terminator::Call {
            callee: Callee::Item {
                def: panic_at.expect("a library's `panic` is declared with it"),
                args: Program::NO_ARGS,
            },
            args,
            dest,
            next,
        };
        self.end(call, node);
    }

    /// What a call of `intrinsic` with the generic arguments `generics` makes of its
    /// arguments, the operands on the stack from `mark` on, as `call` is.
    fn intrinsic(
        &mut self,
        intrinsic: Intrinsic,
        generics: ArgsId,
        mark: usize,
        call: ExprId,
    ) -> Rvalue {
        if let Intrinsic::TargetOs | Intrinsic::TargetArch = intrinsic {
            return self.target(intrinsic, self.ty(call));
        }
        if intrinsic == Intrinsic::CoreFiles {
            let files = self.program.core_files();
            let files = self.program.push_texts(self.ty(call), &files);
            let ty = self.program.global(files).ty;
            let data = self.data(Rvalue::Lend(files), ty, self.hir.nodes[call]);
            return Rvalue::Use(Operand::Copy(data));
        }
        // The bytes at the place, whatever its type: `Operand::Copy`, as rustc lowers
        // `ptr::read`.
        if intrinsic == Intrinsic::Read {
            let from = self.behind_first(mark, call);
            return Rvalue::Use(Operand::Copy(from));
        }
        if intrinsic == Intrinsic::Len {
            let of = self.behind_first(mark, call);
            return Rvalue::Len(of);
        }
        let args = &self.operand_stack[mark..];
        let measured = || {
            let Arg::Ty(ty) = self.program.types.args[generics][0] else {
                unreachable!("what is measured is a type, or a pointer's");
            };
            ty
        };
        let measure = |measure| Rvalue::Measure {
            measure,
            ty: measured(),
        };
        // A value whose type states its size is as large as any other of it.
        let measure_of = |how| {
            let ty = measured();
            if self.program.is_unsized(ty) {
                Rvalue::MeasureOf {
                    measure: how,
                    pointer: args[0],
                    ty,
                }
            } else {
                measure(how)
            }
        };
        match intrinsic {
            Intrinsic::SizeOf => measure(Measure::Size),
            Intrinsic::AlignOf => measure(Measure::Align),
            Intrinsic::SizeOfValue => measure_of(Measure::Size),
            Intrinsic::AlignOfValue => measure_of(Measure::Align),
            Intrinsic::Add | Intrinsic::Sub => Rvalue::Offset {
                step: match intrinsic {
                    Intrinsic::Add => Step::Forward,
                    _ => Step::Back,
                },
                pointer: args[0],
                count: args[1],
            },
            Intrinsic::Cast | Intrinsic::CastMut => Rvalue::Cast(args[0]),
            Intrinsic::AsPtr | Intrinsic::AsMutPtr | Intrinsic::AsBytes | Intrinsic::FromBytes => {
                let reference = args[0];
                let reference = self.in_place(reference, self.hir.nodes[call]);
                Rvalue::Cast(Operand::Copy(reference))
            }
            Intrinsic::FromParts | Intrinsic::FromPartsMut => Rvalue::Parts {
                pointer: args[0],
                len: args[1],
            },
            Intrinsic::OffsetFrom => Rvalue::Distance {
                pointer: args[0],
                origin: args[1],
            },
            Intrinsic::Address => Rvalue::Address(args[0]),
            Intrinsic::FromAddress => Rvalue::FromAddress(args[0]),
            Intrinsic::Filled => Rvalue::Repeat {
                ty: self.ty(call),
                value: args[0],
            },
            Intrinsic::TargetOs
            | Intrinsic::TargetArch
            | Intrinsic::Read
            | Intrinsic::Write
            | Intrinsic::Forget
            | Intrinsic::Len
            | Intrinsic::CoreFiles => unreachable!("made above"),
            Intrinsic::OutOfMemory
            | Intrinsic::Unreachable
            | Intrinsic::NotImplemented
            | Intrinsic::Panic
            | Intrinsic::Assert
            | Intrinsic::PanicEnd => {
                unreachable!("what may panic ends its block")
            }
            Intrinsic::DropInPlace => unreachable!("a drop ends its block"),
            Intrinsic::Syscall
            | Intrinsic::AtomicLoad
            | Intrinsic::AtomicStore
            | Intrinsic::AtomicSwap
            | Intrinsic::AtomicCompareSwap
            | Intrinsic::Lock
            | Intrinsic::Unlock
            | Intrinsic::StartThread
            | Intrinsic::Clone
            | Intrinsic::CloneChild
            | Intrinsic::ThreadEntry
            | Intrinsic::FaultEntry
            | Intrinsic::SignalReturn
            | Intrinsic::HeapAlloc
            | Intrinsic::HeapFree
            | Intrinsic::CopyBytes
            | Intrinsic::RandomWord
            | Intrinsic::StartData
            | Intrinsic::PanicText => {
                unreachable!("a call stays one")
            }
        }
    }

    /// The place an operand reads: a local of its own holds a constant, a literal's `&Str`.
    fn in_place(&mut self, operand: Operand, node: NodeId) -> Place {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => place,
            Operand::Const(value) => {
                let Value::Str(_) = self.program.types.values[value] else {
                    unreachable!("the one constant that is a reference is a text's");
                };
                let pointee = self.program.types.intern(TyKind::Str);
                let ty = self.lent_ty(pointee);
                let place = self.temp(ty, node);
                self.push(place, Rvalue::Use(operand), node);
                place
            }
        }
    }

    /// The place the reference or the pointer an operand reads refers to.
    fn behind(&mut self, operand: Operand, node: NodeId) -> Place {
        let reference = self.in_place(operand, node);
        self.part(reference, Projection::Deref)
    }

    /// What the first argument of the intrinsic that `call` is refers to, the operand on the stack at
    /// `mark`, read where the argument is written.
    fn behind_first(&mut self, mark: usize, call: ExprId) -> Place {
        let Expr::Call { args, .. } = self.hir.exprs[call] else {
            unreachable!("an intrinsic is called");
        };
        let place = self.behind(self.operand_stack[mark], self.hir.nodes[call]);
        self.note_read(place, self.hir.nodes[self.hir.lists[args][0]]);
        place
    }

    /// The system or the architecture the program is compiled for, of the library's `Os` or `Arch`,
    /// `ty`: the variant of the position the compiler's has, as the shapes hold them in one order.
    fn target(&mut self, asked: Intrinsic, ty: TyId) -> Rvalue {
        let Target { arch, os } = self.program.target();
        let position = if asked == Intrinsic::TargetOs {
            Os::ALL.iter().position(|&it| it == os)
        } else {
            Arch::ALL.iter().position(|&it| it == arch)
        };
        Rvalue::Variant {
            ty,
            variant: index::from_usize(position.expect("each arch and system is among them")),
            fields: self.operands.intern(&[]),
        }
    }

    /// A struct, tuple or variant value: its fields' values in the order written, then the
    /// value from them in the order declared.
    fn lower_struct(&mut self, expr: ExprId, inits: &[ExprId], dest: Dest) {
        let hir = self.hir;
        let node = hir.nodes[expr];
        let init = |nth: usize| match hir.exprs[inits[nth]] {
            Expr::Init { field, value } => (field, value),
            other => unreachable!("{other:?} is no `Init`"),
        };
        let mark = self.operand_stack.len();
        // Sorting the operands into layout order must not move a field before an earlier
        // read or a read before an earlier move.
        let mut highest = 0;
        let mut highest_move = 0;
        let mut early = 0;
        for nth in 0..inits.len() {
            let (field, value) = init(nth);
            let moving = matches!(hir.exprs[value], Expr::Move(_));
            if field < highest_move || moving && field < highest || !self.is_inert(value) {
                early = nth;
            }
            highest = highest.max(field);
            if moving {
                highest_move = highest_move.max(field);
            }
        }
        self.push_values(inits.len(), early, |nth| init(nth).1);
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
        let value = match hir.exprs[expr] {
            Expr::Variant { variant, .. } => Rvalue::Variant {
                ty,
                variant,
                fields,
            },
            _ => Rvalue::Aggregate { ty, fields },
        };
        self.push(place, value, node);
    }

    /// `let pattern = value` in the block being lowered: what the pattern binds lives to the
    /// block's end, and what the value is made with to the statement's.
    fn lower_let(&mut self, pat: PatId, value: ExprId, node: NodeId) {
        if let Pat::Binding(binding) = self.hir.pats[pat] {
            let local = self.declare(binding);
            self.begin(local, node);
            let mark = self.start_statement();
            self.lower(value, Dest::Init(Place::whole(local)));
            self.exit(mark, node);
            return;
        }
        self.bindings_of(pat);
        for nth in 0..self.pat_bindings.len() {
            let local = self.declare(self.pat_bindings[nth]);
            self.begin(local, node);
        }
        self.pat_bindings.clear();
        let mark = self.start_statement();
        let subject = self.scrutinee(value);
        let next = self.block();
        let untested = self.lower_cases(&[pat], &[subject], Binds::Begun, next, true);
        debug_assert_eq!(untested, None, "a `let` matches every value");
        self.enter(next);
        self.exit(mark, node);
    }

    /// The place the patterns of a `let` or a `match` match, and what they do to it: a place
    /// is read, one written `.move()` and a value in a local of its own taken apart. Where
    /// the place is written, for what reads it.
    fn scrutinee(&mut self, scrutinee: ExprId) -> Subject {
        let (taking, named) = match self.hir.exprs[scrutinee] {
            Expr::Move(moved) if self.is_of_data(moved) => (Taking::Read, moved),
            Expr::Move(moved) => (Taking::Apart, moved),
            _ if self.is_read(scrutinee) => (Taking::Read, scrutinee),
            _ => (Taking::Apart, scrutinee),
        };
        Subject {
            taking,
            place: self.place(named),
            ty: self.ty(named),
            read_node: self.hir.nodes[named],
        }
    }

    /// What a `match` matches: its scrutinees, each evaluated before the next. A place is read
    /// where it is, so what comes after may not change it; one written `.move()` is moved out
    /// first, where more than its patterns comes after: another scrutinee, or a guard.
    fn subjects(&mut self, scrutinees: &[ExprId], has_guard: bool) -> Vec<Subject> {
        let mut subjects = Vec::with_capacity(scrutinees.len());
        let mut held = Vec::new();
        for (nth, &scrutinee) in scrutinees.iter().enumerate() {
            let mut subject = self.scrutinee(scrutinee);
            let node = self.hir.nodes[scrutinee];
            if let Expr::Move(_) = self.hir.exprs[scrutinee]
                && (has_guard || scrutinees.len() > 1)
            {
                let moved = self.temp(subject.ty, node);
                self.note_read(subject.place, subject.read_node);
                let value = match subject.taking {
                    Taking::Read => Operand::Copy(subject.place),
                    Taking::Apart => Operand::Move(subject.place),
                };
                self.push(moved, Rvalue::Use(value), node);
                subject.place = moved;
            }
            subjects.push(subject);
            if scrutinees[nth + 1..]
                .iter()
                .any(|&next| !self.is_path(next))
            {
                held.extend(self.hold(&subjects[nth..]));
            }
        }
        self.release(&held);
        subjects
    }

    /// Lends the places among `subjects` that are read where they are, until what holds them is
    /// released: nothing changes them in between.
    fn hold(&mut self, subjects: &[Subject]) -> Vec<(Place, Subject)> {
        let mut held = Vec::new();
        for &subject in subjects {
            if subject.taking == Taking::Read {
                let lent = self.shared_ref(subject.ty);
                let lent = self.flag_local(lent);
                self.lend_to(lent, subject.place, subject.read_node, subject.read_node);
                held.push((lent, subject));
            }
        }
        held
    }

    fn release(&mut self, held: &[(Place, Subject)]) {
        for &(lent, subject) in held {
            let read = self.shared_ref(subject.ty);
            let read = self.flag_local(read);
            self.push(read, Rvalue::Use(Operand::Copy(lent)), subject.read_node);
        }
    }

    fn shared_ref(&mut self, pointee: TyId) -> TyId {
        self.program.types.intern(TyKind::Ref {
            mutability: Mutability::Shared,
            pointee,
        })
    }

    /// Writes a shared reference to `place`, which is written at `read_node`, to `lent`.
    fn lend_to(&mut self, lent: Place, place: Place, read_node: NodeId, node: NodeId) {
        self.note_read(place, read_node);
        let borrow = Borrow::Shared;
        self.push(lent, Rvalue::Ref { borrow, place }, node);
    }

    /// `match a, b { arms }`: each arm's cases tested in turn, the first that matches and whose
    /// guard holds binding its names for the arm's value, which goes to `dest`.
    fn lower_match(&mut self, scrutinees: &[ExprId], arms: &[ExprId], dest: Dest, node: NodeId) {
        let hir = self.hir;
        let has_guard = |&arm: &ExprId| matches!(hir.exprs[arm], Expr::Arm { guard: Some(_), .. });
        let subjects = self.subjects(scrutinees, arms.iter().any(has_guard));
        let join = self.block();
        // The arms with no guard cover every value, so the last of them matches untested, and
        // none after it is reached.
        let last = arms.iter().rposition(|arm| !has_guard(arm));
        for (nth, &arm) in arms.iter().enumerate() {
            if last.is_some_and(|last| nth > last) {
                break;
            }
            let Expr::Arm { pats, guard, value } = hir.exprs[arm] else {
                unreachable!("a match's arms are arms");
            };
            let pats = &hir.pat_lists[pats];
            let arm_node = hir.nodes[arm];
            let mut locals = Vec::new();
            for (&pat, &scrutinee) in pats.iter().zip(scrutinees) {
                self.declare_bindings(pat, scrutinee, &mut locals);
            }
            let body = self.block();
            let untested = if let Some(guard) = guard {
                self.open_scope();
                Some(self.lower_guard(guard, pats, &subjects, body))
            } else {
                let is_last = last == Some(nth);
                let untested = self.lower_cases(pats, &subjects, Binds::PerCase, body, is_last);
                self.enter(body);
                self.open_scope();
                untested
            };
            self.live.extend(&locals);
            let mark = self.start_statement();
            self.lower(value, dest);
            self.exit(mark, self.hir.nodes[value]);
            self.close_scope(arm_node);
            self.end(Terminator::Goto(join), arm_node);
            // The next arm is tested where this one's cases do not match.
            if let Some(untested) = untested {
                self.enter(untested);
            }
        }
        // With no arm but guarded ones a scrutinee is never made, and what comes here is reached
        // by nothing.
        if last.is_none() {
            self.end(Terminator::Goto(join), node);
        }
        self.enter(join);
    }

    /// The branches of a `comptime if` or a `comptime match`, each as if it stood in braces.
    fn lower_chosen(&mut self, branches: &[ExprId], nth: u32, dest: Dest, node: NodeId) {
        let chosen = branches[index::to_usize(nth)];
        if self.branches == Branches::Chosen || branches.len() == 1 {
            self.lower_in_braces(chosen, dest);
            return;
        }
        self.has_unchosen = true;
        let blocks: Vec<_> = branches.iter().map(|_| self.block()).collect();
        let cases: Vec<_> = (1..)
            .zip(&blocks[1..])
            .map(|(value, &target)| Case { value, target })
            .collect();
        let ty = IntType::Usize;
        let bits = u64::from(nth);
        let value = Operand::Const(self.program.types.values.intern(Value::Int { ty, bits }));
        let switch = Terminator::Switch {
            value,
            cases: self.cases.intern(&cases),
            otherwise: blocks[0],
        };
        self.end(switch, node);
        let join = self.block();
        for (&branch, block) in branches.iter().zip(blocks) {
            self.enter(block);
            self.lower_in_braces(branch, dest);
            self.end(Terminator::Goto(join), node);
        }
        self.enter(join);
    }

    fn lower_in_braces(&mut self, value: ExprId, dest: Dest) {
        let node = self.hir.nodes[value];
        self.open_scope();
        let mark = self.start_statement();
        self.lower(value, dest);
        self.exit(mark, node);
        self.close_scope(node);
    }

    /// Goes on in `body` where the patterns of an arm match and its `guard` holds, with what the
    /// guard's `is` bind among the live, and binds what they do. The block where they do not, or
    /// it does not.
    ///
    /// The guard is asked once, of the first case that matches, of what the case lends it. The
    /// scrutinees are lent until it is answered, so the same case matches after, and takes them
    /// apart.
    fn lower_guard(
        &mut self,
        guard: ExprId,
        pats: &[PatId],
        subjects: &[Subject],
        body: BlockId,
    ) -> BlockId {
        let (asked, refused) = (self.block(), self.block());
        let elsewhere = self.elsewhere.len();
        for &pat in pats {
            self.bindings_of(pat);
        }
        for nth in 0..self.pat_bindings.len() {
            let binding = self.pat_bindings[nth];
            let Binding { ty, .. } = self.hir.bindings[binding];
            // A binding that is a reference is one to the part in the guard too.
            let is_lent = pats.iter().any(|&pat| self.is_lent(pat, binding));
            let place = if is_lent {
                self.flag_local(ty)
            } else {
                let lent = self.shared_ref(ty);
                let lent = self.flag_local(lent);
                self.part(lent, Projection::Deref)
            };
            self.elsewhere.push((binding, place));
        }
        self.pat_bindings.clear();
        let untested = self.lower_cases(pats, subjects, Binds::Lent, asked, false);
        let untested = untested.expect("a case before the last arm's last is tested");
        self.enter(asked);
        let held = self.hold(subjects);
        self.condition(guard, self.live.len(), refused);
        self.elsewhere.truncate(elsewhere);
        self.release(&held);
        self.lower_cases(pats, subjects, Binds::PerCase, body, true);
        self.enter(refused);
        self.release(&held);
        self.end(Terminator::Goto(untested), self.hir.nodes[guard]);
        self.enter(body);
        untested
    }

    /// Whether a pattern binds `binding` as a reference to what it matches.
    fn is_lent(&self, pat: PatId, binding: BindingId) -> bool {
        match self.hir.pats[pat] {
            Pat::Lent { binding: lent, .. } => lent == binding,
            Pat::Deref(pat) => self.is_lent(pat, binding),
            Pat::Wild | Pat::Binding(_) | Pat::Literal(_) | Pat::Text { .. } => false,
            Pat::Fields(parts) | Pat::Variant { fields: parts, .. } | Pat::Or(parts) => {
                let mut parts = self.hir.pat_lists[parts].iter();
                parts.any(|&part| self.is_lent(part, binding))
            }
        }
    }

    /// The locals of what a pattern of `scrutinee` binds, after those in `locals`: their storage
    /// begins where it matches.
    fn declare_bindings(&mut self, pat: PatId, scrutinee: ExprId, locals: &mut Vec<LocalId>) {
        self.bindings_of(pat);
        for nth in 0..self.pat_bindings.len() {
            let binding = self.pat_bindings[nth];
            let local = self.declare(binding);
            locals.push(local);
            if let Role::Implementation(effect) = self.hir.bindings[binding].role {
                let node = self.hir.nodes[scrutinee];
                self.implementations.push(Implementation {
                    effect,
                    local,
                    node,
                });
            }
        }
        self.pat_bindings.clear();
    }

    /// Lowers the cases of patterns, one for each of `subjects`, `|` by `|`: each tested in turn,
    /// the first that matches doing what `binds` says, ending what it leaves where it takes a
    /// place apart, and going to `matched`. The block where no case matches, which the next arm
    /// tests from; none where this is the last arm, whose last case matches untested, as the
    /// patterns cover every value.
    fn lower_cases(
        &mut self,
        pats: &[PatId],
        subjects: &[Subject],
        binds: Binds,
        matched: BlockId,
        is_last_arm: bool,
    ) -> Option<BlockId> {
        let hir = self.hir;
        let count = Self::cases_of_all(hir, pats);
        let mut untested = None;
        for case in 0..count {
            self.choose_all(pats, case);
            let is_tested = !(is_last_arm && case + 1 == count);
            let fail = is_tested.then(|| self.block());
            if let Some(fail) = fail {
                for (&pat, subject) in pats.iter().zip(subjects) {
                    self.test(pat, subject.place, subject.read_node, fail);
                }
            }
            if binds == Binds::PerCase {
                for &pat in pats {
                    self.bindings_of(pat);
                    for nth in 0..self.pat_bindings.len() {
                        let local = self.local(self.pat_bindings[nth]);
                        self.statements.push(Statement::StorageLive(local));
                        self.nodes.push(hir.pat_nodes[pat]);
                    }
                    self.pat_bindings.clear();
                }
            }
            for (&pat, subject) in pats.iter().zip(subjects) {
                let Subject {
                    taking,
                    place,
                    read_node,
                    ..
                } = *subject;
                if binds == Binds::Lent {
                    self.lend(pat, place, read_node);
                    continue;
                }
                self.bind(pat, place, read_node, taking);
                if taking == Taking::Apart {
                    self.end_taken(pat, place, read_node, true);
                }
            }
            let last = pats.last().expect("an arm has a pattern");
            self.end(Terminator::Goto(matched), hir.pat_nodes[*last]);
            self.choices.clear();
            match fail {
                Some(fail) if case + 1 < count => self.enter(fail),
                fail => untested = fail,
            }
        }
        untested
    }

    /// How many cases patterns side by side have: a choice of a case of each.
    fn cases_of_all(hir: &Hir, pats: &[PatId]) -> usize {
        pats.iter().map(|&pat| Self::cases_of(hir, pat)).product()
    }

    /// How many cases a pattern has: a choice of a side of each `|` in it.
    fn cases_of(hir: &Hir, pat: PatId) -> usize {
        match hir.pats[pat] {
            Pat::Wild | Pat::Binding(_) | Pat::Lent { .. } | Pat::Literal(_) | Pat::Text { .. } => {
                1
            }
            Pat::Deref(pat) => Self::cases_of(hir, pat),
            Pat::Fields(fields) | Pat::Variant { fields, .. } => {
                Self::cases_of_all(hir, &hir.pat_lists[fields])
            }
            Pat::Or(sides) => hir.pat_lists[sides]
                .iter()
                .map(|&side| Self::cases_of(hir, side))
                .sum(),
        }
    }

    /// Chooses the sides of the `|`s of the case at a position of patterns side by side, into
    /// `choices`: the first one's vary fastest, as the cases are counted.
    fn choose_all(&mut self, pats: &[PatId], mut case: usize) {
        for &pat in pats {
            let count = Self::cases_of(self.hir, pat);
            self.choose(pat, case % count);
            case /= count;
        }
    }

    /// Chooses the sides of the `|`s of the case at a position of a pattern.
    fn choose(&mut self, pat: PatId, mut case: usize) {
        let hir = self.hir;
        match hir.pats[pat] {
            Pat::Wild | Pat::Binding(_) | Pat::Lent { .. } | Pat::Literal(_) | Pat::Text { .. } => {
            }
            Pat::Deref(pat) => self.choose(pat, case),
            Pat::Fields(fields) | Pat::Variant { fields, .. } => {
                self.choose_all(&hir.pat_lists[fields], case);
            }
            Pat::Or(sides) => {
                for &side in &hir.pat_lists[sides] {
                    let count = Self::cases_of(hir, side);
                    if case < count {
                        self.choices.push((pat, side));
                        self.choose(side, case);
                        return;
                    }
                    case -= count;
                }
                unreachable!("a case of an `|` is a case of one of its sides");
            }
        }
    }

    /// The side the case being lowered chooses of an `|`.
    fn chosen(&self, or: PatId) -> PatId {
        let choice = self.choices.iter().find(|&&(of, _)| of == or);
        choice.expect("every `|` of the case has a side chosen").1
    }

    /// The bindings of a pattern, into `pat_bindings`: each once, as every side of an `|`
    /// binds the same.
    fn bindings_of(&mut self, pat: PatId) {
        let hir = self.hir;
        match hir.pats[pat] {
            Pat::Binding(binding) | Pat::Lent { binding, .. } => self.pat_bindings.push(binding),
            Pat::Deref(pat) => self.bindings_of(pat),
            Pat::Wild | Pat::Literal(_) | Pat::Text { .. } => {}
            Pat::Fields(fields) | Pat::Variant { fields, .. } => {
                for &field in &hir.pat_lists[fields] {
                    self.bindings_of(field);
                }
            }
            Pat::Or(sides) => self.bindings_of(hir.pat_lists[sides][0]),
        }
    }

    /// The place a field of a pattern matches, in the place `place` that its pattern does.
    /// A part of a value of `Never` is what the value is: nothing comes to where one is read.
    fn field_place(&mut self, pat: PatId, place: Place, field: usize) -> Place {
        if self.program.types[self.hir.pat_tys[pat]] == TyKind::Never {
            self.leave(Terminator::Goto(self.current), self.hir.pat_nodes[pat]);
            return place;
        }
        let field = index::from_usize(field);
        let step = match self.hir.pats[pat] {
            Pat::Variant { variant, .. } => Projection::VariantField { variant, field },
            _ => Projection::Field(field),
        };
        self.part(place, step)
    }

    /// Goes on where the case chosen of a pattern matches what `place` holds, and to `fail`
    /// where it does not: outer tests first, as a part of a variant is read only where the
    /// enum holds it.
    fn test(&mut self, pat: PatId, place: Place, read_node: NodeId, fail: BlockId) {
        let hir = self.hir;
        let node = hir.pat_nodes[pat];
        let ty = hir.pat_tys[pat];
        let fields = match hir.pats[pat] {
            Pat::Wild | Pat::Binding(_) | Pat::Lent { .. } => return,
            Pat::Deref(pat) => {
                let place = self.part(place, Projection::Deref);
                return self.test(pat, place, read_node, fail);
            }
            Pat::Or(_) => return self.test(self.chosen(pat), place, read_node, fail),
            Pat::Literal(literal) => {
                let Expr::Literal(value) = hir.exprs[literal] else {
                    unreachable!("a literal pattern's expression is a literal");
                };
                let bits = match self.program.types.values[value] {
                    Value::Unit => return,
                    Value::Bool(value) => u64::from(value),
                    Value::Char(value) => u64::from(value),
                    Value::Int { bits, .. } => bits,
                    // Compared as `==` does, so `-0.0` matches `0.0`.
                    Value::Float { .. } => {
                        let bool_ty = self.program.types.get(&TyKind::Bool);
                        let bool_ty = bool_ty.expect("`bool` is interned before a body is checked");
                        let is_equal = self.flag_local(bool_ty);
                        self.note_read(place, read_node);
                        let value = Rvalue::Binary {
                            op: BinOp::Eq,
                            lhs: Operand::Copy(place),
                            rhs: Operand::Const(value),
                        };
                        self.push(is_equal, value, node);
                        return self.switch_to(Operand::Copy(is_equal), 1, fail, node);
                    }
                    Value::Str(_)
                    | Value::Param { .. }
                    | Value::Named { .. }
                    | Value::Infer { .. } => {
                        unreachable!("a text's pattern is no literal's")
                    }
                };
                self.note_read(place, read_node);
                return self.switch_to(Operand::Copy(place), bits, fail, node);
            }
            Pat::Text {
                text,
                callee,
                generics,
            } => {
                let is_equal = self.text_equals(place, text, callee, generics, read_node, node);
                return self.switch_to(Operand::Copy(is_equal), 1, fail, node);
            }
            Pat::Fields(fields) => fields,
            Pat::Variant { variant, fields } => {
                let tag = self.flag_local(self.program.position_ty(ty));
                self.note_read(place, read_node);
                self.push(tag, Rvalue::Discriminant(place), node);
                self.switch_to(Operand::Copy(tag), u64::from(variant), fail, node);
                fields
            }
        };
        for (nth, &field) in hir.pat_lists[fields].iter().enumerate() {
            let part = self.field_place(pat, place, nth);
            self.test(field, part, read_node, fail);
        }
    }

    /// Where the call of `callee`, the `Eq.eq` of `Str`, says whether the text `place` holds
    /// is `text`.
    fn text_equals(
        &mut self,
        place: Place,
        text: ValueId,
        callee: DefId,
        generics: ArgsId,
        read_node: NodeId,
        node: NodeId,
    ) -> Place {
        let text_ty = self.program.types.intern(TyKind::Str);
        let reference = self.shared_ref(text_ty);
        let bool_ty = self.program.types.intern(TyKind::Bool);
        let lent = self.flag_local(reference);
        self.lend_to(lent, place, read_node, node);
        let is_equal = self.flag_local(bool_ty);
        let args = [Operand::Copy(lent), Operand::Const(text)];
        let args = self.operands.intern(&args);
        let next = self.block();
        let call = Terminator::Call {
            callee: Callee::Item {
                def: callee,
                args: generics,
            },
            args,
            dest: is_equal,
            next,
        };
        self.end(call, node);
        self.enter(next);
        is_equal
    }

    /// A local for a value a pattern needs beside what it matches, whose storage is the call's.
    fn flag_local(&mut self, ty: TyId) -> Place {
        Place::whole(self.locals.push(Local { ty, name: None }))
    }

    /// Goes on where `value` is `bits`, and to `fail` where it is not.
    fn switch_to(&mut self, value: Operand, bits: u64, fail: BlockId, node: NodeId) {
        let next = self.block();
        let cases = self.cases.intern(&[Case {
            value: bits,
            target: next,
        }]);
        let switch = Terminator::Switch {
            value,
            cases,
            otherwise: fail,
        };
        self.end(switch, node);
        self.enter(next);
    }

    /// Lends what the case chosen of a pattern binds of `place` to the guard of its arm.
    fn lend(&mut self, pat: PatId, place: Place, read_node: NodeId) {
        let hir = self.hir;
        match hir.pats[pat] {
            Pat::Wild | Pat::Literal(_) | Pat::Text { .. } => {}
            Pat::Or(_) => self.lend(self.chosen(pat), place, read_node),
            Pat::Deref(inner) => {
                let place = self.part(place, Projection::Deref);
                self.lend(inner, place, read_node);
            }
            Pat::Binding(binding) | Pat::Lent { binding, .. } => {
                let bound = self.binding_place(binding);
                let lent = Place::whole(bound.local);
                // Another side of an `|` lends the part, and this one finds a reference in it.
                let is_reference = bound == lent && matches!(hir.pats[pat], Pat::Binding(_));
                let of = if is_reference {
                    self.part(place, Projection::Deref)
                } else {
                    place
                };
                self.lend_to(lent, of, read_node, hir.pat_nodes[pat]);
            }
            Pat::Fields(fields) | Pat::Variant { fields, .. } => {
                for (nth, &field) in hir.pat_lists[fields].iter().enumerate() {
                    let part = self.field_place(pat, place, nth);
                    self.lend(field, part, read_node);
                }
            }
        }
    }

    /// Writes what the case chosen of a pattern binds of `place`: copied where it is read,
    /// moved out where what is not copied is taken apart.
    fn bind(&mut self, pat: PatId, place: Place, read_node: NodeId, taking: Taking) {
        let hir = self.hir;
        let fields = match hir.pats[pat] {
            Pat::Wild | Pat::Literal(_) | Pat::Text { .. } => return,
            Pat::Or(_) => return self.bind(self.chosen(pat), place, read_node, taking),
            Pat::Lent {
                binding,
                mutability,
            } => {
                let local = self.local(binding);
                self.note_read(place, read_node);
                let borrow = Borrow::from(mutability);
                let value = Rvalue::Ref { borrow, place };
                self.push(Place::whole(local), value, hir.pat_nodes[pat]);
                return;
            }
            Pat::Deref(inner) => {
                // What is taken apart gives its reference away, and what is bound is lent
                // through that: the place itself holds nothing after.
                let reference = match taking {
                    Taking::Read => place,
                    Taking::Apart => {
                        let held = self.flag_local(hir.pat_tys[pat]);
                        self.note_read(place, read_node);
                        let value = Rvalue::Use(Operand::Move(place));
                        self.push(held, value, hir.pat_nodes[pat]);
                        held
                    }
                };
                let place = self.part(reference, Projection::Deref);
                return self.bind(inner, place, read_node, Taking::Read);
            }
            Pat::Binding(binding) => {
                let ty = hir.pat_tys[pat];
                let local = self.local(binding);
                self.note_read(place, read_node);
                // What is taken apart holds nothing after, whatever its parts' types.
                let value = match taking {
                    Taking::Read => {
                        debug_assert!(
                            self.program.is_copy(ty, self.env.clone()),
                            "a place read binds copies"
                        );
                        Operand::Copy(place)
                    }
                    Taking::Apart => Operand::Move(place),
                };
                self.push(Place::whole(local), Rvalue::Use(value), hir.pat_nodes[pat]);
                return;
            }
            Pat::Fields(fields) | Pat::Variant { fields, .. } => fields,
        };
        for (nth, &field) in hir.pat_lists[fields].iter().enumerate() {
            let part = self.field_place(pat, place, nth);
            self.bind(field, part, read_node, taking);
        }
    }

    /// Ends what the case chosen of a pattern that takes `place` apart leaves of it: a part
    /// matched by `_` ends, and the place holds nothing after. `is_top` where the place is
    /// the scrutinee's, which nothing around ends.
    fn end_taken(&mut self, pat: PatId, place: Place, read_node: NodeId, is_top: bool) {
        let hir = self.hir;
        let ty = hir.pat_tys[pat];
        let node = hir.pat_nodes[pat];
        match hir.pats[pat] {
            Pat::Binding(_) | Pat::Deref(_) => {}
            Pat::Lent { .. } => unreachable!("what is lent is behind a reference"),
            Pat::Or(_) => self.end_taken(self.chosen(pat), place, read_node, is_top),
            Pat::Wild if self.program.needs_drop(ty) => {
                self.note_read(place, read_node);
                self.drop_place(place, node);
            }
            Pat::Wild | Pat::Literal(_) | Pat::Text { .. } => {
                if is_top {
                    self.deinit(place, read_node, node);
                }
            }
            Pat::Fields(fields) | Pat::Variant { fields, .. } => {
                for (nth, &field) in hir.pat_lists[fields].iter().enumerate() {
                    let part = self.field_place(pat, place, nth);
                    self.end_taken(field, part, read_node, false);
                }
                self.deinit(place, read_node, node);
            }
        }
    }

    fn deinit(&mut self, place: Place, read_node: NodeId, node: NodeId) {
        self.note_read(place, read_node);
        self.settle_reads();
        self.statements.push(Statement::Deinit(place));
        self.nodes.push(node);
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
                Expr::Literal(_) | Expr::Global(_) | Expr::Constant { .. } | Expr::Binding(_) => {
                    return true;
                }
                Expr::Field { base, .. } => expr = base,
                Expr::Deref(reference) => expr = reference,
                _ => return false,
            }
        }
    }

    /// The local an expression that writes to no place reads, or reads a part of, where it is
    /// one's.
    fn local_of(&self, expr: ExprId) -> Option<LocalId> {
        let mut expr = expr;
        loop {
            expr = match self.hir.exprs[expr] {
                Expr::Binding(binding) => return Some(self.binding_place(binding).local),
                Expr::Global(_) | Expr::Constant { .. } => return None,
                Expr::Move(place) => place,
                Expr::Field { base, .. } => base,
                Expr::Deref(reference) => reference,
                other => unreachable!("{other:?} names no place"),
            };
        }
    }

    /// Whether a place is behind a reference made in this body, and so behind a loan that lasts
    /// as long as the place is read.
    fn is_behind_loan(&self, expr: ExprId) -> bool {
        let mut expr = expr;
        let mut is_behind = false;
        loop {
            expr = match self.hir.exprs[expr] {
                Expr::Move(place) => place,
                Expr::Field { base, .. } | Expr::Index { base, .. } | Expr::Slice { base, .. } => {
                    base
                }
                Expr::Deref(reference) => {
                    is_behind = true;
                    reference
                }
                Expr::Binding(binding) => {
                    let local = self.binding_place(binding).local;
                    return is_behind && local.index() > self.param_count;
                }
                _ => return is_behind,
            };
        }
    }

    /// Pushes the operands of `count` expressions that are evaluated one after another, on
    /// the operand stack. One that reads a place is copied to a local of its own where an
    /// expression after it may assign to the place, or where it reads through a loan that would
    /// last to a call that takes a `&mut` lent in two phases, which may be of the same value.
    fn push_operands(&mut self, count: usize, expr: impl Fn(usize) -> ExprId) {
        let early = (0..count)
            .rev()
            .find(|&nth| !self.is_inert(expr(nth)))
            .unwrap_or(0);
        self.push_values(count, early, expr);
    }

    fn push_values(&mut self, count: usize, early: usize, expr: impl Fn(usize) -> ExprId) {
        let is_reserved = (0..count).any(|nth| {
            matches!(
                self.hir.exprs[expr(nth)],
                Expr::Ref {
                    borrow: Borrow::TwoPhase,
                    ..
                }
            )
        });
        for nth in 0..count {
            let expr = expr(nth);
            let is_early = nth < early || is_reserved && self.is_behind_loan(expr);
            let operand = if is_early && self.is_read(expr) {
                self.operand_in_temp(expr)
            } else {
                self.operand(expr)
            };
            self.operand_stack.push(operand);
        }
    }

    fn operands<const N: usize>(&mut self, exprs: [ExprId; N]) -> [Operand; N] {
        let mark = self.operand_stack.len();
        self.push_operands(N, |nth| exprs[nth]);
        let operands = array::from_fn(|nth| self.operand_stack[mark + nth]);
        self.operand_stack.truncate(mark);
        operands
    }

    /// Where the value of an expression is: a binding's local, a field of a place, what a
    /// reference in a place refers to, or a local of its own the expression is evaluated
    /// into. Nothing comes past where one of `Never` is read.
    fn place(&mut self, expr: ExprId) -> Place {
        let place = self.place_named(expr);
        self.stop_after_never(expr);
        place
    }

    fn place_named(&mut self, expr: ExprId) -> Place {
        match self.hir.exprs[expr] {
            Expr::Binding(binding) => self.binding_place(binding),
            Expr::Field { base, field } => {
                let base = self.place(base);
                self.part(base, Projection::Field(field))
            }
            Expr::Deref(reference) => {
                let reference = self.place(reference);
                self.part(reference, Projection::Deref)
            }
            Expr::Index { base, index } => {
                let base = self.place(base);
                let step = Projection::Index(self.position(index));
                self.check_step(base, step, self.hir.nodes[expr]);
                self.part(base, step)
            }
            Expr::Slice {
                base,
                start,
                end,
                limits,
            } => {
                let base = self.place(base);
                let [start, end] = [start, end].map(|end| end.map(|end| self.position(end)));
                let step = self.range_of(base, start, end, limits, self.hir.nodes[expr]);
                self.part(base, step)
            }
            Expr::Global(_) | Expr::Constant { .. } if self.is_read(expr) => self.named_data(expr),
            _ => {
                let value = self.temp(self.ty(expr), self.hir.nodes[expr]);
                self.lower(expr, Dest::Init(value));
                value
            }
        }
    }

    /// A local of its own that holds the value of a position of an array, a `usize`: what an
    /// index reads, which nothing assigns to after it.
    fn position(&mut self, position: ExprId) -> LocalId {
        let place = self.temp(self.ty(position), self.hir.nodes[position]);
        self.lower(position, Dest::Init(place));
        place.local
    }

    /// The range of the array, the slice or the text `of` from `start` to `end`, one of which may
    /// be left to `of`, checked as [`check_range`](Self::check_range) does.
    fn range_of(
        &mut self,
        of: Place,
        start: Option<LocalId>,
        end: Option<LocalId>,
        limits: RangeLimits,
        node: NodeId,
    ) -> Projection {
        let len = self.len_of(of, node);
        let end = match limits {
            RangeLimits::HalfOpen => end,
            RangeLimits::Closed => end.map(|last| self.after(last, len, node)),
        };
        self.check_range(of, start, end, len, node);
        let start = start.unwrap_or_else(|| {
            let zero = self.usize_const(0);
            self.usize_local(Rvalue::Use(zero), node)
        });
        Projection::Range {
            start,
            end: end.unwrap_or(len),
        }
    }

    /// The end of a range whose last position is `last`, which is checked to be one of the `len`
    /// there are, so what is after it is a `usize`.
    fn after(&mut self, last: LocalId, len: LocalId, node: NodeId) -> LocalId {
        self.check(BinOp::Lt, last, len, PanicKind::RangeOutOfBounds, node);
        let after = Rvalue::Binary {
            op: BinOp::Add,
            lhs: Operand::Copy(Place::whole(last)),
            rhs: self.usize_const(1),
        };
        self.usize_local(after, node)
    }

    /// Checks a range of the array, the slice or the text `of`, of `len`, at the ends that are
    /// given: the first of all and the end of all are inside it.
    fn check_range(
        &mut self,
        of: Place,
        start: Option<LocalId>,
        end: Option<LocalId>,
        len: LocalId,
        node: NodeId,
    ) {
        let kind = PanicKind::RangeOutOfBounds;
        if let Some(start) = start {
            self.check(BinOp::Le, start, end.unwrap_or(len), kind, node);
        }
        if let Some(end) = end {
            self.check(BinOp::Le, end, len, kind, node);
        }
        if self.is_text(of) {
            for position in [start, end].into_iter().flatten() {
                self.check_edge(of, position, len, node);
            }
        }
    }

    /// The number of values of the array or the slice `of`, or of the bytes of a text.
    fn len_of(&mut self, of: Place, node: NodeId) -> LocalId {
        self.note_read(of, node);
        self.usize_local(Rvalue::Len(of), node)
    }

    /// A local of its own that holds `value`, a `usize`.
    fn usize_local(&mut self, value: Rvalue, node: NodeId) -> LocalId {
        let usize = self.interned(TyKind::Int(IntType::Usize));
        let place = self.temp(usize, node);
        self.push(place, value, node);
        place.local
    }

    fn usize_const(&mut self, bits: u64) -> Operand {
        let ty = IntType::Usize;
        Operand::Const(self.program.types.values.intern(Value::Int { ty, bits }))
    }

    /// Checks an index or a range, `step`, of the array or the slice `of`, written at `node`:
    /// the body goes on where its positions are inside `of`, and panics where they are not.
    fn check_step(&mut self, of: Place, step: Projection, node: NodeId) {
        let len = self.len_of(of, node);
        match step {
            Projection::Index(index) => {
                self.check(BinOp::Lt, index, len, PanicKind::IndexOutOfBounds, node);
            }
            Projection::Range { start, end } => {
                self.check_range(of, Some(start), Some(end), len, node);
            }
            Projection::Field(_) | Projection::VariantField { .. } | Projection::Deref => {
                unreachable!("only an index or a range is checked")
            }
        }
    }

    fn is_text(&self, place: Place) -> bool {
        let projection = &self.projections[place.projection];
        let ty = Projection::ty_of(self.program, self.locals[place.local].ty, projection);
        self.program.types[ty] == TyKind::Str
    }

    /// Checks that `position` of the text `of`, at most its length `len`, is where a character
    /// starts or the text ends.
    fn check_edge(&mut self, of: Place, position: LocalId, len: LocalId, node: NodeId) {
        let [bool, byte_ty] =
            [TyKind::Bool, TyKind::Int(IntType::U8)].map(|kind| self.interned(kind));
        let [position_place, len] = [position, len].map(|local| Operand::Copy(Place::whole(local)));
        // Each starts before the paths part, as each ends where they are one again.
        let [is_end, high, cond] = [bool, byte_ty, bool].map(|ty| self.temp(ty, node));
        let value = Rvalue::Binary {
            op: BinOp::Eq,
            lhs: position_place,
            rhs: len,
        };
        self.push(is_end, value, node);
        let (inside, next) = (self.block(), self.block());
        let cases = self.cases.intern(&[Case {
            value: 1,
            target: next,
        }]);
        let switch = Terminator::Switch {
            value: Operand::Copy(is_end),
            cases,
            otherwise: inside,
        };
        self.end(switch, node);

        // Each byte of a character but the first is `10xxxxxx`.
        self.enter(inside);
        let [mask, more] = [0xc0, 0x80].map(|bits| {
            let ty = IntType::U8;
            Operand::Const(self.program.types.values.intern(Value::Int { ty, bits }))
        });
        let value = Rvalue::Binary {
            op: BinOp::BitAnd,
            lhs: Operand::Copy(self.part(of, Projection::Index(position))),
            rhs: mask,
        };
        self.push(high, value, node);
        let value = Rvalue::Binary {
            op: BinOp::Ne,
            lhs: Operand::Copy(high),
            rhs: more,
        };
        self.push(cond, value, node);
        let assert = Terminator::Assert {
            cond: Operand::Copy(cond),
            kind: PanicKind::InsideCharacter,
            next,
        };
        self.end(assert, node);
        self.enter(next);
    }

    /// Checks each index and range of a slice in `place` again, written at `node`: where code
    /// ran since it was found that may have changed the reference to the slice. An array's
    /// number of values is its type's, which no code changes.
    fn check_again(&mut self, place: Place, node: NodeId) {
        let steps = self.projections[place.projection].len();
        let mut ty = self.locals[place.local].ty;
        for nth in 0..steps {
            let step = self.projections[place.projection][nth];
            let of = ty;
            ty = Projection::ty_of(self.program, of, &[step]);
            let is_of_slice = matches!(self.program.types[of], TyKind::Slice(_) | TyKind::Str);
            if !is_of_slice || !matches!(step, Projection::Index(_) | Projection::Range { .. }) {
                continue;
            }
            self.projection.clear();
            self.projection
                .extend_from_slice(&self.projections[place.projection][..nth]);
            let of = Place {
                local: place.local,
                projection: self.projections.intern(&self.projection),
            };
            self.check_step(of, step, node);
        }
    }

    /// A type the check of the body interned.
    fn interned(&self, kind: TyKind) -> TyId {
        let ty = self.program.types.get(&kind);
        ty.expect("a type a body's index needs is interned as the body is checked")
    }

    /// Goes on where `lhs op rhs` holds, two `usize`s, and panics of `kind` where it does not.
    fn check(&mut self, op: BinOp, lhs: LocalId, rhs: LocalId, kind: PanicKind, node: NodeId) {
        let bool = self.interned(TyKind::Bool);
        let cond = self.temp(bool, node);
        let (lhs, rhs) = (Place::whole(lhs), Place::whole(rhs));
        let value = Rvalue::Binary {
            op,
            lhs: Operand::Copy(lhs),
            rhs: Operand::Copy(rhs),
        };
        self.push(cond, value, node);
        let next = self.block();
        let cond = Operand::Copy(cond);
        self.end(Terminator::Assert { cond, kind, next }, node);
        self.enter(next);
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
        let given = self.given();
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
                Terminator::Call { next, .. }
                | Terminator::Drop { next, .. }
                | Terminator::Assert { next, .. } => found.push(next),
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
                Terminator::Assert { cond, kind, next } => Terminator::Assert {
                    cond,
                    kind,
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
            param_count: self.param_count,
        };
        Lowered {
            mir,
            reads,
            given,
            implementations: self.implementations,
            uncopied: self.uncopied,
            has_unchosen: self.has_unchosen,
        }
    }

    /// What the body has of its caller, and for each effect: its parameters, what a closure
    /// captured, and what a `with` passes.
    fn given(&self) -> Vec<Given> {
        let declared = (self.first_binding..)
            .zip(&self.binding_locals)
            .filter_map(|(binding, &local)| Some((BindingId::new(binding), Place::whole(local?))));
        declared
            .chain(self.elsewhere.iter().copied())
            .filter_map(|(binding, place)| {
                let Binding { name, role, .. } = self.hir.bindings[binding];
                let given = match role {
                    Role::Effect(effect) => GivenAs::Effect(effect),
                    Role::Named | Role::Pattern if place.local.index() <= self.param_count => {
                        GivenAs::Value(name)
                    }
                    Role::Named | Role::Pattern | Role::Implementation(_) => return None,
                };
                Some(Given { place, given })
            })
            .collect()
    }
}
