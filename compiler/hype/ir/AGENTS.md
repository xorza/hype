# ir

Only the compiler in Hype has [an optimizing backend](../../../docs/DESIGN.md#implementation). What an architecture makes of the form is [`codegen`](../codegen/AGENTS.md)'s. The numbers are
[measured](../../../docs/research/2026-12-23-optimizing-backend.md).

```text
Mir ─build→ form ─rewrite, thread, join→ form ─inline, callees first, and again→ form ─search→ form → codegen
```

## What it takes for true

- **What a program does stays the same, its panics too.** The first check that fails is the one that panics, at the line
  written, and one whose result nobody reads still panics. A check goes only where it cannot fail or the same one passed
  before. Floats are computed as written, with nothing reordered or fused.
- **Only what holds of every program.** A local whose address goes nowhere is changed by nothing else, and data known at
  compile time is never written. A store through a pointer, a call and an atomic operation end what was known of all other
  memory.
- **Nothing is taken from a `&` or a `&mut` yet.** What is changed behind a `&` lies in a `Shared`, so it could be. All that
  references promise was worth 2% to a compiler built by rustc, so it is measured in this compiler's own steps first.
- **A NaN is computed where the program runs**, as machines give it different bits, and a build is the same on all.

## The form

- **One form from the `Mir` to the machine code, in SSA, in blocks.** Refused: a second form for the machine, as [B3's
  Air](https://webkit.org/blog/5852/introducing-the-b3-jit-compiler/), a second set of tables, printer and verifier; a
  graph with no blocks, which [V8 left](https://v8.dev/blog/leaving-the-sea-of-nodes) and compiled twice as fast.
- **A block has parameters, and a jump gives them**, as Swift's SIL and Cranelift's form. Refused: phis, whose order at a
  block's start and whose place per edge are rules to remember.
- **A check is an instruction, `Check`, and arithmetic that may overflow is one too.** So a block goes on through a panic,
  as nothing runs after one. As Cranelift's
  [`trapz`](https://docs.rs/cranelift-codegen/latest/cranelift_codegen/ir/trait.InstBuilder.html#method.trapz). Refused: a
  branch to a block that panics, two more blocks for each `a + b`, which every step walks.
- **What a shift asks of its count, a quotient of its divisor and a product by a known number of the other is a `Check` before it**, so what is known of numbers takes it away as any other, and the product is a shift where it can be one. So no step moves a quotient to
  where its check has not been. Refused: a check inside the operator, which only a known count or divisor takes away.
- **An instruction gives one value, and what a call gives are `Given` instructions right after it**, as QBE's and Go's
  form have one result each. Refused: a run of results for each instruction, an index more to every use.
- **The product of two words in 128 bits is one instruction on x86-64, `MulWide`, whose halves are `Given` too, and two on aarch64**, as
  [Go](https://github.com/golang/go/blob/master/src/cmd/compile/internal/ssa/_gen/ARM64.rules) has it, since `mul` gives both and `umulh` one. Refused: `MulHigh`
  and a product for the two on both, a second product on x86-64, which has one unit for them. Where the upper half alone is read, it is `MulHigh` on both.
- **No branch and no address is made of `wrapping_` arithmetic, `& | ^`, a shift by a constant, `mul_wide`, an operation of `Simd` that is an instruction or a comparison kept as
  a value**, a promise to code that keeps a secret, held by `a_secret_is_branched_by_nowhere`, which reads the machine code of a choice, a comparison, a sum
  and a swap on both processors. `+`, `-`, `*`, `from` and a shift by an unknown count end in a jump to a panic, and `if`, `&&`, `||`, `==` of slices, an index
  and `/` are what they say, so such code has none of them.
- **A function that sets `EvenTiming` stays a call**, as what is computed between two of them could be computed before the first in a caller. On Linux the
  processor is asked each time by `mrs`, which the kernel [answers](https://www.kernel.org/doc/html/latest/arch/arm64/cpu-feature-registers.html) in 0.2 µs. Refused:
  what it says kept from the start, one more word of the runtime.
- **A `Simd` is taken apart into values of a register's size as the form is built**, 32 bytes on x86-64 and 16 on aarch64, so nothing after
  knows one that is larger. Refused: a value of any size that `codegen` splits, by which a value is in several registers.
- **An operation of `Simd` is one instruction of the form where the target has instructions for it, and else the call of its body in
  `core`.**
- **An operation on `f16` is done in `f32` where the processor computes with none**, x86-64 here, and rounded back, both of them instructions of the
  form. `+ - * /` and a root are [rounded as once so](../../../docs/research/2026-12-25-f16.md#is-it-rounded-once), and `a * b + c` is not: it goes by way
  of a sum whose last bit says that something was lost, of a number by an `f64` and of a vector within `f32`, which holds twice as many parts.
  Refused: the wide form chosen in `codegen`, which would have no registers left for it.
- **A constant and an address are made again wherever they are read**, so where they stand in the form says nothing.
- **Where an instruction was written is a node of the tree, and no offset**, as the line a panic prints and the one a
  debugger steps to differ, and both come from the node.
- **What a value is made of is said once, by `leaves`**: its scalars, at their offsets, where no two overlap in part. It
  decides which copies become loads and stores, and how a value is passed. A value of many is copied as memory.
- **A switch on an enum tests the number that is stored**, and not the variant's position made from it, so a match on a hidden
  tag is as short as on one of its own.
- **A value of few leaves is passed and returned in registers, a leaf each**, so an `Option<u64>` is two. Refused: the address
  of a copy, a store and a load for each `next()`; System V's classes, which are for C.
- **A struct on its way to C or from it is taken apart by the rules of the target**, `c_rules`, into parts that are words or floats, not its
  scalars. What is placed where is `codegen`'s, which asks for the same parts. A part that ends past the struct, as of 11 bytes, is read from a
  copy with room for it. What System V has on the stack goes as its words, each a value. Refused: a copy straight to the stack,
  an address in the form of memory that the next call writes over. Cost: a struct of kilobytes, passed by value, goes through registers on x86-64
  Linux.
- **A result of C in memory is written to memory of the call's own, then copied**, as
  [System V asks](https://gitlab.com/x86-psABIs/x86-64-ABI) that no other name reach it, and `*p = f(p)` has one.
- **A closure is passed by its address however small**, as a function called through a table is given it where it is.
- **The address of a value of no byte is its alignment, a constant**, where a reference is made to a field or a local, [as `DESIGN.md` has it](../../../docs/DESIGN.md). So a call that is given the `Heap` of a `Vec` does not hold the `Vec` in memory. Refused: a step that finds which parameters a
  callee does not read, which finds this case and few others.
- **A result that is memory is made where the caller has it go**, which nothing else that the function is given leads to: the `Mir` puts the result of a call where nothing is yet, and an assignment moves it from there. As Rust, whose
  [return place](https://github.com/rust-lang/rust/blob/main/compiler/rustc_ty_utils/src/abi.rs) is `noalias`, and C++, where a result is [constructed there](https://en.cppreference.com/w/cpp/language/copy_elision). The compiler takes [5% fewer cycles](../../../docs/research/2026-12-29-backend-measured.md) by it than with
  a copy as the function ends. One of 8 scalars at the most stays a local's, so they are values up to the end. Refused for a function that C calls, as C may reach the memory by another pointer.
- **A local that is moved whole into a part of another, or into the result, is made there from the start**, so the move is no copy, as [rustc](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_transform/src/dest_prop.rs) does it on its `Mir`. `within.hype` finds them before a function has any instruction, so there is less to optimize and
  a build takes no longer. Two that may hold something at once keep memory of their own, and a debugger is told that a variable is gone once it was moved. Refused: to do it on the form, where one cannot tell a move from a copy; to know apart what each part of the larger holds, which found the arguments of panics alone and gained nothing.
- **An argument that leaves a local is lent where it lies**, and the callee owns that memory. Refused: a copy for each, as
  C's conventions ask.
- **What a program for Linux reaches says whether it loads a library, and then glibc's threads take the place of `std`'s**, whose
  calls are changed once all is built. Refused: a `comptime` constant that says so, as what is reached is known after the check; a
  key of the manifest, which a person must remember; the start of a thread as the backend's own instructions, a call of five
  functions for each processor.
- **What is built of a function is kept for the next executable of one checked program, `Forms`**, as each package's tests run much of `core` and `std`:
  [8% of the work](../../../docs/research/2026-12-26-optimizer-measured.md#the-tests-of-many-packages) for 15% more memory. Refused: the functions
  with calls replaced too, as which go into their callers depends on who calls them in one program.
- **`Hidden` gives an address of which nothing is known, nor of what is there**, so what lies there is stored before it and read after,
  as through a pointer that a call gave. It is one move in the machine code. Refused: a function that is never put in its caller's place, a call in
  what a bench times.
- **`--dump ir` prints it, and `--verify` holds each step's result to be well formed**: `tests/cases/ir/` keeps what small
  functions become, each `@cold`, so that it is seen by itself.

## What a debugger shows

- **A mark beside the instructions says what some bytes of a local are from there on**: a value, a constant, an address, what is in the
  local's memory, or nothing any more. No instruction reads it and no step asks it, so the code is the same with it as without.
  Refused: an instruction for it, as LLVM had, which each step has to look past, and which
  [LLVM left](https://llvm.org/docs/RemoveDIsDebugInfo.html). Cost: 8% of the time of a build.
- **Each step that writes a function again carries them.** A local starts as a slot and is shown from there. Once the slot is values, each write
  to a piece of it is a mark, also one that nobody reads and that goes. A value that is replaced takes its marks along.
- **Where ways come together, a local is what all of them say**, and else gone, so a step that joins blocks or leads a way past one says of what
  that block told that it is gone. `--verify` holds each mark to a value given before it on every way.
- **A local of a call that was put in place is that call's**, so each such call has an origin of its own, also where two are written at one node.
- **Of a waiting function's locals, one is shown from the memory of its run** where it lies there, and is gone from the start of a run
  up to where it is read back.

## A function that waits

- **It is one function, `run(frame, task)`, which gives whether it has ended**, and goes on from the state its frame names. A
  caller calls it again in each turn, down to the one that waits, so a debugger shows the calls of a task that runs, and
  nothing is dispatched but by a number. Refused: a frame that holds what to go on with, as Swift's and C++'s, a call through
  a pointer at each return. Cost: a turn passes each caller on the way down.
- **`task` is a parameter**, as an effect's implementation is, so nothing is a thread's own.
- **A local whose address goes nowhere stays a local**: it is written to the frame only where a wait does happen, and read
  back after. A call that has its answer at once costs the call and one test.
- **What a run goes on by is the function's own code**, the tests of its state and what it loads for each wait, and no code of the call that waits.
  Else each wait would cut the code of every block of the source that is open there, and the debug file grow by the square of them, to 7 MB for
  2,000 waits, where it is 0.2 MB. Cost: a debugger that steps into a run that goes on stands at the
  function's first line before it is at the call.
- **A run always reaches its end**, as a task is stopped by an error, so a frame in the middle has no destructor.
- **The table of an `async fn` states where the room of its run starts**, beside the size and the alignment, so whoever has
  the closure alone can run it.

## Doing less

- **A step writes a new function and changes none.** Each instruction goes through one `push` that folds constants,
  simplifies, and finds an equal one computed before it, so every step simplifies what it makes. Two buffers a thread, no
  allocation once they are large. My own choice, for flat tables. Refused: edits in place, which need links between
  instructions and leave holes. Cost: a copy a step.
- **Repeat the dominator walk only when the parent of a block already visited changes.** A later block sees its new parent
  before passing it on, so a confirmation pass would just [meet the same predecessors again](../../../docs/research/2026-12-29-compiler-passes.md#dominator-passes).
  Our stopping rule for the iteration of [Cooper, Harvey and Kennedy](https://www.cs.tufts.edu/comp/150FP/archive/keith-cooper/dom14.pdf).
- **Keep each block's parent, depth and interval together**, as in [LLVM](https://llvm.org/doxygen/GenericDomTree_8h_source.html).
  Count the later siblings' subtrees on the way up to keep sibling order without a separate cursor.
  [One fill](../../../docs/research/2026-12-29-compiler-passes.md#dominator-storage) costs less than growing a list for each field or appending each block.
- **One walk down the tree of dominators does it all**: the pieces, the constants, an equal value found before, and what a
  branch or a check says of the blocks under it, in a table that forgets as the walk leaves a block. As LLVM's
  [EarlyCSE](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/Scalar/EarlyCSE.cpp). Refused: a step for
  each, each a copy of the function.
- **Index the output instructions by hash and value id.** The instruction itself supplies the key, as in
  [EarlyCSE](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/Scalar/EarlyCSE.cpp), avoiding a [second copy and hash](../../../docs/research/2026-12-29-compiler-passes.md#available-values).
  Keep a test explicitly only when a branch established it without writing that comparison.
- **Index word zero and one directly**, as [LLVM](https://llvm.org/doxygen/LLVMContextImpl_8h_source.html#l01772) does for integer constants. Restoring both at a scope exit preserves their original definitions and [avoids hashing them](../../../docs/research/2026-12-29-compiler-passes.md#word-constants-in-a-scope) on every branch.
- **Borrow an instruction to list its operands**, as [rustc](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/mir/visit/trait.Visitor.html#method.visit_rvalue) visits an rvalue.
  A [local copy before the call](../../../docs/research/2026-12-29-compiler-passes.md#reading-operands-in-place) still moves every field, even when the instruction has no operands.
- **Match fieldless variants directly when inspecting instructions.** [Comparing whole instructions](../../../docs/research/2026-12-29-compiler-passes.md#empty-variants) calls the same equality function needed for a store or a call, even when a tag answers the question.
- **Intern a value that is already in its simplest form directly.** Entering the [general simplifier](../../../docs/research/2026-12-29-compiler-passes.md#values-that-are-already-simple) for such a value set up its entire stack frame without changing the instruction.
- **Remake constants and addresses in operand order as the instruction is mapped**, as [LLVM](https://llvm.org/doxygen/ValueMapper_8cpp_source.html#l00979) maps operands in place.
  A stateful mapping keeps the order of values and marks without [walking the operands twice](../../../docs/research/2026-12-29-compiler-passes.md#operand-order).
- **Save the old facts only if the walk continues beyond the current subtree.** [Restoring every scope after the last block](../../../docs/research/2026-12-29-compiler-passes.md#scopes-at-the-end-of-a-walk) costs a walk over facts that the next function clears anyway.
- **A block that only a later one leads to is written by the walk, and the function put in order and walked again.** Refused: the ways
  of every block found before the walk, a second copy of what folds a branch; no constant tests in a function that waits.
- **Every local starts in a slot, and the walk makes values of the slots whose address goes nowhere**, piece by piece, until
  the address of none is in another, and again after inlining, when the `&self` of a method is gone. A block takes a piece
  as a parameter where the [dominance frontiers](https://www.cs.utexas.edu/~pingali/CS380C/2010/papers/ssaCytron.pdf) say so
  and something reads it after. Refused: values made straight from the `Mir`, a second way to the same end; [Braun et
  al.](https://c9x.me/compile/bib/braun13cc.pdf), who give a loop its parameters before its end is known and take back those
  not needed, an edit of what is written.
- **A load gives what is known to be there**, by a load or a write before it, up to a write that may change it. Two addresses
  are apart where they are of two slots, of a slot and what the function is given, or of one base with other offsets; no type
  says so. A copy is known as one, so a load from it reads where it came from, unless the copy may have written there: a value
  moved through a local may go to where it overlaps its old place, as the result of a run does. Refused: a graph of memory's versions, as
  LLVM's `MemorySSA`, for what a list of 24 does.
- **A copy to its own source needs no write**, including when the source is known through a [still valid copy](../../../docs/research/2026-12-29-copies.md#the-same-bytes).
  With only partial overlap the intervening copy stays, as writing the first bytes might destroy the last ones before they are read.
- **A copy may read a [subrange of the original source](../../../docs/research/2026-12-29-copies.md#returning-a-subrange)** where it is still intact and apart from the destination.
  Requiring the original base alone kept the entire temporary for a single field after the first.
- **What a local holds as it begins is of no use, and the form says so**, by an `Op.Fresh` that writes no code, as LLVM's
  [`lifetime.start`](https://llvm.org/docs/LangRef.html#llvm-lifetime-start-intrinsic). So it is known of the bytes that a variant leaves out that nothing is in them, and a copy whose
  bytes are all known is written as the values in them, 8 at the most. An enum that was made to be moved is then made where it goes, and no wide load
  waits for the narrow stores before it: the compiler's code is [2.3% smaller and as much faster](../../../docs/research/2026-12-29-backend-measured.md#copies-of-what-was-just-made). Refused: the bytes a variant leaves out taken for
  known without it, as what was there before may be read by who has their address.
- **A load of the program's data at a known place is what is there**, a number or the address that a reference holds, as [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Analysis/ConstantFolding.cpp) has it. So what a `comptime` struct or `Option` says
  takes away the branch that asks it, which makes the compiler [2% smaller](../../../docs/research/2026-12-29-backend-measured.md#what-the-programs-data-holds). Refused: a vector of it, which would be loaded all the same.
- **A load of the first bytes of a vector that is known to be there takes them from its register**, as of `a.to_array()[0]`. Refused, until a program needs it: any other part.
- **A loop that counts up to a number and does nothing else is left out**, where nothing reads how far it came and the type of the count holds that number: it has an end and no panic. It is what is left of one that ends each value of a list whose values need nothing done. Refused: an
  intrinsic by which `core` asks whether a type needs it, a third thing for each compiler to know.
- **A jump that knows how the next block goes on goes there itself**, by a copy of that block of up to 6 instructions, as
  LLVM's [`JumpThreading`](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/Scalar/JumpThreading.cpp),
  whose limit is 6 too. A block that a loop begins with is not copied, or the loop is entered in two places.
- **Find readers for jump threading only at the first possible copy or idle loop.** Until then only targets and marks change, so the saved ends still give all uses.
  [Walking every operand up front](../../../docs/research/2026-12-29-compiler-passes.md#jump-threading) pays even for a branch that no incoming path decides.
- **A chain of 6 tests or more of one value is a binary search**, made last, as a chain says more to the other steps. Go's
  [switches](https://github.com/golang/go/blob/master/src/cmd/compile/internal/walk/switch.go) are searches too. Refused: a
  table of jumps, a jump whose way a processor guesses worse and a kind of data more, until a program measures a need.
- **Look for two successive tests of the same value before finding predecessors for chains.** No single test can be joined or searched.
  [Finding predecessors in every function](../../../docs/research/2026-12-29-compiler-passes.md#chains-of-tests) grows buffers for them even when there is no chain.
- **Keep each case's locations until the search takes it.** [Discarding them while considering a merge](../../../docs/research/2026-12-29-compiler-passes.md#locations-on-branches) lost values even when the original tests remained.
- **Cases that differ by their own word alone become one test of two values**, so a derived `Eq` of an enum is one comparison.
- **A number's least and most, by the tests that held, take away checks**: `i < n` that of `xs[i]` and of `i + 1`. They go through every operator, and take away a conversion that changes nothing too: the compiler is [0.8% smaller](../../../docs/research/2026-12-29-backend-measured.md#what-is-known-of-numbers) by a product, a quotient and
  a shift. Of numbers without a sign alone. Refused, as each [made nothing faster](../../../docs/research/2026-12-26-optimizer-measured.md#what-was-counted-and-not-built) and the compiler's code less than 1% smaller: how two numbers are related, but for `a >= b` before `a - b`, which Go's
  [`prove`](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/prove.go) follows. Numbers with a sign: both differences of `fib` unchecked made it 2% faster.
- **A number without a sign is divided by a known one by a product**, as [Granlund and Montgomery](https://gmplib.org/~tege/divcnst-pldi94.pdf) have it and LLVM, GCC and Go do: a loop of such divisions takes [a quarter of the time](../../../docs/research/2026-12-29-backend-measured.md#what-is-known-of-numbers). What is
  known of the number gives the shortest product that is right for it. Refused, until a program needs it: the same of numbers with a sign.
- **Bytes that a program reads one by one and joins by shifts and `|` are one load**, turned around by `SwapBytes` where the first is the highest, as
  [Go](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/memcombine.go) and [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/AggressiveInstCombine/AggressiveInstCombine.cpp) have it. So a word of a file or of the network needs no `unsafe` to be read as fast as by it: SHA-256, SHA-3 and ChaCha20 are [4 to 11% faster](../../../docs/research/2026-12-29-backend-measured.md#words-read-by-bytes). Only what is known to be in memory still counts, by
  what a load would give there, so a write between two of the bytes keeps them apart. Refused: a function of `core` that reads a word, a second way to write what the compiler sees.
- **Two shifts that turn a number are a rotation**, `x << 5 | x >> 27` of a `u32`, joined by `|`, `^` or `+`, as [Go](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/_gen/generic.rules) has it: the hash of `tests/kernels` is 23% faster by it, and SHA-256, SHA-512, SHA-3 and
  ChaCha20 [25 to 30%](../../../docs/research/2026-12-26-optimizer-measured.md#the-steps-as-they-landed). Of 32 and 64 bits without a sign, which both processors rotate in a register. Refused: a function of `core` for it, as no code of the repository rotates by a count that is known only as the program runs, and it would be a second way to write what
  the compiler sees.
- **A choice of two values stays a jump.** Made without one it is 2.6 times as fast in a [heap sort](../../../docs/research/2026-12-26-optimizer-measured.md#what-was-counted-and-not-built) that fits the cache, and up to twice as slow in one that does not, and nothing in the program says which. Who knows adds the
  number that a comparison is, as `a.wrapping_sub(b) >> 63` of two below 2^63. Refused: Go's [rule](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/branchelim.go), which leaves alone what an address is computed from, and so this very loop.
- **What an innermost loop computes that is the same in each turn is taken before it, where it is costly**: a product, a quotient or what is of floats, six at the most, once a function is final, so that none that goes into another grows by it. A product that may panic goes as
  its two halves, and the loop tests where it stood that the higher is zero, so the panic that comes first stays first. That is [14% of a product of matrices](../../../docs/research/2026-12-26-optimizer-measured.md#the-steps-as-they-landed). Refused: all that stays the same, as a sum or an address takes a register for the whole loop,
  for which GCC has [a cost](https://github.com/gcc-mirror/gcc/blob/master/gcc/tree-ssa-loop-im.cc) too; other checks, and a loop turned so that they can go before it, each for nothing that showed; loads, which any store may change.
- **A step stays where it measurably helps one of these and hurts none**: the time of a check or of a build of the compiler, the ten loops of [`tests/kernels`](../../../tests/kernels/), the size of its code. The user's choice. The memory that a build takes at the most may grow for one of them, or for fewer files read and written, and is told with the step: that is the user's choice too. The mean of
  the ten moves by 3% from run to run, a check by 0.3%. One that helps one and hurts another is the user's decision. Refused: the compiler alone as the measure, which has few loops that compute; a least gain, as 1% of the compiler, by which many small steps are left out that together are none; loops made
  into vectors or unrolled, from which two of the ten would gain, for the largest step others have and more code. Who needs it has `Simd`.
- **There is one way to build, for speed and for size.** Refused: levels, as `-O2` and `-Os`, a second set of bytes to test and a pick that a person has to make.
- **The backend takes at most half of the time a build of the compiler takes**, both packages of it.

## Inlining

- **On the form, callees before callers.** A callee is finished first, so its real size is known and it is not simplified
  again for each caller. As LLVM and [Cranelift](https://fitzgen.com/2025/11/19/inliner.html) do. Refused: on the `Mir`,
  as rustc does before LLVM, whose sizes say little: a method of one line is mostly storage and copies.
- **A step of its own, which copies and no more**, and the walk simplifies after it. Refused: that walk itself, which would
  keep two functions' state at once.
- **`Holds(test)` says what the program is known to do and no instruction shows**, and writes no code. The builder puts one after the fields of a variant whose enum tells its one other by a number that the field cannot be, as `Some(&x)`, so a loop over the addresses of a list does not
  ask each whether it is null: [34% of a sum of bytes](../../../docs/research/2026-12-26-optimizer-measured.md#the-steps-as-they-landed). The walk and the threader learn from it as from a branch. It keeps no value that nothing else reads, of which LLVM [warns](https://llvm.org/docs/LangRef.html#llvm-assume-intrinsic) for its
  `assume`. Refused: every address with an offset taken for not null, which a pointer's `add` does not promise; an iterator in `core` written so that it has no tag, by which each iterator of a program would still have one. An enum of more variants gets none, as its test is of a number that nothing else reads.
- **No layer of the call graph waits for another.** The functions stand in one list, layer after layer, the largest of each first. A thread takes the next one, has each function made that goes into it, and makes its own, each in a `Once`. A function depends on
  its callees alone, so the bytes do not depend on how the threads ran. Functions that call each other in a ring stay calls, and do not ask for each other. A build of the compiler takes [6% less](../../../docs/research/2026-12-26-optimizer-measured.md#the-steps-as-they-landed) than with a layer at a time. Refused: a queue of those that are
  ready, which needs a lock and a way to wait that no library type gives.
- **By size: 30 instructions, 120 with `@inline`, any size where it is the only call**, and none into a function past 10,000.
  At 20 the compiler is slower, and at 50 its executable is twice the size for nothing.
- **One of a frame over 1 KiB stays a call**, as its callers would keep that memory while they call others, and one that
  calls itself would go less deep: into that one goes 1 KiB in all, however many calls it has. My own number.
- **A call through a table that is known is a call of the function**, and then goes in as any other. So `xs.each(|x| …)`
  and `lock(|c| …)` end with no call, once `each` is in its caller. A table counts as a call in the graph, so the closure
  is ready.
