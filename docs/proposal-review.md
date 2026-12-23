# What a review of the whole project found, and the shape that mends it

Every part was read: both compilers, the library, the cases, the editors and the documents. This is what is to change and in what order.
A bug marked *shown* was met by running a program; the others are proved by reading unless it says *likely*. Paths under `sema/`,
`codegen/`, `syntax/` and the like are of `compiler/hype/<package>/src/`, and each change of a stage that both compilers have goes into both.

## Root causes

1. **One answer serves questions that must err to opposite sides.** The borrow check's `conflicts` says "may touch" and is asked "is surely
   overwritten" too; `is_copy` of a type not known yet says yes, and only some callers ask again. Under it: three ways to read freed memory or
   have two live `&mut` from safe code, and a crash.
2. **What must hold of a type is listed by kinds, in many places.** "Has no size", "needs its end", "holds a parameter", "is a `fn` with these
   marks" each have several hand-written walks, and a new kind of type reached some of them. Under it: a value of an associated type is never
   ended, a wide reference loses its second word, `fn()` and `async fn()` are one type to an impl, a type that doubles hangs the check.
3. **A parameter's marks are held in four of the six places that bind it**, so `@must_close` is lost through an impl.
4. **A table is made in steps, and what stopped half way is found whole later**: the tables of `dyn`, the calls the compiler wrote.
5. **No one owns how far an address may be** between `ir`, selection and the two assemblers: four crashes on correct programs.
6. **What a program inherits is taken for granted**: its streams, and the signal of an ended child.
7. **A look before a call stands for what a system or a file must do in one step**: files are written over in place, a kept package is
   trusted by its folder's name.
8. **The optimizer's steps rest on rules that nothing holds them to.** `ir` says that where an address is made says nothing, and one step looks
   there all the same; its result is verified at the end alone. Under it: stores to a local are dropped without a word.
9. **A comparison of the two compilers does not say what it compared**, so one that compared nothing passes.
10. **The library lacks three plain things** (an array of equal values, a copy of a run, the common traits on containers), and each user makes its
   own, some in `unsafe`.

## Data structures

### The borrow check: `sema/borrowck.hype`

```
enum Depth {
    Shallow,
    Deep,
    /// What a destructor of the place may reach: through a `&mut` only inside a type that has one.
    Drop,
}

/// Whether a use may reach what is lent. Positions of an array may be one.
fn conflicts(self: &Self, lent: Place, used: Place, depth: Depth) -> bool

/// Whether writing `place` surely replaces what `lent` goes through. Positions may be apart.
fn overwrites(self: &Self, place: Place, lent: Place) -> bool
```

- `conflicts` judges the rest of the lent place in one spot, whether the shared part is equal or only may be. `kill` calls `overwrites` alone.
- `Borrowck` keeps `destroying`, which it is given today and hands on, and a `Drop` in it is a use at `Depth.Drop`.

### Where a value is put: `sema/mir/lower.hype`

```
enum Dest {
    Discard,
    /// To a place nothing in the expression reads, as it holds no value yet.
    Init(value: Place),
}
```

- `Dest.Assign` goes: an assignment makes its value first and writes it when each scope inside it has ended.
- A call whose type is `Never` ends its block, as `unreachable` does.

### Facts of a type: `sema/program/types.hype`, new

```
@derive(Copy, Eq)
pub struct TyFacts {
    pub holds_param: bool,
    pub holds_assoc: bool,
    pub holds_infer: bool,
    pub holds_error: bool,
    /// Of the type as a tree, `u32.MAX` where it is more.
    pub node_count: u32,
}

/// The types of a program and the lists they are made of.
pub struct Types {
    kinds: Interner[TyKind],
    facts: SideTable[TyKind, TyFacts],
    pub lists: SliceInterner[TyId],
    pub tuples: SliceInterner[TupleField],
    pub args: SliceInterner[Arg],
    pub values: Interner[Value],
}

impl Types {
    /// The one way to a type: its facts are made of those of its parts.
    pub fn intern(self: &mut Self, kind: TyKind) -> TyId
    pub fn facts(self: &Self, ty: TyId) -> TyFacts
    /// Each type written in it, one level down.
    pub fn each_part(self: &Self, ty: TyId, each: &mut fn(TyId))
}

/// The most nodes a type of an instance may have: past it the error is `InstanceTooDeep`.
pub comptime NODES_MAX = 65_536_u32
```

- `is_concrete` and `holds_infer` are reads. Every other walk goes through `each_part`. What depends on declared fields (`needs_drop`,
  `closes`, `destroys_with`, `hides`) stays a function that names each kind, with no `_`.

### Marks, `fn` types and what has no size: `sema/program/{generic_param,ownership,ty,solve}.hype`

```
impl GenericKind {
    /// Whether a parameter of this kind takes every argument that one of `other` does.
    pub fn takes_all_of(self: Self, other: Self) -> bool
}

@derive(Copy, Eq)
pub enum MarkMissing { Unsized, MustClose }
/// Which of the marks `ty` needs and `marks` does not have.
pub fn mark_missing(program: &Program, marks: Marks, ty: TyId) -> Option[MarkMissing]

/// What a `fn` type says beside the types it takes and gives.
@derive(Copy, Eq, Hash, Show)
export struct FnHead { pub asyncness: Asyncness, pub result_from: Id[[ResultSource]], pub threads: ThreadMarks }
export struct FnTy { pub head: FnHead, pub params: TysId, pub ret: TyId, pub given: PositionsId, pub given_params: PositionsId }

pub enum UnmetWhy { …, Marked(missing: MarkMissing) }
```

- `mark_missing` is asked wherever an argument meets a parameter, by `solve_impl` too; `is_fn_of_trait` asks `takes_all_of` of each own
  parameter before any `subst`. `match_ty` and `unify` compare `head == head`; the reference's `FnHead` has no `asyncness`.
- `is_unsized` is the one answer to "has no size": the coercion to a `dyn`, the assignment and the text with a value in it ask it, and one
  function makes `Rvalue.Erase` and asserts it.
- `unify` takes one interned type for equal only where `!facts.holds_param`.
- A derived struct is `Send` by the fields of its shape, not by the parameter that stands for them.

### Uses of a type not known yet: `sema/check/fit.hype`

```
/// What a value is used for, which is also the error where its type turns out not to allow it.
pub enum Use { Given(reach: Reach), Bound(reach: Reach), Dropped, ErrorDropped, Captured(from: Option[Reach]) }

/// Whether a value of `ty` may be used so. One not known yet is taken to be, and is asked again at the body's end.
pub(parent) fn allowed(checker: &mut Checker, ty: TyId, at: Location, of: Use) -> bool
/// The one table from a use to its error, for now and for the body's end.
fn refusal(checker: &Checker, ty: TyId, at: Location, of: Use) -> SemaError
```

- No other file of `check/` calls `is_copy` or `is_must_close`. `Question` keeps `Moved` and `Discarded` alone.

### Calls the compiler wrote: `sema/hir.hype`, `sema/check/overload.hype`

```
pub enum Lending { Index, Box }
lendings: Map[ExprId, Lending]          // of the body being checked, filled where the call is made
pub(parent) fn lent_mut(checker: &mut Checker, call: ExprId) -> Option[(place: ExprId, of: Lending)]
```

- A call the program wrote is in no table, so it stays what it is. An `Index` needs a `mut` place, a `Box` does not.

### Tables of `dyn`: `sema/program/instances.hype`

```
pub struct Tables { ids: Interner[VTable], runs: Vec[Run], slots: Vec[InstanceId] }
impl Tables {
    /// A table with every slot. There is no other way in.
    pub fn push(self: &mut Self, table: VTable, slots: &[InstanceId]) -> VTableId
}
```

- The slots are gathered first, so a table that could not be made is none. Where one is there, what its slots hold is reached too.
- Whether a trait has a `dyn` is asked where the type is written: `resolve/types.hype` notes each, `struct DynWritten { ty: DynTy, at: Location }`,
  and the end of the signatures' pass asks `dyn_refusal`. What comes after may rely on it.

### Pointers in the machine: `sema/machine/memory.hype`

```
/// Each pointer written to it, by where it is: sorted by `at`, and no two overlap.
pointers: Vec[Written],
/// Those of which a byte is in the range, by binary search.
fn pointers_in(self: &Self, start: u64, size: u64) -> Run
fn replace_pointers(self: &mut Self, start: u64, size: u64, carried: &[Written])
```

- The five scans become calls of it. Measured: 32,000 pushes of a `&Str` take 0.77 s against 0.14 s of a `u64`, and four times as long for each
  doubling, which the bound on steps does not see.

### Errors by stage: `sema/program/error/*.hype`

```
pub enum SemaError {
    Resolve(ResolveError), Check(CheckError), Effect(EffectError), Borrow(BorrowError),
    Trait(TraitError), Lang(LangError), Comptime(ComptimeError), Instance(InstanceError),
}
pub struct Told { pub message: String, pub at: Location, pub notes: Vec[Note] }
impl CheckError { pub(parent) fn tell(self: &Self, program: &Program) -> Told }        // and one for each of the others

CheckError.Unsupported(what: Unbuilt, at: Location)
/// What is decided and not built, each with a line in `unbuilt.md`.
pub enum Unbuilt { … }
```

- One enum of 263 variants and one function of 2,400 lines become a file a stage. `Unsupported` says what it is of.

### A body's tables: `sema/check/body.hype`, new

```
/// What is known of the body being checked.
pub struct Body { exprs, tys, bindings, pats, matched, infer, asked, obligations, crossings, closures, captures, lendings, turn_count }
/// Where in it the check stands, which a closure has of its own.
pub struct Flow { ret: TyId, loops: Vec[LoopFrame], defer_loops: Option[usize], guards, unsafe_depth: usize, condition }
pub struct Checker { pub names: Resolver, pub body: Body, pub flow: Flow, pub scratch: Scratch, in_force }
```

- The end of a body is `replace(&mut self.body, Body.new(heap))`, and a closure's `Flow` is put in and taken out whole. Today 58 fields are
  cleared, asserted and put back by three lists written by hand. The field types are those `Checker` has.

### Addresses in the backend: `codegen/`

```
// machine.hype: of `Machine.write`
/// The offset of an address is any `i32`: one the instruction does not reach is made in a register the machine keeps.

// aarch64/assembler.hype
struct Mem { base: Reg, offset: i64 }
/// `rd = base + offset` for any offset. One past 2^24 goes through `TEMP2`, and is of no frame.
fn address(self: &mut Self, rd: Reg, mem: Mem)

// x86_64/inst.hype: what does not fit cannot be built
struct Address { base: Reg, index: Option[Index], offset: i32 }
.Imm(op: BinaryOp, rd: Reg, imm: i32)

// frame.hype: `came`, the bytes the caller passed that are read, is inside the bound too
fn bounded(end: u64, saved: u64, came: u64) -> Option[u64]
```

- `address` owns every sum of a base and a distance on aarch64. The helpers that ask only shared types (`given`, `word`, `fp`, `FloatSize`,
  `FloatOp`) move to `machine.hype` and `float.hype`.

### The start of a program and its errors: `library/std/src/platform/`

```
// system.hype
/// Has 0, 1 and 2 be open, `/dev/null` where they were not, and each signal be what the library takes it for.
pub unsafe fn start()

// windows.hype
/// What an operation wants at its path: a folder where a file is wanted is `IsAFolder`.
enum Wanted { File, Folder }
fn error(self: &mut Self, wanted: Wanted) -> IoError
```

- `past_streams`, twice, and the `F_GETFD` branch go. `posix.error` names the numbers the two systems do not share, as `NOT_EMPTY` is.

### A task's scope and a deadline: `library/std/src/tasks/{scope,timers,pool,waiters}.hype`

```
pub struct Scope { pub task: *mut Task, pub outer: Option[*mut Scope], pub group: Option[*mut Group], pub is_stopped: Atomic[bool] }
/// A scope that is stopped once its time is up.
pub struct Deadline { pub scope: Scope, pub is_late: bool, pub timer: Timer }
pub enum Calls { Task(task: *mut Task), Deadline(deadline: *mut Deadline) }

impl From[Failure] for NetError                                   // `Failure.error` goes
enum Waited { Done, Stopped, NotYet }
unsafe fn poll(self: &mut Self, waiter: *mut Waiter[T]) -> Waited     // of `Waiters`
async unsafe fn finish(self: &Self, request: *mut Request, stopped: &mut fn() -> bool) -> bool     // of `Pool`
```

- A task carries no timer it never sets, 88 bytes of each. The loops that wait for a `Waiter` and for a `Request` are written once each.

### Files written whole, and packages held to their hash: `compiler/hype/driver`, `manifest`

```
// driver/src/whole_file.hype
/// Writes `bytes` beside `path` and moves them there: whoever opens it has what was there or all of this.
pub fn write(heap: Heap, path: &Str, bytes: &[u8], mode: OpenMode) -> Result[(), IoError] uses Fs
/// As `write`, over a file whose text was `before`: `false`, and nothing written, where it has another since.
pub fn replace(heap: Heap, path: &Str, before: &Str, text: &Str) -> Result[bool, IoError] uses Fs

// manifest/src/content_list.hype
/// The files of a repository at one commit, each with its hash: what a `ContentHash` is the hash of.
export struct ContentList { text: String, files: Map[String, ContentHash] }
export fn of(heap: Heap, files: &[ContentFile]) -> ContentList
export fn read(heap: Heap, text: String, stated: ContentHash) -> Option[ContentList]
export fn holds(self: &Self, heap: Heap, path: &Str, bytes: &[u8]) -> bool

// driver/src/cache.hype
pub struct Kept { pub folder: String, pub list: ContentList }
pub fn files(self: &Self, hash: ContentHash) -> Result[Option[Kept], LoadError]
ReleaseError.Changed(path: String)
```

- `manifest/src/portable_name.hype` comes from `driver`, and the members of a workspace and the names of packages are held to it.
- `Reader.new(heap, ast, text, symbols, errors)` is the one way to a manifest's reader, and its `string` reports a value of another form.

### The library: `library/core`

```
@intrinsic export fn filled(value: T) -> Array[T, N]                    // of `Array[T: Copy, comptime N]`
export fn copy_from(self: &mut Self, from: &[T])                       // of `[T: Copy]`
```

- **A container has `Eq`, `Ord`, `Hash` and `Show` where what it holds has them, by the slice's own**: `Show` for `()`, `[T]`, `Array` and
  `Vec`; `Ord` for `Array`, `Vec` and `Box`; `Hash` for `Vec`, `Box` and `Result`; `Ordering` is `Copy` and has `Show`.
- A `Map` closes its gaps in place only where at most half of its room is live, and doubles else.
- `TextBuffer`, `Big` and `std`'s `Buffer` are arrays of what they hold, with no cast.

```
// path.hype
/// What a path starts with that no `parent` goes above.
struct Root { len: usize, is_absolute: bool }
/// `//server/share` and `C:` with the separators after them on Windows, and a separator.
fn root(path: &[u8]) -> Root
/// Whether `path` is `folder` or lies in it, by names, with either separator on Windows.
export fn is_inside(folder: &Str, path: &Str) -> bool
```

### Ids: `compiler/hype/syntax`

```
export comptime NodeId = Id[Node]
export comptime NodeList = IdList[Node]
export comptime TokenId = Id[Token]
lists: ListPool[Node]                   // of `Ast`
```

### The harness: `compiler/rust/crates/driver/tests/hype/`

```rust
enum Expects {
    /// Nothing is wrong.
    Dump,
    /// Every file is read; the program may be wrong.
    Read,
    /// A path in it may lead nowhere: a manifest, a workspace, a mutant.
    Anything,
}
// host.rs
static HOST: LazyLock<&'static str>;
// run.rs
struct Run { status: Option<i32>, stdout: String, stderr: String }
// program.rs
struct Program { above: PathBuf, name: String }
impl Program {
    fn new(group: &str, name: &str, modules: &str) -> Self;
    /// Interpreted for each target, and built and run for this machine's.
    fn everywhere(&self) -> Vec<(&'static str, Command)>;
}
```

### The optimizer: `compiler/hype/ir`

```
// pieces.hype, whose `addresses` holds sums alone
/// Where in a slot a value points: a `Slot` by what it is, wherever it stands, and a sum by what the walk found.
fn at(self: &Self, function: &Function, value: ValueId) -> Option[Within]

// search.hype: of `Searcher`
/// Whether each block is a later test of a chain that was taken, by its index.
are_parts: Vec[bool],

// verify.hype, `Verify` from `codegen/writer.hype`
export enum Verify { Skip, Every }
/// Between two steps, what is made again where it is read may stand anywhere, or in no block.
export enum Stage { Between, Finished }
export fn verify(heap: Heap, function: &Function, stage: Stage) -> Result[(), Fault]

// program.hype
export fn build(heap: Heap, program: &Program, entry: InstanceId, verify: Verify) -> Result[Self, Unbuilt] uses Threads
```

- `within`, `lend` and `is_gone` ask `at`, and take the function for it.
- A suite in the harness makes programs of fixed seeds and compares what the two compilers' executables print: `random_program.rs`,
  with `struct RandomProgram { seed: u64, text: String }` and `fn of(seed: u64) -> Self`.

## Ownership

```
bootstrap / hype                                             the compilers
└─ owns Program
   ├─ owns Types                       writes TyFacts as it interns; TyId is a handle to it, never stale, as nothing is taken out
   ├─ owns Tables                      VTableId → its slots, whole or not there
   └─ owns Reports → Vec[SemaError]    each a stage's enum
check of a module
└─ owns Checker
   ├─ owns Resolver ─ borrows &mut Program, for the check
   ├─ owns Body                        replaced whole at the body's end
   └─ owns Flow                        replaced for a closure, and put back
Session (driver)
├─ owns Cache
├─ owns PackageGraph
│  └─ owns Kept, one a release → ContentList
└─ whole_file.write: owns its scratch file, until the move or its removal
a program
├─ start()                             0, 1, 2 open; SIGPIPE ignored; SIGCHLD the system's
└─ Scheduler (pages, for good)
   ├─ Worker × processors ─ Mutex[Queue], Mutex[Timers] → handles to a Timer in a frame
   └─ a frame of `timeout` owns Deadline ─ owns Scope, Timer
      a frame of `join` owns Task × 2 ─ each owns its Scope, and no Timer
```

What is shared today, each judged:

| Where | Verdict |
|---|---|
| `Scheduler`, `Worker`, `PoolThread`, by raw pointers | Kept: made once and never given back, and what changes is behind a lock or an `Atomic`. |
| `waits: Mutex[()]` over scopes, groups and tasks | Kept: they lie in the frames of tasks, so no owner could hold them. |
| `Source`, by the poller, a task and the free list | Kept: a system may tell of a socket that is closed, so the record is never freed. |
| The block of a name's lookup | Kept: the thread or who asked frees it, decided under one lock. |
| `Channel`, `Mutex[State]` | Kept: that is what it is for. |
| `Mutex`, `Atomic` of `core`, `Arena`'s cursor | Kept: the primitives the others are made of. |
| `Runtime.pools`, the words of the start | Kept: a global allocator and a panic have no parameter to come by. |
| `next: Atomic` of the writers in `codegen`, of `side_by_side` | Kept: one counter of threads that are joined. |
| `Mutex[TestReport]` of `hype test` | Kept: on the stack of `run`, and lines keep their order by it. |
| `LazyLock` of the harness | Kept: a test function is handed nothing. |

The compilers have no `Rc`, `Arc`, `RefCell` or cell: ids into tables stand for every link.

## Calls

```
check_body                                                                        sema/check
├─ fit.allowed(ty, at, Use) -> bool                    asks `is_copy`, `is_must_close`; else notes the question
├─ overload.index_trait / box_get                      makes the call, and notes its Lending
├─ fit.unsize(from, to)                                `is_unsized` refuses
└─ end: settle_asked -> refusal(Use) -> CheckError
lower(body) -> Mir                                                                sema/mir
└─ assign: operand(value) into a new local, close_scope, then write
borrowck.run(mir, destroying)                                                     sema/borrowck
├─ use            conflicts(.., Shallow | Deep)
├─ Drop           conflicts(.., Drop)
└─ assignment     overwrites -> kill
Reach.run(instance) -> Result[(), InstanceError]                                  sema/program
├─ subst -> Types.intern -> facts.node_count > NODES_MAX: InstanceTooDeep
└─ table: every slot's instance_of(..)? , then Tables.push
hype build                                                                        driver
├─ PackageGraph.read -> Cache.files(hash) -> Kept
│  └─ each file: ContentList.holds, else ReleaseError.Changed                     [I/O: read]
└─ whole_file.write(executable)                                                   [I/O: write, rename]
hype fmt / add / update -> whole_file.replace(path, before, text)                 [I/O: read, write, rename]
```

## Layout

- New: `sema/program/types.hype`, `sema/program/error/{told,resolve,check,effect,borrow,trait,lang,comptime,instance}.hype`,
  `sema/check/body.hype`, `codegen/float.hype`, `driver/whole_file.hype`, `manifest/content_list.hype`; in the harness `host.rs`, `run.rs`,
  `program.rs`, `random_program.rs`. The reference gains the same files of `sema`.
- Moved: `driver/portable_name.hype` to `manifest` and `Verify` from `codegen` to `ir`, each to a package the old one depends on already.
- No package gains an edge. The ring in `sema` stays: it is one unit by decision.

## Decisions

- **Three depths of a use and a question of its own for `kill`**, as rustc has
  ([`AccessDepth`, `PlaceConflictBias`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_borrowck/src/places_conflict.rs)). Refused: a
  flag at `conflicts`, which leaves its callers to know the side to err to.
- **An assignment makes its value first, and then its place**, as rustc's
  [`stmt_expr`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/expr/stmt.rs) does with `as_local_rvalue`.
  Refused: a list of the expressions that open no scope, which each new one has to join. The optimizer takes the copy out.
- **Facts are kept with a type as it is interned**, as rustc's
  [`TypeFlags`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_type_ir/src/flags.rs). Refused: a memo in each walk, of which there are
  fourteen.
- **The backend's assembler makes what an instruction does not reach**, as the reference's does. Refused: `ir` that keeps offsets short, which
  would know each processor.
- **A comparison says what it was of.** Refused: a count of cases in the suite, which each new one changes.
- **A sorted `Vec` for the machine's pointers**, as rustc's interpreter keeps its
  [provenance](https://github.com/rust-lang/rust/blob/master/compiler/rustc_middle/src/mir/interpret/allocation/provenance_map.rs). Refused: a tree,
  as a list is pushed to at its end.
- **A kept package is held to its hash as it is read, and one that was changed is an error that names the file**, and says that the folder may be
  deleted. SHA-256 of 4.5 MB, about all the code of this repository in Hype, takes 23 ms on a high-end laptop processor. As the
  [`.cargo-checksum.json`](https://doc.rust-lang.org/cargo/reference/source-replacement.html) of a vendored folder. Refused: to fetch it again
  unasked, which needs a network and loses an edit made there without a word; files that are only read, as
  [Go's](https://go.dev/ref/mod#module-cache), which stops an editor and neither a file taken away nor one cut short.
- **A type of an instance has 65,536 nodes at most**, as rustc has a
  [`type_length_limit`](https://doc.rust-lang.org/reference/attributes/limits.html#the-type_length_limit-attribute). Refused: the bound on
  nesting alone, which a type that doubles meets after 2^128 nodes.
- **Programs made at random are run through both compilers in the gate, of fixed seeds**, as [Csmith](https://github.com/csmith-project/csmith)
  finds wrong code by comparing compilers. The optimizer's dropped stores leave a function that is well formed, so `verify` after each step does
  not see them. Refused: `verify` alone; seeds that change with each run, by which a gate fails for what the change did not do.
- **A file or a folder under `src/` whose name starts with a `.` is passed over**, before it is asked what it is, and is none of what a hash covers.
  Emacs keeps a link to nothing beside a file being changed, and macOS leaves `._` files on other disks. As
  [Go](https://pkg.go.dev/cmd/go#hdr-Package_lists_and_patterns). Refused: links to nothing alone, by which what is a module depends on where a link leads; an
  error, which stops each command while somebody types. Cost: a module named so by mistake is left out without a word.
- **On Windows a path is absolute with a drive and a separator, `C:/a`, or as a share, `//server/share`**, and `/a` is not, as it is read from the
  drive a program runs on. `join("C:/work", "/a")` is `C:/a`, `join("//server/share", "/a")` is `//server/share/a`, `join("C:", "a")` is `C:a`, and a path
  with a drive is itself. As [Rust](https://doc.rust-lang.org/std/path/struct.Path.html#method.is_absolute),
  [Go](https://pkg.go.dev/path/filepath#IsAbs) and Python [since 3.13](https://docs.python.org/3/library/os.path.html#os.path.isabs). Refused:
  one answer to `/a` on every system, which says that a path is fixed where it is not. Cost: it differs between the systems, as they do.
- **An associated type an impl states is seen by whoever sees both the trait and the type it is for**, as each type of a signature is. As Rust,
  which made [most checks of this kind](https://rust-lang.github.io/rfcs/2145-type-privacy.html) lints and kept this one
  [an error](https://doc.rust-lang.org/error_codes/E0446.html). Refused: allowed, by which a caller holds a type it cannot write. Cost: an iterator
  that `into_iter` gives is exported, with its fields private.
- **An associated type that two traits of a parameter's bounds declare is an error where it is written**, as a method two of them have is, and as
  [Rust's](https://doc.rust-lang.org/error_codes/E0221.html). One trait reached twice is no conflict. Refused: the last bound's, by which `A + B` is
  another signature than `B + A`; a form that names the trait, `<T as A>::Item`, until somebody needs it. Cost: a function with both bounds writes
  neither type.
- **No trait is implemented for a tuple with fields**, as `DESIGN.md` has it, and `()` is the one that may be. As
  [Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0283-tuples-are-equatable-comparable-hashable.md), where only a struct, an enum
  and a class conform. Refused: one's own traits for a tuple, by which it has methods, a struct's job. Cost: a tuple goes nowhere a trait is asked for,
  unless the language gives it that trait.
- **A list shows itself as `[1, 2, 3]`, each value by its own `Show`**, `[]` with none, and the empty tuple as `()`: as a derived struct shows its
  fields, and as Rust's [`Debug`](https://doc.rust-lang.org/std/fmt/trait.Debug.html) of a slice. Refused: text in quotes, as Python has it, by which a value
  is shown in another way inside a list; no `Show`, which leaves an `assert` of two lists nothing to print. Cost: `[a, b, c]` may be two texts.
- **Not taken**: `Program`'s 103 fields in groups, and where a `Resolver` stands in a struct of its own: every file of `sema` changes for them, and no
  bug came of it. States of a node of the package graph as an enum: seven panics nobody met; the one bug under it is mended alone.

## Plan

Each batch leaves the gate green, has the case that shows each bug, and is the same in both compilers where both have the code.

### 1. Safe code that breaks memory

- [ ] `sema/borrowck.hype:1504`: `xs[0] = ..` is taken while a part of `xs[0]` is lent, and what is read then is freed (*shown*). `conflicts` as above.
- [ ] `sema/borrowck.hype:1481`: an assignment to `xs[1]` ends the loan of `*xs[0]`, so two `&mut` to one place live (*shown*). `overwrites`.
- [ ] `sema/borrowck.hype:1373`: a destructor is no use of what its `&mut` refers to (*shown*). `Depth.Drop`.
- [ ] `sema/check/fit.hype:299`, `check/format.hype:188`, `check/operator.hype:226`: a reference to a `fn` or to an `@unsized` parameter becomes a
      `&dyn` and loses its second word (*shown*, as crashes of the compiler). `is_unsized`, and the assert at `Erase`.
- [ ] `sema/program/solve.hype:346`: a derived struct is `Send` where its fields are not. The fields of the shape.
- [ ] `sema/program/solve.hype:802`, `:973`, `resolve/lang.hype:185`: an impl for `fn()` is found for an `async fn()` (*shown* that it is taken). `FnHead`.

### 2. Programs that quietly do something else

- [ ] `ir/pieces.hype:97`, `:137`: an optimized program reads a local that was never written, where a threaded block held the one place its address is
      made (*shown*). `Pieces.at`.
- [ ] `ir/verify.hype`: after each step, under `--verify`, and the suite of random programs, with `async` among them.
- [ ] `sema/program/ownership.hype:130`: a value of an associated type is never ended in a generic body: a list given to a generic `for` leaks,
      and no destructor runs (*shown*). Each kind written out.
- [ ] `sema/resolve/traits.hype:757`, `program/solve.hype:779`: `@must_close` is lost through an impl's function and through an impl's parameter
      (*shown*). `takes_all_of`, `mark_missing`.
- [ ] `sema/mir/lower.hype:1048`: `x = { defer f(x) … }` writes `x` before the deferred call (*shown*). `Dest`.
- [ ] `sema/resolve/conditions.hype:318`: `comptime match test` over a binding named `test` lets a build without tests call what is for tests
      (*shown*). The word stands in a condition and in `comptime if` alone.
- [ ] `compiler/rust/crates/codegen/src/emitter.rs:352`: on aarch64 the second word of a pair stored 32 KiB or more behind a reference goes to about twice
      the offset, as the first store wrote the register its address is in. The address is made once, before both.
- [ ] `library/std/src/platform/system.hype:73`: a program started with a stream closed prints into the next file it opens (*shown*), and one started
      with `SIGCHLD` ignored loses the end of its children (*shown*). `start()`.

### 3. The compiler crashes, hangs, or refuses what is right

- [ ] `codegen/aarch64/assembler.hype:1153`, `:674`, `frame.hype:84`, `x86_64/assembler.hype:1196`: a load before a pointer (*shown*), one 16 MiB past
      it (*shown*), a parameter above a frame at its bound, a copy of 2 GiB (*likely*). `address`, and the helpers of both processors in one place.
- [ ] `sema/program/instances.hype:195`: the second `comptime` that meets a `dyn` table with an error stops the compiler (*shown*). `Tables`.
- [ ] `sema/program/vtable.hype:221`, `resolve/types.hype:213`: a `dyn` of a trait that has none stops the compiler in a generic (*shown*), and passes
      in a field and a signature. `DynWritten`.
- [ ] `sema/program/subst.hype:174`: a recursion whose type doubles hangs (*shown*). `Types`, and `solve.hype:929`, where two impls that name their
      parameters alike are told to overlap (*shown*).
- [ ] `sema/resolve/traits.hype:784`: a value parameter in an impl where the trait has a type stops the compiler (*shown*). `takes_all_of`.
- [ ] `sema/check/closure.hype:413`: a `move` closure in another takes a value whose type is stated later, and lowering stops (*shown*). `allowed`.
- [ ] `sema/check/overload.hype:212`, `check/place.hype:300`: a written `r.index(0)` stops the compiler (*shown*), and `index_mut` is lent what is no
      `mut`. `lendings`.
- [ ] `sema/mir/lower.hype:858`: code after `panic(..)` counts as reached, so a value moved before it is refused after (*shown*). A `Never` call ends its block.
- [ ] `sema/resolve/traits.hype:1095`: `I.Item` in `impl[I: Iterator] X for I` is read as the impl's own (*shown*). By the name written.
- [ ] `sema/resolve/conditions.hype:88`: a `@when` on a method does not know its block's. `sema/program/solve.hype:599`: a bound is counted once for each
      way to it, and refused past 128. `sema/check/statement.hype:166`: `?` in a deferred call names another thing.
- [ ] `sema/resolve/traits.hype:192`: an impl of an exported trait may state a private type (*shown*). It is read for whoever sees the trait and the type,
      and `DESIGN.md` says so with the rule for signatures.
- [ ] `sema/resolve/traits.hype:1135`: of two bounds that each declare `Item`, the last is taken without a word (*shown*). An error that names both traits,
      `ResolveError.AssocOfTwo(name: Symbol, first: DefId, second: DefId, at: Location)`, and `DESIGN.md` says so with the rule for methods.
- [ ] `sema/resolve/traits.hype:515`: a trait is implemented for a tuple with fields, against `DESIGN.md` (*shown*). An error that says to use a struct, also
      for an `impl` block of a tuple's own, and `DESIGN.md` names `()`.
- [ ] `fmt/formatter.hype:132`: a comment before a last comma stops the formatter (*shown*). The assert goes.
- [ ] `syntax/ast.hype:105`, `parser.hype:562`: errors times tokens for a file of another encoding. One walk over both.
- [ ] `ir/search.hype:80`: a `match` of 4,000 cases takes seconds and gigabytes to build, four times as much for each doubling (*shown*). `are_parts`.
- [ ] `ir/inline.hype:53`: a slot of no bytes resets the bound of 1 KiB on a frame that is inlined.
      `memory = min(memory + min(slot.size, MEMORY_MAX + 1), MEMORY_MAX + 1)`.
- [ ] `link/pe.hype:409`: 10 MB of names make a Windows executable "too large". The sections' names first.

### 4. Files and packages

- [ ] `driver/format_run.hype:173`, `executable.hype:83`: a source file is emptied before it is written, and an executable is gone while another run
      starts it. `whole_file`.
- [ ] `driver/package_files.hype:109`: a link to nothing under `src/` stops every command (*shown*). Names that start with a `.` are passed over, in both
      compilers, and `DESIGN.md` says so beside "Every `.hype` file under `src/`".
- [ ] `driver/cache.hype:45`: a kept package that was changed is built. `ContentList`.
- [ ] `ide/rename.hype:91`: each rename in a workspace is refused on Windows. `core.path.is_inside(folder, path)`.
- [ ] `lsp/server.hype:201`: a rename puts edits at old places of a file that changed. It is read again first where the editor tells of no files.
- [ ] `driver/release_error.hype:38`: a stranger's file name reaches the terminal as it is. By the rule of `source/diagnostic.hype`.
- [ ] `lsp/documents.hype:56`: a file opened before its folder is there stays in no package. `Place.Nowhere` splits into `NoPath` and `Missing(path)`.
- [ ] `driver/git.hype:189`: `ssh` through `insteadOf` may ask for a password, and one that stalls is waited for (*likely*). `BatchMode` always, and
      `ServerAliveInterval`.
- [ ] `driver/package_graph.hype:431`: a build with nothing to fetch needs a cache. Opened at its first use.
- [ ] `manifest/folder_path.hype:12`: `aux` and `Game` beside `game` pass as members. `PortableNames`, and `Reader.new`.
- [ ] `syntax/parser/expression.hype:559`, `manifest/dependency.hype:170`: other trees and errors than the reference's. `syntax/lexer/block.hype:41`:
      `""" """` is an empty text in both.

### 5. The library on each system

- [ ] `library/core/src/map.hype:180`: a map one entry below its limit moves every entry at each insert, 5.1 ms against 39 ns (*shown*).
- [ ] `library/core/src/path.hype:11`, `:53`: on Windows `/a` counts as absolute, and `join("C:", "a")` is the drive's root. Both as decided, with
      `tests/run/paths` asked for Windows too.
- [ ] `library/std/src/platform/windows.hype`: `remove_folder` says `IsAFolder` where it may not (`:157`), `real_path` of a share is broken by `join`
      (`:320`), `list("")` lists the drive's root (`:210`), `rename` onto a file that is only read fails (`:296`, *likely*). `Wanted`.
- [ ] `library/std/src/fs.hype:79`: `make_folders("/")` fails on macOS and Windows (*likely*): done where the folder is there.
- [ ] `library/std/src/platform/macos.hype:146`: one read of 2 GiB is an error (*likely*): cut, as on Windows.
- [ ] `library/std/src/process.hype:170`: `find_program` takes a file that may not be run.
- [ ] `library/std/src/platform/posix.hype:15`: a name too long, a disk that is only read and a full quota are the same cases on each system.
- [ ] `library/std/src/tasks`, `net`: `Deadline`, `From[Failure]`, `Waiters.poll`, `Pool.finish`.

### 6. What the library lacks

- [ ] `Array.filled` in both compilers and the interpreter, and its users: `decimal`, `float`, `big`, `text_buffer`, `std`'s `buffer` and `pool`.
- [ ] `copy_from`, and the sixteen loops it replaces.
- [ ] The traits of containers, `[1, 2, 3]` and `()` among them, in `library/AGENTS.md` as a rule: 19 asserts print a type today where the error is asked for.

### 7. The suites

- [ ] `harness/self_hosted.rs:484`: the package `children` is compared by the error that `std` is not there. `Expects.Read`, the packages where their paths
      lead, and an assert that each half of a suite, and each `hype test`, had something to do.
- [ ] `harness/releases.rs:65`: `GIT_DIR` and `GIT_INDEX_FILE` are taken from the environment, so a suite run by a hook commits to that repository.
      Every `GIT_*` is removed.
- [ ] `host.rs`, `run.rs`, `program.rs`; a bound on how long `lsp.rs` waits for an answer.
- [ ] Cases for the 32 errors of a manifest and the 13 of `sema` that none shows, and a test that lists each variant no `.err` has.
- [ ] `editors/check_grammars.py:766`: every file of the repository is parsed and none has an `ERROR`.

### 8. Shape

- [ ] `sema/machine/memory.hype:68`: `pointers`, sorted.
- [ ] `syntax`: `Id`, `IdList` and `ListPool` of `collections`, whose bound its copies lost.
- [ ] `sema/program/error.hype`: a file a stage, and `Unbuilt`.
- [ ] `sema/check/body.hype`: `Body` and `Flow`.
- [ ] `sema/borrowck.hype:1336`, `:1482`: each point goes through every loan: 1.0 s for 8,000 lines that lend, against 0.07 s, and 36% of
      the 1.57 s that a check of `sema` takes. The set bits alone, and the loans of a local by the local.
- [ ] `sema/check/traits.hype:143`: each method call goes through every impl of the program, 10.6% of a check of `sema`. In `Program`, made once the
      items are read: `named: Vec[(name: Symbol, def: DefId)]`, each function of a trait with its trait, sorted by name, and a binary search.
- [ ] `sema/resolve.hype:258`: a `Resolver` is made for each comptime value and each body an instance asks for, and grows a `visible` with a
      place for every name of the program: 5.6% of a check of `sema`. `Program`
      lends the one it keeps, which is empty again as each body ends.
- [ ] The documents: `DESIGN.md:46`, `:149`, `:274`, `:365`, `:454`, `:533`, `:551`; `library/AGENTS.md:132`, `:308`; `compiler/rust/crates/codegen/AGENTS.md:23`;
      `compiler/hype/codegen/AGENTS.md:19`, `:23`.

### 9. Smaller

What a program or a person meets:

- [ ] `library/std/src/fs.hype:192`: `File.open` of a folder to read is `Ok` on Linux and macOS and `IsAFolder` on Windows. `IsAFolder` on each.
- [ ] `library/std/src/process.hype:288`: where a child may not be killed, `Child.stop` has taken it and nobody waits for it. The error gives it back.
- [ ] `library/std/src/platform/windows.hype:73`: two threads that start the first child at once both fill the start's texts. One `compare_swap`, as
      `runtime.started`. `:217`: the root of an empty drive is `NotFound` (*likely*). `platform/windows_command.hype:56`: a child's variables are not sorted, which
      `CreateProcessW` asks.
- [ ] `library/std/src/net/names/system.hype:177`: an address of a family that is neither IPv4 nor IPv6 is an assert. It is passed over.
- [ ] `library/std/src/tasks/scheduler.hype:403`: `share` calls another worker for the one task that this one runs next. It asks once that one is taken out.
- [ ] `library/std/src/net/names/resolver.hype:328`: a test gives each server 20 ms, and fails on a loaded machine. Only the one that is silent has so little.
- [ ] `library/core/src/arena.hype:55`: a run doubles with no bound. 2 MiB more at most, or what is asked.
- [ ] `sema/resolve/adts.hype:221`: a `@layout(c)` struct takes a `*Str`, two words. `is_unsized` of what it points to.
- [ ] `sema/check/fit.hype:190`, `resolve/traits.hype:140`, `:263`: errors that say another thing than what is wrong: a must-close value captured, an associated type
      in an impl's header, and a second error for a trait with a wrong value parameter.
- [ ] `sema/program/solve.hype:148`: `Send` of a type that names one part twice at each level is solved anew each time. The answer of an inner question is kept
      where it hangs on none that is open.
- [ ] `sema/program/names.hype:60`: two instances that differ in a `fn` type's `given_params` alone share a symbol (*likely*). It is printed.
- [ ] `driver/streams.hype:16`: `check --dump` to a full disk ends with 0. `lsp/server.hype:739`: a change whose `version` is `null` is dropped.
      `driver/update_run.hype:115`: a write that fails after others does not say what is changed. `driver/cache.hype:100`: a tag that is moved keeps its old
      answer: answers go by commits.
- [ ] `manifest/release.hype:248`: a host that starts with a `-` passes, which `git` itself refuses. Refused here.

Code, by package, each with no change of what it does:

- [ ] `sema`: one conversion of `Mutability` (`hir.hype:124`); `node` (`borrowck.hype:1623`) and `shared_ref` (`mir/lower.hype:1794`), copies of what is there; the loops that
      `iter().all` and `position` say (`check/fit.hype:485`); `rows` in one flat buffer (`check/usefulness.hype:182`); an enum for the `bool` of
      `program/regions.hype:258`; the false comments of `check/overload.hype:249`, `check/infer.hype:49`, `check/call.hype:50`, `program.hype:332`.
- [ ] `ir`: one name each for the two `largest` and the three `Known`; one type in `collections` for a sort into runs (`layers.hype:138`, `preds.hype:19`); a `BlockId` from
      `writer.hype:94`; a table of pairs as the test of `memory.hype`.
- [ ] `codegen`, `link`: registers and an operator that nothing names (`aarch64/reg.hype:15`, `x86_64/inst.hype:224`); `is_held` (`aarch64/assembler.hype:517`); a frame record in
      aarch64's `panic` (`aarch64/runtime.hype:66`), in both compilers.
- [ ] `syntax`, `source`, `manifest`, `fmt`: one `is_control`; `Span.new` that is checked; `sort_by` for `syntax_errors.hype:35`; one `Line` for `Derive` and `UseLine`;
      comments held in their order (`fmt/same.hype:162`).
- [ ] `lsp`, `driver`: `Value.count` and `Value.is_null`, which only tests use; one place that takes the byte order mark off.
- [ ] `core`, `std`: `each`, `for_each` and `from_utf8`, second ways to `for` and `from_bytes`; `last_mut`; `Eq` and `Ord` of `Instant`; `replace` for a must-close value;
      `SystemPages`, written twice; `Queue.count`; a test of `Arena` and of `Scope.stop`.
- [ ] `compiler/rust`: `Relocation::addend`, always 0; the message of a function's size, wrong on x86-64; the command and its options as enums (`driver/src/command.rs:87`).
- [ ] What is `@when(test)` in all but name: `syntax/number_literal.hype:78`, `sema/value/conversion.hype:156`, `codegen/moves.hype:160`, `library/std/src/platform/windows_start.hype:166`.
