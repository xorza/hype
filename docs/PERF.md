# Performance journal of `perf-hype`

What was tried on the compiler, with what it gave. The measurements of the changes that were kept are in
[`research/2026-12-29-backend-measured.md`](research/2026-12-29-backend-measured.md), and what was decided is in the `AGENTS.md` of its folder.

## Hosts and noise

- **A high-end x86-64 laptop**: a check of the compiler's driver, pinned to one performance core. Instructions repeat to 0.1%, cycles to
  0.5%, misses of the first data cache to 2%. A whole build on all cores: 3% of its wall time, 1% of its processor time.
- **An Apple laptop processor**: the least of four checks in turn. Instructions repeat to 0.1%, cycles to 0.5%.
- **Memory**: a build of the compiler takes 1.5 GB at the most.

## Where it is

| | start | now |
| --- | --- | --- |
| x86-64, instructions of a check | 30.81 G | 29.14 G |
| x86-64, cycles of a check | 15.43 G | 13.82 G |
| x86-64, misses of the first data cache | 86.9 M | 74.4 M |
| x86-64, size of the compiler | 10,694,304 | 9,250,624 |
| Apple, instructions of a check | 32.91 G | 31.48 G |
| Apple, cycles of a check | 10.28 G | 9.70 G |

## Kept

- every list grows by one function; bytes are copied by vectors; the class of a block by the leading zeros of its size
- what was just made is written where it is copied to; a result in memory is made where the caller has it go
- a place of the frame from the frame pointer; a frame by how often its parts are named
- a local that is moved whole into another, or into the result, is made there

## Refused

- **The slow ways of the heap in functions of their own**: no gain in size or cycles.
- **The smallest slots first and the spilled values near the frame pointer**: 0.1% of the size, no cycles.
- **To know apart what each part of the larger holds, for locals made where they go**: it finds 3,000 more, all arguments of panics; no gain, 1.6% more misses of the first instruction cache.

## Open

- **Slots that share memory**, on the branch `spike-share`: 13% fewer misses of the first data cache, 1.5% of the size, no cycles; 2% more processor time and memory in a build. To be measured again, as locals made where they go leave it less.
- Loads that wait for narrower stores before them, some 150 M in a check.
- The places of variables for a debugger, 7% of a build.
- Jump tables; finer classes of the heap; the registers a function saves, saved only on the ways that need it.
- Instances of `Map.insert`, `sort.merge`, `Vec.truncate` and `Drain`: some 430 KB.
- SHA-256 by the instructions for it; the peak of memory of a build.
- A load folded into a comparison, 61,000 places; the ends of blocks that jump to a jump.
