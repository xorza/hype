# Fills, failing blocks, comparisons and joined loads, 2027-01-01

Facts for what makes the code of programs faster. Each change was a prototype on a copy of `855ecb747`, measured beside the same without it, on one performance core of a high-end x86-64 laptop. None was measured on AArch64 but for the size of code. Nothing here is a decision.

## Small loops

The least of two runs of each bench.

| | Today | Changed |
|---|---:|---:|
| `Array.filled(0)` over 16 bytes | 6.95 ns | 2.08 ns |
| over 64 bytes | 12.5 ns | 2.66 ns |
| over 256 bytes | 18.4 ns | 3.12 ns |
| over 1,024 bytes | 35.2 ns | 10.2 ns |
| over 16,384 bytes | 343 ns | 165 ns |
| 64 words of a number not known | 12.2 ns | 3.33 ns |
| 64 bytes filled, two written, read as 8 words | 18.5 ns | 9.06 ns |
| 4,096 bytes read as words by `b[at] \| b[at + 1] << 8 \| …` | 1.16 us | 0.76 us |
| `<=` of 4,096 `u8`, by 32 at once | 157 ns | 146 ns |
| `<=` of 4,096 `i32`, by 8 at once | 541 ns | 534 ns |
| one `assert` in a loop of 4,096 turns, its failing block after the function | 2.87 us | 2.87 us |
| four of them | 4.25 us | 4.07 us |

- **The new fills of 256 bytes vary most**: 3.12 and 3.76 ns in the two runs, each with outliers.
- **Four asserts take 3.99 us with changes that do not touch them as well**, so their 4% is where the code lies.
- **The comparisons were written as `a.min(b).eq_each(a)` in the program**, which are the two instructions that the change would write.

## The compiler

A check of `compiler/hype/driver` with nothing kept, the medians of five runs in turns, and of four for the fills and for all together. Each compiler is built by itself. Today's was 18.54 to 18.65 G from one set of runs to the next.

| | Cycles | Misses of the instruction cache | Stores that a load waited for |
|---|---:|---:|---:|
| Today | 18.64 G | 562 M | 77.2 M |
| Fills | 18.71 G | 560 M | 74.4 M |
| Failing blocks after all others | 18.38 G | 513 M | |
| Failing blocks after what they branch from, still in an outer loop | 18.46 G | 533 M | |
| Both, and joined loads | 18.35 G | 518 M | 74.9 M |

- **A build takes the same cycles with each**, 53.1 to 54.2 G. With the failing blocks last it takes 1.2% more instructions, as each function that has one is written once more.
- **Of the compiler's 6,113 blocks that end in a panic, 2,882 stood in the span of a loop.** With them last none does.
- **The tests of `core`, `crypto`, `compress`, `image` and the kernels pass** with the three together. The shared cases were not run.

## The size of code

Bytes of instructions, x86-64 but where it is said.

| | The compiler | `tour` | `tests/kernels` | The compiler on AArch64 |
|---|---:|---:|---:|---:|
| Today | 8,048,448 | 30,736 | 38,048 | 7,181,552 |
| Fills, each counted by the inliner as 1 instruction | 8,045,056 | 31,632 | 38,944 | |
| Fills, each counted as 20 | 8,039,136 | 30,000 | 37,312 | |
| Failing blocks last | 8,062,048 | 30,720 | 38,032 | 7,180,624 |
| Loads joined at an unknown index | 8,048,448 | 30,736 | 38,048 | 7,181,552 |
| The same by a rule for every sum | 8,049,856 | 30,720 | 38,064 | 7,189,792 |

Counted as 1, a function with a filled buffer goes into its callers: `show_integer` into `show_piece`, which grows by 1,184 bytes.

## The library

`hype bench`, the least of two runs, the change in percent.

| | Today | Fills | Failing blocks last |
|---|---:|---:|---:|
| ML-KEM-768 makes a key | 48.9 us | -5.5 | -0.8 |
| encapsulates | 40.5 us | -4.0 | 0.0 |
| decapsulates | 60.2 us | -2.8 | +1.0 |
| ECDSA signs by P-256 | 71.8 us | -4.0 | -0.1 |
| ChaCha20-Poly1305 seals 16 KiB | 22.7 us | -4.0 | -1.3 |
| `deflate` unpacks 300 bytes | 7.09 us | -4.4 | +0.3 |
| `zstd` packs 300 bytes | 13.8 us | -3.6 | +1.4 |
| `deflate` packs 1 MB of a log, the best | 81.2 ms | +2.0 | +2.1 |

- **With a fill counted as 20 ML-KEM keeps its gain**: 46.4, 39.1 and 58.9 us beside 49.6, 41.1 and 61.4 in the same turn. The others were not run so.
- **RSA moves by 8% and says nothing.** It was 8% faster with fills counted as 1, as fast as today with 20, and 4% slower with changes that do not touch it. It has moved by [where its code lies](2026-12-26-optimizer-measured.md#what-was-counted-and-not-built) before.
- **`fib` was 20% slower in one comparison with the same instructions at the same address**, so a kernel's single number here is no evidence. The other nine moved by less than 1%, but Fannkuch, 9% faster with a change that does not touch it.

## Fills as they landed

The benches of `crypto`, the new build in turns with the old one: on one performance core of a high-end x86-64 laptop, and on an AArch64 laptop. The others moved by less than their own spread.

| | x86-64 | AArch64 |
|---|---:|---:|
| ML-KEM-768 makes a key | -5.5% | -2.2% |
| encapsulates | -3.8% | -2.2% |
| decapsulates | -3.0% | -1.2% |
| ECDSA signs by P-256 | -3.9% | -2.6% |
| AES-256-GCM seals 64 bytes | -3.9% | -2.4% |
| SHA-512 of 16 KiB | no change that shows | -1.4% |
| P-384 is verified | +0.5% | no change that shows |

A check of the compiler takes the same cycles, 18.65 G, and a build of it 77.3 to 78.2 G for 80.1 to 80.8 G. The code of `tests/kernels` is 2.8% smaller on x86-64 and 2.4% on AArch64, and that of `tour` 3.5% and 2.8%.

## Failing blocks as they landed

The compiler built by itself, with blocks that lead only to a stop after all others and without, in turns.

| | Without | With |
|---|---:|---:|
| A check of the compiler, x86-64, cycles | 18.63 G | 18.37 G |
| The same on an AArch64 laptop | 12.48 G | 12.43 G |
| A build of it, x86-64, three runs | 76.5 to 78.6 G | 76.6 to 78.4 G |
| Its code, x86-64, bytes | 8,049,680 | 8,065,152 |

No kernel moved on either processor. Of `crypto` on x86-64, RSA was 4 to 5% slower, AES-128-GCM 5% faster and ML-KEM up to 1.7% slower: RSA has moved by as much with changes that do not touch it.

## `le_each` as it landed

| `<=` of a register | Before | After |
|---|---:|---:|
| x86-64, `u8`, `u16`, `u32` | 6 instructions | 2 |
| x86-64, `i8`, `i16`, `i32` | 3 | 2 |
| x86-64, `i64` and `u64` | 3 and 7 | 3 and 7 |
| AArch64, every integer | 2 | 1 |

The PNG filter that takes it is the same code on x86-64, where a picture is read in the same time. On an AArch64 laptop it is read in 156 ms for 162, and on its side in 198 for 206, in each of two runs.

## Joined loads as they landed

A loop that reads 4,096 bytes as words of 32 bits at an index that is not known, two runs each.

| | x86-64 before | After | AArch64 before | After |
|---|---:|---:|---:|---:|
| `b[at] \| b[at + 1] << 8 \| …` | 1.15 us | 0.75 us | 1.03 us | 0.89 us |
| `b[at] << 24 \| … \| b[at + 3]` | 1.15 us | 0.76 us | 1.03 us | 0.89 us |
| `w[at] \| w[at + 1] << 16` of `u16` | 0.65 us | 0.51 us | 0.89 us | 0.60 us |

The second form had not been joined at known places either, as the last of it is not shifted. A check of the compiler takes the same cycles on both, its code is 624 bytes larger on x86-64, and no bench of `compress` moved. RSA was 9% faster on x86-64, by as much as it was slower with the change before.
