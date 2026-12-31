# What it costs that each allocation tells of a lack of memory, 2026-12-31

Facts for what [`DESIGN.md`](../DESIGN.md#allocators) decides under "Allocators", and for how [`sema`](../../compiler/hype/sema/AGENTS.md) has the ways out of a body share what they end. Nothing here is a decision.

The compiler checks and builds itself on a high-end x86-64 laptop, each time with an empty cache. The first column is `c8e63e89d`, where an allocation that fails ends the program. In the second each gives a `Result`, and in the third the ways out of a body share what they end as well.

Instructions and cycles are in billions, on the eight fast cores alone, and hardly vary between runs. Seconds are medians of six runs in turns on all cores, and vary by a tenth, so they tell less than the instructions.

| | It ends the program | It gives a `Result` | Ways out share |
|---|---:|---:|---:|
| Size of the compiler, bytes | 8,871,976 | 11,325,232 | 9,635,560 |
| Its code, bytes | 6,543,504 | 8,897,824 | 7,229,152 |
| Lines read | 238,043 | 249,657 | 249,834 |
| Functions in the MIR | 35,546 | 36,119 | 36,127 |
| Blocks in the MIR | 611,927 | 1,027,721 | 823,394 |
| Statements in the MIR | 2,087,808 | 3,296,893 | 2,842,829 |
| Check, instructions | 28.2 | 35.9 | 36.2 |
| Check, cycles | 14.1 | 17.5 | 17.7 |
| Check, s | 3.3 | 4.1 | 4.6 |
| Build, instructions | 65.6 | 89.1 | 80.7 |
| Build, cycles | 39.1 | 51.8 | 47.8 |
| Build, s | 4.8 | 5.5 | 5.3 |
| Most memory of a build, MiB | 1,266 | 1,646 | 1,436 |
| Tests of the gate, s | 195 | 219 | 218 |

- **The heap is as fast as it was**: 563 million cycles of a check went to `runtime_alloc`, and 552 million go to what took its place.
- **What is left is the ways out themselves.** A call that allocates has one more, so there are more blocks for the same functions. Moves and loans are checked before the ways out are joined, so joining them makes a build cheaper and not a check.

## The limit of the heap, where threads ask at once

Eight threads each asked for one block of 256 KiB to 1 MiB and gave it back, 20,000 times, so at most 8 MiB were in use. The limit was 8.25, 8.5 or 9 MiB, with eight runs of each.

| | Runs in which a block was refused | Blocks refused in a run, at the most |
|---|---:|---:|
| Pools give back what they keep, and the thread asks once more | 19 of 24 | 4 of 160,000 |
| And no pool keeps anything until it has asked | 0 of 24 | 0 |
