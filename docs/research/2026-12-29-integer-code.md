# Integer instructions in the compiler

29 December 2026. The compiler ran on the [same driver and hosts](2026-12-29-compiler-passes.md) as the optimizer changes.
Each executable under test built itself. The kernel programs also came from `879b5e0e`.

## Repetition

Each of the ten kernels ran in five groups of four, in the order A B B A, on one performance core of the x86-64 laptop
and with sleep inhibited on the Apple laptop. With A and B the same executable, the largest absolute difference between
medians was 0.81% for the byte sum on x86-64 and 0.22% for the tree on Apple. The count of allocations agreed for every pair.

## Sums on x86-64

In a fixed build of the driver, 339 adds, 263 subtracts and 444 address calculations used 32-bit destinations.
There were 693 fewer moves of the low half of a register to itself and 101 fewer shifts to check the high half.
The executable went from 8,809,032 to 8,804,552 bytes. The kernels lost 32 bytes of code and the tour lost 16.
On Apple the driver and the kernels were identical. A cross-check against the bootstrap and integer arithmetic agreed
on all 2,387 inputs including 326 panics, with their locations.

Fannkuch kept the same start address and replaced a sign extension and comparison before a branch by a branch on overflow
and a sign extension on success. Its two median times fell by 6.67% and 5.92%. Mandelbrot replaced a move, sum and extension
by a single `lea` twice, for 1.29% and 0.45% less time.
After accounting for addresses, the other eight kernels kept the same instructions. The sieve moved 32 bytes earlier
and took 5.16% and 4.84% longer. Matrix multiplication moved as far and took 2.80% and 3.32% less time.
Neither change measures the cost of an addition.

Before the dominator arrays were combined, misses of the first instruction cache in a check were 403.2 / 404.8 M.
With them combined the same change gave 407.4 / 416.8 M. Data misses were 66.5 M on both sides.
The wall times below also varied. Eight more builds per compiler in alternating order gave minima of 4.407 / 4.424 s
and medians of 4.670 / 4.549 s. The reduction in instructions repeated.

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 28.144 / 28.017 | 13.423 / 13.361 | 3.79 / 3.784 | 3.668 / 3.634 | 0.101 / 0.115 | 615 / 617 |
| x86-64 build | 74.024 / 73.621 | 43.165 / 43.154 | 4.337 / 4.636 | 15.801 / 16.167 | 0.649 / 0.656 | 1776 / 1768 |
| Apple check | 30.95 / 30.96 | 9.627 / 9.567 | 2.58 / 2.57 | 2.5 / 2.51 | 0.36 / 0.34 | 641 / 641 |
| Apple build | 79.31 / 79.49 | 26.218 / 26.372 | 3.57 / 3.59 | 7.8 / 7.85 | 0.83 / 0.88 | 1534 / 1536 |

## Comparisons with memory

The x86-64 driver had 60,218 comparisons with memory in place of 57,536, taking the executable from 8,804,552 to 8,796,456 bytes.
For two signed half words the first load still extends the value. A single `cmp di, word ptr [rsi]` replaced the second
load and the register comparison. Tests of the six relations over signed and unsigned values of 8, 16, 32 and 64 bits,
with another load or an immediate, matched the bootstrap, the earlier compiler and the expected answers in 19,488 cases.

The kernels' bench executable lost 16 bytes. Among the timed loops only the heap sort changed instructions.
It took 0.39% more time in the median. The unchanged sieve moved another 16 bytes earlier and took 3.84% less.
The driver and kernel executables on Apple were unchanged. First instruction cache misses on x86-64 in a check went from 416.9 to 407.5 M.

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 28.017 / 27.974 | 13.379 / 13.361 | 3.796 / 3.767 | 3.657 / 3.636 | 0.117 / 0.106 | 617 / 617 |
| x86-64 build | 73.622 / 73.515 | 43.050 / 43.119 | 4.584 / 4.654 | 16.175 / 16.228 | 0.663 / 0.658 | 1775 / 1775 |
| Apple check | 31.05 / 31.05 | 9.636 / 9.648 | 2.59 / 2.59 | 2.51 / 2.51 | 0.36 / 0.37 | 641 / 641 |
| Apple build | 79.62 / 79.57 | 26.446 / 26.45 | 3.6 / 3.6 | 7.86 / 7.85 | 0.9 / 0.89 | 1530 / 1532 |

## Unsigned arithmetic on AArch64

The compressor in `hype.collections` went from 624 to 576 bytes. Eleven additions in W registers replaced
eleven additions in X registers followed by bit field extractions. The fixed Apple driver went from 7,879,922 to
7,863,410 bytes. The x86-64 executable and debug file stayed identical. The compiler itself grew by 1,008 bytes on x86-64.
The same 2,387 inputs ran on Apple as on x86-64, with the same results and 326 matching panics.

The AArch64 kernel program lost 16 bytes of code. The matrix benchmark took 22.03% less time on Apple.
The 204 bytes containing its inner loop were identical, 16 bytes earlier in the file. Its 64-bit index arithmetic
and floating-point instructions give no evidence about 32-bit addition.

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.974 / 27.974 | 13.391 / 13.312 | 3.735 / 3.718 | 3.606 / 3.59 | 0.102 / 0.107 | 617 / 617 |
| x86-64 build | 73.514 / 73.513 | 43.022 / 43.076 | 4.504 / 4.393 | 16.012 / 15.947 | 0.664 / 0.628 | 1788 / 1793 |
| Apple check | 31.07 / 30.96 | 9.644 / 9.586 | 2.55 / 2.58 | 2.48 / 2.49 | 0.37 / 0.37 | 641 / 641 |
| Apple build | 79.62 / 79.11 | 26.475 / 26.141 | 3.6 / 3.57 | 7.86 / 7.8 | 0.9 / 0.85 | 1532 / 1532 |

## Arithmetic with memory

The driver contains 16,702 additions, 211 subtractions and 820 bitwise operations taking an operand directly from memory.
In a checked addition, `mov rsi, [rsi]` followed by `add rax, rsi` became `add rax, [rsi]`, with the same branch on carry.
The prototype computed 222 addresses separately when a register holding part of the address also took the result.
For 207 commutative operations the load can instead go directly into that register.
The fixed driver went from 8,796,456 to 8,750,440 bytes and the kernel program lost 48 bytes of code.
The Apple executables matched. The bootstrap, the older compiler and the candidate agreed with the expected results of
10,926 arithmetic operations on direct and scaled addresses and 19,488 comparisons.

The x86-64 check went from 411.0 to 399.5 M first instruction cache misses and 66.4 to 66.8 M first data cache misses.
The heap sort took 2.42% less time, the sieve 2.60% more, and the unchanged recursive Fibonacci function
took 6.63% more after moving 144 bytes earlier. Its median of 330,025 ns is close to the initial 332,558 ns.
The ten kernels allocated the same number of blocks on both sides.

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.974 / 27.609 | 13.369 / 13.264 | 3.775 / 3.739 | 3.641 / 3.605 | 0.109 / 0.109 | 617 / 617 |
| x86-64 build | 73.514 / 72.120 | 43.084 / 42.648 | 4.421 / 4.33 | 15.927 / 15.782 | 0.617 / 0.654 | 1772 / 1785 |
| Apple check | 31 / 30.96 | 9.575 / 9.582 | 2.56 / 2.58 | 2.43 / 2.49 | 0.36 / 0.37 | 641 / 641 |
| Apple build | 79.24 / 79.26 | 26.314 / 26.254 | 3.59 / 3.58 | 7.82 / 7.78 | 0.88 / 0.88 | 1534 / 1531 |

## Byte registers on x86-64

The encoder wrote 0x40 for a memory base numbered 4 through 7 even where the instruction used
`al` through `bl`. A zero extension could also get the prefix from the destination of 32 bits.
The new tests failed on `cmp byte ptr [rdi + 8], al` and `movzx edi, al` and now agree with
`llvm-mc` on both operands of each form. All 19,488 generated comparisons and the 269 sizes of
copy passed with both compilers and the bootstrap.

Disassembly of the fixed driver counted 2,274 bare REX prefixes before, including 1,800
unnecessary ones on stores and 72 on comparisons. All 402 left named a low byte register that
requires the prefix. The driver went from 8,741,976 to 8,740,312 bytes after alignment.
The Apple driver, debug information and kernels were byte identical. On x86-64 the ten kernel
loops stayed in place. The hash of 100,000 words differed by 1.42% in the first set. Its 80 bytes
were identical and a repeat with 20 samples per position took 107,029 and 107,037 ns.

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.605 / 27.605 | 13.174 / 13.153 | 3.734 / 3.718 | 3.601 / 3.594 | 0.101 / 0.103 | 617 / 617 |
| x86-64 build | 70.280 / 70.285 | 41.428 / 41.357 | 4.453 / 4.278 | 15.395 / 15.099 | 0.63 / 0.61 | 1784 / 1777 |
| Apple check | 31.26 / 31.22 | 9.67 / 9.608 | 2.54 / 2.6 | 2.43 / 2.48 | 0.39 / 0.37 | 641 / 641 |
| Apple build | 77.48 / 77.34 | 25.875 / 25.649 | 3.58 / 3.58 | 7.63 / 7.61 | 0.9 / 0.86 | 1533 / 1530 |
