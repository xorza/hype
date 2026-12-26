# The optimizer: smaller code, faster loops, less waiting

The backend is held to one program, the compiler, and is good at that. This holds it to loops, to the size of what it writes and to its own time too. The measurements and what others do are [here](research/2026-12-26-optimizer-measured.md);
what stands today is decided in [`ir`](../compiler/hype/ir/AGENTS.md) and [`codegen`](../compiler/hype/codegen/AGENTS.md).

## Why

| | Today | With this proposal | How that is known |
|---|---|---|---|
| Ten kernels, the mean, `clang -O2` as 1 | 2.23 | about 2.0 | the loops changed by hand: 1.98 |
| The compiler's code | 10.0 MB | about 8.6 MB | a copy, and the last 9% computed over it |
| The backend's time in a build of the compiler, 16 threads | 2.5 s | 1.9 s | a copy |

- **A turn of a loop does what it need not**: it computes again what does not change, a quarter of the time of a product of matrices, and an iterator tests that an address is not null, more than a third of that of a sum of bytes. A step has to make the compiler 1% faster to stay, and the compiler has few such loops.
- **A seventh of the code can go**: a product checked where each `Vec` ends, 17 bytes for each of 58,000 panics, and jumps of 6 bytes where 2 reach.
- **Threads wait**: the backend is 2.5 times as fast with 16 threads as with one, and for 1.2 of its 2.5 s one thread or none runs.

What is left after it to Go's 1.60 and Rust's 1.39 is mostly calls, a heap sort and a hash, and nothing here says why. It is looked into by the kernels once they stand.

## Decided

What is held to what:

- **A step stays where it is worth one of these**: the kernels 3% faster in their mean or one of them 10%, the compiler 1% faster at checking itself, or its code 1% smaller. It may cost the others no more than half of that, and a build of the compiler no more than 1%. My own numbers: the mean moves by 3% from run to run.
  This takes the place of `ir`'s rule of 1% of the compiler alone. The rule that the backend takes at most half of a build stays.
- **The kernels are a package of the repository, `tests/kernels`, a bench and a test for each of the ten**, the test for what it computes. `hype bench --against` compares two builds, by the median of ten turns each. The benches of `deflate`, `serial`, `linear` and `crypto` stand beside them, as code that somebody wrote for its use. Refused:
  a program suite of others, as SPEC or the Benchmarks Game, of which most is input, output and libraries; the times as a test of the gate, which fail by what else the machine does.
- **A kernel's sizes go through `hidden`**, of which the compiler knows nothing. A size it saw made the product of matrices a third faster by a step that does nothing for one it does not see.
- **The size of code is a test of the gate**: the bytes of `tests/kernels` and of `tour`, for x86-64 and aarch64 Linux, in a file that `HYPE_BLESS=1` writes, so a change that makes code larger is seen in its diff. They are the same whatever machine builds them. Refused: `server` too, whose libraries change with most commits; it and the compiler are measured with
  each step.

Smaller code:

- **The memory of a `Vec` and of a `Deque` is given back by a product with no check**, as it was asked for by the same product, which did not overflow.
- **The address of a value of no byte is its alignment, a constant**, made where the builder makes a reference, as [any that is aligned and not null](https://doc.rust-lang.org/std/ptr/index.html#safety) may be one in Rust. So a call that is given a `Heap` no longer holds its `Vec` in memory, and with this and the one before the compiler is 5.9% smaller. Refused: a
  step that finds which parameters a callee does not read, which finds this case and few others.
- **What a check that fails does is two instructions, the text's address and a call**, 12 bytes for 17 on x86-64 and for 16 on aarch64: the text's length stands in the 4 bytes before it, and `Panic` reads it there. 3% of the compiler. Refused: a call alone, by whose place in the code the text is found, as
  [Go's](https://github.com/golang/go/blob/master/src/runtime/panic.go) in a table, or by a number in the instruction after it. It saves 1.3% more, and each architecture would have its own way to it.
- **Each check keeps a panic of its own**, though 34,000 of the compiler's are the same as another in their function. `link` tells of each call that was put in place, so that [a panic's stack shows it](../compiler/hype/link/AGENTS.md#the-debug-info), and what a variable was at the check. Refused: one for those alike in a function, 5% smaller, whose place in
  a debugger would be that of any of them; one for those of the same call that was put in place, as Go has for some of its panics, which is 0.4%.
- **A branch on x86-64 takes 2 bytes where that reaches, and one to what follows it none.** `X64Assembler.finish` does it, over the function as it is written now, all of them long. All are taken for short, those that do not reach grow, and again until none does, and the bytes are moved once. A branch that grew stays long, so it ends; after 16 rounds all that are left
  are long. What fills up before a loop is measured anew in each round, so `align_loop` keeps where it stands. `Code` maps the places it holds, the labels, links, rows, saved registers and returns, and tells `Writer` where a byte is now, which maps `Spots` by it. This takes back what `codegen` refused, 5% then and 6% now, as size is a goal.
  Refused: short from the start and written again where one does not reach, which selects and encodes a function several times. aarch64 has one length.
- **A zero is made by `xor`**, 2 or 3 bytes for 5 or 6. It changes the flags, and nothing makes a constant between a comparison and what reads it: each does both itself, and `masked`, which reads those of an `and` before it, asks that nothing stands between.
- **The frame is left as it is until it is known what would help.** A quarter of the code reads and writes frames, and offsets of 8 bits would save 7.6% at most, but to put the smallest slots first gave nothing. Slots whose locals are never alive at once could share memory; what this gives is
  counted on a copy before it is proposed.

Loops:

- **That a value is not one of the numbers of a hidden tag is said by an instruction, `Holds(test)`, which writes no code.** The builder puts one after the fields of a `Variant` whose tag is hidden in them, `Some(&x)` among them, by the test that `variant_test` makes, and the walk learns from it as from a branch. `Live` counts no read by it: it goes where nothing else reads the value. `Selected` leaves it out, and `Facts`
  does not count it. So it keeps nothing alive, of which LLVM [warns](https://llvm.org/docs/LangRef.html#llvm-assume-intrinsic) for its `assume`. Refused: every address with an offset taken for not null, which a pointer's `add` does not promise; an iterator in `core` written so that it has no tag, by which each iterator of a program would still have one.
- **What a loop computes anew is taken before it**, by a step of its own, `Hoister` in `ir/src/hoist.hype`, once a function is final, so that no function that goes into another grows by it. The `Rewriter` runs after it where it did something, and `Searcher` last. It takes innermost loops alone, as [Go's](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/licm.go), and:
  - what has no effect and cannot panic, by `has_effect`, and reads no memory, where its operands are from outside the loop or taken too;
  - a check or arithmetic that may panic, where each turn comes to it and all that stands before it in the turn and writes, calls or may panic is taken too. So the first that fails is still the one that panics.
  - At most 6 a loop, in their order. My own number, as x86-64 has 15 registers. A constant and an address are made again wherever they are read, and are not taken.
  - Nothing from a loop that has an `EvenTiming`: what is computed under it must stay there.
- **A loop of which something is taken that may panic is turned**: what stood before it tests once whether it is entered, by a copy of its first block where that has 6 instructions at most, as the threader's, and the test stands at the end of each turn. What the first block gave and the code after the loop reads becomes a parameter there, given by a block of its own on each of the two ways, as a branch gives nothing. Without it a loop that is entered no time
  would panic. Refused: every loop turned, [0.5%](research/2026-12-23-optimizing-backend.md) of the compiler, and the body right after the test in place of it, which made one kernel of ten faster.
- **What is taken out has the origin of the jump into the loop, unless it may panic**, or a debugger would step into the loop's body before the loop, for which LLVM [drops the place](https://llvm.org/docs/HowToUpdateDebugInfo.html#when-to-drop-an-instruction-location). One that may panic keeps its own, as its line is printed.
- **`Loops` moves from `codegen` to `ir`**, as both ask for it.

Less waiting:

- **No layer waits for another.** All functions stand in one list, layer after layer and the largest of each first, as today. A thread takes the next one, has each function made that it calls of a layer before its own, and makes its own. Those of a ring are of one layer and do not ask for each other: none goes into another, and `Inliner` asks `Going.Apart` before it reads anything else of
  a callee. What a function becomes depends on its callees alone, so the bytes are the same however the threads ran. Refused: a queue of those that are ready, which needs a lock and a way to wait that no library type gives, for what is left of 0.7 s with one thread.
- **It takes `Once[T]` in `core.sync`**: `new()`, `get() -> Option[&T]`, `get_or_make(make: fn() -> T) -> &T` and `into_value() -> Option[T]`. Who asks first makes the value, and others that ask meanwhile wait, by the lock that `Mutex` has. As Rust's [`OnceLock::get_or_init`](https://doc.rust-lang.org/std/sync/struct.OnceLock.html#method.get_or_init), Go's
  [`sync.OnceValue`](https://pkg.go.dev/sync#OnceValue) and C++'s [`call_once`](https://en.cppreference.com/w/cpp/thread/call_once). A `make` that asks the same `Once` never returns, as with a `Mutex`. Refused: a value that one thread sets and others wait for, as the locks of macOS and Windows are given back by the thread that took them, so it needs a thing of each system more.
- **`Finished` holds each function's first form, which nothing changes, and a `Once[Made]` for it**: `Made { function: Option[Function], facts: Facts }`, `None` where no call was replaced. Nothing is asked for while a `Once` is being made, so no thread waits for itself. Cost: 52 MiB more at the most, 4%, which [the review of the backend](review-backend.md)
  more than takes back in `backend-14`.
- **Machine code in one round is `backend-24` of that review**, and stands there. It is worth 0.2 s more.

What is not in it, each by a measurement:

- **No loop is made into vectors and none is unrolled.** Two of the ten kernels would gain, a sum of bytes and a product of matrices. It is the largest step others have, code grows by it, and a sum of floats could not be done so, as its order is kept. Who needs it has `Simd`.
- **No constants of floats read from memory or held over a loop**: Mandelbrot is as fast with them held.
- **No ranges of numbers with a sign**: `fib` with both differences unchecked is 2% faster.
- **No loads taken before a loop**, though others do: what is there may be changed by any store, and an address may be one that only a test in the loop makes good. To look at again when a program measures it.
- **Ranges through a product, and which value is below which other, are counted on a copy first.** The first did nothing for a size the compiler does not see. The second is Go's [`prove`](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/prove.go), its largest step.
- **What the threads wrote is joined by one**, 0.17 s, as it is not known how much of that is copying.
- **No level to choose, as `-O2` or `-Os`.** One way to build, for speed and for size. A second one is a second set of bytes to test, and a pick that a person has to make.
- **No other form and no other allocator of registers**, as nothing measured points at either, and **no joining of functions that are the same**, for 1.1 to 2.5% of the code.

## How it is held to be right

- **`build --verify` holds each new step's result**, as it does the others', and `tests/ir/` keeps what small loops become. `Hoister` joins the steps that `backend-9` of the [review](review-backend.md) runs the form before and after.
- **The panic that comes first stays first.** `tests/run/` gets a case for each: a loop entered no time whose check would fail; a check that fails in the first turn after another that fails; one after a write, and one after a call, in the same turn; a product that overflows in a loop that is left before it.
- **What is under an `EvenTiming` stays there**, by a case of `tests/ir/`.
- **Short jumps are held at their ends**: a branch whose target is 127, 128, -128 and -129 bytes away, one to what follows it, a chain where one that grows has the next one grow, and a loop whose filling grows as a branch before it shrinks. The rows, spots and links after a branch that shrank are where their instructions are.
- **`Once` makes its value one time** with several threads that ask at once, all of which get the same address.
- **Two builds are the same bytes with a `Threads` that runs its calls backwards and with one that runs them in order**, for a program with functions that call each other in a ring and are called from outside it.

## The plan

Each step leaves the gate green and is measured by the rule above when it lands, and one that does not hold is taken out. The research file gets the numbers.

1. **What it is held to.** `tests/kernels` in the workspace, the file of sizes in the gate, and the rule in `ir`'s notes.
2. **Small and sure.** The product where memory is given back, the address of no byte, the text's length before the text, a zero by `xor`.
3. **Short jumps**, with `Code`'s map of places.
4. **Less waiting.** `Once`, then the list in place of the layers. Then `backend-24`. Before the loops, which add to the backend's work.
5. **`Holds`.**
6. **Loops.** `Loops` moves to `ir`, by itself. Then `Hoister` with the loops it turns.
7. **Counted, each on a copy**: slots that share memory; ranges through a product, by the benches of `linear`, `compress` and `crypto`; how two values compare, by how many checks of the compiler go; and what makes `fib`, the heap sort and the hash slow. What pays gets a proposal of its own.

Of the [review of the backend](review-backend.md), `backend-14` lands before step 4 and `backend-9`, which runs the form, before step 6. The [compiler's cache](proposal-compiler-cache.md) keeps functions by what they are written from: its steps 6 and 7 come after steps 3 and 4 here, as both change the same files.

When it lands, the decisions go to the notes of [`ir`](../compiler/hype/ir/AGENTS.md) and [`codegen`](../compiler/hype/codegen/AGENTS.md), in place of what they refuse today: values taken before a loop, short jumps, a loop's test after its body, and the layers. `Once` goes to [the library's](../library/AGENTS.md).
