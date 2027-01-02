# May code grow so that short blocks are written in place of a jump to them?

**The question.** A jump to a short block can be that block itself, written again. It saves the jump each time, and costs the bytes of the block once more at each such place. A step that helps the time and hurts the size of code is [the user's decision](../../../../compiler/hype/ir/AGENTS.md#doing-less).

Two kinds of blocks are worth it, and each can be had without the other:

- **Returns**, up to 10 instructions, the registers that the caller has back among them. Today all but one way through a function jump to its one return.
- **The test of a loop that calls something**, where the loop jumps back. Loops without a call [have it already](../../../research/2027-01-02-block-order.md#the-test-written-again), as there it costs nothing.

## What is gained and lost

The change in percent, by 12 orders of the functions, and the interval that holds it 95 times in 100. Bold is where that leaves out zero.

**Returns alone**, with a compiler 1.5% larger:

| | Intel | AMD | Apple |
|---|---:|---:|---:|
| Check of the compiler | **−1.5**, −1.7 to −1.3 | **−2.3**, −2.7 to −1.9 | **−0.8**, −0.9 to −0.6 |
| The ten kernels together | +0.2, −0.6 to +0.9 | +1.9, −0.7 to +4.5 | **−1.1**, −1.5 to −0.8 |
| The benches of the library together | **−0.8**, −1.2 to −0.5 | **−0.4**, −0.8 to −0.1 | **−0.6**, −0.9 to −0.3 |

**Both**, with a compiler 2.1% larger:

| | Intel | AMD | Apple |
|---|---:|---:|---:|
| Check of the compiler | **−2.6**, −2.9 to −2.4 | **−2.5**, −2.9 to −2.2 | **−1.2**, −1.4 to −1.0 |
| The ten kernels together | −0.6, −1.3 to +0.2 | +2.5, −0.1 to +5.2 | **−0.7**, −1.1 to −0.3 |
| The benches of the library together | **−1.0**, −1.4 to −0.6 | **−0.6**, −0.9 to −0.3 | +0.1, −1.1 to +1.4 |

Measured on Linux with the Intel processor, on Windows with the AMD one and on macOS with the Apple one. What the time of a build does is not measured, and the gate ran on Linux on x86-64 alone.

## The options

| | What it does | What it costs |
|---|---|---|
| **Both (recommended)** | the most time saved in a check on every processor, and in every function with more than one way out | 2.1% more code |
| Returns alone | most of it | 1.5% more code |
| Returns of up to 3 instructions | [less than half](research.md#what-was-tried) of what returns save in jumps. Counted, and not timed | 0.1% more code |
| Neither | as it is today | the time above |

Both is recommended: on Intel and AMD a check gains more time than the code grows, on Apple less, and LLVM and GCC [copy short blocks](research.md#what-others-do) too.

## The change

[`change.patch`](change.patch) is both, with their tests. It applies to `afd408a0c` and passes the gate there. The rule on a loop's test in the [backend](../../../../compiler/hype/codegen/AGENTS.md) changes with it, and is not in the patch. For returns alone, `Plan.repeated` asks `self.is_tight(to, id)` of a test too, as it does today.
