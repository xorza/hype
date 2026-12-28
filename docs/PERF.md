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
| x86-64, instructions of a check | 30.81 G | 29.23 G |
| x86-64, cycles of a check | 15.43 G | 13.92 G |
| x86-64, misses of the first data cache | 86.9 M | 76.2 M |
| x86-64, size of the compiler | 10,694,304 | 9,322,608 |
| Apple, instructions of a check | 32.91 G | 31.60 G |
| Apple, cycles of a check | 10.28 G | 9.74 G |

## Kept

- every list grows by one function; bytes are copied by vectors; the class of a block by the leading zeros of its size
- what was just made is written where it is copied to; a result in memory is made where the caller has it go
- a place of the frame from the frame pointer; a frame by how often its parts are named

## Refused

- **The slow ways of the heap in functions of their own**: no gain in size or cycles.
- **The smallest slots first and the spilled values near the frame pointer**: 0.1% of the size, no cycles.

## Open

- **Slots that share memory**: 13% fewer misses of the first data cache, 1.5% of the size, no cycles; 2% more processor time and memory in a build.
- Locals that are moved whole into a part of another, or into the result, made there from the start.
- Loads that wait for narrower stores before them, some 150 M in a check.
- The places of variables for a debugger, 7% of a build.
- Jump tables; finer classes of the heap; the registers a function saves, saved only on the ways that need it.
- Instances of `Map.insert`, `sort.merge`, `Vec.truncate` and `Drain`: some 430 KB.
- SHA-256 by the instructions for it; the peak of memory of a build.
- A load folded into a comparison, 61,000 places; the ends of blocks that jump to a jump.
