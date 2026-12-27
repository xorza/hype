# What an optimizing backend is worth, and what small ones do (2026-12-23)

Measured on a high-end x86-64 laptop CPU, the least of three runs, of `check` over the compiler in Hype: 12,454 functions
with a body, of which an executable holds 9,677. Facts for [`ir`](../../compiler/hype/ir/AGENTS.md).

## The gap is the code, not the port

| Compiler | Time | Instructions |
| --- | --- | --- |
| In Hype | 10.7 s | 208 G |
| In Rust, `opt-level=0` | 9.6 s | 125 G |
| In Rust, `opt-level=1` | 2.5 s | |
| In Rust, `opt-level=3`, as the gate builds it | 1.4 s | 21 G |

- **A whole build takes 11.3 s**, so machine code and linking are 5% of it.
- **62% of the instructions the one in Hype runs load or store**: 74.6 G and 54.2 G.

## What each optimization is worth

The compiler in Rust, by LLVM, with parts of the optimizer turned off:

| Build | Time | Instructions |
| --- | --- | --- |
| Neither inlining nor registers | 9.6 s | 125 G |
| Inlining alone, by rustc on its MIR, `opt-level=0` | 3.85 s | 65 G |
| Everything but inlining | 3.83 s | 63 G |
| Everything | 1.16 s | 20.4 G |
| Everything but vectorizing and unrolling | 1.15 s | 20.7 G |

- **Inlining and registers are worth 2.5 times each, and multiply.**
- **Vectorizing and unrolling are worth nothing here.**
- **What a reference promises is worth 2%**: with every `noalias`, `readonly` and alias scope taken out of the LLVM IR
  before its optimizer ran, 1,052 ms against 1,032, and 17.1 G instructions against 16.5.

## What the compiler in Hype calls

5.3 G calls in one check, by a sample of the returns, against the size of what is called in today's code:

| Up to | Of the calls | Functions |
| --- | --- | --- |
| 20 instructions | 37% | 2,327 |
| 40 | 67% | 4,451 |
| 80 | 85% | 6,859 |
| 200 | 96% | 8,526 |

- **Ten functions take 41% of the calls**, 100 take 83%: `Id.index` 13%, `Vec.index` 11%, `Vec.as_slice` 11%.
- **A third of the calls are of functions that call nothing.**

## What its `Mir` holds

204,154 locals, 361,010 statements that do something, 45,886 calls. Half the functions have at most 7 statements.

| Locals | Of all | Borrowed |
| --- | --- | --- |
| References and pointers | 37% | 1% |
| Numbers, `bool`, `char` | 29% | 2% |
| Structs and enums | 19% | 10% |
| Tuples | 9% | 0.1% |
| `Option` and `Result` | 3% | 8% |
| `Vec` and `String` | 1.5% | 32% |
| Arrays | 1% | 93% |

- **A `match` is a chain of tests**: of 25,352 switches 12 have more than 4 cases, and none more than 10, while one function
  matches 98 variants.

## What others do

- **[QBE](https://c9x.me/compile/) aims at "70% of the performance of industrial optimizing compilers in 10% of the code"**,
  with copy elimination, constant propagation, dead code, slots made registers, a spiller apart from the allocator, and no
  inlining. Its shared passes are about 3,100 lines of C, and an architecture 720 to 1,210.
- **[The interference graph of an SSA program is chordal](https://compilers.cs.uni-saarland.de/projects/ssara/)**, which allows
  "decoupling the tasks of coloring, spilling and coalescing completely".
- **[Go](https://raw.githubusercontent.com/golang/go/master/src/cmd/compile/internal/ssa/regalloc.go) allocates by a greedy
  scan**, and spills the value whose next use is farthest. It has
  [no register a call keeps](https://go.googlesource.com/go/+/refs/heads/master/src/cmd/compile/abi-internal.md), "at some
  performance cost", and passes a struct by its fields, each in a register.
- **[Go optimizes by default](https://go.dev/doc/gdb)**, and `-N -l` turns it off. [Zig](https://ziglang.org/documentation/0.14.1/)
  and [Cargo](https://doc.rust-lang.org/cargo/reference/profiles.html) build unoptimized by default.
- **[Cranelift's inliner](https://fitzgen.com/2025/11/19/inliner.html) takes callees before callers**, a layer of the call
  graph at a time, each in parallel, so its output does not depend on how the threads ran.
- **[rustc's MIR inliner](https://github.com/rust-lang/rust/blob/main/compiler/rustc_mir_transform/src/inline.rs) takes a
  function of a cost up to 50**, 100 with `#[inline]`, where an instruction costs 5 and a call 25.
- **[Cranelift's checker](https://cfallin.org/blog/2021/03/15/cranelift-isel-3/) "uses abstract interpretation to prove
  correctness for a specific register allocation result"**, and a fuzzer runs on it.
- **[SSA is built without dominance frontiers](https://c9x.me/compile/bib/braun13cc.pdf)** by Braun et al. as fast as by Cytron
  et al. Of the instructions LLVM's front end makes, 25% are locals in memory that this then removes.
- **[V8 left its Sea of Nodes](https://v8.dev/blog/leaving-the-sea-of-nodes) for blocks**, and "compile time got divided by 2".
- **[GCC compares its second stage with its third](https://gcc.gnu.org/install/build.html)**: a difference "normally indicates
  that the stage2 compiler has compiled GCC incorrectly".

## Tables known at compile time

- **`TABLE[i]` copies the whole table to the stack first**, in both compilers, and so does `TABLE.len()`.
- **`let r = &TABLE` is an error once `r` is used**, as the copy ends with its statement. `bump(&mut TABLE)` is taken, and
  changes the copy. `TABLE[0] = 3` is an error.
- **Once `&TABLE` lent the program's own data and a table could hold texts**, on the same day, the compiler in Hype checked
  itself in 161 G instructions in place of 208, and in 8.3 s in place of 10.7.
- **The repository has 13 tables**, and 8 functions whose `match` gives a text for each of 161 variants.

## Inlining

The compiler checks its own package, and builds it, by the compiler built with each set of limits. A high-end x86-64
laptop, one fast core for the check, the best of five.

| Limits | Instructions | Check | Build | Size |
|---|---|---|---|---|
| no inlining | | 4.9 s | | 5.7 MB |
| 20 instructions | 34.7 G | 2.40 s | 2.91 s | 5.5 MB |
| 30 | 33.2 G | 2.33 s | 2.87 s | 5.5 MB |
| **40** | 31.5 G | 2.28 s | 2.89 s | 6.7 MB |
| 55 | 31.4 G | 2.29 s | 2.95 s | 7.5 MB |
| 80 | 31.7 G | 2.36 s | 3.14 s | 10.7 MB |
| 40, a function called once held to it too | 31.7 G | 2.30 s | 2.83 s | 6.9 MB |
| 40, one round, so no closure seen through | 33.1 G | 2.37 s | 2.92 s | 6.9 MB |
| 40, a frame of 16 KiB | 31.5 G | 2.26 s | 2.97 s | 6.6 MB |

A closure's limit, 40 or 300, changes nothing here.

## What was left after inlining

The compiler checks its own package and builds it, by itself with each step added. A high-end x86-64 laptop, one fast core
for the check, the best of five.

| Step | Instructions | Cycles | Check | Build |
|---|---|---|---|---|
| before | 32.1 G | 10.7 G | 2.25 s | 2.94 s |
| loads whose value is known | | 10.5 G | | |
| jumps that know where the next block goes on | 27.5 G | 9.9 G | 2.14 s | |
| a chain of 6 tests or more is a search | 26.9 G | 9.0 G | 1.94 s | |
| what tests say of a number's size | 25.0 G | 8.5 G | 1.84 s | 2.66 s |
| equal cases joined, as in each derived `Eq` | 24.2 G | 8.1 G | 1.77 s | 2.59 s |
| copies seen through, writes nobody reads left out | 23.5 G | 7.6 G | 1.67 s | 2.47 s |
| ways led past a test that one before answers | 23.5 G | 7.4 G | 1.63 s | 2.43 s |
| `next >= end` in two iterators, in place of `==` | 22.2 G | 7.0 G | 1.57 s | 2.37 s |
| a `Map` three in four full, in place of seven in eight | 19.3 G | 6.4 G | 1.44 s | 2.27 s |
| the allocator keeps blocks from 4 KiB to 1 MiB | 19.4 G | 6.1 G | 1.20 s | 1.79 s |
| the largest functions of a layer first, and more threads | 19.4 G | 6.1 G | 1.20 s | 1.74 s |
| 30 instructions as the inliner's limit | 19.4 G | 6.1 G | 1.20 s | 1.70 s |

- **By a chain's length**: a search from 3, 4, 5 or 8 tests on is slower than from 6.
- **The same function took 754 M or 1,004 M cycles by where it stood**, `Map.find` with not a byte changed. With functions at
  multiples of 16 bytes that is gone, and 32 or 64 gain no more; nor does 32 for loops. LLVM has
  [16 for both](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Target/X86/X86ISelLowering.cpp), and Go
  [32 for functions](https://github.com/golang/go/blob/master/src/cmd/link/internal/amd64/l.go).
- **A `Map` half full or five in eight full is no faster** than one three in four full.
- **A build mapped memory 125,000 times and took 541,000 page faults**, 96% of the blocks under 64 KiB. With 4 MiB of free
  blocks a pool that is 206,000 faults, and a third of the system's time. 1 MiB gives 1.84 s, and 16 MiB no less than 4.
  The most memory in use at once goes from 440 MiB to 517.
- **The inliner's limit again**: 20 instructions 1.29 s, 25 1.26 s, 30 1.20 s, 35 1.19 s, 40 1.22 s, 50 1.23 s, 60 1.21 s. At 30
  the executable is 8.8 MB, at 40 9.6 and at 50 15.9.
- **Not worth it**: panicking blocks after all others, 8.6 G cycles for 8.5. A loop's test after its body, 4% fewer branches
  and 0.5% fewer cycles.
- **Not built**: values a loop computes anew. Of the 66,726 instructions of the innermost loops, 636 values and 862 loads
  could stand before them, and at most 4 of 131 in the function that takes longest. Go has none for
  [the same reason](https://github.com/golang/go/issues/63670). Jumps of 2 bytes, 5% of the code's size.
- **The backend takes 0.6 s of a build of 1.7**, and 1.5 s on one core. The late layers of the call graph hold a few large
  functions, for which the other threads wait.
- **Three loops against `gcc -O1`**, a sieve, a product of matrices and a heap sort: 1.5 times the cycles, with every index and
  sum checked.

## Numbers on x86-64

On 2026-12-27, on one core of a high-end laptop CPU of 2023, the time of a pass of a loop, the better of two runs:

| What a pass computes | Before | After |
| --- | --- | --- |
| `1.0 / f64.from(i32)`, summed | 0.81 ns | 0.75 ns, the result cleared before the conversion |
| `u32 / u32`, the divisor unknown | 1.87 ns | 1.12 ns, `div` of 32 bits |
| `i32 % i32`, the divisor unknown | 1.86 ns | 1.12 ns, `idiv` of 32 bits |
| `i32 * i32` | 0.56 ns | 0.47 ns, one branch for the overflow instead of two |

## The end of a copy on aarch64

On 2026-12-27, on an Apple laptop processor, a pass that copies one struct of a list of 64 to another place in it, the best of three runs.
Before, what was left of a copy after its chunks of 16 bytes went by chunks half as long each; after, by one that holds
some bytes of the one before.

| Bytes | Before | After |
| --- | --- | --- |
| 15 | 1.89 ns | 1.15 ns |
| 31 | 2.19 ns | 1.18 ns |
| 47 | 2.62 ns | 1.70 ns |
| 143, by a loop | 5.26 ns | 4.46 ns |
