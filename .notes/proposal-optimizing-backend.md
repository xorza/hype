# The optimizing backend

The compiler in Hype writes fast code: functions put into their callers, and values in registers. It alone has this, as
`DESIGN.md` has it. The compiler in Rust keeps its one pass and stays the reference. Facts are in
[`research/`](research/2026-12-23-optimizing-backend.md).

**The goal: the compiler in Hype checks itself in 3 s, where it takes 10.7 now.** The one in Rust, whose code does the
same work, takes 9.6 s with no optimizer, 2.5 at `opt-level=1` and 1.4 at 3. So the gap is the code and not the port.
Inlining and registers are worth 2.5 times each there, and multiply. Neither alone reaches the goal.

## The stages

```text
Mir ─build→ Ir ─rewrite→ Ir ─inline, callees first→ Ir ─rewrite→ Ir ─select→ Ir ─allocate→ Ir + registers ─emit→ code
            └──────────────── package `ir`, for every target ──────┘  └────────────── package `codegen` ──────────────┘
```

```hype
/// One function in SSA form. Flat tables: a pass reads one and writes the next into a buffer kept by its thread.
pub struct Function {
    pub blocks: Table[Block],      // in the order they are written: each after one that leads to it
    pub insts: Table[Inst],        // a block's stand in a row
    pub values: Vec[ValueId],      // the arguments of calls and of jumps, in runs
    pub slots: Table[Slot],        // memory of the frame: a size and an alignment
    pub origins: Table[Origin],
}
pub struct Block { params: Run, insts: Run, end: End }           // `params` in place of phis
pub struct Inst { op: Op, class: Class, origin: Id[Origin] }     // its id is its value
pub enum Class { Nothing, Word, F32, F64 }                       // a `Word` is held extended to 64 bits, as now
/// Where an instruction was written, and the call it was put in the place of.
pub struct Origin { def: DefId, node: NodeId, inlined_at: Option[Id[Origin]] }

/// What `codegen` asks of an architecture, in place of `MacroAssembler`.
pub trait Machine {
    fn registers(system: System) -> Registers                    // of each class, which a call keeps, which pass arguments
    fn fits(op: Op, immediate: u64) -> bool                      // as an operand of the instruction itself
    fn reaches(address: Address, width: Width) -> bool           // base + index * scale + offset
    fn fixed(op: Op) -> Fixed                                    // `rax` and `rdx` of a division, `rcx` of a shift
    fn emit(self: &mut Self, inst: Inst, places: &Places)
}
```

## Decisions

### What a user sees

- **Every build is optimized, with no option and no second mode**, so what is tested is what ships. As
  [Go](https://go.dev/doc/gdb). Refused: a `--release`, as Cargo and Zig have, by which programs run several times slower
  until someone asks; a `--debug`, a second backend to keep. A build is 95% the check now, so leaving the optimizer out
  saves little. Cost: a debugger steps back and forth between lines.
- **What a program does stays the same, its panics too.** The first check that fails is the one that panics, at the line
  written, and one whose result nobody reads still panics. A check goes only where it cannot fail or the same one passed
  before. Floats are computed as written, with nothing reordered or fused.
- **A debugger still names every function on the stack**, one put into its caller too, as `DESIGN.md` promises. The debug
  info says so: DWARF by `DW_TAG_inlined_subroutine`, as
  [Go's](https://go.googlesource.com/proposal/+/master/design/22080-dwarf-inlining.md), and the PDB by `S_INLINESITE`.
  With `--strip` the names are those of the calls that are left.
- **`@inline` raises the limit a function is held to, and `@cold` keeps it out of its callers** and its calls out of the
  way. Neither is an order.

### What it takes for true

- **Only what holds of every program now.** A local whose address goes nowhere is changed by nothing else, data known at
  compile time is never written, and a `bool` or an enum holds one of its values. A store through a pointer, a call and an
  atomic operation end what was known of all other memory.
- **Nothing is taken from a `&` or a `&mut`.** So no rule for memory changed behind a `&`, as Rust's
  [`UnsafeCell`](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html), comes with this backend, and `Mutex` and
  `Atomic` stay as they are. All such promises are worth 2% to the compiler in Rust. Refused: the rule now, which every
  `unsafe` block would be held to for that.
- **Memory that two threads reach, and one writes, is read by the atomic operations or under a lock.** An ordinary read
  may be done once for several. `DESIGN.md` says so under Unsafe code, as safe code cannot do it.

### The form

- **One form from the `Mir` to the machine code, in SSA, in blocks.** The steps for a machine rewrite it, as Go's and
  QBE's do. Refused: a second form for the machine, as [B3's
  Air](https://webkit.org/blog/5852/introducing-the-b3-jit-compiler/), a second set of tables, printer and verifier; a
  graph with no blocks, which [V8 left](https://v8.dev/blog/leaving-the-sea-of-nodes) and compiled twice as fast.
- **A block has parameters, and a jump gives them**, as Swift's SIL and Cranelift's form. Refused: phis, whose order at a
  block's start and whose place per edge are rules to remember.
- **A pass writes a new function and changes none.** It walks the old one, and each instruction goes through one `push`
  that folds constants, simplifies, and finds an equal one computed before it. So every pass simplifies what it makes,
  and there is no edit of a list in place. Two buffers a thread, no allocation once
  they are large. Putting callees in is a pass of its own, which copies and no more. My own choice, for flat tables.
  Refused: edits in place, which need links between instructions and leave
  holes. Cost: a copy a pass.
- **Every local starts in a slot, and a walk makes values of the slots whose address goes nowhere**, piece by piece. It
  runs until the address of none is in another, and again after inlining, when the `&self` of a method is gone. A block
  takes a piece as a parameter where the
  [dominance frontiers](https://www.cs.utexas.edu/~pingali/CS380C/2010/papers/ssaCytron.pdf) say so and something reads
  it after. Refused: values made straight from the `Mir`, a second way to the same end, as most slots come free only by
  inlining.
- **One walk down the tree of dominators does it all**: the pieces, the constants, an equal value found before, and what a
  branch or a check says of the blocks under it, in a table that forgets as the walk leaves a block. As LLVM's
  [EarlyCSE](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/Scalar/EarlyCSE.cpp). Refused: a pass for
  each, each a copy of the function.
- **A NaN is computed where the program runs**, as machines give it different bits, and a build is the same on all.

- **What a value is made of is said once, by `leaves`**: up to 8 scalars, at their offsets. A struct has its fields', an
  enum its tag and its variants', where no two overlap in part. It decides which copies become loads and stores, and how a
  value is passed. A larger value is copied as memory.

- **A check is an instruction, `Check`, and arithmetic that may overflow is one too.** So a block goes on through a panic,
  as nothing runs after one. As Cranelift's
  [`trapz`](https://docs.rs/cranelift-codegen/latest/cranelift_codegen/ir/trait.InstBuilder.html#method.trapz). Refused: a
  branch to a block that panics, two more blocks for each `a + b`, which every pass walks.
- **An instruction gives one value, and what a call gives are `Given` instructions right after it**, as QBE's and Go's
  form have one result each. Refused: a run of results for each instruction, an index more to every use.
- **Where an instruction was written is a node of the tree, and no offset**, as the line a panic prints and the one a
  debugger steps to differ, and both come from the node.
- **A closure is passed by its address however small**, as a function called through a table is given it where it is.
- **An argument that leaves a local is lent where it lies**, and the callee owns that memory. Refused: a copy for each, as
  C's conventions ask, and as the one pass makes.

### Inlining

- **On the `Ir`, callees before callers.** A callee is optimized first, so its real size is known and it is not optimized
  again for each caller. As LLVM and [Cranelift](https://fitzgen.com/2025/11/19/inliner.html) do. Refused: on the `Mir`,
  as rustc does before LLVM, whose sizes say little: a method of one line is mostly storage and copies.
- **The call graph is taken a layer at a time, each layer by all threads.** A function depends on its callees alone, so
  the bytes do not depend on how the threads ran. Functions that call each other in a ring stay calls.
- **By size: 30 instructions of `Ir`, 120 with `@inline`, any size where it is the only call**, and none into a function
  past 10,000. [Measured](research/2026-12-23-optimizing-backend.md#what-was-left-after-inlining): 20 is slower, and 50 gives
  an executable of twice the size for nothing.
- **One of a frame over 1 KiB stays a call**, as its callers would keep that memory while they call others, and one that
  calls itself would go less deep. My own number.
- **`@cold` keeps a function out of its callers**, and the cases of `tests/ir` see one function at a time by it.
- **A call through a table that is known is a call of the function**, and then goes in as any other. So `xs.each(|x| …)`
  and `lock(|c| …)` end with no call, once `each` is in its caller. A table counts as a call in the graph, so the closure
  is ready.

### What tests and memory say

- **A load gives what is known to be there**: by a load or a write before it, up to a write that may change it. Two addresses
  are apart where they are of two slots, of a slot and what the function is given, or of one base with other offsets; no type
  says so. A copy is known as one, so a load from it reads where it came from. Refused: a graph of memory's versions, as
  LLVM's `MemorySSA`, for what a list of 24 does.
- **A jump that knows how the next block goes on goes there itself**, by a copy of that block of up to 6 instructions, as
  LLVM's [`JumpThreading`](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/Scalar/JumpThreading.cpp),
  whose limit is 6 too. A block that a loop begins with is not copied, or the loop is entered in two places.
- **A chain of 6 tests or more of one value is a binary search**, made last, as a chain says more to the other steps. Go's
  [switches](https://github.com/golang/go/blob/master/src/cmd/compile/internal/walk/switch.go) are searches too. Refused: a
  table of jumps, a jump whose way a processor guesses worse and a kind of data more, until a program measures a need.
- **Cases that differ by their own word alone become one test of two values**, so a derived `Eq` of an enum is one comparison.
- **A number's least and most, by the tests that held, take away checks**: `i < n` that of `xs[i]` and of `i + 1`. Of numbers
  without a sign alone. Refused: how two numbers are related, but for `a >= b` before `a - b`.
- **Functions and loops begin at multiples of 16 bytes on x86-64**, as LLVM has them, or a change here makes a loop there
  slower by a third. On aarch64 functions alone, as no such processor was measured.

### Registers

- **One walk over the blocks gives registers**, and frees the one whose value is read farthest ahead, a loop counting as
  far, as [Go's](https://go.dev/src/cmd/compile/internal/ssa/regalloc.go). A value that leaves its register is written to
  memory once, where it is given, and the ways between blocks move what differs. Refused: spilling first and registers
  after, as [SSA form lets](https://compilers.cs.uni-saarland.de/projects/ssara/), which gives a value loaded again a new
  name, so the form is rewritten;
  [regalloc2](https://cfallin.org/blog/2022/06/09/cranelift-regalloc2/)'s search over ranges it splits and evicts, better
  where registers are short and far more to write; graph coloring, to which [QBE](https://c9x.me/compile/) calls its own
  way "simpler and faster".
- **A constant and an address are made again and never spilled.**
- **A call keeps `rbx` and `r12` to `r15` on x86-64, and `x19` to `x28` on aarch64**, as each system's own rule. Refused:
  none, as [Go](https://go.googlesource.com/go/+/refs/heads/master/src/cmd/compile/abi-internal.md), "at some performance
  cost". What a system calls, a thread's start, saves all that its system asks.
- **A value of at most 4 leaves is passed and returned in registers, a leaf each**, so an `Option[&T]` is two. Refused:
  the address of a copy, as now, a store and a load for each `next()`; System V's classes, which are for C.
- **Every function keeps its frame record**, and saves registers below it, so Windows goes on unwinding all by one record.
  Cost: there a debugger shows a caller's saved registers wrong, which no local names yet.
- **A float is in a float's register**, and no longer its bits in a general one.

### In the repository

- **An eleventh package, `ir`, between `sema` and `codegen`**: it knows types and no machine. `codegen` takes it and no
  `Mir`.
- **The one pass of the compiler in Hype is deleted, once every case passes without it.** Until then a hidden `--backend`
  picks. The machine code of the two compilers is compared no more, and what the programs print is. Their errors, `Hir`
  and `Mir` are compared as now. Refused: both kept, for a comparison of code that no user runs.
- **`hype build --verify` checks the compiler's own work**, hidden, and the gate sets it: each pass's result is well
  formed, and each use reads the value it is to, after registers are given, by running the code on names in place of
  values, as [Cranelift's checker](https://cfallin.org/blog/2021/03/15/cranelift-isel-3/). `--dump ir` prints a function
  between passes.
- **The compiler builds itself twice, and the two are the same bytes**, as [GCC](https://gcc.gnu.org/install/build.html)
  compares its stages. The rest of the gate runs with the second, the fast one, and what a user is given is that one.
- **Limits.** The backend takes at most half of the time a build of the compiler takes. A pass that is not needed for
  another stays only where it gains 1% on the compiler's check.
- **Refused as measured**: vectorizing and unrolling, worth nothing on this program. **Not here**: a tag hidden in a
  value's unused bits, and fields moved in a struct. They change `size_of`, so they are of both compilers.

## Plan

Each batch leaves the gate green. The compiler in Rust changes in none.

- [ ] **8. The text.** `DESIGN.md`: that every build is optimized, the line on debug and release builds, and the rule on
  memory two threads reach. A new `compiler/hype/ir/AGENTS.md` and `codegen/AGENTS.md` take the decisions that last.
  `unbuilt.md` keeps the rule for memory behind a `&`, with its worth of 2%, and what changes layouts. Then this proposal
  is deleted.

## Changed

- **7, the limit on the backend's time.** It takes 35% of a build and not a quarter: 0.6 s of 1.7. A build took 3 s as the
  limit was set, and the check that is the rest of it is twice as fast since. Held from now on: no more than half.
- **7, the library gained most at the end.** The allocator keeps free blocks up to 1 MiB, and a `Map` is three in four full,
  as the profile named them once the code was quick.
- **7, what it gained.** The compiler checks itself in 1.20 s, where it took 2.25, builds itself in 1.70 s, where it took 2.94,
  and is 8.8 MB, where it was 11.5.
- **2, the way to values.** Dominance frontiers in place of [Braun et al.](https://c9x.me/compile/bib/braun13cc.pdf): theirs
  gives a loop its parameters before its end is known and takes back those not needed, an edit of what is written.
- **3, how registers are given.** One walk in place of a pass that spills and one that assigns, as decided above now.
- **3, selection stands beside the form.** `Selected` says which instructions are left and what each asks of the
  registers, and `Plan` where each value is. So the form knows no machine, and `ir` holds it to one set of rules.
- **6, what it gained.** `gate-self` takes 25 s, where it took 41, and a quarter of the processor's time.
- **5, what it costs.** The compiler builds itself in 3.1 s in place of 2.9, and is 11.5 MB in place of 6.7. `--strip` leaves
  that out.
- **4, a pass of its own.** Callees go in by a plain copy, which the one walk then simplifies, in place of that walk itself:
  it would have had to keep two functions' state at once.
- **4, what it gained.** The compiler checks itself in 2.3 s, where it took 4.9, and is 6.7 MB, where it was 5.7.
- **3, what it gained.** The compiler checks itself in 4.9 s, where it took 9.7, and is 5.7 MB, where it was 7.9.

## Declined

- **7, blocks in the order they are likely run.** Panicking blocks after all others: no gain. A loop's test after its body:
  0.5%, under the limit of 1%.
- **7, what a loop computes anew each time.** 2% of the instructions of inner loops could move, before any pass is written.
