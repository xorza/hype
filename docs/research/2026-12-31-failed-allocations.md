# What it costs that each allocation tells of a lack of memory, 2026-12-31

Facts for what [`DESIGN.md`](../DESIGN.md#allocators) decides under "Allocators", and for how [`sema`](../../compiler/hype/sema/AGENTS.md) has the ways out of a body share what they end. Nothing here is a decision.

The compiler checks and builds itself on a high-end x86-64 laptop, each time with an empty cache. The first column is `c8e63e89d`, where an allocation that fails ends the program. In the second each gives a `Result`, and in the third the ways out of a body share what they end as well.

Instructions and cycles are in billions, on the eight fast cores alone, and hardly vary between runs. Seconds are medians of six runs in turns on all cores, and vary by a tenth.

| | It ends the program | It gives a `Result` | Ways out share |
|---|---:|---:|---:|
| Size of the compiler, bytes | 8,871,976 | 11,325,232 | 10,055,648 |
| Its code, bytes | 6,543,504 | 8,897,824 | 7,649,888 |
| Lines read | 238,043 | 249,657 | 249,657 |
| Functions in the MIR | 35,546 | 36,119 | 36,119 |
| Blocks in the MIR | 611,927 | 1,027,721 | 825,892 |
| Statements in the MIR | 2,087,808 | 3,296,893 | 2,869,512 |
| Check, instructions | 28.2 | 35.9 | 35.9 |
| Check, cycles | 14.1 | 17.5 | 17.6 |
| Check, s | 3.1 | 4.1 | 4.2 |
| Build, instructions | 65.6 | 89.0 | 83.0 |
| Build, cycles | 39.3 | 51.9 | 49.1 |
| Build, s | 4.4 | 5.8 | 5.9 |
| Most memory of a build, MiB | 1,244 | 1,628 | 1,484 |
| Tests of the gate, s | 195 | 219 | 222 |

- **The heap is as fast as it was**: 563 million cycles of a check went to `runtime_alloc`, and 552 million go to what took its place.
- **What is left is the ways out themselves.** A call that allocates has one more, so there are more blocks for the same functions. Moves and loans are checked before the ways out are joined, so joining them makes a build cheaper and not a check.
