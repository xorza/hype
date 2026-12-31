# What it brings that the same function is written once, 2026-12-31

Facts for what [`codegen`](../../compiler/hype/codegen/AGENTS.md) decides, measured on an x86-64 laptop, on one of its large cores. Each compiler is built by itself, and all build and check one tree, that of the compiler. The cycles are the medians of five runs in turns. Nothing here is a decision.

| | Each written | One of each definition | One of all |
|---|---:|---:|---:|
| The compiler, bytes, x86-64 | 9,064,040 | 8,873,528 | 8,869,512 |
| The compiler, bytes, aarch64 | 8,461,216 | 8,263,616 | 8,257,712 |
| The compiler, bytes, Windows | 9,174,528 | 8,966,144 | 8,960,512 |
| Check, cycles | 13,728 M | 13,654 M | |
| Build, cycles | 31,070 M | 31,022 M | |
| Build, instructions | 65,555 M | 65,591 M | |

- **To find the sets takes 0.05% more instructions of a build**, and the cycles do not tell the two apart.
- **A small program has little of it**: `examples/tour` has 128 bytes less of 53,688.
