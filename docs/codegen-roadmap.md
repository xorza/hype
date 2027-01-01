# Roadmap of generated code

What to try so that the programs `hype` builds run faster, in the order it is recommended. It stands beside the [roadmap](roadmap.md), which holds all other work. Nothing here is decided: an item gets a proposal and a prototype when it is next, and stays only by the [rule for a step](../compiler/hype/ir/AGENTS.md#doing-less). The numbers are [measured](research/2027-01-02-generated-code.md) unless a source is linked.

## What the numbers say

- **Every program runs more instructions than it needs.** In the hot loops of the library 49 to 90% of what the processor can do goes to instructions that finish, so fewer of them is less time.
- **Moves between registers are the largest part that is waste everywhere**: 10 to 20% of the instructions in the compiler and in seven of eight benches, and 4.9% in clang's code.
- **Only large programs wait for their code.** The compiler loses 42% to it and misses the instruction cache 14 times in 1,000 instructions. The benches lose 1 to 32% and hardly miss it.
- **Order of code is worth less than its count of jumps suggests.** Without its placement of blocks clang's code takes 19.5% more jumps and 2.4% more time.

## In order

| | Item | Who gains | What speaks for it | Size |
|---|---|---|---|---|
| 1 | [A measurement that placement does not move](#1-a-measurement-that-placement-does-not-move) | every item below | the same bytes moved are up to 27% slower | small |
| 2 | [Fewer moves](#2-fewer-moves) | all programs | 10 to 20% of instructions, 4.9% in clang's code | small |
| 3 | [Instructions each processor has](#3-instructions-each-processor-has) | all programs | 4% of AArch64's instructions by pairs alone | small, in parts |
| 4 | [Blocks in the order they run](#4-blocks-in-the-order-they-run) | large programs, loops a little | 2.4% of the time of clang's code | medium |
| 5 | [Registers saved only where needed](#5-registers-saved-only-where-needed) | programs of many small calls | 1.8% of the compiler's instructions | medium |
| 6 | [Locals that leave memory](#6-locals-that-leave-memory) | loops over a `Vec` | two of ten kernels load it in each turn | large |
| 7 | [Spills outside loops](#7-spills-outside-loops) | large loops | 15 to 18% of instructions reach the frame as a PNG is read or a log packed | large |
| 8 | [Inlining by how often a call runs](#8-inlining-by-how-often-a-call-runs) | large programs | less code for the same speed | small |
| 9 | [Cold code apart](#9-cold-code-apart) | large programs | what the compiler runs fills 42 pages and lies on 394 | medium |
| 10 | [Loops](#10-loops) | numeric programs | 2.4 times clang's time for matrices, without vectors | medium |

Small items that help every program come first. 4 comes before 5, 8 and 9, which read what it finds, and 7 before 10.

### 1. A measurement that placement does not move

Builds with the functions in several random orders, timed together, so that a result is a mean over placements. Beside them programs of three kinds, since each item helps another: the compiler, the benches of the library and the ten kernels.

- **First, as every item changes where code lies.** RSA and `fib` have moved by 8 to 20% with changes that do not touch them, which is more than most items here can bring.
- **It needs times on AArch64, and on Windows and macOS.** So far AArch64 was counted and the other two were not looked at.

### 2. Fewer moves

A value is given in the register where it is wanted next: a call's argument, a block's parameter, the operand that x86-64 writes over. Today that is a hint for some of them, and it is lost where the register is taken.

### 3. Instructions each processor has

- **AArch64**: `ldp` and `stp` for neighbors, the largest part by far. Then `madd`, a shift inside a sum, and an index inside a load.
- **x86-64**: one address for a read and the write after it, a place of the frame with an index, float constants read from memory, and shorter encodings, as 29% of the compiler's micro-operations come from the slow decoder.

### 4. Blocks in the order they run

Each block is rare or not, and blocks are chained so that the likely way falls through, a loop's test at its end included. [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CodeGen/MachineBlockPlacement.cpp), [.NET](https://github.com/dotnet/runtime/blob/main/src/coreclr/jit/fgopt.cpp) and [Go](https://github.com/golang/go/blob/master/src/cmd/compile/internal/ssacompile/layout.go) all do this.

- **What is rare comes from the language.** A failed `?`, a lack of memory and a `@cold` call are rare by what they mean, where a C compiler has to guess. Blocks that end in a panic are last already. A profile would know more, and is [postponed](roadmap.md#postponed).
- **Loops alone save 15% of the jumps taken.** Knowing each way that never runs would save 34%, which is the limit for what the language tells.
- **It reopens two refusals** of the [backend](../compiler/hype/codegen/AGENTS.md), a loop's test after its body and the form's own order. The first was refused for 0.5%, by itself and before panics were moved.

### 5. Registers saved only where needed

A function that returns early saves nothing before it does. Half of the compiler's calls end without a call of their own, and 58% of what those save they did not need to.

- **Clang gains nothing from it in the C compiler**, so a prototype comes before a proposal.
- **A caller that knows which registers a callee changes** is a second step, if enough is left. GCC does it [by default](https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html#index-fipa-ra), and clang's form of it changed nothing here.
- **Windows** needs to be told of a register saved later, by [chained unwind info](https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64) in the executable. Linux and macOS have it in the debug file alone.

### 6. Locals that leave memory

A local lives in memory for a whole function if any call takes its address. A `Vec` that is pushed to is the common case: its `grow` is rare, yet each turn of the loop loads start and length. It should live in registers and go to memory around that call alone.

- **What `&` and `&mut` promise belongs here.** It was worth 2% to rustc's code, and may be worth more where it frees a `Vec`. It is measured before it is relied on.
- **So do the 75 M loads of a check that wait for a narrower store.**

### 7. Spills outside loops

A value without a register is written where it is given, also in a loop. Choosing what to spill first, and where, then assigning registers, is the known answer on [SSA](https://i44vm2.informatik.kit.edu/uploads/publikationen/braun09cc.pdf). It rewrites the allocator, so it comes after 2, 5 and 6, which change what is left to gain.

### 8. Inlining by how often a call runs

A call on a rare way stays a call, and one in a loop may be larger than 30 instructions. The limits of today were found when all calls counted alike, and are measured again after items 2 to 5, as those make a call cheaper.

### 9. Cold code apart

What item 4 knows to be rare goes behind all functions, and functions that call each other lie together.

- **AArch64**: a conditional branch reaches 1 MiB, so cold code of a large program needs a stop on the way.
- **Windows**: each part of a function needs its own unwind record.
- **Linux alone** could map code on large pages. That is speed with the same result, so it is allowed, and worth a try at the end.

### 10. Loops

Places that go up by a step instead of a product, checks that hold for the whole loop made before it, and values that stay the same kept out of it where a register is free. The last was [refused](../compiler/hype/ir/AGENTS.md#doing-less) for the register it takes, so it waits for item 7.

A check may move only where the panic stays the same, so most of them need two versions of the loop.

## Not recommended

| | Why not |
|---|---|
| Loops made into vectors | 2 of 10 kernels gain, by 3 and 4 times. Checked sums forbid most others, and `Simd` is there for who needs it |
| Choices without a jump, in general | at most 4% of the compiler's jumps guessed wrong, and up to twice as slow [out of the cache](research/2026-12-26-optimizer-measured.md#what-was-counted-and-not-built) |
| More proofs that a check cannot fail | checks are guessed right. Taking 6% of them away made [nothing faster](research/2026-12-26-optimizer-measured.md#what-was-counted-and-not-built) |
| Ordering instructions for the units | these processors reorder by themselves, and without it clang's code is as fast within 1% |
| Tables of jumps for a `match` | a third of the compiler's wrong guesses are in such chains, yet without tables clang's code is as fast within 1% |
| An e-graph | its author measured [0.1%](https://www.cfallin.org/blog/2026/04/09/aegraph) for what it adds to a walk like ours |
| Equal runs of code made functions | smaller and [slower](https://discourse.llvm.org/t/state-of-the-art-for-reducing-executable-size-with-heavily-optimized-program/87952) |

## Decisions

- **Fewer instructions come before a better order of code.** They help every program measured, and order helps those too large for the instruction cache. Front-end waits alone would put order first, but they were seen in one program.
- **Whether a block is rare is one fact, kept with the block in `ir`.** Items 4, 5, 8 and 9 read it, so none of them finds it again by its own rule.
- **What clang gains is a guide and no proof.** Its code is another program's, so it can lower an item or ask for a prototype first, and does not strike one off.
