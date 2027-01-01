# A `gpu fn` against its GLSL

Measured on 2027-01-01, before the library was built on it: each row of [the rules](2026-12-26-gpu-rules-measured.md#measured) that compares shaders, once as a `gpu fn` whose SPIR-V the compiler writes, and once in GLSL
by `glslc -O`. The median of 31 runs after two that are not counted, the two forms in turn, in ms from the submission until it is done. The whole was run three times, and a row moved by less than 1.5% between them. It is an integrated GPU with a driver of Mesa. The same on a second one is [below](#on-a-second-driver).

| Row | GLSL | `gpu fn` |
|---|---|---|
| Matrix times vector, 1,200 rounds, summed from the last column | 5.65 | 5.62 |
| The same, `precise`, each product and sum written out | 7.93 | 7.93 |
| A curve for colors, 800 rounds, `f32` | 5.82 | 5.78 |
| The same, `f16` | 3.61 | 3.59 |
| Three numbers and a kind of curve, 400 rounds, read from the root | 4.54 | 4.54 |
| The same, stated | 1.42 | 1.42 |
| A mean of 129 numbers, each reads its own | 12.54 | 12.54 |
| The same, the group reads them once | 4.57 | 4.61 |
| One sum of 33.5 million numbers, an atomic each | 4.44 | 4.44 |
| The same, by the group | 4.37 | 4.37 |
| The same, by the subgroup | 4.27 | 4.25 |
| Two reads and a write, 200 rounds, what is read may be written | 3.24 | 3.25 |
| The same, what is read is read alone | 1.32 | 1.32 |
| A struct of 64 bytes | 3.17 | 3.17 |
| An index into 4,096 numbers, 600 rounds | 16.7 | 16.7 |

The bits of the results are the same, but in the color curve of `f16` and in the struct, where they differ by one step of an `f16` and by 4 steps of an `f32` at most.

- **The order of a matrix's sum is worth 12%.** From the first column to the last it took 6.35, in GLSL written out so as well: the last column is the one that is often multiplied by a constant 1, and a driver that starts with it has one operation less. GLSL's `m * v` starts with it.
- **GLSL's `precise` with `m * v` took 5.80**, as this driver fuses within that one instruction whatever is said of it. Written out, both languages take 7.93.
- **What was not taken again**: the rows that led to no form of the language, as `restrict` and an index of 64 bits.

## What is set as the pipeline is made

Taken later on the same day, by the benches of `hype.gpu` on the same GPU, which time a submission and its end as the library's user sees them. The three rows differ only in where the kind of the curve and its three numbers stand.

| Where they stand | ms |
|---|---|
| In the root | 5.03 |
| In a `Fixed`, a specialization constant each | 1.49 |
| In the code | 1.47 |

## On a second driver

Taken later on the same day on another integrated GPU, with AMD's own driver, by the same program: the median of 31 runs, all of it twice, and the better of the two. Its clock moves, so a row that is done in under 1 ms is good to about 5%.

| Row | GLSL | `gpu fn` |
|---|---|---|
| Matrix times vector, 1,200 rounds, summed from the last column | 2.36 | 2.19 |
| A curve for colors, 800 rounds, `f32` | 2.96 | 2.97 |
| The same, `f16` | 3.23 | 2.75 |
| Three numbers and a kind of curve, 400 rounds, read from the root | 0.92 | 0.93 |
| The same, stated | 0.72 | 0.75 |
| A mean of 129 numbers, each reads its own | 1.44 | 1.44 |
| The same, the group reads them once | 1.05 | 1.09 |
| One sum of 33.5 million numbers, an atomic each | 20.99 | 20.92 |
| The same, by the group | 2.95 | 2.95 |
| The same, by the subgroup | 3.31 | 2.98 |
| Two reads and a write, 200 rounds, what is read may be written | 0.82 | 0.82 |
| The same, what is read is read alone | 0.82 | 0.82 |
| A struct of 64 bytes | 2.99 | 2.99 |
| An index into 4,096 numbers, 600 rounds | 1.58 | 1.53 |

- **The mean that a group reads once is 3 to 4% slower**, in five runs of 200 rounds too. It stays so with the division written as a product, with addresses as pointers, without the inputs that nothing reads and after `spirv-opt -O`, which leaves the two alike to the line. So why is not known.

## An address as its number

An address was a pointer in each type that holds one, and is its number since, as that driver [takes no array of such pointers](../../compiler/hype/shader/AGENTS.md). The benches of `hype.gpu` before and after, twice in turn, on both GPUs above and on a Mac: no row moved by more than one does between two runs of the same.

## In a build

What `--metrics` tells of a build of `library/gpu/tests/numbers` after an edit of its `main.hype`, on a laptop: the median of 9. It has 57 shaders and little else, and its packages lie in the cache.

| Stage | For Vulkan | For a Mac |
|---|---|---|
| `load` and `declare` | 76 ms | 78 ms |
| `check` | 162 ms | 160 ms |
| `shade`, all shaders, by one thread | 15 ms | 16 ms |
| `optimize`, `encode`, `link` and `write` | 140 ms | 131 ms |
