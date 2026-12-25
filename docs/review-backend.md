# Backend: `ir`, `codegen`, `link`

Paths that start with `ir/`, `codegen/` or `link/` are below `compiler/hype/`. All others are relative to the repository.

## 1. Root causes

- **A rule on the bytes of a scalar is computed in 64 bits.** The builder works on words and extends them by hand, and the interpreter
  works on the type. Two rules forget the cut to the type's bytes: the doubled bits of an `f32`, and the number of a hidden tag in a signed
  integer. Both build wrong programs.
- **A way between two blocks has no name of its own.** The threader names a way by the block it leaves, so it changes both arms of a branch
  by what it knows of one. The rewriter takes a block for live as some later block leads to it, and does not ask whether that one is live.
  The first builds wrong programs, the second stops the compiler.
- **What an instruction asks of the registers is gathered in parts.** `Needs` says it once, but the allocator collects what to save by three
  routes, and one is missing. The checker of a plan reads half of `Needs`. The locator and the checker each run a step in their own way, and
  both forget that instructions overwrite the scratch registers.
- **The tests hold text and one target, and not what a function does.** `tests/ir/` keeps blessed text for one target. No test runs a function
  of the form before and after a step, none compares each operation at compile time with a run, and no unit test plans for Windows or for a function that C calls.
  All five miscompiles and stops passed the gate for that.
- **A module holds both the data of a layer and what acts on it.** `link/src/object.hype` is what the backend fills and also what calls
  the three writers, so 25 files import each other in a ring. `codegen/src/registers.hype` holds the name of a register and also the table
  that needs a calling convention.
- **What is finished stays in the buffers it grew in.** Each function of the program keeps the room of the buffer that a step wrote it into:
  253 of the 392 MiB of `Functions.list`. The linker puts files together out of pieces, though it knows each size before.

## 2. Target

### Data structures

#### `ir/src/thread.hype`

```
/// A way from a block to the next.
@derive(Copy, Eq)
struct WayTo { from: BlockId, arm: Arm }
```

- Names one way between two blocks. Two arms of one branch are two ways, also where both lead to one block.
- `fn decided(self: &Self, function: &Function, way: WayTo, test: Test) -> Option[bool]`: the test of `way.from` holds on `Yes` and not on `No`.
  With the arm given, the first step needs no comparison of `yes` and `no`. A step further up goes through a block with one way to it, whose arm is found from `ends`.

#### `ir/src/function.hype`

```
/// By which arm of its end a block leads on.
@derive(Copy, Eq)
pub enum Arm { Jump, Yes, No }

impl End {
    /// The block it leads to by an arm, or `None` where it has no such arm.
    pub fn along(self: Self, arm: Arm) -> Option[BlockId]
    /// The same end with one arm led to another block.
    pub fn led(self: Self, arm: Arm, to: BlockId) -> Self
}

/// A place in a slot.
@derive(Copy, Eq)
pub struct SlotPlace { pub slot: Id[Slot], pub offset: u64 }

impl Function {
    /// The place of a slot that a value is the address of: a slot, or a sum of one and constants.
    pub fn slot_place(self: &Self, value: ValueId) -> Option[SlotPlace]
    /// A copy whose lists have room for what they hold and no more.
    pub fn fitted(self: &Self, heap: Heap) -> Self
}
```

- `led` panics where the end has no such arm. `slot_place` takes at most `STEPS_MAX` sums.
- `fitted` is the only form of a function that outlives the step that made it. `Functions.build` holds this: each list that a function enters is filled by `fitted`.

#### `ir/src/program.hype`

```
struct Worker {
    builder: Builder, rewriter: Rewriter, threader: Threader, searcher: Searcher, inliner: Inliner,
    /// The function that is worked on, and the one it is made of.
    work: Function,
    next: Function,
    made: Vec[(nth: usize, function: Function)],
    error: Option[(nth: usize, error: Unbuilt)],
}

impl Builder { pub fn build(self: &mut Self, program: &Program, instance: InstanceId, out: &mut Function) -> Result[(), Unbuilt] }
impl Inliner { pub fn expand(self: &mut Self, program: &Program, finished: &Finished, function: &Function, out: &mut Function) -> bool }

/// The simplified form of each instance that a program of this run reached.
export struct Forms { built: SideTable[Instance, Option[Function]] }
impl Forms { export fn new(heap: Heap) -> Self }
impl Functions {
    export fn build(heap: Heap, program: &Program, entry: InstanceId, verify: Verify, forms: Option[&mut Forms]) -> Result[Functions, Unbuilt]
}
```

- `work` and `next` keep their memory from one function to the next. Each `Worker` belongs to one thread.
- `out` is cleared by the callee. `expand` gives `false` and leaves `out` alone where nothing goes in.
- `Forms` holds what `build` and `simplify` give of an instance. That depends on the instance alone, so a second program takes it as it is.
  What `link_threads` changes and what inlining makes is never put in it.

#### `ir/src/run.hype`, under `@when(test) module`

```
/// How a run of a function in the form ended.
@derive(Eq, Show)
pub enum Ended { Returned(values: Vec[u64]), Panicked(kind: PanicKind), Stopped, OutOfSteps }

/// A call that was made, in the order of the calls.
@derive(Eq, Show)
pub struct Called { pub callee: Callee, pub args: Vec[u64] }

@derive(Eq, Show)
pub struct Trace { pub ended: Ended, pub calls: Vec[Called] }

/// Runs a function on the words given to its parameters, at most `STEPS_MAX` instructions of it.
pub fn trace(heap: Heap, function: &Function, given: &[u64]) -> Trace

/// A function with random ways between its blocks, of a fixed seed.
pub fn random_form(heap: Heap, seed: u64) -> Function
```

- `trace` runs words, scalar floats, slots, checks, calls and ways between blocks. A vector or an atomic operation panics as "the tests write no other".
- A call gives the number of the call as its result, so two runs that make the same calls get the same values.
- Integer operators go through `BinOp.eval_int` and floats through `eval_float` of `sema/src/value/`, the one place that says what an operator means.

#### `codegen/src/any_reg.hype`, `reg_set.hype`, `needs.hype`, `size.hype`

Moved as they are: `AnyReg`, `REGS_MAX`; `RegSet`, `RegsOf`, `NO_REGS`; `Needs`, `Need`; `multiple_from`, `saturating_add`. One addition in `any_reg.hype`:

```
/// The kind of register that holds a value of a class.
pub fn kind_of(class: Class) -> RegKind
impl AnyReg { pub fn kind(self: Self) -> RegKind }
```

- `kind_of` is one `match` over all classes, so a new class of `ir` does not compile until it says where it lies. `Class.Nothing` panics.
- `Registers.bank(self: &Self, kind: RegKind) -> &[AnyReg]` takes the kind in place of the class.

#### `codegen/src/plan.hype`

```
pub struct Plan { /* as now */
    /// The registers that the function writes and its caller has back, by their indexes.
    pub saved: Vec[AnyReg],
    pub saved_floats: Vec[AnyReg],
}
```

- Invariant: every register of `given_back(linkage)` that a step or an instruction writes is in one of the two. `Allocating.read` adds all it writes, and `check_plan` checks it.

#### `codegen/src/check_plan.hype`

```
@derive(Copy, Eq, Show)
pub enum Fault {
    Misread(at: ValueId, value: ValueId), MisreadAtEnd(block: BlockId, value: ValueId),
    WrongWay(from: BlockId, to: BlockId, value: ValueId), NotInMemory(value: ValueId),
    /// An instruction reads a value from a register that it writes before it read all.
    Overwritten(at: ValueId, value: ValueId),
    /// A value that is read is given in no register.
    NoRegister(value: ValueId),
    /// The result is in another register than the instruction gives it in.
    WrongResult(value: ValueId),
    /// The function's own parameters are not where its caller puts them.
    WrongStart(value: ValueId),
    NotSaved(value: ValueId),
}
```

#### `codegen/src/locate.hype`

```
/// The register that a step of a plan changes, and what it holds after.
fn change(registers: &Registers, regs: &[Option[ValueId]], action: Action) -> Option[(to: AnyReg, value: Option[ValueId])]
```

- The one place in the locator that says what `Move`, `Load`, `Remake` and `CopyWords` do. `act` and `go_aside` both ask it.
- Invariant: `reg_of` never names a scratch register. `give`, `lose` and `start_block` hold it through `fn is_home(registers: &Registers, reg: AnyReg) -> bool`.

#### `codegen/src/moves.hype`

```
pub struct Moves {
    /// Those to the stack that a call reads: nothing reads their places, so they go first and in one pass.
    passed: Vec[Move],
    list: Vec[Move],
}
```

#### `codegen/src/names.hype`, `codegen/src/writer.hype`, `codegen/src/compiler.hype`, `codegen/src/symbols.hype`

```
/// A function that no source file holds.
@derive(Copy, Eq, Hash)
pub enum RuntimeItem { Start, Panic, Main, ThreadEntry(runtime: InstanceId), FaultEntry(runtime: InstanceId), SignalReturn }

@derive(Copy, Eq, Hash)
pub enum Item { Runtime(item: RuntimeItem), Instance(value: InstanceId) }

/// The functions that a pass writes.
@derive(Copy)
pub struct Job {
    pub program: &Program,
    pub functions: &Map[InstanceId, Function],
    /// The order they are taken in: the largest first.
    pub order: &[InstanceId],
    pub registers: &Registers,
    pub verify: Verify,
}

/// What the code around a program's `main` depends on.
@derive(Copy)
pub struct Around { pub program: &Program, pub entry: InstanceId, pub os: Os, pub calls_library: bool }

impl[M: Machine] Writer[M] {
    pub fn write_all(self: &mut Self, job: Job, next: &Atomic[usize])
    pub fn write_runtime(self: &mut Self, around: Around, item: RuntimeItem)
    /// The function at `nth` of those written.
    pub fn written(self: &Self, nth: usize) -> WrittenFunction
}

/// A function's code and all that is told of it, as slices of the writer's lists.
@derive(Copy)
pub struct WrittenFunction {
    pub symbol: &Str, pub code: &[u8], pub caller: Caller, pub names: Run, pub links: &[Link],
    pub lines: &[CodeLine], pub scopes: &[ScopeAt], pub saved: &[SavedReg], pub returns: &[usize], pub shown: Shown,
}

impl[M: Machine + Send] Compiler[M] {
    pub fn compile(mut self: Self, program: &Program, functions: Functions, entry: InstanceId) -> Result[Object, CodegenError] uses Threads
}

impl Symbols {
    pub fn add(self: &mut Self, program: &Program, function: WrittenFunction, resolved: &[SymbolRef])
    pub fn finish(self: Self, program: &Program) -> Object
}
```

- `Compiler.compile` owns `Functions` and ends it once all code is written and before the first join.
- `Symbols.object` is private. `add` alone gives a function its saved registers, returns, rows and relocations, so none can go to the next function.
- The object is the same however the threads ran: `join` goes by the queue of `Symbols`, in the order each function is first named.

#### `codegen/src/arguments.hype`

```
pub struct Arguments { convention: &Convention, pub stack_size: u64, integer_next: usize, float_next: usize }
impl Arguments {
    pub fn of(convention: &Convention) -> Self
    pub fn next(self: &mut Self, class: Class, bytes: u64) -> ArgLoc
    pub fn next_variadic(self: &mut Self, class: Class) -> (loc: ArgLoc, also: Option[AnyReg])
    pub fn next_struct(self: &mut Self, parts: &[Leaf], into: &mut Vec[ArgLoc])
}
```

- The counters are of one convention, which the type now holds.

#### `codegen/src/runtime.hype`

```
pub struct Runtime[M] { asm: &mut M, names: &mut Names, registers: &Registers }
impl[M: Machine] Runtime[M] {
    pub fn run(self: &mut Self, main: Main)
    pub fn write_main(self: &mut Self, main: Main)
    pub fn end_told(self: &mut Self, line: NamedLine)
}
pub comptime STDERR: u64 = 2
/* EXIT_PANIC, PROT_READ, PROT_WRITE and NOT_MOVED too, as they are today in both folders */
```

- What both architectures do alike around `main`, said by `enter`, `leave`, `call`, `address_of` and `constant` of `Machine`. What names an instruction stays in the folder of its architecture.

#### `codegen/src/aarch64/assembler.hype`

```
/// How a conditional branch is written.
@derive(Copy, Eq)
enum BranchForm {
    /// One instruction, which reaches 1 MiB.
    Short,
    /// The inverse condition over a branch that reaches 128 MiB.
    Far,
}
```

- `Machine.finish` gives `Finished { Done, TooFar, TooLarge }`, and `Writer.write` emits a function again in `Far` on `TooFar`, once.

#### `link/src/parts.hype`

```
export comptime FunctionId = Id[Function]
export comptime DatumId = Id[Datum]
export comptime ImportId = Id[Import]
export comptime LibraryId = Id[Library]

export struct Function { /* as now */ }
export struct Datum { /* as now */ }
export enum DatumKind { /* as now */ }

/// A library that the loader finds. `None` is the system's own.
@derive(Copy, Eq)
export struct Library { pub name: Option[Run] }

@derive(Copy, Eq)
export struct Import { pub name: Run, pub library: LibraryId }
```

- What the rows of an object are, and what names them. It imports `collections`, `core` and `frame` alone.
- Each library is one row of `Object.libraries: Table[Library]`. `Object.add_import` finds or adds it, and a name that is the system's own library becomes the row `None`.

#### `link/src/placed.hype`

```
pub struct DataLayout { /* as now, from object.hype */ }
pub struct Addresses { /* as now, from object.hype */ }

/// An object, and where its code and its data are in memory.
@derive(Copy)
pub struct Placed { pub object: &Object, pub arch: Arch, pub data: &DataLayout, pub addrs: Addresses }

impl Placed {
    pub fn datum_address(self: Self, datum: DatumId) -> usize
    /// Appends the code to a file and fills in every address.
    pub fn put_code(self: Self, file: &mut File) -> Result[(), LinkError]
}
pub fn lay_out_data(heap: Heap, object: &Object) -> DataLayout
pub fn patch_data(object: &Object, layout: &mut DataLayout, addrs: Addresses) -> Result[(), LinkError]
```

- Made once by each writer, after `patch_data`, and passed on as one value.

#### `link/src/executable.hype`

```
/// The executable for `target`, which starts at the first function, and its debug file.
export fn link(heap: Heap, object: &Object, target: Target, name: &Str) -> Result[Linked, LinkError] uses Threads
```

- Panics for a pair of architecture and system that `codegen.compile` refuses. `LinkError` keeps the one case `TooLarge`.

#### `link/src/file.hype`, `link/src/crc32.hype`

```
impl File {
    pub fn with_room(heap: Heap, size: usize) -> Self
    /// Leaves room for the length of a section of DWARF, and gives where it is.
    pub fn begin_section(self: &mut Self) -> usize
    pub fn end_section(self: &mut Self, at: usize) -> Result[(), LinkError]
}

/// Goes on with a CRC-32 of the reflected polynomial 0xedb88320 over more bytes.
pub fn update(value: u32, bytes: &[u8]) -> u32
```

- The tables of `update` are one `comptime` array. ELF starts at all ones and inverts the end, a PDB starts at 0.

#### `link/src/pdb/variables.hype`, `link/src/pdb.hype`, `link/src/row.hype`

```
/// What an address counts from, in what the records can say.
@derive(Copy, Eq)
enum CountsFrom { Reg(number: u8), Frame }

@derive(Copy, Eq)
enum Said {
    General(number: u8), Float(number: u8),
    /// So far from where the base points.
    Past(base: CountsFrom, offset: i64),
    /// So far from the address that is so far from where the base points.
    Behind(base: CountsFrom, offset: i64, past: i32),
}

/// The strings of a PDB, and where each source's name starts.
struct Strings { file: File, offsets: Vec[usize] }

/// The row that a function's body starts at, or `None` for one with no body.
pub fn body_row(rows: &[Row]) -> Option[Row]
```

- Every `Said` with the base `Frame` takes its code from `add_framed`, which leaves out where the frame pointer is the caller's.
- `Row.is_prologue_end` goes. `body_row` is the one place that says which row it is.

### Ownership graph

```
compile (codegen)                                        ownership
├─ owns Functions { list: Map[InstanceId, Function] }    moved into Compiler.compile, ended before the join
└─ owns Compiler[M]
   ├─ owns Registers                                     lent & to every thread
   ├─ owns Symbols
   │  └─ owns Object                                     private; moved out by finish
   └─ owns Vec[Writer[M]] (up to 64)                     ═ each &mut to one thread of one Threads.each
      ├─ owns M (assembler), Selected, Allocator, Plan, Frame, Locator
      └─ owns its written functions                      handle Id[Named] → Writer.names

Functions.build (ir)                                     ownership
├─ owns Vec[Worker] (up to WORKERS_MAX)                  ═ each &mut to one thread
│  └─ owns work, next: Function                          buffers, kept from one function to the next
├─ owns Finished { functions: Vec[Function], facts, going, places }    lent & to the threads of a layer
└─ borrows Forms (from the caller, for the call)         absent for a single program

link (link.executable)                                   ownership
├─ borrows Object (from the driver, for the call)
├─ owns DataLayout                                       lent & by Placed once it is patched
├─ Placed { &Object, &DataLayout, Addresses }            by value, lent to threads
├─ owns File (the executable), owns DebugFile
└─ gives Linked { executable, debug, debug_path }
```

Shared ownership in the code of today. There is no reference count, mutex, cell or raw pointer in the three packages.

| Where | What | Verdict |
|---|---|---|
| `ir/src/program.hype:320` | `next: Atomic[usize]` in `by_all`, lent to the threads of one call | Kept. Threads take numbers from it, and no one thread can own it. |
| `codegen/src/compiler.hype:105` | the same in `Compiler.write` | Kept, for the same reason. |
| `ir/src/program.hype:380` | `&Finished`, read by all threads of a layer | Kept. It is a borrow for one `Threads.each`, and one thread writes after it. |
| `codegen/src/compiler.hype:92` | `&Program`, `&Functions`, `&Registers` in a `Job` | Kept as borrows. `Functions` gets one owner that ends it. |

### Call graph

```
codegen.compile(heap, &Program, InstanceId, Verify) -> Result[Object, CodegenError]           [fails: CodegenError]
├─ ir: Functions.build(heap, &Program, entry, verify, forms) -> Result[Functions, Unbuilt]    [fails: Unbuilt]
│  ├─ build_all: Threads.each(workers)
│  │  ├─ Builder.build(&mut self, &Program, InstanceId, &mut Function) -> Result[(), Unbuilt]
│  │  ├─ simplify(steps, &mut Worker, instance): rewrite, thread, join, up to 8 times
│  │  └─ Function.fitted(&self, heap) -> Function                                             [alloc: once a function]
│  ├─ link_threads, then Steps.hold of each function it changed
│  ├─ inline_layer, callees first: Threads.each(workers)
│  │  ├─ Inliner.expand(&mut self, &Program, &Finished, &Function, &mut Function) -> bool
│  │  └─ simplify, Function.fitted
│  └─ last search and rewrite: Threads.each(workers), Function.fitted where it changed
└─ codegen: Compiler.compile(self, &Program, Functions, InstanceId) -> Result[Object, CodegenError]
   ├─ Writer.write_all(&mut self, Job, &Atomic[usize])                      one Threads.each over all functions
   │  └─ select → allocate → [verify → check_plan] → lay_out → emit → finish → tell
   ├─ Functions ends here
   ├─ join, in the order of the queue, on one thread
   │  ├─ Writer.write_runtime(&mut self, Around, RuntimeItem)               as one is first named
   │  ├─ Symbols.resolve(&mut self, &Program, &Names, Named) -> SymbolRef
   │  └─ Symbols.add(&mut self, &Program, WrittenFunction, &[SymbolRef])
   └─ Symbols.finish(self, &Program) -> Object

link.executable.link(heap, &Object, Target, &Str) -> Result[Linked, LinkError]                [fails: LinkError]
├─ elf.link | macho.link | pe.link
│  ├─ placed.lay_out_data(heap, &Object) -> DataLayout
│  ├─ the format's addresses and tables, each check of size on an exact number
│  ├─ placed.patch_data(&Object, &mut DataLayout, Addresses) -> Result[(), LinkError]
│  ├─ File.with_room(heap, size), Placed.put_code(self, &mut File) -> Result[(), LinkError]
│  ├─ dwarf.sections(heap, Placed) | pdb.write(heap, &Object, headers)                        Threads
│  └─ identity.identify(heap, &mut [u8], usize, &mut DebugFile)                               Threads
└─ Linked
```

No package of the three does I/O. The driver writes both files.

### Module layout

```
ir/src
├─ build/convert.hype     conversions, and what float_bounds.hype holds today
├─ build/call.hype        calls, and values on their way to and from C
├─ run.hype               the interpreter of the form for tests, @when(test) module
├─ run/tests.hype         each step held to change nothing that a function does
└─ inst.hype              also Leaf, beside Access; Class.of_lanes

codegen/src
├─ any_reg.hype, reg_set.hype, needs.hype, size.hype      leaves, out of registers.hype and frame.hype
├─ runtime.hype           what both architectures do around `main`
├─ select/tests.hype, lives/tests.hype, moves/tests.hype
├─ draft.hype             @when(test) module
├─ aarch64/assembler/tests.hype
├─ x86_64/address.hype    Address, Index
└─ system.hype            deleted: target.platform.Os

link/src
├─ parts.hype, placed.hype, executable.hype, crc32.hype
├─ elf/section.hype       Part, Section, Segment, Header, their constants and `put_*`
├─ macho/commands.hype, macho/fixups.hype, macho/signature.hype
├─ dwarf/numbers.hype     the constants of the format, `abbreviation`
├─ dwarf/written.hype     Written, List, ListLink
└─ pdb/numbers.hype       the constants that a part of `pdb` and `pe` share
```

Dependencies, each line on what is above it:

```
codegen   reg → any_reg → reg_set → needs
          size                                  (no imports of the package)
          any_reg, size → arguments;  arguments, reg_set → registers
          any_reg → plan;  plan, size → frame
          registers, needs, plan → moves, select, allocate, check_plan, locate, emit → writer → compiler → compile
          machine → runtime → aarch64.*, x86_64.* → compile

link      frame, row, types, file, error, linked, crc32
          frame → parts → relocation, variable → object → placed, scopes → spans
          placed, spans → dwarf.{frames, places};  dwarf.numbers, dwarf.written → dwarf.{variables, types} → dwarf.functions → dwarf
          pdb.numbers → pdb.records → pdb.{types, variables, symbols, rules} → pdb
          elf.section → elf.{dynamic, moved};  elf.section, dwarf → elf.debug_file → elf
          macho.commands → macho.{fixups, signature};  macho.commands, dwarf → macho.debug_file → macho
          pdb → pe;  elf, macho, pe → executable
```

Rings that stay, each one unit split over files: the assembler of an architecture with its `vector` and its runtime folder; `ir/src/build.hype` with
`ir/src/build/*`, free functions over `&mut Building`; `ir/src/{inst,function,variable}.hype`, whose rows hold ids of each other.

### Decisions

- **A way is a block and an arm.** Refused: a block alone, by which one arm's knowledge changes both; the way left for the next round where the
  other arm changed, which spends the 8 rounds of `simplify`. LLVM has the same care in another form: of an edge that is not the only one between its two blocks, its dominator tree says
  that it [can never dominate a use](https://github.com/llvm/llvm-project/blob/main/llvm/include/llvm/IR/Dominators.h).
- **A block is written only where the block right above it in the tree of dominators was.** Every way to a block goes through its dominator, so a block under a dead one is dead. Refused: all
  ways found before the walk, which `ir/AGENTS.md` refuses already. My own reasoning, from what a dominator is.
- **One route for the registers to save.** What `Allocating.read` calls written is what is saved, if the caller has it back. Refused: a
  special case for each kind of loss, of which one was missing. [Windows](https://learn.microsoft.com/en-us/cpp/build/x64-software-conventions) keeps `rdi`, `rsi`
  and `xmm6` to `xmm15`; [aarch64](https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst) keeps `x19` to `x28` and the low 64 bits of `v8` to `v15`, which no value is put in here.
- **The steps of `ir` are held by what a function does.** A random function is run before and after each step. Cranelift does so: its fuzzer [compares a function in its interpreter with the
  optimized one](https://github.com/bytecodealliance/wasmtime/blob/main/fuzz/fuzz_targets/cranelift-fuzzgen.rs), drops a run that is out of steps, and does the same with compiled code.
  Refused: more blessed text, which kept the wrong result as right; a prover as LLVM's Alive2, a dependency and a second model of the form.
- **A meaning is compared where it is stated twice.** Each operation is computed at compile time and by a run, in one program that prints both. No second compiler is needed.
  [Csmith](https://users.cs.utah.edu/~regehr/papers/pldi11-preprint.pdf) found more than 325 bugs by comparing results of random programs, and says that fixed suites are not enough.
- **The checker of a plan holds everything that `Needs` says.** As [regalloc2's](https://github.com/bytecodealliance/regalloc2/blob/main/src/checker.rs), which checks the constraint of each operand and
  forgets what a clobbered register held.
- **A finished function is copied into lists of its own size.** The copy takes the time of 139 MiB once and gives back 253 MiB. Refused: a function on `Vec.shrink`, which `core` has not, and
  which copies too; one arena for all functions, by which one that inlining replaces keeps its memory. The buffers stay with the thread, as in Go's
  [`Cache`](https://github.com/golang/go/blob/master/src/cmd/compile/internal/ssa/cache.go).
- **All functions are written in one pass, the largest first, and joined after it.** `Functions.list` holds exactly those that are reached. Go
  [compiles the longest first](https://github.com/golang/go/blob/master/src/cmd/compile/internal/gc/compile.go) "to avoid stragglers". Refused: rounds by who names whom, 19 for the compiler, 8 of them of under 128 functions.
  Cost: all code is held twice for the time of the join, some 9 MB for the compiler.
- **Moves to the stack are a list of their own, and those to registers stay a search.** Registers are some 30, so the search is short, and nothing reads what is passed. Refused: the
  worklist of [Boissinot and others](https://inria.hal.science/inria-00349925), linear for all moves, until a program with thousands of block parameters in memory shows a need.
- **The debugger is never told of a scratch register.** A value that lies only there is gone. Refused: the register shown for the time of the ring, one instruction long, which every later instruction has to end.
- **`object` holds what the backend made, and `executable` decides who writes it.** Refused: a file with the ids alone, which leaves the ring, as an id names its row's type.
- **No second trait for the runtime.** Refused: `Runtime[M]` over a trait `Entry` with five methods. It costs more lines than the 40 that are alike.
- **`next_multiple` and `multiple_from` stay two functions.** The first stops the linker where it overflows. The second saturates, so that the bound of a frame refuses it.
- **Names stay where they are used in the DWARF.** Most are nearly as short as the four bytes of an offset. A string section saves 0.7 MB of the 12.9 MB of the compiler's `.debug_info`, 5%. The reason in `link/AGENTS.md` changes, not the form.
- **A conversion of an integer to a float clears its register first.** [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/test/CodeGen/X86/break-false-dep.ll) puts an `xorps` before `cvtsi2sd` for the same reason. Measured: 0.87 against 3.7 ns a pass of a
  loop, on a high-end laptop CPU.
- **Inlining adds at most 1 KiB in sum to a function that is in a ring of calls**, and has no sum elsewhere. LLVM has the same number [for a recursive caller alone](https://github.com/llvm/llvm-project/blob/main/llvm/include/llvm/Analysis/InlineCost.h), though for each callee. Refused: a sum for every function, a second number with no measured reason; the limit on each callee alone, by which the depth of a recursion goes by how many calls it holds.
- **A function for aarch64 may have 128 MiB**: one whose branches do not reach is written once more, with the inverse condition over a `b`, as LLVM's [`BranchRelaxation`](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CodeGen/BranchRelaxation.cpp) does it. Refused: 1 MiB for aarch64, as today, or for every processor, by which a program builds on one and not on the other, or one that builds today is refused. Cost: a second pass over such a function alone.
- **The compiler keeps nothing between two runs for now**, and the first thing it will keep is that a package was found right. Not in this plan.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

Batches 1 to 5 fix programs that are built wrong, and each has its own case. Batches 14 to 18 fix the other bugs and need nothing before them unless they say so. They may go before the moves of 6 to 8.

A case in `tests/run/` is held by both compilers, and the bootstrap writes its `.out`. The bootstrap gives the right results of batches 1 and 3 when run. Each case below is new for both compilers, and no code of `compiler/c` changes in this area. A case with an `f16` is of
`compiler/hype` alone, as `tests/AGENTS.md` has it.

### Programs that are built wrong

#### backend-1. Lead one way past a test, and not both
Files: `ir/src/thread.hype`, `ir/src/function.hype`, `tests/run/shared_ways.hype`, `tests/run/shared_ways.out`
Needs: nothing      Waits for the owner: nothing
- [ ] `ir/src/thread.hype:250`: `lead_past` decides a test by one arm of the way's end, then changes every arm that leads to the block now. Where both arms of a branch come to lead there in one walk, the second arm goes where only the first may.
      A right program then takes the wrong branch. `--verify` sees nothing, as the result is well formed. Target: `lead_past` goes over the arms of `self.ends[way]` that led to `id` as the walk began. It decides by `WayTo(from: way, arm:)` and sets that arm alone, by `End.led`, and only
      where `function.blocks[way].end.along(arm)` is still `id`. `decided` takes the `WayTo`.
      Test: `tests/run/shared_ways.hype` with `f`, whose body is `if y || x != 5 { if x == 5 { return 1 } }` and then `if x == 7 { 2 } else { 3 }`, and `g`, the same by a `loop` with two `break`s, each `@cold`. It prints `f(7, false)`, `f(5, false)`, `f(5, true)`, `f(6, false)`: `2 3 1 3`, and the same of `g`: `2 3 1 3`. Today
      one of the two functions gives 3 for the first.

#### backend-2. Double the bits of an `f32` in 32 bits
Files: `ir/src/build.hype`, `ir/src/float_bounds.hype`, `tests/run/half.hype`, `tests/run/half.out`, `tests/run/panic_from_f16.hype`, `tests/run/panic_from_each_f16.hype` with their `.out`, `library/core/src/half.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `ir/src/build.hype:1201`: `fit` drops the sign of a float by adding its bits to themselves in 64 bits. The sign of an `f32` then stays as bit 32, so each `f32` of -65,520 and below passes for one that fits an `f16`: `f16.checked_from(-70_000.0_f32)` is `Some(-inf)`, and `f16.from` does not panic. Target:
      `past(from, to)` gives `(ty: IntType, first: u64, len: u64)`, with `ty` `u32` for an `f32` and `u64` for an `f64`. `fit` doubles by `Op.Int(op: BinOp.AddWrapping, ty:, lhs: bits, rhs: bits)`. The subtraction after it stays in 64 bits, as both sides are then below 2^32 or whole.
      Test: `tests/run/half.hype` prints `f16.checked_from` of `-65_519.0_f32`, `-65_520.0_f32` and `-70_000.0_f32`, each through a `@cold` function: `Some(-65500.0) None None` (-65,504 is shown as the shortest text that reads back). `tests/run/panic_from_f16.hype` prints `f16.from(-65_519.0_f32)`, `-65500.0`, and then
      panics at `f16.from(-65_520.0_f32)` with `integer overflow` and status 101, and `tests/run/panic_from_each_f16.hype` does the same with `Simd[f16, 4].from_each` of four such numbers. `library/core/src/half.hype:187` tries `-*value` beside `*value` for the three `f32`s, as it does above for `f64`.


#### backend-3. Compare a hidden tag in the bytes it has
Files: `ir/src/build.hype`, `tests/run/hidden_tags.hype`, `tests/run/hidden_tags.out`, `compiler/hype/sema/src/value/tag.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `ir/src/build.hype:785`: where three or more variants share a tag in a signed integer, `variant_test` takes the first number from the held one in 64 bits. A held `i7` with the byte 0x80 is loaded as -128, so -128 - 64 is no small number and the variant is taken for the one with a value. A `match` goes the wrong way, and the end of the enum
      ends a value that nobody made. Target: in that branch alone, and only for a scalar with a sign, `nth` goes through `Op.Extend` to the integer without a sign of the same bytes. Refused: a load without a sign, which would add an instruction to each read of an `Option[i7]`.
      Test: `tests/run/hidden_tags.hype` gets `enum Many { Held(a: i7), V0, …, V64 }`. Its numbers are 0x40 for `V0` to 0x80 for `V64`, so `V63` has 0x7f and `V64` is the first past the sign bit. A `@cold` function says which are `Held`: of `V64`, `V63`, `V0`, `Held(-64)`, `Held(63)` it prints `false false false true true`.
      A second enum holds a struct of an `i7` whose `destroy` prints. The end of its `V63` and its `V64` prints nothing, that of `Held(1)` prints one line. The test in `compiler/hype/sema/src/value/tag.hype:69` gets an `i7` with 66 variants: the number of the last is 0x80, and `variant(0x80)` is 65.

#### backend-4. Save every register that a function called by C writes
Files: `codegen/src/allocate.hype`, `codegen/src/plan.hype`, `codegen/src/allocate/tests.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `codegen/src/allocate.hype:141`: what to save is found by three routes: the registers a value is put in, the scratch register of floats, and, where a call returns, all that a call loses. A register that another instruction loses is in none. `lt_each` of `u64` parts writes `xmm14`, which Windows has a function give back. So an
      `extern fn` with one builds to code that changes a number of its C caller, and `--verify` ends the compiler with `NotSaved`. An `extern fn` whose only call is a panic has the same fault with `rdi` and `rsi`. Target: `Allocating.read` does `self.saved = self.saved.with_all(written.common(self.given_back))` once `written` has
      `needs.lost`, each `Need.In` and each `Pass` to a register. The block at `:141-144` goes. `mark` and the scratch register of floats stay. The comment of `Plan.saved` says "the registers it writes".
      Test: `is_planned` in `codegen/src/allocate/tests.hype:109` takes the linkage and the system, and the sweep runs x86-64 on Linux and Windows and aarch64 on Linux and macOS, each as its own and as one that C calls. A function of one `Op.Vector(op: .Lt, lanes: .U64)`, called by C on Windows, has
      `saved_floats` of exactly `xmm14`, `xmm15`, and on Linux none. One that ends in a call that does not return, with two arguments, has `saved` of exactly `rsi`, `rdi` in the order of their indexes.
      By reading for a run with a caller in C: that needs Windows, where `tests/harness/tests/hype/random_calls.rs` makes such calls. Its functions that C calls get a comparison of `u64` parts.

#### backend-5. Leave out a dead part with a loop that has two entries
Files: `ir/src/rewrite.hype`, `ir/src/writer.hype`, `tests/run/dead_waits.hype`, `tests/run/dead_waits.out`
Needs: nothing      Waits for the owner: nothing
- [ ] `ir/src/rewrite.hype:226`: a block that no written way leads to is still written where a later block leads to it, for the sake of functions that wait. That later block may be dead itself. A dead loop with two entries, as a function that waits in a loop has, is then written. The compiler panics with "a block that is led to is written" or, by reading, builds
      a live block without its code. Target: `Rewriter.block` returns at its start where `id != ENTRY` and the block right above it, `self.dominators.above(id)`, was not written. `ir/src/writer.hype:109`: `Writer.start` asserts that the block before it was ended, so the second result stops the compiler and is not built.
      Test: `tests/run/dead_waits.hype` has the head of `tests/run/async_frames.hype`, a function `is_on` that gives `false`, and two `@cold` functions. Each calls, `if is_on()`, a function that runs a closure which waits three times in a loop: one resumes it until it is over, the other once. It prints `7 7`, what each gives where `is_on` does not
      hold. Today each of the two stops the compiler. In `ir/src/rewrite.hype` a unit test over `dominators.graph(heap, &[&[1, 2], &[], &[3, 4], &[4], &[3]])`, whose first test always holds: 2, 3 and 4 are dead, and one block is left, which ends in `Stop`.

### Import cycles of `link` and `codegen`

#### backend-6. Part the object from what writes it
Files: `link/src/object.hype`, `link/src/parts.hype`, `link/src/placed.hype`, `link/src/executable.hype`, `link/src/relocation.hype`, `link/src/variable.hype`, `link/src/dwarf/places.hype`, the files of `link` and `codegen` that import the moved names, `compiler/hype/driver/src/executable.hype`
Needs: nothing      Waits for the owner: nothing
Moves alone, with no change in what is built.
- [ ] `link/src/object.hype:473`: `Object.link` calls the writers of the three formats, which all read `Object`. So 25 files with 7,910 lines import each other, and `codegen`, which needs the data alone, depends on every format. Target: `link/src/executable.hype` with `link(heap, object, target, name)`.
      `compiler/hype/driver/src/executable.hype:53` is its one caller, and the test at `link/src/object.hype:606` moves along. The largest ring left has 6 files. Test: that test, and the bytes of `hype` are the same before and after.
- [ ] `link/src/relocation.hype:5`, `link/src/variable.hype:7`: both import `object` for the ids of its rows, and `object` imports both. Target: `Function`, `Datum`, `DatumKind`, `Import` and the three ids go to `link/src/parts.hype`.
- [ ] `link/src/object.hype:95-160`, `:494-575`: the layout of the data and the filling in of addresses stand between the rows of the object. Target: `DataLayout`, `Data`, `Addresses`, `lay_out_data`, `patch_data` and `patched_code` go to `link/src/placed.hype`, with `Placed` of `link/src/dwarf/places.hype:57`.

#### backend-7. Part each format's numbers from its writer
Files: `link/src/dwarf.hype`, `link/src/dwarf/*`, `link/src/pdb.hype`, `link/src/pdb/*`, `link/src/pe.hype`, `link/src/elf.hype`, `link/src/elf/*`, `link/src/macho.hype`, `link/src/macho/*`
Needs: backend-6      Waits for the owner: nothing
Moves alone.
- [ ] `link/src/dwarf.hype`, `link/src/pdb.hype`, `link/src/elf.hype`, `link/src/macho.hype`: the parts of each format import its constants and its `Section` from the file that calls them, four rings of 2 to 6 files. Target: `dwarf/numbers.hype`, `dwarf/written.hype`, `pdb/numbers.hype`, `elf/section.hype` and `macho/commands.hype`, as section 2 lists them.
- [ ] `link/src/macho.hype:371`, `:515`: 920 lines hold the commands, the table of what the loader fills in, the signature and the layout. Target: `macho/fixups.hype` and `macho/signature.hype` too. `link` and `Layout` stay.
- [ ] `link/src/pdb.hype:61`, `:63` and `link/src/pe.hype:55`, `:63`: `SECTION_HEADER_LEN` and `IMAGE_FILE_MACHINE_AMD64` are stated in both. Target: `pdb/numbers.hype` has them, and `pe` imports it.
      Test for the batch: a search of the imports finds no ring in `link/src`, and the bytes of `hype` for the four targets with debug files are the same.

#### backend-8. Part the names of registers from what is made of them
Files: `codegen/src/registers.hype`, `any_reg.hype`, `reg_set.hype`, `needs.hype`, `size.hype`, `arguments.hype`, `frame.hype`, `select.hype`, `select/tests.hype`, `lives.hype`, `lives/tests.hype`, `draft.hype`, `system.hype`, `x86_64/address.hype`, `x86_64/encoding.hype`, `x86_64/inst.hype`, all in `codegen/src`, and the files that import them
Needs: nothing      Waits for the owner: nothing
Moves alone.
- [ ] `codegen/src/registers.hype:1`, `arguments.hype:7`, `:11`, `frame.hype:9`, `plan.hype:8`: `registers` needs a `Convention`, `arguments` needs `AnyReg` and a sum of `frame`, `frame` needs `Plan`, and `Plan` needs `AnyReg`. Target: the four leaves of section 2. Both cuts are needed, the sum and `AnyReg`.
- [ ] `codegen/src/select.hype:1`, `:27`, `codegen/src/lives.hype:8-20`: two modules that know no machine import both assemblers for their tests. Target: `select/tests.hype` and `lives/tests.hype`, under `@when(test) module`. `codegen/src/draft.hype` gets that line too, as every use of it is in a test.
- [ ] `codegen/src/x86_64/encoding.hype`: it imports `Address` and `Index` from `inst`, which imports it. Target: `x86_64/address.hype`.
- [ ] `codegen/src/system.hype`: `System` has the three variants of `target.platform.Os`, and `codegen/src/compile.hype:31` maps one to the other. Target: `Os` in the 14 files, and `compile` keeps the check of the pair. The arms that panic stay.
      Test for the batch: a search finds the assembler of each architecture, with its `vector` and `runtime`, as the only ring in `codegen/src`.

### Tests that would have found them

#### backend-9. Hold each step of `ir` to what a function does
Files: `ir/src/run.hype`, `ir/src/run/tests.hype`, `ir/src/writer.hype`, `ir/src/thread.hype`, `ir/src/search.hype`, `ir/src/dominators.hype`
Needs: backend-1, backend-5      Waits for the owner: nothing
- [ ] `ir/src/writer.hype:467`: `eval` runs one block for the tests of the writer, and no test runs a function over its blocks. No step that changes ways has a unit test. Target: `ir/src/run.hype` as in section 2. The tests of the writer use `trace`, and `eval` goes.
      Test: a function that adds 1 to a slot in a loop until it is its parameter, then calls with it: for 3, `Returned([3])` with one call `[3]`; for a limit of steps too small, `OutOfSteps`; a check that fails, `Panicked(Overflow)` and no later call.
- [ ] `ir/src/thread.hype`, `rewrite.hype`, `joins.hype`, `search.hype`, `inline.hype`: nothing holds that they keep what a function does. Target: `ir/src/run/tests.hype`. `random_form` makes 10 blocks with two parameters. A test compares a parameter or a constant with a constant from 0 to 3 by `Eq`, `Ne` or `Below`. A block may write a slot, read it, call with its number, or check. Half of the forms lead forward only, half anywhere.
      Test: 400 forms of fixed seeds, and for each all 25 pairs of words from 0 to 4: `trace` is the same before and after `rewrite`, after `thread` with a `rewrite`, after `join` with a `rewrite`, after `search` with a `rewrite`, and after `expand` into a function that calls the form. `verify` holds each result. A pair that is `OutOfSteps` before is left out, and a count says that at least half are not.
      By hand, the form of `f` in `tests/run/shared_ways.hype` after its first round: `0: y != 0 → 2, 1`, `1: x != 5 → 2, 3`, `2: x != 5 → 3, 4`, `3: x != 7 → 5, 6`, where 4, 5 and 6 return 1, 3 and 2. After `thread`, (7, 0) gives 2, (7, 1) 2, (5, 0) 3, (5, 1) 1 and (6, 0) 3.
- [ ] `ir/src/search.hype:392`: the test of a chain counts instructions and not where a word leads. Target: in the same test, `trace` for the words 9, 10, 11, 45, 79, 80 and 81: the return of its own block for 10 and 80, and that of no case for the others, before and after.

#### backend-10. Compare each operation at compile time with a run
Files: `tests/run/comptime_integers.hype`, `comptime_conversions.hype`, `comptime_halves.hype`, `comptime_floats.hype`, `comptime_tags.hype`, each with its `.out`, all in `tests/run`
Needs: backend-2, backend-3      Waits for the owner: nothing
- [ ] `tests/run/half.hype:23`: what an operation means is written in `compiler/hype/sema/src/value/` for the interpreter and in `ir/src/build.hype` with `codegen` for a run. One case compares the two, for `f16` alone. Target: five cases by its pattern. One function for each operation gathers a hash over a table of numbers. The program prints the hash of a `comptime` constant and the one of a run
      whose numbers went through `hidden_address`, and `true` where they are equal.
      Test, the tables:
      `comptime_integers`: each operator, shift and count at widths 1, 7, 8, 9, 31, 32, 33, 63 and 64, with and without a sign, over the least, the least plus 1, -1, 0, 1, the largest less 1 and the largest, with `checked_` forms where an operator may panic.
      `comptime_conversions`: `from` where it fits, `checked_from` and `wrapping_from` for each pair of `i7 u8 i32 u64 f32 f64 char`, over both bounds of the narrower type and their neighbours, both signs, infinities and NaN.
      `comptime_halves`: the same with `f16`, a case of its own, for `compiler/hype` alone.
      `comptime_floats`: `+ - * /`, `mul_add`, `sqrt`, rounding and comparisons, over zeros of both signs, the least and the largest number, infinities and NaN, each NaN counted as one.
      `comptime_tags`: enums of 2, 3 and 66 variants over `bool`, `char`, `i7`, `u7`, `i63` and a reference, at the first, the last and the two numbers on each side of the sign bit.
      Each prints two equal hashes and `true`. Planted: with backend-2 or backend-3 taken back, `comptime_halves` or `comptime_tags` prints `false`.

#### backend-11. Let the checker of a plan hold all that `Needs` says
Files: `codegen/src/check_plan.hype`, `codegen/src/allocate/tests.hype`, `codegen/src/moves.hype`, `codegen/src/moves/tests.hype`, `codegen/src/frame.hype`, `codegen/AGENTS.md`
Needs: backend-4, backend-8      Waits for the owner: nothing
- [ ] `codegen/src/check_plan.hype:203`: `inst` never reads `needs.result`. A plan with the quotient in `rbx`, or the two results of a call exchanged, passes. Target: `Fault.WrongResult` where `needs.result` names another register than `plan.given`.
- [ ] `codegen/src/check_plan.hype:232`: an operand that may be in any register is accepted in one that the instruction overwrites before it read all. Target: for `Need.Any`, `Fault.Overwritten` where the register is in `needs.lost`, or is a `Need.In` or a `Pass` of another value. The use at `:224` becomes `NoRegister`.
- [ ] `codegen/src/check_plan.hype:84`: what the first block begins with is taken for true. Target: each `Held` of `starts[ENTRY]` is held to `selected.incoming`, and the parameters that came on the stack to `plan.came_on_stack`: `Fault.WrongStart`.
- [ ] `codegen/src/check_plan.hype:152`, `:203`: a value in a scratch register stays there over an instruction, though the instruction may use that register on its way. Target: `.Inst` and `.Remake` set `registers.scratch` and `registers.float_scratch` to nothing.
      Test: the sweep in `codegen/src/allocate/tests.hype:130` also changes, one at a time, `given` of each value with a fixed result (`WrongResult`), a register of `reads` to one that is lost (`Overwritten`), two of `starts[ENTRY]` exchanged (`WrongStart`), and puts a read of a scratch register after an instruction (`Misread`).
- [ ] `codegen/src/allocate/tests.hype:109`: the function that is planned has a quotient, a remainder and a call, and no other instruction that asks for a register. Target: a table of `Op`s added to `crowded`: `MulWide`, `AtomicCompareSwap`, `Syscall`, a `Mul` of `u64` with its check, and `Vector(Lt, U64)`.
- [ ] `codegen/src/moves.hype:308`: the moves are held by a dozen lists. Target: all maps from 4 places, two registers and two in memory, to 5 sources, those four and one that is made again: 5^4 = 625 lists. Test: each ends with every place holding what its source held before.
- [ ] `codegen/src/frame.hype:114`: no test asks where saved floats are. Test: with `rbx` and two floats saved and 24 bytes of slots, `saved_float(0)`, `saved_float(1)` and `saved_float_below` differ by 16 and lie below the 8 bytes of `rbx`, by numbers written out by hand.

#### backend-12. Hold the other targets to their own code
Files: `tests/harness/tests/hype/self_hosted.rs`, `tests/run/called_by_system.hype`, `tests/run/called_by_system.out`, `tests/ir/numbers.hype`, `tests/ir/vectors.x86_64-linux.ir`, `tests/ir/numbers.x86_64-linux.ir`, `tests/ir/called_by_c.x86_64-windows.ir`
Needs: backend-4, backend-11      Waits for the owner: nothing
- [ ] `tests/harness/tests/hype/self_hosted.rs:684`: each case of `tests/run/` is built with `--verify` for this machine and one other target, and CI has a machine for each target. That is decided in `tests/harness/AGENTS.md`, as all cases for all targets take the suite past its 30 seconds. The fault of backend-4 was missed for another reason: no case has a function that C calls and that compares `u64` parts.
      Target: the decision stays. `tests/run/called_by_system.hype` has one `extern fn` for each way to lose a register: a comparison of `Simd[u64, 4]`, a quotient, a call, a call that panics, and more floats than an instruction leaves. `EVERY_TARGET`, a list of names in the harness, says which cases are built for all four targets: this one, `simd_instructions` and
      `integer_edges`, 6 builds more. Test: with backend-4 taken back, the suite fails on every machine with `NotSaved` for x86_64-windows.
- [ ] `tests/harness/tests/hype/self_hosted.rs:434`: every form in `tests/ir/` is of aarch64-linux, and five places of the builder make other instructions for x86-64. Target: `ir()` gives a second `Outcome` for three cases, with the target in the extension: `vectors` and `numbers` for x86_64-linux, `called_by_c` for x86_64-windows. Test: `tests/ir/numbers.hype` gets a product of two `u64` whose halves are both read; its form has a `MulWide` for x86_64-linux and none for aarch64-linux.

#### backend-13. Hold a function of the form to its signature
Files: `ir/src/verify.hype`, `ir/src/program.hype`, `ir/src/dump.hype`, `ir/src/inst.hype`
Needs: backend-9, backend-12      Waits for the owner: nothing
- [ ] `ir/src/verify.hype:158`, `:270`: a function may return, take or pass another number of values than its signature has, or of other classes, and `--verify` says nothing. A step that puts one function into another makes such mistakes. Target: `Steps.hold` gives `verify` the program and the instance. New faults `WrongReturn(block)`, `WrongParams`, `WrongArgument(call, nth)` for calls of `Callee.Function`, by the leaves of
      `Leaves.passed`; `NoCall` where a call has more `Given`s than results; `NoSlot(value)`. Test: the table in `ir/src/verify.hype:371` gets one case of each, and the right form beside it passes.
- [ ] `ir/src/program.hype:230`: `link_threads` changes the callee of calls, and nothing holds the result. Target: `steps.hold("link threads", …)` for each function it changed. Test: that of `NoSlot` and the others above.
- [ ] `ir/src/dump.hype:157`: the text of a `MulWide` leaves out the two values it gives, so x86-64 text has values that no line defines. Target: `Op.gives_after(self) -> bool`, for `.Call(..) | .MulWide(..)`, asked here and in `ir/src/verify.hype:130`. Test: `tests/ir/numbers.x86_64-linux.ir` prints its `MulWide` with two names on the left, as a call with two results.

### Memory of the build

#### backend-14. Keep a finished function in lists of its own size
Files: `ir/src/function.hype`, `ir/src/program.hype`, `ir/src/build.hype`, `ir/src/inline.hype`, `ir/src/rewrite.hype`
Needs: driver-26, for `Table.fitted`      Waits for the owner: nothing
- [ ] `ir/src/program.hype:274`, `:405`, `ir/src/rewrite.hype:150`: each step writes into a buffer that grew by doubling, and the function takes the buffer along. In a build of the compiler `Functions.list` has 3,628 functions with 392 MiB of lists, of which 253 MiB hold nothing. The build's peak of 1,197 MiB is while they live. Target: `Builder.build` and `Inliner.expand` write into the worker's
      `work` and `next`. A function enters `functions` of `build_reached`, `finished.functions` and `Functions.list` through `Function.fitted` alone. The last search does the same for the functions it changes. The bytes built do not change. Test: a function of 5 instructions and one slot that is `fitted` equals the old one list by list, and has room for 5, by a counting `Heap` as `core`'s tests have: the bytes asked for are the sums of the lists' sizes.
      Measure: the peak of a build of the compiler, 1,197 MiB before. 250 MiB less is expected, and under 150 less means that the list was not the cause.
- [ ] `ir/src/inline.hype:152`: `expand` makes a new function with empty lists for each function and each of up to 4 rounds. Target: `out`, cleared and filled again.

### Other bugs

#### backend-15. Show no variable in a scratch register
Files: `codegen/src/locate.hype`, `codegen/src/locate/tests.hype`, `codegen/src/scopes.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `codegen/src/locate.hype:723`, `:736`: a ring of moves keeps one value in a scratch register for an instruction. The locator then names that register as the value's place and never leaves it, as no instruction is said to lose it. A debugger shows a wrong number after a call that passes two arguments exchanged: 7 for 5 in gdb. Target: a scratch register is never a value's place. `is_home` is asked in `give`, in the search of `lose` and in the loop of
      `start_block` at `:488`. Test: in `codegen/src/locate/tests.hype` a plan with `r11 <- rdi`, `rdi <- rsi`, `rsi <- r11` and a call. The spans of `a`, which came in `rdi`: `rdi` up to one byte into the second move, nothing up to the end of the third, `rsi` up to one byte into the call, then nothing.
- [ ] `codegen/src/locate.hype:590`, `:667`: `act` and `go_aside` each say what a step does to the registers. Target: `change`, asked by both. Test: the plan above with the ring on the way that stands apart gives the next block `a` in `rsi`.
- [ ] `codegen/src/locate/tests.hype:138`: 972 lines are held by one straight line. Target: a table of plans with their spans: a loop, two ways that meet with a value in one register and in two, a value written to memory, a block's parameter in memory, a check of two instructions, and a scope in a scope. A test in `codegen/src/scopes.hype` of two nested blocks with a call that was put in place.

#### backend-16. Tell Windows' debuggers of a variable behind an address in memory
Files: `link/src/pdb/variables.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `link/src/pdb/variables.hype:267`: a variable that is reached by an address has a record only while the address is in a register. Once the address is written to the frame, the variable is "optimized out". In a program with eight calls, 160 of 192 bytes of code are covered, and on Linux all of them. Target: `Said.Behind(base: CountsFrom.Frame, offset: offset + FRAME_RECORD_LEN, past:)`, written as `S_DEFRANGE_REGISTER_REL_INDIR` with
      `rbp`, whose code goes through `add_framed`. LLVM reads that record as [`*(Register + BasePointerOffset) + OffsetInUDT`](https://llvm.org/doxygen/classllvm_1_1codeview_1_1DefRangeRegisterRelIndirSym.html), which is what the register form here writes. Test: the test "a variable is told of by each place of each part" gets a place `At(Address(base: .Caller, offset: -40, loads: [16, 0, 0], load_count: 1))`: the
      record has kind 0x1177, register 334, offset -24 and 16 past it. By reading for the debugger itself: that needs Windows, by `cargo gate-debug`.

#### backend-17. Pass many words in time that grows with their number
Files: `codegen/src/moves.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `codegen/src/moves.hype:95`, `:146`: each move asks all others whether they read the place it goes to, also a move to the stack, whose place nothing reads. A struct of 64,000 words passed to C by value takes 1.2 s, one of 16,000 takes 0.1 s, and one of a MiB, which the frame allows, some 5 s by that rule. Target: `Moves.passed`, written first in one pass. `list` holds what goes to registers and to the memory of a block's parameters.
      Test: 3 moves to the stack beside a ring of two registers give the three `Pass` first, then `scratch <- a`, `a <- b`, `b <- scratch`. 100,000 moves to the stack are written within the second that a test may take: the old way needs 5 * 10^9 comparisons.

#### backend-18. Say that debug info is too large, and leave room for its length
Files: `link/src/dwarf.hype`, `link/src/dwarf/functions.hype`, `link/src/dwarf/types.hype`, `link/src/dwarf/frames.hype`, `link/src/file.hype`
Needs: backend-7      Waits for the owner: nothing
- [ ] `link/src/dwarf/functions.hype:133`: where the parts of `.debug_info`, `.debug_rnglists` or `.debug_loclists` pass 4 GiB together, an addition stops the compiler, and the message "the program is too large for one executable" never comes. By reading; it needs a program some 340 times the compiler. Target: `functions.put` returns `Result[(), LinkError]` and compares the three sums of the parts' lengths with 0xffff_fff0 before it joins them.
      `types.put` checks its own length at its end. Test: the sum is a function of its own, `fn joined_len(lens: &[usize]) -> Result[usize, LinkError]`: of 0xffff_ffef `Ok`, of 0xffff_0000 and 0xfff0 `TooLarge`.
- [ ] `link/src/dwarf.hype:182`: `with_len` copies each section, some 21 MB for the compiler, to put four bytes before it. Six places add those four bytes to each offset ahead of time. Target: `File.begin_section` and `File.end_section`; `with_len`, `LEN_LEN` in the offsets and the parameter `before` go, and `link/src/dwarf/frames.hype:187` uses the same two. Test: the bytes of the debug file do not change; `end_section` after 5 bytes writes 5 low byte first.

#### backend-19. Let a function for aarch64 be as long as elsewhere
Files: `codegen/src/aarch64/assembler.hype`, `codegen/src/machine.hype`, `codegen/src/writer.hype`, `codegen/src/error.hype`, `codegen/AGENTS.md`, `compiler/hype/driver/src/executable.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `codegen/src/aarch64/assembler.hype:834`: a function in which a conditional branch does not reach is an error for aarch64 alone. The checks' panics stand after the last block, so in a function past 1 MiB the first check is out of reach. Target: `BranchForm`. In `Far`, `branch_when` leaves two words, and `write_branches` writes the negated condition over the next instruction and then a `b`. `finish` says `TooFar`, and `Writer.write` emits
      again with the same plan and frame. The error stays for 128 MiB. Test: in `codegen/src/aarch64/assembler.hype:1368`, 2^18 - 2 instructions between a branch and its label are short, 2^18 - 1 say `TooFar`, and in `Far` the two words are `b.ne +8` and `b` over 2^18 instructions. `tests/run/` gets no case, as such a source has megabytes; a test in `tests/harness/tests/hype/self_hosted.rs` beside
      `the_check_of_a_long_function_takes_memory_by_its_length` builds one with a generated function for each target. `codegen/AGENTS.md:78` states the new limit.

#### backend-20. Bound what inlining adds to the stack of a recursive function
Files: `ir/src/inline.hype`, `ir/AGENTS.md`, `tests/ir/inlined.hype`, `tests/ir/inlined.ir`
Needs: nothing      Waits for the owner: nothing
- [ ] `ir/src/inline.hype:213`: `pick` adds up the size of what goes into a function and not its memory. A function that calls itself, with four calls of one that keeps 960 bytes, gets four slots of 960 bytes, held through each level. Target: `memory`, added up beside `size`. In a function of a ring what goes in has at most `MEMORY_MAX` together. `ir/AGENTS.md:162` says so. Test: `tests/ir/inlined.hype` gets `deep` with four calls of `kept`, 960 bytes each: its form has one
      slot of 960 bytes and three calls, as 960 + 960 is past 1,024. The same body in a function that does not call itself has four slots.

### Structure

#### backend-21. Hold the bytes that the three writers make
Files: `link/src/elf.hype`, `link/src/macho/fixups.hype`, `link/src/macho/signature.hype`, `link/src/pe.hype`, `link/src/dwarf/*`, `link/src/pdb/types.hype`, `tests/harness/src/executable.rs`, `tests/harness/tests/hype/self_hosted.rs`
Needs: backend-7      Waits for the owner: nothing
- [ ] `link/src/elf.hype:324`, `link/src/pe.hype:279`, `link/src/macho.hype:371`: the harness reads what whole programs give, and no program has a part at its bound. No unit test in Hype holds one. Target: tests of the functions that take plain inputs: `fixups`, `filled_places`, `data_const_bytes`, `signature_len`, `relocation_table`, `Imports.new`. The 19 tests of the deleted compiler in Rust, in the history at `829594b2`, have numbers worked out by hand.
      Test, the bounds: names of imports that end at 2^23 - 1 and one byte more; the 2,049th import, which starts a chain of its own, as a page of 16 KiB holds 2,048 slots; a relocation table with an odd count of addresses in a page, which is padded to a multiple of 4; an address on each side of a page's end; an ELF file with no data and one with all three kinds.
- [ ] `tests/harness/src/executable.rs:262`: the reader takes the imports, the chains and the UUID of a Mach-O file, and nothing reads its signature. A wrong one is told by a Mac alone, which kills the program. Target: `Executable::macho_pages(file) -> Vec<[u8; 32]>`, which reads the list of hashes. Test: beside `an_executable_of_the_one_in_hype_lists_each_address_its_data_holds`, for aarch64-macos: hash n is `sha256` of the harness over page n of 4 KiB,
      the last one of what is left, and their count times 4 KiB reaches the signature's start and no page further.
- [ ] `link/src/dwarf/functions.hype`, `link/src/dwarf/types.hype`, `link/src/dwarf.hype:344`, `link/src/pdb/types.hype`: an attribute added to an entry and not to its abbreviation breaks all of `.debug_info`. The harness finds it, over two whole programs, and no test in Hype does. Target: two tests over what no program has. Test: `line_program` over rows by hand, with a step of -5, -6, 8 and 9 lines and of the largest and the next number of bytes that one opcode holds, gives the
      opcodes worked out by hand; a struct whose list of fields passes the limit of a record is split, and the two parts read back are all its fields.

#### backend-22. Say where each part of a file is before it is written
Files: `link/src/elf.hype`, `link/src/elf/debug_file.hype`, `link/src/macho.hype`, `link/src/macho/debug_file.hype`, `link/src/macho/fixups.hype`, `link/src/pe.hype`, `link/src/dwarf.hype`
Needs: backend-21      Waits for the owner: nothing
- [ ] `link/src/macho.hype:790`: the number of segments and the place of `__DATA_CONST` are counted apart from the list of segments. One added to the list alone gives a table that names the wrong segment, which only a Mac would tell. Target: `fixups` is given `segments.len()` and the position of `__DATA_CONST`, both from `Layout.empty().segments(heap, import_count, &data)`. `link/src/elf.hype:337` counts by the list it writes too. Test: with an import, with an address and with neither, the
      count in the table is that of the commands.
- [ ] `link/src/elf/debug_file.hype:21`: it takes nine parameters, and the object, the layout of its data and its addresses go together through six functions. Target: `Placed`, made once by each writer, and `struct Headers { header: Header, segments: Vec[Segment], sections: Vec[Section], names: File, code_section: usize }`.
- [ ] `link/src/pe.hype:279`, `link/src/elf.hype:324`: one function of 224 lines and one of 200 give addresses, make tables, and write headers and bytes. Target: three functions each: the addresses with the tables whose size they need, the headers, the bytes. No common interface: nothing calls the three formats alike.
- [ ] `link/src/pe.hype:290`: whether the image fits is guessed by a second copy of what the tables take, which refuses images a little under 2 GiB. Target: three exact checks: `imports_addr` before the tables are made, `writable_addr` after, and `image_end` before a header is written, each against `IMAGE_SIZE_MAX`. Test: the check is `fn fits(end: usize) -> Result[(), LinkError]`: `Ok` at `IMAGE_SIZE_MAX`, `TooLarge` one past it.

#### backend-23. Name each library once
Files: `link/src/parts.hype`, `link/src/object.hype`, `link/src/elf/dynamic.hype`, `link/src/macho.hype`, `link/src/macho/fixups.hype`, `link/src/pe.hype`, `codegen/src/symbols.hype`
Needs: backend-22      Waits for the owner: nothing
- [ ] `link/src/object.hype:238`: each import has the text of its library, and each writer finds the list of libraries again by comparing texts, Mach-O twice. A program that names the system's own library by its text gets it twice in the file. Target: `Library` and `LibraryId` of section 2. Each writer has `order: Vec[LibraryId]` and the number of each by its index. ELF keeps C's last, Mach-O the system's first. Test: two imports of `libm.so.6` and one of `libc.so.6` give two rows and the needed list
      `libm.so.6`, `libc.so.6`; on macOS an import that names `libSystem` and one that names none have one number.

#### backend-24. Write all functions in one pass
Files: `codegen/src/compiler.hype`, `codegen/src/compile.hype`, `codegen/src/writer.hype`, `codegen/src/names.hype`, `codegen/src/symbols.hype`
Needs: backend-8      Waits for the owner: nothing
- [ ] `codegen/src/compiler.hype:67`: each round writes the functions that the one before named, then joins them on one thread while the others wait. The compiler takes 19 rounds, 8 of them of under 128 functions, which take 81 ms; the joins take 172 ms beside 473 ms of writing. `Functions.list` holds all of them before the first round. Target: one `Threads.each` over the list, the largest first by `insts.len()`, and then one join in the order of the queue. A function of the runtime is written by the joining thread when its turn
      comes. `Functions` ends between the two, so 139 MiB are gone before the object grows. The join asserts that it took every function of the list. Test: with a `Threads` that runs its calls backwards, the object of a small program is the same, field by field, as with one that runs them in order. The bytes of `hype` are the same before and after.
- [ ] `codegen/src/compiler.hype:121`: `join` puts saved registers and returns into the object, then the function, then its relocations. The object gives a function whatever was put before it, so another order gives them to the next one with no error. Target: `Symbols.add(program, function: WrittenFunction, resolved:)`, with `Symbols.object` private and `finish` giving it.

#### backend-25. Move conversions and calls out of `build.hype`
Files: `ir/src/build.hype`, `ir/src/build/convert.hype`, `ir/src/build/call.hype`, `ir/src/float_bounds.hype`
Needs: backend-2, backend-3      Waits for the owner: nothing
Moves alone.
- [ ] `ir/src/build.hype:1118`, `:1326`: 500 of 1,691 lines are conversions and calls. The test of a conversion is in one file and its bounds in another, which is how backend-2 came to be. Target: `convert`, `fit`, `fit_f16`, `holds`, `largest` and all of `float_bounds.hype` in `build/convert.hype`; `held_to_library`, `call_any`, `instruction`, `call` and the helpers for C in `build/call.hype`. Free functions over `&mut Building`, as in the rest of the folder. Test: the bytes of `hype` are the same.

#### backend-26. Say each thing about the form once
Files: `ir/src/{build,c_rules,leaves,lanes,inst,vectors,function,pieces,tracker,thread,variable,dominators}.hype`, `ir/src/build/wait.hype`, `codegen/src/types.hype`, `compiler/hype/sema/src/program/layouts.hype`
Needs: backend-9, backend-25      Waits for the owner: nothing
- [ ] `ir/src/build.hype:238`, `ir/src/build/wait.hype:145`, `ir/src/c_rules.hype:103`, `ir/src/vectors.hype:39`: four functions ask for a layout or panic, as `known_layout` does. Target: `export fn known_layout` in `compiler/hype/sema/src/program/layouts.hype:33`, and the four go.
- [ ] `ir/src/c_rules.hype:10`, `ir/src/lanes.hype:7`: `Leaf` and `Class` each close a ring of two modules. Target: `Leaf` stands beside `Access` in `ir/src/inst.hype`, and `Lanes.class` becomes `Class.of_lanes` there.
- [ ] `ir/src/pieces.hype:95`, `ir/src/tracker.hype:353`: both find the place of a slot that an address is of, with two structs of one name, and `pieces` keeps a table as long as the function for it. Target: `Function.slot_place`, and `pieces.sums` goes. `live` and `writer` ask something else and stay. Test: `slot_place` of a slot is (slot, 0), of slot + 8 + 16 (slot, 24), of a parameter + 8 `None`, of slot + a parameter `None`.
- [ ] `ir/src/thread.hype:172`: the method `is_copied` says that a block can be copied, and the field `is_copied` that a way leads to a copy. Target: the method is `can_copy`.
- [ ] `ir/src/variable.hype:106`, `codegen/src/types.hype:31`: `Bytes.holds` is called by nothing, and `Types.heap` is read by nothing. Target: both go.
- [ ] `ir/src/dominators.hype:173`, `link/src/scopes.hype:160`: `graph` and `at` are for tests alone and are in every build. Target: `@when(test)`.

#### backend-27. Give a call its convention, and a register its kind
Files: `codegen/src/{arguments,select,allocate,registers,any_reg}.hype`, `codegen/src/x86_64/assembler.hype`, `codegen/src/aarch64/assembler.hype`
Needs: backend-11      Waits for the owner: nothing
- [ ] `codegen/src/arguments.hype:99`: each call gives the convention again, and may give another than the counters are of. Target: `Arguments` of section 2, which borrows it. Test: those of `codegen/src/arguments.hype`, with the argument gone.
- [ ] `codegen/src/allocate.hype:199`: `release` leaves the value in `held`, so the guard "no register is free" in `farthest` cannot fire once a register was used. Target: `release` sets `self.held[reg.index()] = NO_VALUE`.
- [ ] `codegen/src/registers.hype:176` and 16 more places: which kind of register holds a class is asked as `class == Class.Word`, and `F64` stands for floats and vectors. Target: `kind_of`, `AnyReg.kind` and `Registers.bank(kind)`. `enter_loop` goes over the two kinds. Test: `kind_of` of each class.

#### backend-28. Write the common part of the runtime once
Files: `codegen/src/runtime.hype`, `codegen/src/aarch64/runtime.hype`, `codegen/src/x86_64/runtime.hype`, both `runtime/linux.hype`, both `assembler.hype`
Needs: backend-8      Waits for the owner: nothing
- [ ] `codegen/src/aarch64/runtime.hype:21`, `codegen/src/x86_64/runtime.hype:21`: `run`, `write_main`, the end of a panic that is told, the exit status and the text "not moved" are written twice. Target: `Runtime[M]` of section 2. What starts and ends a program, a thread and a fault stays with each architecture. Test: the bytes of a program for each target are the same before and after.

### Speed

#### backend-29. Take the checks off a difference that a test before allows
Files: `ir/src/writer.hype`, `tests/ir/known.hype`, `tests/ir/known.ir`
Needs: backend-9      Waits for the owner: nothing
- [ ] `ir/src/writer.hype:342`: what a test says is kept with the earlier value on the left. Before `a - b` the question is asked as it is written. So `if a >= b { a - b }` loses its check only where `a` was given first, and the usual `if start <= end { end - start }` keeps it. Target: `fn known_test(self: &Self, test: Test) -> Option[bool]`, which puts a test into the form that is kept, looks it up and asks the bounds. `decided` and `simpler` both use it. Test: `tests/ir/known.hype` gets
      `left_after(b: u32, a: u32)` with the body of `left`: its form has `SubWrapping` and no `Check`, as `left` has.

#### backend-30. Shorter code for numbers on x86-64
Files: `codegen/src/x86_64/assembler.hype`, `codegen/src/x86_64/inst.hype`, `codegen/src/x86_64/assembler/tests.hype`, `codegen/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `codegen/src/x86_64/assembler.hype:854`, `:1119`: no unit test holds the code of `grow`, `enter` and `leave`, or `divide`. Test, before the changes below, as lists of instructions: `grow(4080, 0)` is one `sub`, as 4080 + 16 is 4096; `grow(4096, 0)` is a loop of one step and no rest; `grow(4112, 0)` the loop, then `sub 16` and a write; `enter` and `leave` with `rbx` and `xmm6`; `divide` of `i64` by an unknown number with its test for 0, the path of -1, `cqo` and `idiv`.
- [ ] `codegen/src/x86_64/assembler.hype:1239`: `vcvtsi2sd` keeps the upper half of the register it writes, so it waits for whoever wrote that last. A loop that converts and divides takes 3.7 ns a pass, and 0.87 ns with the register cleared first, on a high-end laptop CPU. Target: one `Inst.XorFp(rd:, rn: rd, rm: rd)` at the head of `int_to_float`. `codegen/AGENTS.md:62` says that a conversion is the exception. Test: the list for `i32` to `f64` is the clearing and the conversion; for `u64` the clearing stands once, before the
      test of the sign.
- [ ] `codegen/src/x86_64/assembler.hype:1133`, `:1155`: numbers of 32 bits and fewer are divided by the form of 64 bits, which older processors take several times as long for. Target: `Inst.Unary` takes a `Width`; `mov edx, 0` and `div` of 32 bits, or `cdq` and `idiv` with `movsxd` of the result. The path of -1 stays. By reading; the gain needs a processor before Ice Lake or Zen 2. Test: the lists for `u32` and `i32`; `tests/run/integer_edges.hype` has the least `i32` by -1, 1 and itself.
- [ ] `codegen/src/x86_64/assembler.hype:1087`: a product of two numbers of 32 bits or fewer with a sign fits 64 bits, and still gets a branch for overflow of 64. Target: `if is_signed(ty) && ty.bits() > 32`, as aarch64 has it. Test: the list for `i32` has one branch, for `i64` one, for `i33` two.
- [ ] `codegen/src/x86_64/assembler.hype:249`: a constant float is made in a register before it is stored. Target: the condition is `!class.is_vector()`, and the store takes the bits. Test: a store of `1.0_f32` is one `mov dword [m], 0x3f800000`.

#### backend-31. Hold the sequences of the aarch64 assembler, and end a copy in one chunk
Files: `codegen/src/aarch64/assembler/tests.hype`, `codegen/src/aarch64/assembler.hype`, `codegen/src/aarch64/inst.hype`, `codegen/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `codegen/src/aarch64/assembler.hype:1271`: the tests hold encodings and four helpers. What `int`, `shift`, `copy`, `grow` and the compare and swap write is held by runs on ARM machines alone. Target: `codegen/src/aarch64/assembler/tests.hype`, a table for each method of its places and its instructions. Test: `is_imm_either` is true for 4095, 4096, 0xff_f000 and their negatives, false for 4097, 2^24 and theirs; `copy` of 15, 16, 17, 127, 128 and 129 bytes, of which 16 is one load and one store and 128 eight of each;
      `grow(4080, 0)`, `grow(4096, 0)` and `grow(4112, 0)` as on x86-64; a shift by 0 and by `bits - 1` for 8, 33, 63 and 64 bits; the compare and swap with its result in the register of the address and in that of the new number.
- [ ] `codegen/src/aarch64/assembler.hype:1046`: `even_timing` within `even_timing` prints 42 whatever is written to the processor's state. Target: in the same table, `Asked` with the operand in the result's register: `lsl`, `mrs` of the features, `ubfx` 48 by 4, `cbz` to the end, `mrs`, `ubfx` 24 by 1, `msr`. `WithBarrier`: `lsl`, `mrs`, `ubfx`, `msr`, `dsb`, `isb`.
- [ ] `codegen/src/aarch64/assembler.hype:1194`: the last 15 bytes of a copy take four loads and four stores. Target: `Inst.LoadFpUnscaled` and `StoreFpUnscaled`, `ldur` and `stur`, for one last chunk that holds some bytes of the one before, for copies of 16 bytes and more that are written out. Pairs of 32 bytes wait for a measurement on ARM. `codegen/AGENTS.md:56` says that 32 bytes at a time are x86-64's. Test: 31 bytes are 4 instructions, the second load at 15; today 10.

#### backend-32. Write each file once, at its size
Files: `link/src/{file,placed,elf,macho,pe}.hype`, `link/src/elf/debug_file.hype`, `link/src/macho/debug_file.hype`, `link/src/dwarf.hype`
Needs: backend-18, backend-22      Waits for the owner: nothing
- [ ] `link/src/placed.hype`, `patched_code` (today `link/src/object.hype:555`): the code is copied to be filled in, copied into the file, and copied again as the file grows. Target: `File.with_room` of the size that each layout knows, and `Placed.put_code`, which fills in the addresses in the file. Test: the bytes do not change. The peak of a build is in the backend and not here, so this is simpler code and some milliseconds.
- [ ] `link/src/pe.hype:354`: each section is copied from a list of tuples into a list of sections. Target: `Section { name: &Str, flags: usize, addr: usize, bytes: &[u8] }`.
- [ ] `link/src/elf/debug_file.hype:75`, `link/src/macho/debug_file.hype:148`: all sections of DWARF live beside the file they are copied into. Target: they are taken by value, and each ends once it is put.

#### backend-33. Build what the tests of all packages share once
Files: `ir/src/program.hype`, `codegen/src/compile.hype`, `compiler/hype/driver/src/main.hype`, `compiler/hype/driver/src/executable.hype`
Needs: backend-14      Waits for the owner: nothing
- [ ] `compiler/hype/driver/src/main.hype:398`: `built_tests` writes one executable for each package out of one checked program. Each builds and simplifies what `core`, `std` and the packages below give again, 19.5% of the time of the build of all tests here. Target: `Forms`, owned by `built_tests` and lent to `compile` and `Functions.build`. `build_reached` copies what is there and adds what is not. `link_threads` changes the copy. Test: the executables of `tests/packages/` with
      two packages that share one are the same bytes as each built alone. Measure: `hype test --only a .` before and after, and its peak, as the shared forms stay for all packages.

#### backend-34. Sign the pages of a Mach-O file on all threads
Files: `link/src/macho/signature.hype`, `link/src/identity.hype`
Needs: backend-7; `digest` that gives an `Array[u8, 32]` and takes no heap: driver-21      Waits for the owner: nothing
- [ ] `link/src/macho.hype:569`: 8.8 MB of the compiler are hashed in pages of 4 KiB by one thread, some 45 ms by the speed of the hash, right after all threads hashed the same bytes. Target: runs of 256 pages by `Threads.each`, each into its own part of the list. Test: a file of 257 pages and one byte has 258 hashes, each that of its page alone. By reading; the share of the build was not measured.

### Cleanup

#### backend-35. Small things of the linker
Files: `link/AGENTS.md`, `tests/harness/tests/hype/messages.rs`, `link/src/{identity,error,executable,row,dwarf,pdb,macho,relocation,object,crc32}.hype`, `link/src/pdb/hash.hype`, `link/src/elf/crc32.hype`, `codegen/src/symbols.hype`
Needs: backend-7      Waits for the owner: nothing
- [ ] `link/src/identity.hype:31`: the comment says that Windows takes the id for a UUID made of a hash. Windows reads that part with its low byte first and shows version 13. No debugger looks. Target: the comment claims it for macOS alone.
- [ ] `link/src/error.hype:9`: no user can meet `Unsupported`, as `codegen` refuses such a target before. Target: `LinkError` keeps `TooLarge`, and `executable.link` panics for the pair. `tests/harness/tests/hype/messages.rs:34` lists the text as one that no test shows, and loses the entry.
- [ ] `link/src/row.hype:24`: where a body begins is a flag that DWARF reads and a position that the PDB reads. Target: `body_row(rows)`, asked by both, and the flag goes. Test: of no row `None`, of one `None`, of three the second.
- [ ] `link/src/elf/crc32.hype:37`, `link/src/pdb/hash.hype:27`: one checksum in two forms, one of them a bit at a time. Target: `link/src/crc32.hype` with `comptime` tables, which both compilers evaluated in a trial. Test: `update(!0, "123456789")` inverted is 0xcbf43926, and the hash of a record is what it was.
- [ ] `link/src/pdb.hype:147`, `:271`, `:382`: where a name starts in the strings of the PDB is worked out three times. Target: `Strings`, made first and asked by the others. Test: of `a`, `bc` the offsets are 1 and 3, after the first zero byte.
- [ ] `link/src/macho.hype:267`, `link/src/relocation.hype:37`, `link/src/object.hype:385`: a loop counts what `trailing_zeros` gives, and two links in comments are in Rust's form. Target: `usize.from(align.trailing_zeros())`, and the links as the other comments have them.

- [ ] `link/AGENTS.md:93`: "a text that is here never written twice but for the first file's name" is false since variables are told of. The compiler's file has 438,383 names of parameters, of 818 kinds. Target: the reason by size, as in the decision of section 2.

#### backend-36. Small things of the assemblers
Files: `codegen/src/aarch64/{assembler,inst,vector,runtime}.hype`, `codegen/src/aarch64/runtime/linux.hype`, `codegen/src/x86_64/{assembler,vector,encoding,inst}.hype`, `codegen/src/machine.hype`
Needs: backend-30, backend-31      Waits for the owner: nothing
- [ ] `codegen/src/aarch64/assembler.hype:659`: a register and a number are added by `offset`, which refuses two of its four operators and numbers from 2^24, and by `address`, which takes all. Target: `address` for all 17 callers, and `offset` private to it. Test: the bytes are the same.
- [ ] `codegen/src/aarch64/assembler.hype:481`, `:492`, `:794`, `:824`: the far load and store of a float are written out four times. Target: `load_fp` and `store_fp`, the only ones that make such an address, always in `TEMP2`.
- [ ] `codegen/src/aarch64/assembler.hype:775`, `:808`: an address with an index and an offset is written without the offset. None is made today. Target: `assert(from.offset == 0)` and an assertion that the index counts in 1 or in the bytes of the access.
- [ ] `codegen/src/x86_64/encoding.hype:89`: `imm32` cuts a number to four bytes, and its comment says that it fits. Target: `imm32` asserts that the number is from -2^31 to 2^32 - 1, and `indirect` that an offset is from -2^31 to 2^31 - 1.
- [ ] `codegen/src/x86_64/assembler.hype:1226`, `codegen/src/x86_64/vector.hype:182`: which form of a fused product goes with which shared register is chosen twice. Target: one function that gives the form and its registers from the last bit of the opcode, for a number and for a vector.
- [ ] `codegen/src/aarch64/inst.hype:54`, `:62`, `:267`, `codegen/src/machine.hype:67`, `codegen/src/aarch64/runtime.hype:61`: a comment says of all of `Logical` what holds of `Ands`; `CmpExtended` has a case that no caller asks for; `is_scaled` means two things; `mov_any` says that it takes no vector, and takes one; the start does other work before it asks the processor. Target: the comments; `CmpSigned(width:, reg:)`; `reaches(offset, bytes)`; the check of the processor
      right after the program moved its addresses, as `codegen/AGENTS.md` has it.

#### backend-37. Remove imports that nothing reads
Files: the files listed below
Needs: backend-6, backend-7, backend-8, backend-25      Waits for the owner: nothing
- [ ] 19 names in `codegen/src`, 17 in `ir/src` and 5 in `link/src` are imported and never written again: in `codegen/src` in `aarch64/{runtime,vector}`, `allocate`, `allocate/tests`, `locate`, `locate/tests`, `scopes`, `writer`, `x86_64/{runtime,vector}` and `x86_64/runtime/linux`; in `ir/src` in `build`, `build/{bodied,float,variables,vector,wait}`, `c_rules`, `dominators`, `simplify`, `tracker` and `vectors`; in `link/src` in `dwarf/{frames,types,variables}`,
      `elf/dynamic` and `pdb`. Target: they go. Test: the packages check with no error.

