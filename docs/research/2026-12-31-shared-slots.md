# What it brings that slots share memory, 2026-12-31

Facts for what [`ir`](../../compiler/hype/ir/AGENTS.md) decides, measured on an x86-64 laptop, on one of its large cores. Both compilers are built by themselves, and both check and build the same tree: the compiler, with nothing kept. The medians of five runs in turns. Nothing here is a decision.

| | Each slot of its own | Shared |
|---|---:|---:|
| Check, cycles | 13,855 M | 13,792 M |
| Check, misses of the first data cache | 74 M | 64 M |
| Build, cycles | 30,691 M | 31,161 M |
| Build, instructions | 63,974 M | 65,349 M |
| Build, misses of the first data cache | 156 M | 146 M |
| Build, memory at the most | 1,216 MiB | 1,245 MiB |
| The compiler, bytes, x86-64 | 9,137,584 | 9,042,536 |
| The compiler, bytes, aarch64 | 8,483,944 | 8,442,552 |

- **A third of the smaller size comes from the slots of functions that are inlined**, which end where such a function returns. With the ends of locals alone the compiler has 9,072,368 bytes.
- **The step takes less than 1% of a build.** The rest of what a build takes more is of the instructions that say where a slot ends, which every step before it reads.
- **The loops of `tests/kernels` are as fast as before.** The three that seemed 3 to 4% slower in three runs were equal by the medians of eight more, and one of the three has the same code in both.
