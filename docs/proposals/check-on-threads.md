# The bodies of a program are checked by several threads

The check is one thread's: 3.0 of the 4.3 s in which `hype` builds itself, and 22.8 of the 29 s that the gate waits for the first `hype`. Everything after it, and the parser before it, already runs on several. The numbers
are [measured](../research/2026-12-28-check-on-threads.md).

## Why it is not a loop over threads today

A check takes `&mut Program`, as a body adds to it: types, values, instances, closures, data and what a comptime value computes. Two thirds of the bodies add something, some 11 rows each in the mean. The number of a row is the order it was
made in, and a dump, a backend and the bytes of an executable go by that order, so it must not depend on which thread was faster.

## Target

- **A body is checked in a layer of its own over a program that nobody changes.** A layer has the same tables. A number below the length that the program has is a row of the program, and one past it a row of the layer. What asks for a row to be made looks in the program first.
- **The bodies go in rounds, and one thread puts the layers of a round into the program, in the order of the bodies.** Each row that is new gets the next number, each that another body of the round made first is that one, and the finished `Mir`, which is copied to lists of its size already, is written with the numbers of the program.
  Errors, warnings and used effects are added in that order too.
- **So every number is the one that one thread gives today**, as a body asks for its rows in the same order, and the first of two bodies wins. The bytes of an executable stay, and the test is to compare them for one thread and for many.
- **What is computed when it is first asked for**, a signature, the fields of a struct, a comptime value, is computed in the layer that asks, and the first that is put in counts. Two bodies of a round may both compute one. `Running` is of one layer, so a comptime value that needs itself is found as today,
  and no thread ever waits for another.
- **The walk over the instances goes in the same rounds**: it is breadth first already, and a round is one breadth.
- **A round has a fixed number of bodies, whatever the number of threads**, so what is computed twice is the same on every machine. An editor's round is one body, so it still stops between two.
- **`&mut Program` stays what adds to it, and `&mut Layer` is what a body's check takes.** So a signature still says what a call may do, which [`ARCHITECTURE.md`](../../compiler/hype/ARCHITECTURE.md) asks for.

`bootstrap-c` stays on one thread, and the language does not change.

## Decide

**Is it built, and in which shape?** The check of a body reads and adds to one table, and each way of sharing it costs something else.

| | What it is | At most | Cost |
| --- | --- | --- | --- |
| **A. Layers and rounds** (my pick) | the target above | all but the declarations and the putting in | 228 places that take `&mut Program` are gone through; each read of a row asks which table it is in; some values are computed twice |
| B. Only moves and borrows on threads | they read the program and add nothing to it, so bodies are handed over once they are lowered | 1.35 times as fast, from 26% of the time | small, and thrown away if A follows. A body that a comptime value runs is still checked at once |
| C. Nothing | one thread, made faster piece by piece | | the profile is flat: no function is above a few percent |

Refused:

- **Tables that threads write behind locks**, as [rustc](https://rustc-dev-guide.rust-lang.org/parallel-rustc.html) and [Odin](https://github.com/odin-lang/Odin/blob/master/src/checker.cpp) have. Numbers then follow the faster thread, so everything that prints or sorts needs another order. rustc has a handler for threads that wait for each
  other in a circle, still names [errors that differ from those of one thread](https://goals.rust-lang.org/2026/parallel-front-end.html) as open, and tells of [20 to 30% less time](https://goals.rust-lang.org/2025h2/parallel-front-end.html). Odin puts off a nested procedure until the one around it is checked.
- **A whole checker for each thread, over the same trees**, as [TypeScript](https://github.com/microsoft/typescript-go/blob/main/internal/compiler/checkerpool.go) has, 4 of them unless told otherwise. Each makes every type it meets for itself, which suits a compiler that only tells errors. Here a backend goes on from one program, so they would have to be put together all the same, and each holds what one does.
- **A package for each thread**, by the records that are kept of dependencies already. The longest chain of packages is 2.56 of the 3.03 s, so it is 1.2 times as fast at most, and nothing for a program of one package.

## What it brings, and what it does not

- `hype` checking itself, and the wait for the first `hype`, are what it shortens. With `n` threads and a share `s` that stays on one, the check takes `s + (1 - s) / n` of what it did; `s` is not known before batch 3 measures it.
- The gate ends with the build by the first `hype`, which takes 65 of its 85 s beside all the rest. Made shorter, it lets the gate end some 4 s sooner, as `hype test` of the workspace ends then; more only where that gets shorter too.
- The rest of the gate has every core busy with many small programs. There it saves nothing, and what is computed twice is added.
- A small program gains little, as with the parser: below a number of bodies there is one thread.

## Plan

Each batch leaves the gate green and the bytes of every executable as they were.

1. **What a layer costs, before anything rests on it.** `Types` alone gets the two tables, on one thread. Measured on the check of the compiler: over 5% more time, and the work stops here and the numbers go to `docs/research/`.
2. **The passes take a layer.** Every table that a body adds to has two parts, and `Checker`, `Lowerer`, `Machine` and `Reach` take `&mut Layer`. One body a round, still one thread. Tests: a body's rows get the numbers they had; two layers that make one type, one value and one comptime value; errors in the order of the bodies.
3. **Rounds of many bodies, on one thread.** What is computed twice is counted by `--metrics`, and the length of a round is chosen by it. Comptime values of modules get rounds before the bodies if they are most of it.
4. **Threads.** `Threads.each` over the layers of a round, as the backend has its workers. The harness builds every program of the repository and the changed copies by one thread and by many, and compares bytes and errors.
5. **The walk over the instances** in the same rounds.
6. The decision goes to `ARCHITECTURE.md`, the last measurement to `docs/research/`, and this file is deleted.
