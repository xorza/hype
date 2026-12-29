# The backend, measured again

29 December 2026. What each change of the library and of the optimizer brought, by `perf stat` of `hype check` on
`compiler/hype/driver` with an empty cache, on one performance core of a high-end x86-64 laptop. Two runs of one compiler differ
by 0.3% in cycles and 0.1% in instructions. The size is that of the compiler's own executable for x86-64 Linux.

| | instructions | cycles | branches guessed wrong | loads that missed the first cache | size in bytes |
|---|---|---|---|---|---|
| before | 30.81 G | 15.43 G | 146.5 M | 86.9 M | 10,694,304 |
| one function that grows a list | 30.89 G | 15.41 G | 144.4 M | 87.4 M | 10,240,912 |
| bytes copied by vectors | 30.18 G | 15.28 G | 144.7 M | 88.4 M | 10,240,736 |
| a size's class by its leading zeros | 29.80 G | 15.02 G | 137.3 M | 88.3 M | 10,240,832 |
| copies of what was just made taken apart | 29.67 G | 14.65 G | 136.8 M | 77.5 M | 10,004,736 |
| results made where they go | 29.23 G | 13.87 G | 135.4 M | 75.8 M | 9,832,640 |
| places of the frame from the frame pointer | 29.23 G | 13.90 G | 136.5 M | 75.9 M | 9,467,032 |
| a frame by how often its parts are named | 29.23 G | 13.92 G | 136.8 M | 76.2 M | 9,322,608 |
| locals made where they go | 29.13 G | 13.78 G | 136.1 M | 74.8 M | 9,250,624 |
| what is known of numbers goes through every operator | 29.11 G | 13.77 G | 134.9 M | 74.8 M | 9,180,520 |
| a division by a known number is a product | 29.11 G | 13.80 G | 135.6 M | 74.8 M | 9,183,400 |
| a comparison with a run of ones is a shift | 29.13 G | 13.78 G | 134.8 M | 74.8 M | 9,162,752 |
| bytes read one by one are a word | 29.13 G | 13.81 G | 135.7 M | 75.6 M | 9,170,112 |

Loads that missed the last cache went from 2.6 M to 3.3 M as bytes were copied by vectors, while the cycles went down. Why is not
known: wide loads may ask for memory before the processor has fetched it ahead.

On an Apple laptop processor the four together take 1.9% fewer instructions, 32.91 G to 32.27 G, and 2.6% fewer cycles, 10.28 G to
10.01 G. The most memory of a check is the same, 632 MB.

## Copies of what was just made

An enum or a struct of more than 8 scalars, or with variants that lie over each other, is memory in the form, and a move of it a copy of all
its bytes. One made to be moved was written by narrow stores and read by a wide load right after, which waits for them. `Op.Fresh` says where a local's memory holds nothing, so all bytes of such a value are known, and
the copy is written as its values.

- the compiler: 2.3% smaller, 2.7% fewer cycles, 12% fewer loads that missed the first cache
- loads that waited for a store before them (`ld_blocks.store_forward`): 165 M to 154 M, by all four changes; most have another cause
- code of `tests/kernels`: 45,280 to 42,544 bytes on x86-64 with the list growth above, 39,744 to 36,544 on aarch64
- the ten loops of `tests/kernels`: none moved by more than their noise

## Words read by bytes

The library reads a word of bytes as `u32.from(b[0]) | u32.from(b[1]) << 8 | …`, as Go's does, which was a load, a shift and an `or` for each byte. By `hype bench library/crypto` on one performance core of the x86-64 laptop, the least of two:

| | before | one load |
|---|---|---|
| ChaCha20-Poly1305 seals 16 KiB | 58.3 us | 51.7 us |
| SHA3-256 of 16 KiB | 44.4 us | 41.9 us |
| SHA-512 of 16 KiB | 37.7 us | 36.2 us |
| SHA-256 of 16 KiB | 66.5 us | 64.4 us |

The checksum of `zstd` is 108 instructions for 147, and the search of `deflate` 690 for 763; packing and unpacking take as long as before. AES-GCM of 16 KiB went from 5.0 to 5.7 us with the same instructions in its loop, which lies elsewhere now.

## A build

A build of the compiler's driver by all performance cores, from an empty cache, on the same x86-64 laptop: the least of four.

| change | instructions | cycles |
| --- | --- | --- |
| locals made where they go | 92.78 G | 50.0 G |
| where a variable is, by dominators | 89.72 G | 49.0 G |
| words read by bytes, and what is known of numbers | 87.93 G | 48.7 G |
| the id and the checksum | 83.19 G | 47.3 G |

Of a variable all of whose marks are in one block, which are nine in ten of the blocks gone through, what it is elsewhere follows from the tree of
dominators. The step before went through each block and those that lead to it, twice where there is a loop. It took what comes from outside of a scope for
unknown, so some 12,500 blocks of the compiler more have a variable now, and none has one less.

### The id and the checksum

SHA-256 of the executable and its debug file, 42 MB, and then the checksum of the debug file on one thread were 7% of the instructions of a build. With XXH64 for each MiB, and the checksum in pieces of a MiB
on all threads, the stage that links takes 110 ms and not 199, and 0.80 s of processor time and not 1.25. The whole build takes 17.5 s of processor time and not 18.2, the least of three.

### Lists that grow

5,662 copies of 64 KiB and more move 1.65 GB in a build, most as a list doubles. The functions join the object on one thread, whose lists are now asked for once, by the sums of what the writers have: the stage
that writes machine code takes 458 ms of wall time and not 512, and a build has 13.7 M loads that miss the last cache and not 15.4 M.

### Pages of the heap

Of the 478,000 page faults of a build, 368,000 are in the copy of a list that grew, to memory that is new. The same build on the x86-64 laptop, the least of four, with a heap that takes its pages from chunks of 4 MiB
once a pool asked for 2 MiB. Without large pages is with `PR_SET_THP_DISABLE`, as on a system that has them only for who asks.

| | wall | user | kernel | peak |
| --- | --- | --- | --- | --- |
| each mapping by itself | 4.88 s | 17.61 s | 1.48 s | 1,492 MB |
| chunks | 4.57 s | 17.56 s | 0.68 s | 1,850 MB |
| chunks, and four sizes for each power of two | 4.59 s | 17.60 s | 0.66 s | 1,665 MB |
| each by itself, without large pages | 4.94 s | 17.68 s | 1.68 s | 1,477 MB |
| chunks, without large pages | 4.72 s | 17.44 s | 1.35 s | 1,468 MB |

A check of the same package has 6,700 page faults and not 135,100. Four sizes for each power of two take no less memory on an Apple laptop, whose pages are of 16 KiB, and 5% more of the system's time, the mean of eight.
A limit of 64 MiB for each pool in place of 4, with chunks, moves nothing.

## What the program's data holds

A load of a `comptime` value that is no plain number, as a field of a struct or the tag of an `Option`, read memory as the program ran, and both ways of a branch on it were kept. A check of the driver by the compiler that folds them, on the x86-64 laptop:

| | before | after |
| --- | --- | --- |
| the executable | 9,177,752 bytes | 8,992,968 bytes |
| instructions | 29.12 G | 28.97 G |
| cycles | 13.54 G | 13.42 G |
| misses of the first data cache | 69.0 M | 65.8 M |
| misses of the first instruction cache | 438 M | 422 M |

`examples/tour` goes from 31,824 to 30,944 bytes on x86-64. A build takes as long as before.

## Loads that a test does

Of the 1.76 million instructions of the compiler on x86-64, some 25,000 loaded a word that the next one compared with a register, most of them a length for the check of an index,
and 64,000 loaded what the next one compared with zero. A comparison with memory does both. A check of the driver by the compiler that has it, on the x86-64 laptop:

| | before | after |
| --- | --- | --- |
| the executable | 8,958,488 bytes | 8,809,032 bytes |
| instructions | 28.84 G | 27.84 G |
| cycles | 13.31 G | 13.24 G |
| misses of the first instruction cache | 415.5 M | 401.6 M |

A build takes 17.47 s of the processor's time, from 17.65 s. On aarch64 only loads and stores reach memory, and nothing changes.

## What is known of numbers

The least and the most of a number went through a sum, a difference and a shift by a known count alone. They go now through a product, a quotient, what is left by one, a shift to
the left, `|` and `^` too, and the check of a shift, a quotient and a product by a known number is an instruction of its own, which they take away.

- code of `tests/kernels` with the shifted comparison: 39,728 to 39,040 bytes on x86-64, 35,568 to 35,024 on aarch64
- the ten loops of `tests/kernels`: no more than where a function lies moves them. `fib`, whose instructions are the same, takes 15% less time 32 bytes further on
- 6,000,000 numbers of 64 bits taken apart into decimal digits, with three divisions of a `u32` by 60 and 7 for each: 2.995 G to 0.733 G cycles on the x86-64 laptop, 1.06 G to 0.61 G on the Apple one
