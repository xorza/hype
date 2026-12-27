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

- **The frame is left as it is until it is known what would help.** A quarter of the code reads and writes frames, and offsets of 8 bits would save 7.6% at most, but to put the smallest slots first gave nothing. Slots whose locals are never alive at once could share memory; what this gives is
  counted on a copy before it is proposed.

What is not in it, each by a measurement:

- **No loop is made into vectors and none is unrolled.** Two of the ten kernels would gain, a sum of bytes and a product of matrices. It is the largest step others have, code grows by it, and a sum of floats could not be done so, as its order is kept. Who needs it has `Simd`.
- **No constants of floats read from memory or held over a loop**: Mandelbrot is as fast with them held.
- **No ranges of numbers with a sign**: `fib` with both differences unchecked is 2% faster.
- **No loads taken before a loop**, though others do: what is there may be changed by any store, and an address may be one that only a test in the loop makes good. To look at again when a program measures it.
- **Ranges through a product, and which value is below which other, are counted on a copy first.** The first did nothing for a size the compiler does not see. The second is Go's [`prove`](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/prove.go), its largest step.
- **What the threads wrote is joined by one**, 0.17 s, as it is not known how much of that is copying.
- **No level to choose, as `-O2` or `-Os`.** One way to build, for speed and for size. A second one is a second set of bytes to test, and a pick that a person has to make.
- **No other form and no other allocator of registers**, as nothing measured points at either, and **no joining of functions that are the same**, for 1.1 to 2.5% of the code.

## Decisions

Taken as the steps were built:

- **The file of sizes is `tests/kernels/code_sizes.txt`, and its test one of `gate-self`**, as the compiler in Hype writes that code. A bench of a kernel takes a millisecond a call at the most, by a size smaller than those of the table above, as `hype bench` calls it many times.
- **A pointer to all of what another leads to, `&*p`, keeps its address where that has no byte**, by a rule in `DESIGN.md`: C declares types of which it says nothing, and a handle to one is a pointer to a struct with no field. [Rust's](https://doc.rust-lang.org/std/ptr/index.html#safety) reference to such a type keeps its address too.
- **The address of a panic's line is that of its length**, 4 bytes before the text, and not of the text: one address is as good as the other to pass, and what prints it computes no place below the one it was given.
- **What is taken of a loop is what is costly**, as by GCC's [`stmt_cost`](https://github.com/gcc-mirror/gcc/blob/master/gcc/tree-ssa-loop-im.cc), which holds a product or a quotient worth a register, and a sum not.

## Changed

- **A loop is not turned, and what may panic is not taken before it, but by the halves of a product.** Turned loops with their checks taken made no kernel faster, and the product of matrices has its `k * n` after a sum that may panic first, so the rule as it stood took nothing there. By its halves it is taken wherever it
  stands, and the panics keep their order: 13% of that kernel.
- **Only products, quotients and what is of floats are taken**, not all that has no effect: held over a loop, sums and addresses took registers from it, and a bench of `serial` was 10% slower, one of `compress` 4%.

## The plan

Each step leaves the gate green and is measured by the rule above when it lands, and one that does not hold is taken out. The research file gets the numbers.

7. **Counted, each on a copy**: slots that share memory; ranges through a product, by the benches of `linear`, `compress` and `crypto`; how two values compare, by how many checks of the compiler go; and what makes `fib`, the heap sort and the hash slow. What pays gets a proposal of its own.

The [compiler's cache](proposal-compiler-cache.md) keeps functions by what they are written from: its steps 6 and 7 change the same files, and may come now.
