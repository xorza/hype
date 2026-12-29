# Performance journal of `perf-hype`

What was tried on the compiler, with what it gave. The measurements of the changes that were kept are in
[`research/2026-12-29-backend-measured.md`](research/2026-12-29-backend-measured.md), and what was decided is in the `AGENTS.md` of its folder.

## Hosts and noise

- **A high-end x86-64 laptop**: a check of the compiler's driver, pinned to one performance core. Instructions repeat to 0.1%, cycles to
  0.5%, misses of the first data cache to 2%. A whole build on all cores: 3% of its wall time, 1% of its processor time.
- **An Apple laptop processor**: the least of four checks in turn. Instructions repeat to 0.1%, cycles to 0.5%.
- **Memory**: a build of the compiler takes 1.8 GB at the most.

## What counts

A change is kept where one number is better beyond the noise and none is worse. The peak of memory is the exception: it may grow where a build is faster, its code better or
fewer files are read and written, and is told with the change. The user's choice, as memory is there to be used.

## Where it is

| | start | now |
| --- | --- | --- |
| x86-64, instructions of a check | 30.81 G | 27.84 G |
| x86-64, cycles of a check | 15.43 G | 13.24 G |
| x86-64, misses of the first data cache | 86.9 M | 66.2 M |
| x86-64, size of the compiler | 10,694,304 | 8,809,032 |
| x86-64, processor time of a build | 19.5 s | 17.7 s |
| x86-64, wall time of a build | 5.49 s | 4.92 s |
| x86-64, cycles of a build | 51.9 G | 47.3 G |
| x86-64, peak of the heap in a build | 1.79 GB | 1.84 GB |
| Apple, instructions of a check | 33.03 G | 30.50 G |
| Apple, cycles of a check | 10.31 G | 9.49 G |

## Kept

- every list grows by one function; bytes are copied by vectors; the class of a block by the leading zeros of its size
- what was just made is written where it is copied to; a result in memory is made where the caller has it go
- a place of the frame from the frame pointer; a frame by how often its parts are named
- a local that is moved whole into another, or into the result, is made there
- where a variable is that one block tells of, by the dominators: 3.3% fewer instructions of a build
- how large what each operator gives is, by which checks go away; a division by a known number by a product; a comparison with a run of ones by a shift
- bytes that are read one by one are one load: ChaCha20 11% faster, SHA-3 6%
- the id of a build by XXH64, and the checksum of its debug file on all threads: 3.4% less processor time of a build
- room for the object's lists asked for once: 50 ms less wall time of a build
- pages of the heap from chunks of 4 MiB, on Linux: 7% less wall time of a build, 0.8 s less of the kernel's, 24% more memory at its peak
- a load of the program's own data at a known place is what is there: 2% less code, 4% fewer misses of both first caches
- the room of a list is doubled in the function that all lists share: 0.4% less code
- the words of a SHA-256 block by one load each, and the loans of each local counted in one pass: 0.2% fewer instructions of a check each
- no list of arguments made that is the one there is, and no name of a `let` held to the check of patterns: 0.4% fewer instructions of a check, 5% fewer allocations
- on x86-64 a test does the load that it alone reads: 1.7% less code, 3.5% fewer instructions of a check, 0.5% fewer cycles

## Refused

- **The slow ways of the heap in functions of their own**: no gain in size or cycles.
- **The smallest slots first and the spilled values near the frame pointer**: 0.1% of the size, no cycles.
- **To know apart what each part of the larger holds, for locals made where they go**: it finds 3,000 more, all arguments of panics; no gain, 1.6% more misses of the first instruction cache.
- **Four sizes of a larger block for each power of two**: 185 MB less at the peak on Linux, nothing on macOS but 5% more of the system's time.
- **More bytes kept in each pool**: with chunks, nothing.
- **The body of a function kept as it was built, not copied into lists of its size**: 0.8% fewer cycles of a check on x86-64, 1% more on Apple's, and 7% more memory at the peak of a build.

## Open with the user

Slots that share memory, functions that are the same written once, and the check on threads: `ISSUES.md`, "Decide".

## Open

- Loads that wait for narrower stores before them, some 150 M in a check.
- Jump tables; the registers a function saves, saved only on the ways that need it.
- Instances of `Map.insert`, `sort.merge`, `Vec.truncate` and `Drain`: some 430 KB.
- SHA-256 by the instructions for it, for the names of kept packages.
- What a build reads again or writes and then reads, and what each stage makes anew that the one before had: memory may hold it.
- A load folded into a sum, some 9,000 places; a comparison of a `u32` or less by a shorter instruction; the ends of blocks that jump to a jump.
