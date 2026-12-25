# sema-bodies: the check of a body, its lowering, the borrow check and the machine

All paths without a prefix are under `compiler/hype/sema/src/`. "The driver" is `compiler/hype/driver`, the largest
program measured: its check takes 2.0 to 2.2 s and 316 MiB on a high-end laptop CPU. Of that the borrow check is 17 %,
allocation 10 % (5 % in the lowering, 1.8 % in the borrow check).

Both compilers are held to `tests/check`, `tests/mir` and `tests/run`, whose expected files the bootstrap writes, and say the
same words. So a batch changes both where both are wrong. Where an item about the shared language names no file of C, C gives
the right answer today, by a run or by reading, unless the item says otherwise.

## 1. Root causes

**A value that is known to be missing has no type that says so.** A step that gives up answers `None`, `()` or `_ => ty`,
and the reader takes that for "nothing to do" or "told already". A range with an unknown bound is dropped with no error, a variable stays in a type, a `()` is written on one way of two, and a number that is an
address is kept as 0. The walks end in a catch-all arm, so the compiler of the compiler finds none of them.

**One question is answered by two walks.** "Could this be that" is asked by `could_be` and by `unify`, what an
operand of an `Rvalue` is by four matches, whether a value is data by `is_constant` and by
`constant_data`, and where a statement stands by `Borrowck.node` and `Mir.node_of`. The two of the first
pair have drifted, and right programs are refused.

**An answer is read before what it rests on is known.** Whether a closure is called once is read from a move that the end
of the body takes back. Whether a value is wrapped is asked before the coercions of its place. Which side of
`|` is around another is read from the order of a list, and when a moved value is evaluated from the move alone.

**The machine checks what a program does and not what its own arithmetic does.** A place moves by a plain sum, a table is
an index nobody checked, a step costs 1 whatever it moves, and what an ended call held is not counted. Its floats are the host's.

**Owners grew by fields, and phases became options.** `Lowerer` has 32 fields and 124 methods in one file of 3,156 lines, `Borrowck` 24 fields of which two are `Option`s that only say which phase runs, and
`check.hype` holds six jobs. Each is made anew for each body, which is where the allocation of the
lowering comes from.

## 2. Target

### 2.1 Data structures

#### The lowering

`mir/lowered.hype`, moved out of `mir/lower.hype` unchanged:

```
pub struct Lowered { pub mir: Mir, pub(parent) reads: Vec[Read], pub given: Vec[Given],
                     pub implementations: Vec[Implementation], pub uncopied: Vec[LocalId], pub has_unchosen: bool }
@derive(Copy)     pub struct Given { pub place: Place, pub given: GivenAs }
@derive(Copy)     pub enum GivenAs { Effect(def: DefId), Value(name: Symbol) }
@derive(Copy)     pub enum Root { Function(ret: TyId), Closure(value: usize) }
@derive(Copy)     pub struct Implementation { pub effect_def: DefId, pub local: LocalId, pub node: NodeId }
@derive(Copy, Eq) pub(parent) struct Read { pub at: Point, pub place: Place, pub node: NodeId }

impl Lowered {
    pub fn read(self: &Self, at: Point, place: Place) -> NodeId
    pub fn find_read(self: &Self, at: Point, place: Place) -> Option[NodeId]
    pub fn moves_out_of_destroyed(self: &Self, program: &Program, found: &mut Vec[(node: NodeId, ty: TyId)])
    fn moved_out(…)                                          // as today
}
```

- Responsible for: a body as lowered, and what an error about it points at.
- `reads` is in the order of the points: asserted by `BodyBuilder.finish`, which `find_read` rests on.

`mir/body_builder.hype`, new:

```
/// The blocks of one body while they are written: the one writer of its statements.
pub(parent) struct BodyBuilder {
    blocks: Vec[Draft],
    entered: Vec[BlockId],
    statements: Vec[Statement],
    nodes: Vec[NodeId],
    reads: Vec[Read],
    pending: Vec[(place: Place, node: NodeId)],
    pub(parent) locals: Table[Local],
    pub(parent) projections: SliceInterner[Projection],
    pub(parent) operands: SliceInterner[Operand],
    pub(parent) cases: SliceInterner[Case],
    current: BlockId,
    projection: Vec[Projection],
}
struct Draft { start: usize, reads_start: usize, end: Option[End] }          // `Pending` of today
@derive(Copy) struct End { statement: usize, reads_end: usize, terminator: Terminator, node: NodeId }

impl BodyBuilder {
    pub(parent) fn new(heap: Heap) -> Self
    pub(parent) fn block(self: &mut Self) -> BlockId
    pub(parent) fn enter(self: &mut Self, block: BlockId)
    pub(parent) fn end(self: &mut Self, terminator: Terminator, node: NodeId)
    pub(parent) fn leave(self: &mut Self, terminator: Terminator, node: NodeId)
    pub(parent) fn switch_to(self: &mut Self, value: Operand, bits: u64, fail_: BlockId, node: NodeId)
    pub(parent) fn push(self: &mut Self, place: Place, value: Rvalue, node: NodeId)
    pub(parent) fn push_ahead(self: &mut Self, place: Place, value: Rvalue, node: NodeId)
    pub(parent) fn begin_storage(self: &mut Self, local: LocalId, node: NodeId)
    pub(parent) fn end_storage(self: &mut Self, local: LocalId, node: NodeId)
    pub(parent) fn deinit(self: &mut Self, place: Place, read_node: NodeId, node: NodeId)
    pub(parent) fn note_read(self: &mut Self, place: Place, node: NodeId)
    pub(parent) fn flag_local(self: &mut Self, ty: TyId) -> Place
    pub(parent) fn part(self: &mut Self, of: Place, step: Projection) -> Place
    pub(parent) fn finish(self: &mut Self, heap: Heap, param_count: usize, captured: Vec[Captured])
        -> (mir: Mir, reads: Vec[Read])
    fn settle_reads(self: &mut Self)
}
```

- Responsible for: blocks, statements, their nodes and their reads, and the interned lists they name.
- `statements.len() == nodes.len()`, and every pending read gets the point of the next assignment or block end: held by
  privacy, as the lists are written by this type alone. `push_ahead` is the one way to write an assignment that leaves
  the reads pending; it takes a `Lend` or a `LendConstant` alone, asserted.
- A block has its `End` once: asserted in `end`. `finish` leaves out what nothing reaches.
- `deinit` takes a place of `Field` and `VariantField` steps alone: asserted there.
- It holds no borrow, so its owner can keep it from one body to the next.

`mir/lower.hype`, what stays:

```
pub struct Lowerer {
    pub(parent) program: &mut Program,
    pub(parent) file: FileId,
    pub(parent) hir: &Hir,
    pub(parent) env: Run,
    pub(parent) builder: BodyBuilder,
    pub(parent) scopes: Scopes,
    pub(parent) binding_locals: Vec[Option[LocalId]],
    pub(parent) first_binding: usize,
    pub(parent) elsewhere: Vec[(binding: BindingId, place: Place)],
    pub(parent) captured: Vec[Captured],
    pub(parent) given: Vec[Given],
    pub(parent) implementations: Vec[Implementation],
    pub(parent) uncopied: Vec[LocalId],
    pub(parent) operand_stack: Vec[Operand],
    pub(parent) choices: Vec[(pat: PatId, side: PatId)],
    pub(parent) pat_bindings: Vec[BindingId],
    pub(parent) param_count: usize,
    pub(parent) branches: Branches,
    pub(parent) has_unchosen: bool,
}
```

- Responsible for: the walk over one `Hir`; what a binding, a scope or a pattern stands for while it goes on.
- `pub(parent)` is what a module below reads; the language gives a module below no private item of the one above
  (`docs/DESIGN.md:440`). `mir/` sees them too, and nothing there names `Lowerer`.
- `given` is a field once soundness's fix of soundness-12 has made it one. If that fix is not in, `given` and `push_given` move
  as they are.
- `Branches`, `Dest` with `Dest.place` stay in this file. `Root` goes to `mir/lowered.hype`, as the borrow check names it.

`mir/lower/scopes.hype`:

```
pub(parent) struct Scopes { live: Vec[LocalId], scopes: Vec[Scope], defers: Vec[ExprId], loops: Vec[Loop] }
@derive(Copy) pub(parent) struct Scope { live: usize, temps: usize, defers: usize, node: NodeId }
@derive(Copy) pub(parent) struct Loop { next: BlockId, exit: BlockId, live: usize, scopes: usize }
```

- Responsible for: which storage is live, and what ends at each way out.
- Each scope's marks lie inside the one around it: `close_scope` truncates to them.

#### Made bodies

`mir/start.hype` holds `StartOf`, `CaseArgs`, `of_start`, `of_async_start`, `of_tests` and `of_cases`, with the signatures of
today. They write by a `BodyBuilder`, so a block is named by the id `block()` gave it and no block by a sum.

#### Reading the operands of a statement

In `mir.hype`:

```
impl Mir      { pub fn each_operand(self: &Self, value: Rvalue, mut each: &mut fn(Operand)) }
impl Operand  { export fn place(self: Self) -> Option[Place] }
```

- `each_operand` gives the operands in the order they are written, and nothing for `Ref`, `Own`, `Discriminant` and
  `Len`, whose place each walk reads its own way. Its match has no `_`, so a new `Rvalue` does not compile until it is
  placed.

#### The check of a body

`check/pending.hype`, moved out of `check/body_tables.hype`:

```
/// What was put off until the types of the body are known, and the order it is asked in.
pub struct Pending {
    pub matched: Vec[Matched], pub inferred: Vec[Inferred], pub held: Vec[MarkedArg], pub asked: Vec[Asked],
    pub put_off: Vec[PutOff], pub obligations: Vec[Obligation], pub crossings: Vec[Crossing], pub hidings: Vec[Hiding],
}
pub(parent) fn settle(checker: &mut Checker)
@derive(Copy, Eq) pub enum Question {
    Allowed(value: Use), Moved(value: ExprId), Discarded, Returned(value: ExprId, into: ExprId),
    Converted(error: ExprId, into: ExprId),
    /// How the closure at a position of the body's is given its captures, once every `Moved` is settled.
    Env(closure: usize),
    /// Which `fn` the call or the place `into` takes of `closure`, once its `Env` is known.
    EnvUsed(closure: ExprId, into: ExprId, by: EnvUse),
}
@derive(Copy, Eq) pub enum EnvUse { Called, Given(fn_ty: FnTy, env: Env) }
```

- Responsible for: every judgement that waits, and the one order they are settled in.
- `Env` is asked after every `Moved` and before every `EnvUsed`: `settle` goes over `asked` once for each of the three.
- `settle` leaves every list empty: asserted at its end.

`hir.hype`:

```
pub struct HirTables { pub exprs: Table[Expr], pub tys: SideTable[Expr, TyId], pub nodes: SideTable[Expr, NodeId],
    pub lists: ListPool[Expr], pub bindings: Table[Binding], pub binding_tokens: Vec[TokenId], pub pats: Table[Pat],
    pub pat_tys: SideTable[Pat, TyId], pub pat_nodes: SideTable[Pat, NodeId], pub pat_lists: ListPool[Pat],
    pub closures: Vec[ClosureBody], pub captures: Vec[Captured] }
pub struct Hir { pub tables: HirTables, pub param_count: usize, pub root: ExprId }
```

- `BodyTables` holds one `HirTables` and gives it away whole, so a new table cannot be forgotten in `take_hir`.

`BodyTables` after both: `function`, `tables: HirTables`, `pending: Pending`, `infer`, `loop_variants`, `lendings`,
`turn_count`, `closure_defs`.

`check/fit.hype`:

```
/// Whether a comparison of two types states what is not known yet.
@derive(Copy, Eq) pub(parent) enum Unify { Bind, Ask }
pub(parent) fn unify(checker: &mut Checker, found: TyId, expected: TyId, mode: Unify, is_open: &mut bool) -> bool
pub(parent) fn could_be(checker: &mut Checker, found: TyId, expected: TyId) -> bool
pub(parent) fn never_where_unstated(checker: &mut Checker, var: TyId, at: Location)
```

- `Ask` binds no variable and puts nothing off: `bind_any`, the two `infer.bind` and `is_same_value` look at the mode.
- `could_be` is true for a `Never` or an error at the top, else what `unify` says with `Ask`.
- `Ask` leaves out what a `fn` says of its regions and its head, as today, and compares the `threads` of two `dyn`s, as
  the C compiler does.

`check/iteration.hype`: `fn through(…) -> Result[Through, Reported]`, so a way out with nothing told cannot be written.

`check/usefulness.hype`:

```
@derive(Copy, Eq) struct ChosenSide { side: PatId, around: Option[PatId] }
struct Alternative { flats: Vec[usize], sides: Vec[ChosenSide] }
```

- `around` is the side of the `|` that holds this one, whatever stands beside it: set by `expand` alone.

Files moved out of `check.hype`, unchanged: `check/expect.hype` (`Names`, `Expect`, `Change`, `Use`), `check/resolved.hype`
(`resolved`, `resolved_args`, `settled`), `check/matched.hype` (`check_matched`, `at_side`, `is_never_made`).

```
/// A type at the end of a body: with no variable, or the error that was told.
pub(parent) fn settled(checker: &mut Checker, ty: TyId) -> TyId
```

#### The borrow check

`borrowck/constraints.hype`, `borrowck/solved.hype` and what stays in `borrowck.hype`:

```
/// What a body is checked by. No phase changes it.
@derive(Copy) pub struct CheckedBody { pub program: &Program, pub body: Body, pub lowered: &Lowered, pub same: &SameRegions,
                                       destroying: &BitSet[Block], pub file: FileId }

/// The regions and loans of a body and what outlives what, while they are gathered.
pub(parent) struct Constraints {
    points: Points, pub(parent) regions: Regions, all: Vec[Outlives], loans: Table[Loan],
    pub(parent) lent: Vec[(param: usize, region: RegionId)], pub(parent) taken: Vec[(param: usize, region: RegionId)],
}
/// Reads the statements and calls of a body into its constraints.
struct Gatherer { of: CheckedBody, to: Constraints, derefs: Vec[(region: RegionId, mutability: Mutability)],
    groups: Vec[ArgRegions[RegionId]], variances: Vec[Variance], found: Vec[OfRegion[RegionId]], handed: Vec[usize],
    sources: Vec[ResultSource], written: Vec[RegionId] }

/// What every region holds. Nothing can be added to it.
pub(parent) struct Solved {
    pub(parent) points: Points, pub(parent) regions: Regions, pub(parent) values: RegionValues,
    pub(parent) loans: Table[Loan], loan_starts: Vec[usize], loan_ends: Vec[(element: Id[Element], loan: LoanId)],
    loan_at: Map[usize, LoanId], two_phase: Map[LocalId, LoanId],
    pub(parent) lent: Vec[(param: usize, region: RegionId)], pub(parent) taken: Vec[(param: usize, region: RegionId)],
    all: Vec[Outlives], by_short: Option[ByShort],
}
/// The constraints by the region that is outlived.
struct ByShort { starts: Vec[usize], longs: Vec[RegionId] }

pub struct Borrowck { pub of: CheckedBody, pub(parent) solved: Solved }

pub(parent) fn gather(of: CheckedBody, heap: Heap, room: Constraints) -> Constraints
impl Constraints {
    pub(parent) fn outlives(self: &mut Self, long: RegionId, short: RegionId, at: Point)
    pub(parent) fn solve(self: Self, of: CheckedBody, heap: Heap) -> Solved
}
impl Solved {
    pub(parent) fn sources(self: &mut Self, heap: Heap, to: &[RegionId], is_passed: &fn(LocalId) -> bool) -> BitSet[Region]
    pub(parent) fn into_room(self: Self) -> Constraints
}
```

- `solve` takes the constraints by value, so the assert `self.values is None` and the `panic` in `values()` have no
  reason left. `outlives`, `relate_one` and `relate` move from `Regions` to `Constraints`; `Regions` keeps the
  numbering and the lists of the places read, which later phases still add to.
- `by_short` is built at the first ask by a counting pass, with a sentinel at the end of `starts`, as
  `RegionValues.solve` does for `shorts`. This `Option` is a cache with one source, and no phase.
- `flow` returns the `EntryStates[Loan, Phase]` that `check_loans` takes, in place of the field `entry: Option[…]`.
- The list of a body's assumptions (soundness, soundness-9) is no part of `Constraints.all`, or the check would prove itself.

#### The room of a body

`check/body_room.hype`, new:

```
/// The buffers the lowering and the borrow check of a body fill, kept from one body to the next.
pub struct BodyRoom { builder: BodyBuilder, scopes: Scopes, constraints: Constraints }
```

- Owned by the `Checker`. A body takes it with `replace` and gives it back empty. A body checked in the middle of another
  has a `Checker` of its own (`Checker.check_body` makes one), so it has a room of its own.

#### The machine

```
pub struct Machine { program: &Program, memory: Memory, frames: Vec[Frame], calls_max: usize, fuel: u64,
                     panic_text: Vec[u8], result: Option[Pointer] }
/// The body a frame runs, and the slot of its first local.
@derive(Copy) struct Body { mir: &Mir, locals: usize }
@derive(Copy) enum Stop { Panic(kind: PanicKind), Undefined(value: Undefined), OutOfFuel }
@derive(Copy, Eq) pub enum Unkept { Undefined(value: Undefined), Reference, Held, Address }

impl Machine {
    pub fn new(program: &Program, calls_max: usize) -> Self
    pub fn call(self: &mut Self, entry: InstanceId) -> Outcome
    pub fn panic_text(self: &Self) -> &[u8]
    pub fn result(self: &Self, ty: TyId) -> Result[Returned, Unkept]
    fn spend(self: &mut Self, bytes: u64) -> Result[(), Stop]
    fn place(self: &Self, body: Body, place: Place) -> Result[Located, Undefined]
    fn held_pointer(self: &Self, body: Body, operand: Operand) -> Result[(ty: TyId, to: Pointer), Undefined]
    fn table_at(self: &Self, reference: Pointer, ty: TyId) -> Result[VTableId, Undefined]
}
```

- `fuel` is work and no count of statements: `spend(bytes)` takes `1 + bytes / 64`, asked before the bytes are touched.
- `Unkept.Address`: a number that is the address of a pointer, alone or inside the result.

`machine/memory.hype` and, new, `machine/stack.hype`:

```
@derive(Copy, Eq, Hash) enum Base { Data(value: LinkTarget), Stack(value: usize), Heap(value: AllocationId), Number }
impl Pointer { pub(parent) fn moved(self: Self, size: u64) -> Result[Pointer, Undefined]
               pub(parent) fn along(self: Self, count: u64, stride: u64) -> Result[Pointer, Undefined] }

pub(parent) struct Memory { program: &Program, stack: Stack, heap: Vec[Allocation], heap_free: Vec[AllocationId],
                            heap_bytes: u64, lives: u64, carried: Vec[Written], nowhere: Allocation }

/// The locals of the calls that run, one after another in two buffers.
pub(parent) struct Stack { bytes: Vec[u8], is_set: Vec[bool], slots: Vec[LocalSlot], live_count: usize, live_bytes: u64 }
struct LocalSlot { start: usize, size: usize, align: u64, life: u64, pointers: Vec[Written] }
comptime POINTERS_KEPT_MAX: usize = 16
```

- Responsible for: `Stack`, the bytes of locals and which slot each belongs to. `Memory`, every read, write and copy.
- `bytes.len() == is_set.len() <= BYTES_MAX`: `leave` truncates both to the start of the first slot it ends. So the stack
  keeps at most twice 8 MiB.
- A slot that ends gives its list of pointers back where it has room for more than `POINTERS_KEPT_MAX`.
- A place moves by `moved` and `along` alone: `offset` is private to `machine/memory.hype`. A sum or a product past 64
  bits is `Undefined.OutOfBounds`, and a step from a number `Undefined.NoPointer`.
- The program's data is not copied: a `Pointer` names a `LinkTarget`, and a read goes to `program.text` or
  `program.global`. It never ends, so its `life` is 0. `LinkTarget` derives `Hash` too.

`value/float.hype`, new:

```
/// `bits`, or where they are a NaN the one NaN the compiler gives of `ty`: positive and quiet.
export fn one_nan(ty: FloatType, bits: u64) -> u64            // 0x7e00, 0x7fc0_0000, 0x7ff8_0000_0000_0000
```

In C (`compiler/c/src/sema`): `one_nan(unsigned width, uint64_t bits)` in `float.c`; `uint64_t steps` of `interpret.c`
taken by `static bool spend(uint64_t *steps, uint64_t bytes)`; `ChosenSide { const Expr *side, *around; }` in `coverage.c`.

### 2.2 Ownership graph

```
Checker                                      one a run over many bodies; a new one for a body checked inside another
├─ owns names: Resolver ── borrows &mut Program (for the life of the checker)
├─ owns body: BodyTables                     one body; made anew by `end_body`
│  ├─ owns tables: HirTables ............... given to `Hir` by `take_hir`
│  │  └─ handles TyId, DefId, ValueId → the type and definition tables of Program
│  ├─ owns pending: Pending ................ handles ExprId, PatId → tables
│  └─ owns infer: InferTable
├─ owns walk: Walk, flow: Flow, same: SameRegions
└─ owns room: BodyRoom                       lent out by value for one body, given back empty
   ├─ owns builder: BodyBuilder
   ├─ owns scopes: Scopes
   └─ owns constraints: Constraints
```

```
Lowerer                                      one body or closure
├─ borrows program: &mut Program, hir: &Hir  (from the Checker, for the lowering)
├─ owns builder: BodyBuilder                 (from the room)
│  ├─ owns blocks, statements, nodes, reads, pending
│  ├─ owns locals: Table[Local] ............ handle LocalId
│  └─ owns projections, operands, cases .... handles in Place, OperandsId, CasesId
├─ owns scopes: Scopes ..................... handles LocalId → builder.locals, ExprId → hir
└─ owns binding_locals, elsewhere, captured, given, implementations, uncopied, operand_stack, choices, pat_bindings
gives Lowered { mir: Mir, reads, given, implementations, uncopied }        lists at their exact length
```

```
Borrowck                                     one body
├─ holds of: CheckedBody ── borrows &Program, &Lowered, &SameRegions, &BitSet[Block] (for the check)
└─ owns solved: Solved
   ├─ owns points, regions, values, loans .. handles RegionId, LoanId, Id[Element]
   ├─ owns all: Vec[Outlives], by_short: Option[ByShort]
   └─ `into_room` gives the buffers back to the room
Gatherer (ends in `solve`): owns to: Constraints and its scratch lists, holds of: CheckedBody
```

```
compute (check/comptime_value.hype)
├─ borrows &mut Program
└─ owns, in a block of its own, Machine ── borrows &Program (ends before the program is changed)
   ├─ owns memory: Memory ── borrows &Program
   │  ├─ owns stack: Stack { bytes, is_set, slots: Vec[LocalSlot { pointers }] }
   │  ├─ owns heap: Vec[Allocation { bytes, is_set, pointers }]     at most 1 GiB, HEAP_BYTES_MAX
   │  └─ handles Pointer → a slot, a block or a LinkTarget of the program
   ├─ owns frames: Vec[Frame] .............. at most calls_max; handle InstanceId → the instances of Program
   └─ owns panic_text: Vec[u8] ............. bounded by the fuel
```

Shared ownership: none, today and after. The area has no `Shared`, `Mutex`, `Atomic` and no raw pointer; what is shared is
an id or a borrow. No thread boundary: a body is checked by one thread, by decision (`compiler/hype/AGENTS.md`).

### 2.3 Call graph

```
Checker.function(def: DefId)                                                       check
├─ body(def, …) -> Result[(), Reported]                                            check         [fails: Reported]
│  ├─ body_head(def, …) -> Result[Signature, Reported]; body_params(…); body_block(…) -> ExprId
│  ├─ pending.settle(&mut Checker)                                                 check.pending
│  │  ├─ settle_literals → settle_put_off → settle_inferred → settle_put_off
│  │  ├─ settle_asked: every Moved, then every Env, then every EnvUsed and the rest
│  │  ├─ settled(ty) for each expression, binding and pattern                      check.resolved
│  │  ├─ settle_closures, settle_obligations, fill
│  │  ├─ matched.check_matched(&mut Checker)                                       check.matched
│  │  └─ settle_hidings, settle_crossings, note_bindings
│  └─ lower_body(…) -> Option[Mir]
│     ├─ take_hir(param_count, root) -> Hir
│     └─ lower_checked(…, room: BodyRoom) for each closure, then the function      check
│        ├─ Lowerer.run(program, hir, root, branches, builder, scopes) -> Lowered  mir.lower     [alloc: exact lists]
│        ├─ prepare(program, &Mir, def) -> Result[(), Reported]                    program.instances [fails: Reported]
│        ├─ Dataflow.run(heap, &Mir) → uses_after_moves, unclosed                  mir.dataflow  [alloc]
│        ├─ Borrowck.run(program, same, body, &Lowered, …, room: Constraints) -> Constraints      borrowck
│        └─ Elaborator.run(…) -> Mir                                               mir.elaborate
└─ records Done(Err(Reported())) where the body was left out for an error
```

```
Lowerer.run
├─ bindings.closure_params, bindings.declare
├─ lower(&mut Lowerer, heap, expr, dest: Dest)                                     mir.lower     one line an arm
│  ├─ operands.*, places.*, bounds.*                         -> Operand, Place
│  ├─ conditions.*, matches.*, patterns.*, asserts.*
│  ├─ calls.lower_call, calls.lower_call_fn, intrinsics.intrinsic
│  ├─ values.lower_struct, lower_own, lower_ref, lower_assign, lower_compound_assign, write_unit
│  ├─ scopes.open_scope … close_scope → lower_deferred → lower                     the ring
│  └─ BodyBuilder.push, push_ahead, end                                            mir.body_builder
└─ BodyBuilder.finish -> (mir: Mir, reads: Vec[Read])
```

```
Borrowck.run
├─ constraints.gather(of, heap, room) -> Constraints                               borrowck.constraints
│  └─ lend_params, constrain → lend, hide, call → relate_*
├─ Constraints.solve(of, heap) -> Solved            by value                       borrowck.solved
├─ signature.check_same, check_signature, check_taken                              borrowck.signature
├─ check_effects, check_withs → Solved.sources -> BitSet[Region]                   borrowck.effects, .withs
├─ loans.flow(…) -> EntryStates[Loan, Phase]                                       borrowck.loans
├─ loans.check_loans(…, &EntryStates, errors) → blame                              borrowck.loans, .blame
└─ Solved.into_room() -> Constraints
```

```
compute(program: &mut Program, instance, ty) -> Result[Comptime, Reported]         check.comptime_value [fails: Reported]
├─ reach_instances(…)                                                              [fails: Reported]
├─ { Machine.new(&*program, COMPTIME_CALLS_MAX)
│    ├─ call(entry) -> Outcome
│    │  └─ run_frame → assign(body, place, value) -> Result[(), Stop]              machine
│    │     ├─ spend(bytes)                                                         [fails: Stop.OutOfFuel]
│    │     ├─ place(body, place) → Pointer.moved, along                            [fails: Undefined]
│    │     └─ memory.copy, write, write_pointer                                    [fails: Undefined]
│    └─ result(ty) → Kept.new → reach                                              [fails: Unkept]
│  } gives struct Ended { outcome: Outcome, returned: Option[Result[Returned, Unkept]], panic_text: String }
└─ program.push_block, push_global, errors.push
```

No I/O in the area.

### 2.4 Module layout

The language puts a type's methods in the module that declares it (`docs/DESIGN.md:669`). So what leaves `Lowerer` is a
free function over `&mut Lowerer`, as `check/` has them over `&mut Checker`.

| File | Holds |
|---|---|
| `mir/lowered.hype` | types `Lowered`, `Root`, `Read`, `Given`, `GivenAs`, `Implementation`; `read`, `find_read`, `moves_out_of_destroyed`, `moved_out` |
| `mir/body_builder.hype` | types `BodyBuilder`, `Draft` (today `Pending`), `End`; `ended`, `settle_reads`, `push`, `block`, `end`, `enter`, `leave`, `note_read`, `flag_local`, `switch_to`, `deinit`, `part`, `finish`; new `new`, `push_ahead`, `begin_storage`, `end_storage` |
| `mir/lower.hype` | types `Lowerer`, `Branches`, `Dest`; `Dest.place`, `run`, `lower`, `lower_loop_body`, `place_of`, `stop_after_never`, `ty`, `lent_ty`, `lend_to`; new from arms of `lower`: `lower_block`, `lower_if`, `lower_while`, `lower_jump` |
| `mir/lower/scopes.hype` | types `Scopes`, `Scope`, `Loop`; `temp`, `begin`, `forget`, `end_local`, `drop_local`, `drop_place`, `end_above`, `end_run`, `leave_scopes`, `lower_deferred`, `open_scope`, `start_statement`, `innermost`, `close_scope`, `exit`, `end_params` |
| `mir/lower/bindings.hype` | `closure_params`, `binding_place`, `local`, `span`, `is_named`, `known_after`, `known_after_let`, `declare`, `declare_bindings`, `given`, `push_given` |
| `mir/lower/operands.hype` | `read` (of `Lowerer`), `is_closure_written`, `named_data`, `data`, `read_named`, `is_read`, `is_written_once`, `is_of_copied_name`, `is_of_data`, `data_named`, `is_path`, `operand`, `operand_in_temp`, `is_inert`, `local_of`, `is_of_other`, `is_behind_loan`, `push_operands`, `push_values`, `operand_pair` |
| `mir/lower/places.hype` | `place` (of `Lowerer`), `place_named`, `position` |
| `mir/lower/bounds.hype` | `range_of`, `after`, `check_range`, `len_of`, `usize_local`, `usize_const`, `check_step`, `is_text`, `check_edge`, `check_again`, `interned`, `check` |
| `mir/lower/conditions.hype` | `condition`, `tests_pattern`, `lower_condition`, `lower_logic` |
| `mir/lower/asserts.hype` | types `Comparison`, `Compared`; `lower_assert`, `comparison`, `shown_side`, `lent_copy`, `panic_place`, `panic` |
| `mir/lower/calls.hype` | `call_item`; new from arms of `lower`: `lower_call`, `lower_call_fn` |
| `mir/lower/intrinsics.hype` | `intrinsic`, `in_place`, `behind`, `behind_first`, `target`, `ty_arg` |
| `mir/lower/values.hype` | `lower_struct`, `init`, `unsized_as`, `lower_box_unsized`; new from arms of `lower`: `lower_own`, `lower_ref`, `lower_assign`, `lower_compound_assign` |
| `mir/lower/matches.hype` | types `Taking`, `Subject`, `Binds`, `Held`; `lower_let`, `scrutinee`, `subjects`, `hold`, `release`, `lower_match`, `lower_chosen`, `lower_in_braces`, `lower_guard`, `is_lent`, `lower_cases` |
| `mir/lower/patterns.hype` | `cases_of_all`, `cases_of`, `choose_all`, `choose`, `chosen`, `bindings_of`, `field_place`, `test`, `text_equals`, `lend`, `bind`, `end_taken` |
| `mir/start.hype` | `StartOf`, `CaseArgs`, `of_start`, `of_async_start`, `of_tests`, `of_cases` and their helpers `given_cases`, `heap_ty`, `mut_ref`, `status_of`, `lang_call`, `generic_lang_call` |
| `mir/operators.hype` | `Operators`, `of_operator`, `of_drop` |
| `mir/dump.hype` | `dump(mir: &Mir, program: &Program, out: &mut String)` and its helpers, with the test of the format |
| `check/pending.hype`, `expect.hype`, `resolved.hype`, `matched.hype`, `body_room.hype` | as in 2.1 |
| `borrowck.hype` | `Borrowck`, `CheckedBody`, `Body`, `run` |
| `borrowck/constraints.hype` | `Constraints`, `Gatherer`, `gather`, `lend_params`, `constrain`, `lend`, `hide`, `call`, the `relate_*`, `join` of regions |
| `borrowck/solved.hype` | `Solved`, `ByShort`, `solve`, `order_loans`, `end_loans`, `sources` |
| `borrowck/signature.hype` | `check_same`, `check_narrow`, `check_signature`, `check_taken`, `not_constant`, `outlives_owner`, `know_source`, `kept_by`, `result_rule`, `may_hold_taken` |
| `borrowck/loans.hype` | `Loan`, `Use`, `Depth`, `UseKind`, `Phase`, `flow`, `pass`, `kill`, `overwrites`, `conflicts`, `is_destroyed_through`, `forbidding`, `forbids`, `check_loans` |
| `borrowck/blame.hype` | `Holder`, `blame`, `holder`, `holder_name`, `ended_while_lent`, `node_of_use`, `lent`, `end_location` |
| `machine/stack.hype` | `Stack`, `LocalSlot` and the tests of a slot's life |

```
check ──► mir.lower ──► mir.body_builder ──► mir.lowered ──► mir
  │         └─► mir.lower.{scopes, bindings, operands, places, bounds, conditions, asserts, calls,
  │                         intrinsics, values, matches, patterns}      one recursion with mir.lower
  ├──► mir.dataflow ──► mir.lowered, mir.move_paths, mir.entry_states
  ├──► borrowck ──► borrowck.{constraints ► solved ► regions, signature, effects, withs, loans ► blame} ──► mir.lowered
  └──► check.comptime_value ──► machine ──► machine.{kept, memory ► stack} ──► program, value
program.entry ──► mir.start ──► mir.body_builder
```

- `mir.dataflow` and `borrowck` no longer import `mir.lower`.
- The modules of `mir/lower/` use each other and `mir.lower` in a ring, as an expression holds any other. This is the ring
  that `compiler/hype/AGENTS.md` records for `sema`; the leaves above it are outside.

### 2.5 Decisions

- **Free functions over one state, and types only where they own fields.** The parts of the lowering that own nothing are
  files; `BodyBuilder` and `Scopes` are types, as they own lists nobody else writes. rustc parts its own the same way:
  `cfg.rs`, `scope.rs`, `matches/` and `expr/` under
  [`rustc_mir_build/src/builder`](https://github.com/rust-lang/rust/tree/master/compiler/rustc_mir_build/src/builder).
  Refused: files alone, by which "each statement settles its reads" stays a habit; a type for each file, which would
  need all of `Lowerer` by reference.
- **One cut in the borrow check, at the solving.** What is gathered and what is solved are two types, as rustc's
  `RegionInferenceContext` is made from the constraints
  ([RFC 2094](https://rust-lang.github.io/rfcs/2094-nll.html)). Refused: a type for each of five phases, more than the
  one rule needs (own reasoning).
- **One walk with a mode for comparing types.** The C compiler has it (`compiler/c/src/sema/inference.c:342`). Refused:
  the three missing arms in `could_be`, which drift again.
- **A closure's env is asked again at the end of the body.** This keeps the recorded rule that no answer rests on a type
  not known yet (`compiler/hype/sema/AGENTS.md:36`). Refused: an error at the capture that asks for the type
  before it, which refuses programs taken today.
- **A `()` is written like any value.** The rule "a `let` leaves its local with a value" then has no exception. Refused:
  `StorageLive` that gives a `()` its value in the dataflow, a rule about a type where types are not known; and `mover`
  answering `None`, which would hide a local that was never written.
- **Fuel pays for bytes.** 64 bytes a unit is the width of a cache line (own reasoning); the Ethereum machine charges its
  copies [by the word](https://ethereum.org/en/developers/docs/evm/opcodes/) for the same end. Refused: a clock, by which
  a build would differ from one machine to the next.
- **The stack is two buffers, and the pointers stay with each local.** Refused: one sorted list of pointers for the whole
  stack, where a write through a `&mut` to an outer local shifts the list of every call inside it; and a mark for each byte
  with the pointer in the 8 bytes, as the C compiler has, which needs block, life and offset in 64 bits and is a design of
  its own.
- **The program's data is named and not held.** `LinkTarget` is the identity it has already, and it never ends, so it
  needs no table in the machine (own reasoning). Refused: a table of data with a life each.
- **A room is given and taken back by value.** `BodyBuilder`, `Scopes` and `Constraints` hold no borrow, so they can
  outlive a body. Refused: a stack of rooms on `Program`; a nested body has a `Checker` of its own.
- **A NaN made at compile time is the positive quiet one of its type, on every host**: `0x7e00`, `0x7fc0_0000`, `0x7ff8_0000_0000_0000`, with the payload of WebAssembly's [canonical NaN](https://webassembly.github.io/spec/core/syntax/values.html#floating-point). Today one source and one target give two executables, against `docs/DESIGN.md:1057`. Refused: the NaN of the target's processor, a table that also has to have the payload rules of two operands; an error, by which `f64.NAN` could not be written. Cost: the same expression may give another NaN as the program runs.
- **A returned value that fits after a coercion is wrapped too**: `fn view(b: &Array[u8, 4]) -> Option[&[u8]] { b }`, and a `Box` of a `Circle` where a `Result[Box[dyn Shape], Error]` is returned. Each rule of `docs/DESIGN.md` holds alone, and nothing says why both at once do not. The languages that wrap by themselves take both: Swift, [Kotlin](https://kotlinlang.org/docs/null-safety.html), whose `T` is a `T?`, and [C#](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/builtin-types/nullable-value-types#conversion-from-a-nullable-value-type-to-an-underlying-type). Refused: an error that names the `let`, as Rust has in effect, which wraps nothing by itself. No program changes its meaning.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

Order against the area `soundness`:

- **Before** soundness-4: sema-bodies-2, whose first item puts `.Slice` into `is_read`, as a slice is held only then.
- **After** soundness-3, -4, -7 and -12: sema-bodies-15 (the split of `mir/lower.hype`). All change `mir/lower.hype`, and
  a moved file makes each fix hard to read.
- **After** soundness-2, -4, -5, -9 and -10: sema-bodies-18 and -19 (the borrow check). What a signature states is
  `state_contract` in `borrowck/contract.hype`, which soundness-9 makes and which stays there.
- The rest has no order against it.

#### sema-bodies-1. `Never` and `extern fn` leave a type variable behind
Files: `check/construct.hype`, `check/closure.hype`, `check/fit.hype`, `check.hype`, `compiler/c/src/sema/array.c`, `check.c`, `tests/check/never.hype`, `tests/check/called_by_c.hype`, `tests/run/`
Needs: nothing      Waits for the owner: nothing

- [ ] `check/construct.hype:115`: an array whose every value is `Never` keeps the fresh variable of its element, and a build panics with "a type of a checked body has its layout". Target: after the values, `never_where_unstated(checker, elem, at)` binds a variable of the kind `Any` that is still free to `Never` where every value's type is `Never`; `check/closure.hype:195-200` calls the same function. In C, `[panic("later"), 1_u8]` is refused: `array_literal` (`compiler/c/src/sema/array.c:73-76`) takes the first value's type, and is to take the first that is not `Never`, as the `if` does at `check.c:2435`.
      Test: `tests/check/never.hype`, `let views = [n, n]` with the type `Array[Never, 2]`, `let later = [panic("later")]` with `Array[Never, 1]`, `let mixed = [n, 1_u8]` with `Array[u8, 2]`. A case `tests/run/never_values.hype` that builds `fn main() { if false { let a = [panic("later")] } }` and gives the status 0.
- [ ] `check.hype:1072`: `resolved` returns an `extern fn` as it is, so `Some(same(of_u8))` stays `Option[extern fn(*?0) -> i32]` and a build panics. Target: an arm `.ExternFn` that resolves the parameters and the result, or gives the error where one is it; the loop over a list is `resolved_list(checker, tys: TysId) -> Result[TysId, Reported]`, which the arm `.Fn` uses too.
      Test: in `tests/check/called_by_c.hype`, `fn same[T](f: extern fn(*T) -> i32) -> extern fn(*T) -> i32 { f }` and `let kept = Some(same(of_u8))`, whose type is `Option[extern fn(*u8) -> i32]`; the same two lines in a case of `tests/run/` that is built. `bootstrap-c` has to print the same type.
- [ ] `check/construct.hype:189`: a tuple's field that is given a `Never` takes the type `Never`, so `let t: (a: i32, b: i32) = (a: not_implemented(), b: 1)` is a mismatch. Target: the field takes the stated type where the value's type is `Never` and a type is stated. C refuses it in the same words: `check.c:135` takes `hint->type` where `item->type.kind == NEVER` too.
      Test: that line in `tests/check/never.hype`, with the type `(a: i32, b: i32)`, and `(a: n, b: 1_u8)` with no type stated, which stays `(a: Never, b: u8)`.
- [ ] `tests/check/never.hype:46`: the case has a `Never` in some of the forms that take a value and not in all. Target: one function `everywhere(n: Never)` with it as a field of a struct, a variant and a tuple, a value of an array with and without a stated type, an argument, an operand, an `else`, a `catch` and a closure's result.
      Test: the `.hir` of that function.

#### sema-bodies-2. The lowering panics on right programs
Files: `mir/lower.hype`, `compiler/c/src/sema/lower.c`, `tests/mir/`, `tests/run/`, `tests/check/`
Needs: nothing      Waits for the owner: nothing

- [ ] `mir/lower.hype:837`: `is_read` has no `.Slice`, so `text[..2] is "0x"` is taken apart, and `MovePaths.new` panics on the `Deinit` of a range. Target: `.Slice(..)` joins the first arm of `is_read`, and `deinit` (`:2603`) asserts that its place has steps `Field` and `VariantField` alone. C has it right (`arms.c:28-37`).
      Test: `tests/run/match_texts.hype`: `fn is_hex(text: &Str) -> bool { text[..2] is "0x" }` gives `true` for `"0x1f"` and `false` for `"1f00"`; `match text[0..2] { "ab" => 1, _ => 0 }` gives 1 for `"abc"`. `tests/mir/text_patterns.hype`: the function `is_hex`, with no `Deinit`.
- [ ] `mir/lower.hype:935`: a `()` that is a literal, a block without a tail, an assignment, a `.drop()`, a loop or an `if` without `else` is written nowhere, and a call's `()` is. Where the two meet, ending it panics in `mover` (`mir/dataflow.hype:345`). Target: each of those arms ends by `write_unit(dest, node)`, which pushes the unit constant where `dest` is a place other than `RESULT`. C stops at none of these, and writes the same statement, as both are held to one `.mir`: in `into`, the arms `LITERAL` (`compiler/c/src/sema/lower.c:805`), `BLOCK`, `BINARY`, `DROP`, `IF` and the loops, where `dest` is neither `SIZE_MAX` nor 0.
      Test: `tests/run/`: `fn f() { }`, `fn g(c: bool) { let u = if c { f() } else { }  u.drop() }`, called with `true` and with `false`, and `match (if c { f() } else { }) { _ => { } }`; status 0. `tests/mir/branches.hype`: `g`, with one write of `u` on each way. A golden that changes is one where a `()` goes to a local.
- [ ] `mir/lower.hype:1285-1289`: the `else` of an `.If` does not end its temporaries on its own way, so `i32.checked_from(n).drop()` has a `StorageDead` with no `StorageLive`. Target: `self.exit(mark, node)` after `self.lower(heap, otherwise, dest)`, as after `then`. C forgets the temporary with no `StorageDead` at all: `branch` (`lower.c:348-354`) calls `unwind(b, mark)` after the `else` too.
      Test: that statement in `tests/mir/branches.hype`: the `StorageDead` of the temporary stands in the `else` block and not after the join.
- [ ] `mir/lower.hype:799-804`: `data` pushes a `Lend`, and `push` gives it the reads still waiting for the call. So `take(x, ORIGIN)` with `x` moved underlines the whole call. Target: `data` writes its statement and its node without `settle_reads`; after sema-bodies-15 this is `BodyBuilder.push_ahead`.
      Test: `tests/check/err_moves.hype`: `take(x, ORIGIN)` after `x.move()`, with `ORIGIN` a `Copy` struct constant; the error's place is `x`, as for `take(x, 1)`.

#### sema-bodies-3. A `for` over a range nobody typed yet panics
Files: `check/iteration.hype`, `compiler/c/src/sema/iteration.c`, `tests/check/err_later_types.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `check/iteration.hype:203`: `through` answers `None` for every variable, and `None` means "told". For the bound of `a..a` with `a` of an unknown type nothing is told, and `assert_reported` stops the compiler. Target: `.Infer(InferVar(kind: .Any, ..))` goes to `not_known(checker, bound, iterable)`; `through` returns `Result[Through, Reported]`, made by `not_known` and by `names.error`. C tells the error of another mistake there, "`for` takes a range of integers, …, and this is `Range[_]`": `for_loop` (`iteration.c:200`) asks `known_for(c, bound, LI_NONE, source)` for the bound of a range too, which gives the text of `not_known`.
      Test: `tests/check/err_later_types.hype`: `mut v = Vec.new(heap)`, `let a = v.pop() else { return }`, `for i in a..a { }`, `v.push(1_i32)`: one error, at `a..a`: "nothing before this states its type: write it where the value is made".

#### sema-bodies-4. The machine panics on what `unsafe` code did, and keeps an address as 0
Files: `machine.hype`, `machine/memory.hype`, `machine/kept.hype`, `program/error/comptime_error.hype`, `check/comptime_value.hype`, `compiler/c/src/sema/constants.c`, `tests/check/`
Needs: nothing      Waits for the owner: nothing

- [ ] `machine/memory.hype:91`: `Pointer.moved` is an unchecked sum, and fifteen places of `machine.hype` (`:493`, `:498`, `:505`, `:530`, `:540`, `:725`, `:776`, `:835`, `:969`, `:984`, `:996`, `:1038`, `:1130`, `:1259`, `:1288`) add to `offset` themselves. A place behind a number near 2^64 panics the compiler, and so does `slice.from_parts(p, 1 << 62)[1 << 61]`. Target: `Pointer.moved(size) -> Result[Pointer, Undefined]` and `along(count, stride)`: `NoPointer` for a step of more than 0 bytes from a number, as `Memory.moved` (`:531`) has it, and `OutOfBounds` past 64 bits; every `offset +=` goes through one of them, and `offset` becomes private.
      Test: `tests/check/err_comptime_undefined.hype`, new: `(*p).b` with `p` made of the number `0xffff_ffff_ffff_fff8` as a `*mut Pair` of two `u64`; the slice above; `match *p` of an enum behind the same number. The first and the third are "bytes that hold no pointer are used as one", the second "a value is read or written past its end, or a pointer moved past it". C gives these already (`storage.c:346`, `operands.c:57`).
- [ ] `machine.hype:561`: `table` makes a `VTableId` of any word and `program.tables[..]` indexes with it. Target: `table_at(reference, ty)` gives `Undefined.Invalid` where the number is none of the program's tables or the table is of another trait than `ty`'s; `measured` takes the `VTableId` that `table_at` gave.
      Test: in the same case, a `&dyn Shape` read through a pointer to `(at: *i32, table: usize)` with `table: 999`, and one with the table of another trait: "a value is read that its type does not have", as C says (`interpret.c:407-426`).
- [ ] `machine/kept.hype:181`: a number inside the result is kept with no look at its bytes. `[p.address()]` becomes 0, quietly, and so does a byte that was never written. In C the raw cells are kept, another wrong number (`compiler/c/src/sema/constants.c:224-254` has no arm for one). Target: `reach` has an arm for each scalar that asks `memory.bytes(at, count * size)`; `PointerRead` is `Unkept.Address`, `Unset` stays `Unkept.Undefined`. A result that is one such number alone gives `Address` too, in place of `Reference` (`machine.hype:796`). In C, `retain_item` gets the arm: `check_bytes` gives `NOT_SET`, and a byte of a pointer sets `keep->reason`. The error is one text in both: "`X` holds the address of a pointer, which is known as the program runs".
      Test: `tests/check/err_comptime_heap.hype`: `comptime AT = fn(heap: Heap) -> Array[usize, 1] { let x = 5_i32  let p: *i32 = &x  [p.address()] }` is that error; a struct of two `u8` read out of `heap.alloc(2, 1)` with one written is "a byte that was never written is read".
- [ ] `value/undefined.hype:7`: of thirteen ways a run is undefined the cases of `tests/check` reach two. Target: `tests/check/err_comptime_undefined.hype` gets one `comptime` value for each variant, taken from `tests/interpret/undefined_*.hype` and `relocked.hype`. The thirteen texts are the same in C (`storage.c:29-48`).
      Test: thirteen errors, one a variant: `OutOfBounds`, `Dead`, `ReadOnly`, `Unset`, `Misaligned`, `NoPointer`, `PointerRead`, `Invalid`, `FreeMismatch`, `Apart`, `Overlap`, `Relocked`, `NotLocked`. The comparison with generated code is backend-10's, in the area `backend`.

#### sema-bodies-5. One walk says whether two types could be one
Files: `check/fit.hype`, `check/fallible.hype`, `check/construct.hype`, `check/closure.hype`, `check/traits.hype`, `tests/check/errors.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `check/fallible.hype:202-238`: `could_be` is a second walk beside `unify`. It has no arm for `*T`, `fn` and `extern fn`, and takes a `Never` at any depth. So `fn part(p: *u8) -> Option[*i32] { p.cast() }` and `fn outer(r: Result[Never, bool]) -> Result[Result[Never, bool], bool] { r.move() }` are refused, and C takes both. Target: `unify` takes `mode: Unify`, and `could_be` moves to `check/fit.hype` as section 2.1 has it. `args_could_be`, `is_inferred` and the second `stands_for` go.
      Test: `tests/check/errors.hype`: the two functions, and `fn held[T]() -> Option[&fn(i32) -> i32] { none_of() }` with `fn none_of[T]() -> &fn(T) -> T`; each `.hir` has one `Some` or `Ok` around the value. `tests/check/err_errors.hype`: a `*i32` returned where `Option[*u8]` is stated still names `Option[*u8]`.

#### sema-bodies-6. A side of `|` beside another is told of
Files: `check/usefulness.hype`, `compiler/c/src/sema/coverage.c`, `tests/check/err_matches.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `check/usefulness.hype:512-552`: which side is around another is read as "the one before in the list", but `expand_all` puts sides that stand beside each other in one list too. Target: `Alternative.sides: Vec[ChosenSide]`; `expand` sets `around` on the entries of its own case that have none; `unreached_sides` asks for a useful case with `around`, or for the arm where it is `None`. In C, `last_side` (`coverage.c:300`) keeps one side a case, so it accepts a side that nothing reaches: a case keeps every side with its `around`. The C half is c-11, whose own target would carry this defect over; this one stands in its place.
      Test: `tests/check/err_matches.hype`, after an arm `P(x: 1, ..)`: `P(x: 1 | 2, y: 3 | 3)` tells of `1` and of the second `3`; `P(x: 1 | 2, y: 3 | 4)` tells of `1` alone.

#### sema-bodies-7. What the refactorings of an editor think of a value
Files: `code.hype`, `compiler/hype/ide/src/refactoring_tests.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `code.hype:384-385`: a moved binding counts as the same value whenever it is evaluated. "Put the value where it is read" then moves `x.move()` past `x = 5` and changes the result with no word. Target: delete the arm; the general rule asks whether the binding is `mut`. Fix it with front-4 (area `front`), another hole of the same refactoring.
      Test: `ide/src/refactoring_tests.hype:518`, among `others`: `fn f() -> u8 { mut x = 1_u8  let ‹a› = x.move()  x = 5  seen(a) }` is not offered. `let ‹part› = p.move()` of a parameter stays offered.
- [ ] `code.hype:473`: `is_constant` counts `-value` as data, and `constant_data` does not: a literal `-5` is folded before. Target: delete `.Unary(op: .Neg, ..)` from the arm, and have the doc comment name `constant_data` as the rule it is a part of.
      Test: in the same file, "take out" on `&-(5_i32)` is not offered.

#### sema-bodies-8. A comptime run pays for what it moves
Files: `machine.hype`, `machine/memory.hype`, `program.hype`, `compiler/c/src/sema/interpret.c`, `machine/tests.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `machine.hype:279-282`, `:306-309`: a statement costs 1 whatever it writes, so 100,000,000 steps may be hours. Target: `spend(bytes)` before the frame of a call, `Repeat`, a copy of more than a word, `heap_alloc`, `StorageDead`, `CopyBytes` and `PanicText`; `Stop.OutOfFuel` ends the run. C charges the same places by the same formula (`interpret.c:236`, `:532-536`), so both stop at the same programs. The doc of `Limits.fuel` (`program.hype:346`) says that the unit is work.
      Test: `machine/tests.hype`: a `main` that fills an `Array[u8, 6_400]` is `OutOfFuel` with a fuel of 100, as its frame alone costs 101, and returns with 10,000. No shared case: a run to the end of the fuel takes over a second. `Limits` has no switch in C, so its formula is held by reading.
- [ ] `machine/memory.hype:139-150`: a copy inside one allocation goes a byte a turn. Target: both buffers go through `core.slice.copy_within` (`library/core/src/slice.hype:134`), and `Allocation.copy_within` goes.
      Test: the tests of `machine/memory.hype` that copy over a shared range stay as they are and pass.

#### sema-bodies-9. The stack of the machine is two buffers
Files: `machine/stack.hype` (new), `machine/memory.hype`, `compiler/hype/sema/AGENTS.md`
Needs: sema-bodies-4, sema-bodies-8      Waits for the owner: nothing

- [ ] `machine/memory.hype:34-37`, `:316-345`: a slot keeps the largest local that was ever at its place, and nothing counts it. A local of 4,000,000 bytes reached at many depths took 773 MiB; the C compiler takes 17. Target: `Stack` and `LocalSlot` as in section 2.1. `enter` appends one run for the call, `leave` truncates, `renew` clears a range and gives the slot a new life. A copy between two locals is a copy inside one buffer, so `copy_between` serves the heap alone. The decision "Each allocation is its own buffer" (`compiler/hype/sema/AGENTS.md:139`) changes with it: each local is bounded by its slot, and each block of the heap has a buffer; a use past an end is found as before.
      Test: `machine/stack.hype`: a local of 4,000,000 bytes begun after 0, 1 and 2 others of 8 bytes: `bytes.len()` is 4,000,000, 4,000,008 and 4,000,016, and 0 after each `leave`. The peak of the program above is measured before and after. The tests of lives and bounds in `machine/memory.hype` hold for two locals side by side: a read of 1 byte past the first is `OutOfBounds`, and not the first byte of the second.
- [ ] `machine/memory.hype:578-596`, `:728-740`: `write_pointer` takes the old pointer out by `write` and puts the new one in, so the list moves twice. Target: `put(at, size, bits)` writes the bytes, and `write` and `write_pointer` each call `replace_pointers` once.
      Test: `stand_at(d, &[0, 8, 24, 32])` and the rest of that test stay as they are.

#### sema-bodies-10. One NaN for every host
Files: `value/float.hype` (new), `value/bin_op.hype`, `value/un_op.hype`, `value/conversion.hype`, `compiler/c/src/sema/float.c`, `docs/DESIGN.md`
Needs: nothing      Waits for the owner: nothing

- [ ] `value/bin_op.hype:130`, `value/un_op.hype:43`, `value/conversion.hype:106`: a NaN takes the bits of the host. Target: `one_nan` after `+ - * /`, `sqrt`, `floor`, `ceil`, `trunc`, `mul_add` and a change of width; not after `-`, which turns a bit. `exact` returns `bits` where `from == to`. C: `float_op`, `float_method` and `convert_float` (`float.c:54`, `:66`, `:102`) do the same. `ir/src/simplify.hype:174` goes on leaving a NaN to the program. `docs/DESIGN.md:806` gains half a sentence.
      Test: `value/float.hype`, a table: `0.0 / 0.0`, `sqrt(-1.0)` and a NaN with a payload plus 1 give `0x7e00`, `0x7fc0_0000` and `0x7ff8_0000_0000_0000` by type; the negation of the `f64` one is `0xfff8_0000_0000_0000`; `f32.from` of the signaling `0x7f80_0001` is `0x7f80_0001`. `tests/run/`: `comptime BITS = f64_bits(0.0_f64 / 0.0)` prints `9221120237041090560`. That two hosts gave two executables is by reading; the unit table shows it on one.

#### sema-bodies-11. A returned value is held to what the `Option` holds
Files: `check/fit.hype`, `check/fallible.hype`, `compiler/c/src/sema/check.c`, `fallible.c`, `docs/DESIGN.md`, `tests/check/errors.hype`
Needs: sema-bodies-5      Waits for the owner: nothing

- [ ] `check/fit.hype:309-343`: `held_to` asks `wrapped` and then tries each coercion against the whole `Option`. Target: for `Expect.Returned(result)` the place is chosen first: `could_be(found, result)` holds the value to `result`, anything else is held by `Expect.Ty(fallible.value)` and wrapped. `given` reads the same place, by the rule of `operand_hint`. The error of a value that fits neither names the whole result. C: `check_as` and `returned` take the same order.
      Test: `tests/check/errors.hype`: the three functions of the question, each with one `Some` or `Ok` around an `Unsize`, an `Unsize` and an `Unmark`. `tests/check/err_errors.err`: "expected `Option[i32]`, found `bool`" stays.

#### sema-bodies-12. No type at the end of a body holds a variable
Files: `check.hype`, `check/fit.hype`, `program/subst.hype`, `check/infer.hype`
Needs: sema-bodies-1, sema-bodies-3      Waits for the owner: nothing

- [ ] `check.hype:577`: the assert looks at the outermost kind, so `Array[?0]` passes. Target: `settled(checker, ty)`: where the type still holds a variable, the program has an error, which is asserted, and the type is the error; else the type. Every type written back goes through it.
      Test: every case of `tests/check` and the repository's packages pass with it. Beside it, a `test` in `check/resolved.hype`: a free variable inside an `Array` with an error told gives the error type.
- [ ] `check.hype:1072`, `program/subst.hype`: both walks end in `_ => ty`, which is how `extern fn` was forgotten. Target: each names every kind and has no `_`. `holds_var` (`check/fit.hype:727-775`) asks `Types.any_part` in place of its own walk.
      Test: none new; a kind added to `TyKind` does not compile until it is placed.
- [ ] `check/infer.hype:20`: the one part of the checker that needs no program has no test. Target: tests in the file.
      Test: `?0 -> ?1 -> ?2 -> i32` resolves to `i32`, and each of the three is then bound to `i32`; a chain of values that ends in an error gives `Err`; a free variable resolves to itself.

#### sema-bodies-13. What is put off has one file
Files: `check/pending.hype` (new), `check/body_tables.hype`, `check.hype`, `check/fit.hype`
Needs: sema-bodies-12      Waits for the owner: nothing

A move with no change in behaviour, right before sema-bodies-14.

- [ ] `check/body_tables.hype:37-57`, `check.hype:563-618`: eight lists wait for the end of the body, and their order stands in `settle_body` among other work. Target: `Pending` with `settle`, which holds the order of today, and the types `Matched`, `Inferred`, `Asked`, `PutOff`, `Question`, `Obligation`, `Crossing` and `Hiding`.
      Test: every `.hir`, `.err` and `.mir` is as it was, byte for byte.
- [ ] `check/walk.hype:80`: `is_empty` leaves out `called`. Target: it asks `called is None` too. `condition` stays out: it belongs to a checker made for one value and is never cleared.
      Test: the assert on `Walk.is_empty` over all cases.

#### sema-bodies-14. How a closure is given its captures is asked at the end
Files: `check/closure.hype`, `check/pending.hype`, `check/fit.hype`, `tests/check/closure_values.hype`, `err_closure_values.hype`
Needs: sema-bodies-13      Waits for the owner: nothing

- [ ] `check/closure.hype:253-273`: `env_found` reads an `Expr.Move` that `settle_asked` may take back. `let x = v.pop()`, `let g = move || x`, `g()`, `g()`, `v.push(1_i32)` is refused as a use after a move, and is taken with the `push` first. Target: where a move of a capture is still asked, the closure's `env` is provisional and `Question.Env(closure)` waits. Its uses push an expression `into` and ask `Question.EnvUsed`: `closure_called` (`:954`) and `closure_as` (`:851`), which tells `ClosureLentChanges` and `ClosureLentOnce`. `settle` writes the final `Ref` or `Own` into `into`, as `Returned` does.
      Test: `tests/check/closure_values.hype`: the five lines with `g().drop()` twice, in both orders of `v.push`, with the same `Expr` for each call. `tests/check/err_closure_values.hype`: the same with `v.push` of a `Box`, which is not copied: the second call is a use after a move.

#### sema-bodies-15. `mir/lower.hype` is split around `BodyBuilder`
Files: `mir/lower.hype`, `mir/lowered.hype`, `mir/body_builder.hype`, `mir/lower/*.hype` (new), `mir/dataflow.hype`, `borrowck.hype`, `borrowck/effects.hype`, `check.hype`
Needs: sema-bodies-2, soundness-3, soundness-4, soundness-7, soundness-12, which change the same file      Waits for the owner: nothing

No change in behaviour: every file of `tests/mir/` and the bytes of the built compiler are as before. Each item is a
commit that builds.

- [ ] `mir/lower.hype:47-166`: what a body becomes is declared in the file that makes it, so the dataflow and the borrow check import the lowering. Target: `mir/lowered.hype`, with `Root`.
      Test: `tests/mir`, `tests/check`.
- [ ] `mir/lower.hype:182-246`: twelve of the 32 fields are the blocks being written, and four places push a statement without `push` (`:580`, `:588`, `:599`, `:2245`). Target: `BodyBuilder` with its private lists, `begin_storage` and `end_storage`; `Pending` is named `Draft`. `Lowerer.builder` holds it.
      Test: a `test` in `mir/body_builder.hype`: two blocks of which nothing reaches the second give a `Mir` of one block, and the read noted before `push` has the point of that statement.
- [ ] `mir/lower.hype:293-321`: the scopes, loops, defers and live locals are four lists with one rule. Target: `Scopes` in `mir/lower/scopes.hype`, with the functions the table of section 2.4 names.
      Test: `tests/mir/defer.mir`, `drops.mir`, `loops.mir`.
- [ ] `mir/lower.hype:403-3156`: the rest of the methods become free functions in the files of section 2.4, and the long arms of `lower` (`:930-1341`) the functions named there. Target: the table; the longest are `mir/lower.hype` and `matches.hype`, and `lower` is one line an arm.
      Test: `tests/mir`, whole.

#### sema-bodies-16. Starts, dumps and the walk over operands
Files: `mir/start.hype`, `mir/dump.hype` (new), `mir/operators.hype`, `mir.hype`, `program/entry.hype`, `mir/move_paths.hype`, `borrowck.hype`, `borrowck/liveness.hype`, `borrowck/effects.hype`
Needs: sema-bodies-15      Waits for the owner: nothing

- [ ] `mir/operators.hype:280-603`: what a run starts at stands beside the operators, and names its blocks by sums (`first + 1` to `first + 5`, `3 * nth + 1`). Target: `mir/start.hype`; each block is `builder.block()`. `of_operator` and `of_drop` stay.
      Test: `tests/mir/main_result.mir` and `tests.mir`, unchanged.
- [ ] `mir.hype:725-1076`: 350 lines of a dump stand in the file of the type. Target: `mir/dump.hype`. sema-tables-22 is the same for `hir.hype` (area `sema-tables`); one shape for both.
      Test: `tests/mir`, unchanged.
- [ ] `mir.hype:488-519`, `borrowck.hype:1535-1564`, `mir/move_paths.hype:241-270`, `borrowck/liveness.hype:226-259`: four matches say what the operands of an `Rvalue` are. Target: `Mir.each_operand`; each walk keeps its arms for `Ref`, `Own`, `Discriminant` and `Len`. `Operand.place` for the matches that open one.
      Test: a `test` in `mir.hype`: `Binary(a, b)` gives a then b, `Aggregate` of three its three in order, `Len(p)` none.
- [ ] `borrowck.hype:1849`: `Borrowck.node` is `Mir.node_of` line for line, and `borrowck.hype:530-531` and `borrowck/effects.hype:52-53` build a block's end by hand. Target: `node` goes; the two take `mir.end_of(block)`.
      Test: `tests/check/err_borrows.err` and `err_effect_borrows.err`, unchanged.
- [ ] `mir/lower.hype:103-110`: `find_read` scans every read of the body, for each `Deinit`. Target: `reads.count_before(|read| read.at < at)` and then the run of that point; `Point` implements `Ord`, by its block and then its statement, and `finish` asserts the order.
      Test: a `test` in `mir/lowered.hype`: reads at the points 0, 2, 2 and 5; the second of point 2 is found by its place, point 3 gives `None`.

#### sema-bodies-17. `check.hype` holds the checker alone
Files: `check.hype`, `check/expect.hype`, `check/resolved.hype`, `check/matched.hype` (new), `check/body_tables.hype`, `hir.hype`, `check/iteration.hype`
Needs: sema-bodies-14      Waits for the owner: nothing

No change in behaviour.

- [ ] `check.hype:788-905`: `check_matched`, `at_side` and `is_never_made` are used by nothing else there. Target: `check/matched.hype`, with `check_matched` split by what is matched: a `let`, a `match`, an `is`, a loop's pattern.
      Test: `tests/check/err_matches.err`, `err_patterns.err`, unchanged.
- [ ] `check.hype:115-215`, `:959-1110`: the types of a place and the walk that puts variables in stand in the file of the checker. Target: `check/expect.hype` and `check/resolved.hype`. They do not go to `check/infer.hype`, which needs no program and is tested so.
      Test: `tests/check`, unchanged.
- [ ] `check.hype:406-541`: `body` is 136 lines of three steps. Target: `body_head`, `body_params` and `body_block`.
      Test: `tests/check`, unchanged.
- [ ] `check/body_tables.hype:21-33`, `hir.hype:34-57`: twelve tables stand in two structs and are moved one by one. Target: `HirTables`.
      Test: `tests/check`, unchanged.
- [ ] `check/iteration.hype:15`, `:484`: `held` is imported by name and written `statement.held`, as a local has its name. Target: the local is `item`.
      Test: none.

#### sema-bodies-18. The borrow check is split into files
Files: `borrowck.hype`, `borrowck/constraints.hype`, `signature.hype`, `loans.hype`, `blame.hype` (new)
Needs: sema-bodies-16, soundness-2, soundness-4, soundness-5, soundness-9, soundness-10, which change the same file      Waits for the owner: nothing

- [ ] `borrowck.hype:258-1901`: one file holds what is gathered, what a signature is held to, the loans and the words of the errors. Target: the files of section 2.4, as free functions over `&Borrowck` or `&mut Borrowck`, beside `borrowck/contract.hype`, which soundness-9 made and which keeps what a signature states; `constrain` has a function for each statement and end that is over ten lines. No change in behaviour.
      Test: `err_borrows`, `err_references`, `err_moves` and each `err_effect*` of `tests/check`, unchanged.

#### sema-bodies-19. What is solved cannot be added to
Files: `borrowck/constraints.hype`, `borrowck/solved.hype` (new), `borrowck/regions.hype`, `borrowck.hype`, `borrowck/effects.hype`, `withs.hype`
Needs: sema-bodies-18      Waits for the owner: nothing

- [ ] `borrowck.hype:139-187`, `borrowck/regions.hype:365-397`: `values` and `entry` are `Option`s that say which phase runs, with an assert and a panic beside them. Target: `Gatherer`, `Constraints.solve(self) -> Solved`, and `flow` returning its `EntryStates`.
      Test: `tests/check`, unchanged; a constraint after `solve` does not compile, as the value is moved.
- [ ] `borrowck/regions.hype:330-361`: `sources` scans every constraint for each region it reaches. It takes 41 % of the check of a body with 4,000 calls that ask it, and 0.02 % of this repository. Target: `ByShort`, built at the first ask.
      Test: a `test` in `borrowck/solved.hype`: with `a: b`, `b: c` and `d: c` the sources of `c` are a, b, c and d; with `is_passed` refusing the local of `b` they are c and d. Measured by the check of the generated body at 2,000 and 4,000 calls: the time doubles, and does not grow 3.4 times.

#### sema-bodies-20. The machine holds the program it runs
Files: `machine.hype`, `machine/memory.hype`, `machine/kept.hype`, `machine/tests.hype`, `check/comptime_value.hype`, `program/comptime_value.hype`
Needs: sema-bodies-9      Waits for the owner: nothing

- [ ] `machine.hype:198-219`, `machine/kept.hype:268`, `machine/memory.hype:596-611`: the loop over the parameters of `call`, the entry `None` of `held`, the arm that reads it and `write_bytes` serve nobody. `Located`, `Machine.place` and `Pointer` are `pub` for no user, and three doc links name nothing. Target: they go, or narrow to `pub(parent)`.
      Test: `machine/tests.hype` as it is.
- [ ] `machine.hype:478-1290`: eleven methods take `program, mir, locals`, and eleven matches open an operand to its place. Target: `Machine.program`, `Body`, `Operand.place` and `held_pointer`. `compute` runs the machine in a block and takes an `Ended` out of it, as the program is changed after.
      Test: `tests/check/err_comptime*`, `tests/run/comptime*`, unchanged.
- [ ] `machine.hype:637-689`, `machine/memory.hype:277-311`: each value that reads a table copies it, with a mark for each byte, into a machine that lives for that value. Target: `Base.Data(LinkTarget)`. `texts`, `globals`, `held` and `Kept.held` go. A copy out of data writes the offset of each link into its 8 bytes.
      Test: `machine/memory.hype`: a write through a pointer to data is `ReadOnly`, a read of a link as a number `PointerRead`, and a copy of a `&Str` out of a global gives a pointer to that text.
- [ ] `machine/kept.hype:157-162`: an array of structs puts an entry for each of its values on the list at once. Target: one entry stays with `count - 1`, so the list is as long as the type is deep.
      Test: the order of the links does not matter, as they are sorted; `tests/run/comptime.out` unchanged.

#### sema-bodies-21. The buffers of a body are kept for the next
Files: `check/body_room.hype` (new), `check.hype`, `mir/lower.hype`, `mir/body_builder.hype`, `borrowck.hype`
Needs: sema-bodies-15, sema-bodies-19      Waits for the owner: nothing

- [ ] `check.hype:696-775`, `mir/lower.hype:390-426`, `borrowck.hype:211-239`: each body makes some forty lists, grows each by doubling and drops it. Allocation is 10 % of a check, 5 % in the lowering and 1.8 % in the borrow check. The lists of the `Mir`s kept hold 186 MiB of which 54 are unused. Target: `BodyRoom` on `Checker`. `finish` copies the statements, nodes, blocks and interned lists out at their length and clears its own.
      Test: a `test` in `mir/body_builder.hype`: two bodies written by one builder give the two `Mir`s that two builders give. `tests/mir` unchanged. Measured on the driver: the share of allocation in the lowering and the peak, before and after; without a fall of both the batch is taken back.

#### sema-bodies-22. Tests and one loop of the move analysis
Files: `mir/entry_states.hype`, `mir/held.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `mir/entry_states.hype:31`: the fixpoint that moves and loans rest on has no test, and takes only a graph. Target: a table of small bodies made by `push_block`.
      Test: a block that leads to itself and gives row 0 a value starts with the join of none and that value; of a chain of three blocks the last two have no list, and `visit` gives them what the one before ends with; a block nothing leads to starts empty.
- [ ] `mir/held.hype:131`: for each write of a kept local every local of the body is asked. Target: `for other in among.iter()`.
      Test: `program/frame.hype`, its test of `Held`, unchanged.

