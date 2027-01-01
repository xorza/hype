# Where the time of generated code goes, 2027-01-02

Facts for the [roadmap of generated code](../codegen-roadmap.md). Measured at `254aefe76` on one performance core of a high-end x86-64 laptop. AArch64 was only counted in the executable, and nothing was timed there. Nothing here is a decision.

## The compiler checks itself

`hype check` of `compiler/hype/driver` with nothing kept: 18.7 G cycles and 39.4 G instructions. Beside it `bootstrap-c`, built by `clang -O3` as one unit, which does the same check with another design and no checked sums, in 12.8 G cycles and 20.3 G instructions.

What the processor's slots went to:

| | Hype | The C compiler, by clang |
|---|---:|---:|
| Waiting for instructions | 42% | 20% |
| Lost to wrong guesses, nearly all of jumps | 18% | 18% |
| Waiting for data or a unit | 10% | 38% |
| Work done | 31% | 24% |

- **The first instruction cache is missed 14 times in 1,000 instructions.** BOLT's guide takes [more than 10](https://llvm.googlesource.com/llvm-project/+/e0ad34e56590fa2e6ffdf617e044de7eadee2139/bolt/docs/OptimizingClang.md) as the sign that a better layout pays.
- **29% of the micro-operations come from the slow decoder**, not from the cache of decoded ones.
- **By samples, nine tenths of the instructions run lie in 165 KiB of cache lines, spread over 394 pages** of 4 KiB. Packed, they would be 42.
- **75 M loads waited for a narrower store before them.**
- **The heap is 8% of the cycles**, `asked` and `runtime_free`, which is the library's and not the backend's.

## What is run

Percent of all instructions, counted from 9,426 records of the last 32 jumps taken. Samples of single instructions count jumps too often, and gave 8% for `jmp`.

| | Hype | The C compiler |
|---|---:|---:|
| Conditional jumps | 16.8, of them 5.7 to a panic | 15.8 |
| Comparisons, memory's too | 15.0 | 18.0 |
| `push` and `pop` | 10.5 | 8.8 |
| Moves from register to register | 10.3 | 4.9 |
| Loads and stores of the frame, vectors' too | 10.0 | 8.9 |
| `jmp` | 3.0 | 1.5 |
| Calls and returns | 2.7 | 1.8 |
| A choice without a jump, `set` or `cmov` | 0.0 | 2.7 |

- **The moves**: 3.2 before a call, 2.0 before a jump to a block with parameters, 1.9 as x86-64 writes over its first operand, 1.8 as a function begins, 1.4 others.
- **Half of the calls end without calling anything**, and each of those saves and gives back 2.35 registers beside the frame pointer, together 3.0% of all instructions.
- **58% of those registers need not have been saved on the way that was run**: 37% are never written, and 21% only take in a parameter. That is 1.8% of all instructions.

## Programs that are not the compiler

Benches of the library, each run by itself on the same core. Percent of the slots, and of the instructions run:

| | Waiting for instructions | Wrong guesses | Waiting for data or a unit | Work done | Moves | Frame | `push`, `pop` | `jmp` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A PNG is read | 11 | 20 | 13 | 55 | 11.1 | 14.7 | 1.8 | 2.4 |
| A JPEG is read | 5 | 12 | 23 | 61 | 11.9 | 9.5 | 1.8 | 2.6 |
| A log is packed | 14 | 25 | 11 | 49 | 13.1 | 18.2 | 1.1 | 2.4 |
| A log is unpacked | 8 | 23 | 18 | 51 | 14.7 | 7.6 | 1.4 | 2.3 |
| A log from JSON | 32 | 3 | 5 | 60 | 9.6 | 3.4 | 11.4 | 3.6 |
| A log to `text` | 27 | 7 | 5 | 61 | 9.7 | 4.6 | 12.1 | 2.4 |
| Places by a matrix | 1 | 0 | 9 | 90 | 3.7 | 11.1 | 0.0 | 3.7 |
| P-256 by a point | 3 | 0 | 17 | 80 | 20.5 | 8.2 | 3.1 | 0.0 |

- **The first instruction cache is missed at most 0.05 times in 1,000 instructions**, and 14 times in the compiler. Each bench is one small loop over much data, so a program between the two is not shown.

## What each technique is worth to clang

`bootstrap-c` built by clang at `-O3` with one technique off, checking the compiler, in turns. Cycles are the median of 4 or 5 runs, which differ by up to 5% in the second half of the table. Instructions and jumps repeat to 0.1%.

| | Cycles | Instructions | Jumps taken |
|---|---:|---:|---:|
| No placement of blocks | +2.4% | +0.7% | +19.5% |
| No vectors, no unrolling | +1.8% | +5.8% | +15.6% |
| With a profile of checking three other packages | −4.2% | −12.9% | −41.5% |
| Registers all saved at the start | +0.1% | +0.1% | 0.0% |
| The registers a callee changes known to its callers | +1.9% | 0.0% | 0.0% |
| No ordering of instructions | +0.9% | 0.0% | 0.0% |
| No tables of jumps | +0.7% | +0.6% | +0.8% |
| Nothing taken out of loops by the backend | +1.7% | +0.2% | 0.0% |

- **The last five are less than the runs differ by**, so they say that the effect is small and not which way it goes.
- **Clang's code waits for instructions in 20% of its slots and Hype's in 42%**, so the same fewer jumps may bring Hype more.

## Jumps that are taken

One instruction in 9 is a jump that is taken. 75% of these are jumps within a function, the rest calls and returns. The blocks of each function were put in order anew on paper, heaviest way first, by one half of the records, and the other half counted:

| The order knows | Jumps taken within functions | Of all jumps taken |
|---|---:|---:|
| loops and panics alone | 19% fewer | 15% |
| which ways are never taken | 45% fewer | 34% |
| how often each way is taken | 68% fewer | 51% |

- **The second row is a limit**: it was told what no compiler knows, which ways the run never took.
- **How many cycles that saves is not known.** It counts jumps. To clang a fifth of the jumps is worth [2.4%](#what-each-technique-is-worth-to-clang).
- **Blocks that lead only to a stop were last already**, so the first row is by loops.

## Jumps guessed wrong

91% are at branches that lead to code of some length, with calls or writes, and 3% at returns. At most 4% are a short choice between two values that could do without a jump. 34% are in chains that compare one value with several numbers, as a `match` is written.

## Ten kernels

The same source as [before](2026-12-26-optimizer-measured.md#ten-kernels), in Hype ported to today's syntax. The last of four turns, as a multiple of `clang -O2`, and then of clang with no vectors and no unrolling:

| | Of `clang -O2` | Of clang with no vectors | What the inner loop shows |
|---|---:|---:|---|
| Heap sort | 2.5 | 2.4 | a choice as a jump; addresses made twice |
| Product of matrices | 7.5 | 2.4 | sums and indexes checked; the place computed anew |
| `fib` | 2.0 | 1.7 | registers saved before the test; no call put into itself |
| Binary tree in a `Vec` | 1.6 | 1.6 | start and length of the `Vec` loaded in each turn |
| Fannkuch | 1.3 | 1.2 | values written to the frame in each turn |
| Sieve | 1.4 | 1.2 | two jumps a turn |
| 5 bodies | 1.4 | 1.2 | the `Vec` loaded in each turn |
| Mandelbrot | 1.2 | 1.2 | constants made anew through a general register |
| Sum of bytes | 4.5 | 1.0 | |
| Hash of words | 1.0 | 1.0 | |
| **Geometric mean** | **1.95** | **1.42** | |

- **It was 2.23 on 26 December.** Rust with overflow checked is at 1.4 and Go 1.27 at 1.6 in the same turns.
- **A `Vec` stays in memory for a whole function** where one rare call, `grow`, takes its address.
- **Each loop has its test at the top and a `jmp` at its end.**

## AArch64, counted

Of 1.79 M instructions of the compiler for Linux:

| | Of all instructions |
|---|---:|
| Two loads or stores side by side that one `ldp` or `stp` could do | 4.1%, half of them of the frame |
| Constants to a register | 9.3% |
| Moves from register to register | 6.9% |
| A product and then a sum, for `madd` | 0.6% |
| A shift and then a sum that could hold it | 0.6% |
| A sum and then a load or store that could hold it | 0.3% |

Pairs are written today for the frame record alone.

## What others report

- **Layout by a profile**: BOLT takes [25% of the time](https://llvm.googlesource.com/llvm-project/+/e0ad34e56590fa2e6ffdf617e044de7eadee2139/bolt/docs/OptimizingClang.md) off a clang built without one. [Propeller](https://research.google/pubs/propeller-a-profile-guided-relinking-optimizer-for-warehouse-scale-applications/) takes 7% off a clang that already had one.
- **Layout without a profile**: [VESPA](https://research.facebook.com/file/1069107583863481/VESPA-Static-Profiling-for-Binary-Optimization.pdf), a learned guess, is 5.5% faster than `clang -O3`, which has simple rules already. A profile gave 35% on the same programs.
- **Cold parts apart**: up to [40% fewer misses of the instruction TLB](https://research.google/pubs/propeller-a-profile-guided-relinking-optimizer-for-warehouse-scale-applications/) and 5% fewer of the instruction cache in Propeller.
- **Go's profile** is a file in the package that the build finds by itself, for [2 to 14%](https://go.dev/doc/pgo). It decides inlining and calls through interfaces, and not the order of blocks.
- **Registers saved where they are needed**: [15% fewer loads and stores](https://digitalcommons.calpoly.edu/csse_fac/21) with a profile, in GCC on SPEC 2000. The simple form of it gave 1%.
- **Spilling apart from assignment, on SSA**: [54.5% fewer reloads run](https://i44vm2.informatik.kit.edu/uploads/publikationen/braun09cc.pdf) than LLVM's linear scan of 2009.
- **E-graphs**: Cranelift's author finds that holding [several forms of a value](https://www.cfallin.org/blog/2026/04/09/aegraph) gave about 0.1%. What paid was one walk with rewrite rules, which Hype has.
- **Measuring**: where code lies moves a result as much as an optimization does. [Stabilizer](https://people.cs.umass.edu/~emery/pubs/stabilizer-asplos13.pdf) lays code out at random many times, and then finds `-O3` no better than `-O2`.
