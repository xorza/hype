# The compiler passes

29 December 2026. Each compiler built itself, then checked and built the driver at `879b5e0e` with an empty package cache.
The x86-64 laptop ran checks on one performance core and builds on all cores, with separate builds on the performance cores for the counters.
The Apple laptop ran both on all cores. Each column takes the least of interleaved runs, three for the local counters and four for the rest.
Memory is the peak resident size in decimal MB.

## Repetition

| Same compiler twice | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 28.144 / 28.144 | 13.388 / 13.398 | | | | |
| x86-64 build | | | 4.399 / 4.501 | 16.538 / 16.512 | 0.670 / 0.694 | 1750 / 1803 |
| Apple check | 30.75 / 30.82 | 9.575 / 9.605 | 2.51 / 2.57 | 2.46 / 2.51 | 0.34 / 0.36 | |
| Apple build | 80.58 / 80.54 | 26.662 / 26.662 | 3.59 / 3.59 | 7.97 / 7.99 | 0.82 / 0.82 | |

The x86-64 checks missed the first data cache 67.0 / 67.1 M times and the first instruction cache 404.9 / 405.2 M times.
Branch misses were 132.8 M in both.

## Dominator passes

Finding dominators and their common ancestors accounted for 1.93% and 1.40% of the x86-64 build samples.
The first incoming edge used to schedule a second walk, which called `common` even for a single predecessor.
Both machines now compare the block numbers only when a known parent changes.
A separate enumeration compared the parent of every block with the old iteration on all 56,059 ordered graphs of one to five blocks with up to two distinct successors per block. All agreed.

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 28.144 / 28.144 | 13.402 / 13.302 | | | | |
| x86-64 build | 75.264 / 74.374 | 44.087 / 43.381 | 4.597 / 4.422 | 16.720 / 16.156 | 0.772 / 0.759 | 1704 / 1717 |
| Apple check | 30.84 / 30.84 | 9.602 / 9.613 | 2.51 / 2.56 | 2.45 / 2.49 | 0.35 / 0.36 | |
| Apple build | 80.56 / 79.95 | 26.628 / 26.687 | 3.55 / 3.60 | 7.97 / 7.91 | 0.82 / 0.91 | |

The x86-64 build missed 348.34 / 340.72 M branches. The compiler grew from 8,809,032 to 8,809,064 bytes on x86-64
and stayed at 7,879,922 on Apple. The fixed source produced the same executable and debug file byte for byte on x86-64.

## Available values

The old table hashed a new instruction at lookup and again at insertion. Every candidate in a bucket cost two 32-byte loads
and stores on x86-64 and four 16-byte pairs on Apple. The new 32-byte row keeps the hash and refers to the output instruction.
The hash filters a bucket before any full comparison. A separate test forced equal hashes for different constants and classes
and checked that leaving a branch brings the previous comparison back.

The prototype on `spike-known`, against `879b5e0e`, took 75.152 G instructions to build on x86-64 (from 75.264) and 80.36 G
on Apple (from 80.76). The following comparison includes the change to the dominator walk on both sides.

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 28.144 / 28.144 | 13.343 / 13.367 |  |  |  |  |
| x86-64 build | 74.374 / 74.273 | 43.472 / 43.227 | 4.412 / 4.421 | 16.122 / 16.067 | 0.681 / 0.695 | 1776 / 1746 |
| Apple check | 30.9 / 30.9 | 9.621 / 9.618 | 2.53 / 2.58 | 2.46 / 2.5 | 0.36 / 0.36 |  |
| Apple build | 79.85 / 79.53 | 26.57 / 26.32 | 3.58 / 3.58 | 7.89 / 7.86 | 0.88 / 0.85 |  |

L1 data misses in the x86-64 build fell from 216.96 M to 213.87 M. The compiler grew by 408 bytes on x86-64.
The fixed source gave the same executable and debug file. Neither check saves instructions.

## Dominator storage

Seven growing arrays each ran a doubling copy loop in `find`. Grouping the tree fields but pushing a node on each visit
left a capacity check per block. On x86-64 it took 74.296 G build instructions against 74.375 G. Apple took 79.66 G against 79.69 G.
A single fill including the pending parent reduced those to 74.125 G against 74.373 G and 79.74 G against 79.91 G.
The code for `find` fell from 3,744 to 1,552 bytes on x86-64 and from 3,424 to 1,520 on Apple.

The reverse count can retain the size of a child's subtree and all later siblings. Subtracting it from the parent's end gives the
same start as the old cursor in sibling order. A comparison on all 46,234 trees of up to nine nodes whose parent precedes its
children agreed on both ends of every interval.

The x86-64 wall time needed a second look. The first four builds of each version took at least 4.414 and 4.585 s.
Eight more in alternating order gave 4.352 and 4.343 s. Their medians were 4.492 and 4.731 s, of which the check alone
took 2.955 and 3.184 s before the optimizer ran. Median processor time in the optimizer fell from 8.709 to 8.590 s.
The wall times give no clear result.

With the new value table on both sides, the optimizer made 336,331 / 334,872 allocations at the least on x86-64.
The driver built from fixed source and its debug file still matched byte for byte.

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 28.144 / 28.144 | 13.348 / 13.36 |  |  |  |  |
| x86-64 build | 74.273 / 74.024 | 43.311 / 43.161 | 4.38 / 4.567 | 16.064 / 16.229 | 0.655 / 0.674 | 1769 / 1781 |
| Apple check | 30.9 / 30.89 | 9.612 / 9.619 | 2.52 / 2.58 | 2.45 / 2.51 | 0.36 / 0.36 |  |
| Apple build | 79.65 / 79.42 | 26.403 / 26.357 | 3.59 / 3.59 | 7.85 / 7.83 | 0.88 / 0.87 |  |

## Predecessors for debug locations

Register allocation sees exactly the blocks and jumps the locator sees. On both architectures the call to
`Preds.find` disappeared from `Locator.fill` and stayed in `Allocator.allocate`. On x86-64 the largest instruction
count of the prototype was 73,477,345,695 and the smallest of the original was 73,512,893,130 over three builds
each. The optimization affects only a build. The x86-64 driver and its separate debug file were byte-identical,
as was the Apple executable.
With arithmetic loads folded, the gain on x86-64 was smaller. The three pairs took
72.121 / 72.114, 72.123 / 72.113 and 72.121 / 72.114 G instructions. The encoder made between
10,497 and 10,507 allocations before, and between 10,477 and 10,490 afterwards.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.609 / 27.609 | 13.302 / 13.241 | 3.75 / 3.736 | 3.625 / 3.609 | 0.094 / 0.104 | 615 / 617 |
| x86-64 build | 72.121 / 72.113 | 42.858 / 42.713 | 4.398 / 4.337 | 15.781 / 15.677 | 0.638 / 0.678 | 1778 / 1774 |
| Apple check | 30.98 / 30.97 | 9.605 / 9.583 | 2.58 / 2.58 | 2.44 / 2.49 | 0.37 / 0.37 | 641 / 641 |
| Apple build | 79.17 / 79.06 | 26.144 / 26.065 | 3.58 / 3.57 | 7.79 / 7.8 | 0.85 / 0.83 | 1535 / 1534 |

## Register sets

An iterator with registers 3 and 63 used to shift its mask 64 times. Taking the least significant set bit and
clearing it leaves two iterations in the same order. At the end of allocation, the loop in the x86-64 compiler
uses `tzcnt`, and the Apple compiler uses `rbit` then `clz`. The x86-64 compiler lost 304 bytes. The fixed driver
and its debug file still matched on x86-64, and the Apple driver matched too.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.609 / 27.609 | 13.194 / 13.243 | 3.779 / 3.744 | 3.64 / 3.614 | 0.102 / 0.101 | 617 / 617 |
| x86-64 build | 72.114 / 71.863 | 42.699 / 42.551 | 4.408 / 4.492 | 15.874 / 15.875 | 0.663 / 0.639 | 1775 / 1765 |
| Apple check | 31 / 31.03 | 9.588 / 9.581 | 2.58 / 2.58 | 2.49 / 2.48 | 0.37 / 0.37 | 641 / 641 |
| Apple build | 79.27 / 79.01 | 26.304 / 26.156 | 3.58 / 3.58 | 7.82 / 7.76 | 0.88 / 0.89 | 1533 / 1534 |

## Registers in debug locations

The debugger needs to know all the places that hold a value as copies come and go. Two scans of all 64 registers
at each block and another when a register was lost became walks of just the occupied bits in the same order.
The compiler uses `tzcnt` on x86-64 and `rbit` then `clz` on Apple. The main walk shrank from 7,648 to 7,232 bytes
and from 6,464 to 6,096 respectively.

The first version appended a list of occupied registers when an edge needed saving. In three builds on x86-64 the
encoder made 10,550 to 10,558 allocations against 10,471 to 10,482. A mask and an array sized for the registers
together took 10,460 to 10,502 against 10,483 to 10,490. On Apple the corresponding counts were 12,219 to 12,247
against 12,267 to 12,288. A block reached only from the preceding block needs no copy in either version.

The driver and its debug information were byte-identical on all four targets. The register locations at a jump
over another block, around a scratch register and after a call leaving two copies matched the previous locator.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.609 / 27.609 | 13.232 / 13.234 | 3.735 / 3.743 | 3.599 / 3.605 | 0.11 / 0.112 | 617 / 617 |
| x86-64 build | 71.862 / 70.417 | 42.521 / 41.949 | 4.391 / 4.386 | 15.767 / 15.507 | 0.608 / 0.627 | 1775 / 1771 |
| Apple check | 31.13 / 31.13 | 9.613 / 9.624 | 2.58 / 2.59 | 2.48 / 2.49 | 0.38 / 0.38 | 641 / 641 |
| Apple build | 79.18 / 77.53 | 26.312 / 25.856 | 3.6 / 3.57 | 7.76 / 7.63 | 0.93 / 0.91 | 1534 / 1531 |

## Scratch tables

Group placement assigns each item in the order of its key. The counts need resetting, but the old items
are never read. The same holds for the entries a pass writes before use or resets on its way out.
In the predecessor builder the compiler subtracts the retained length from the new count. Both the x86-64
`je` and the AArch64 `cbz` now skip the copy loop if the table fits in the previous length. The code of the
walk over variable locations shrank from 7,232 to 7,168 bytes and from 6,096 to 6,048 respectively.

The driver and its separate debug information matched byte for byte on all four targets.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.609 / 27.609 | 13.222 / 13.208 | 3.762 / 3.762 | 3.638 / 3.637 | 0.102 / 0.099 | 617 / 617 |
| x86-64 build | 70.417 / 70.288 | 41.991 / 41.938 | 4.371 / 4.271 | 15.516 / 15.336 | 0.655 / 0.64 | 1782 / 1785 |
| Apple check | 31.15 / 31.18 | 9.604 / 9.63 | 2.58 / 2.6 | 2.48 / 2.48 | 0.38 / 0.38 | 641 / 641 |
| Apple build | 77.53 / 77.23 | 25.851 / 25.652 | 3.58 / 3.56 | 7.62 / 7.62 | 0.9 / 0.85 | 1532 / 1532 |

## Operand order

Building a block took a separate walk to remake constants and addresses before mapping the operands of each
instruction. Calls walked their argument list twice as well. Letting the mapping function update the writer
removed the call of `Op.operands` and the preparatory walk. In exchange the mapping must visit operands in
order, including a base before its index, a low half before the high half and a callee before its arguments.

The block writer shrank from 13,680 to 13,120 bytes on x86-64 and from 11,952 to 11,424 on Apple.
The driver and its debug information were byte-identical for all four targets.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.206 / 13.14 | 3.797 / 3.802 | 3.673 / 3.677 | 0.102 / 0.104 | 615 / 617 |
| x86-64 build | 70.255 / 69.810 | 41.063 / 40.724 | 4.57 / 4.495 | 15.422 / 15.316 | 0.681 / 0.655 | 1786 / 1783 |
| Apple check | 31.34 / 31.32 | 9.655 / 9.683 | 2.61 / 2.61 | 2.43 / 2.49 | 0.39 / 0.4 | 641 / 641 |
| Apple build | 77.6 / 77.09 | 25.94 / 25.841 | 3.59 / 3.6 | 7.63 / 7.58 | 0.93 / 0.94 | 1531 / 1532 |

## Jump threading

A test with a single incoming edge does not start a search for a way past it. Nor do parameters on a
return or stop require any graph analysis. Waiting for one of the remaining blocks before finding
dominators and readers gave the first result below. The second version postponed the scan for readers
until the first short block with parameters. That required a separate scan for tests that hold and made
little difference by itself.

The last version first checks that a branch has a known way in or that a jump does nothing else.
Finding readers can wait until then or until the first candidate for an idle loop. On both targets
the call of `Threader.known` for eligibility now precedes the loop calling `Op.operands`. Debug marks
need their values replaced only if a block was copied.

The driver and its debug information matched on all four targets in all three trials. A longer run
of the random test checked the effects of the optimization steps on 12,000 functions.

### After ruling out single predecessors and terminal blocks

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.141 / 13.149 | 3.766 / 3.76 | 3.64 / 3.62 | 0.105 / 0.103 | 617 / 617 |
| x86-64 build | 69.811 / 69.639 | 40.887 / 40.497 | 4.239 / 4.262 | 14.925 / 14.931 | 0.634 / 0.662 | 1790 / 1774 |
| Apple check | 31.36 / 31.34 | 9.678 / 9.695 | 2.54 / 2.61 | 2.43 / 2.49 | 0.39 / 0.39 | 641 / 641 |
| Apple build | 76.78 / 76.69 | 25.492 / 25.545 | 3.56 / 3.57 | 7.58 / 7.56 | 0.83 / 0.87 | 1529 / 1530 |

### At the first short block with parameters

| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.177 / 13.19 | 3.718 / 3.72 | 3.581 / 3.579 | 0.117 / 0.102 | 617 / 617 |
| x86-64 build | 69.810 / 69.669 | 40.590 / 40.685 | 4.258 / 4.346 | 15.007 / 15.006 | 0.626 / 0.621 | 1777 / 1795 |
| Apple check | 31.32 / 31.37 | 9.669 / 9.677 | 2.6 / 2.61 | 2.49 / 2.49 | 0.38 / 0.39 | 641 / 641 |
| Apple build | 77.06 / 76.83 | 25.823 / 25.68 | 3.59 / 3.58 | 7.59 / 7.56 | 0.92 / 0.9 | 1530 / 1530 |

### At the first possible copy or idle loop
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.113 / 13.139 | 3.687 / 3.694 | 3.556 / 3.553 | 0.109 / 0.109 | 617 / 617 |
| x86-64 build | 69.810 / 69.329 | 40.799 / 40.380 | 4.194 / 4.259 | 14.97 / 14.842 | 0.663 / 0.631 | 1786 / 1778 |
| Apple check | 31.34 / 31.34 | 9.684 / 9.664 | 2.57 / 2.61 | 2.46 / 2.49 | 0.39 / 0.39 | 641 / 641 |
| Apple build | 77.09 / 76.47 | 25.771 / 25.551 | 3.58 / 3.58 | 7.59 / 7.51 | 0.92 / 0.91 | 1530 / 1532 |

## Chains of tests

Both targets now call `link` twice before the first possible call to `Preds.find`. A chain still needs
a single incoming edge to each test after its head. A test without debug marks also skips the walk
to forget them at every target. Driver and debug bytes matched on all four targets.

The first difference in build wall time on x86-64 exceeded the 3% range. In eight more builds in alternating
order the minima were 4.243 and 4.183 s. The medians were 4.325 and 4.498 s, of which the check before
the changed pass took 2.904 and 3.064 s. Pinned checks used the same instructions. Median optimizer CPU
time fell from 7.836 to 7.795 s and its median allocation count from 340,700 to 340,457.
Over eight runs on Apple the median build instruction count was 76,627 / 76,503 M, cycles 25,676 / 25,613 M
and optimizer allocations 335,268 / 335,078. The table gives the first four builds.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.159 / 13.133 | 3.744 / 3.732 | 3.577 / 3.577 | 0.121 / 0.104 | 617 / 617 |
| x86-64 build | 69.329 / 69.217 | 40.381 / 40.281 | 4.139 / 4.276 | 14.806 / 14.84 | 0.616 / 0.666 | 1772 / 1779 |
| Apple check | 31.41 / 31.37 | 9.69 / 9.673 | 2.56 / 2.61 | 2.44 / 2.49 | 0.39 / 0.39 | 641 / 641 |
| Apple build | 76.36 / 76.39 | 25.361 / 25.511 | 3.57 / 3.58 | 7.5 / 7.5 | 0.87 / 0.91 | 1530 / 1531 |

## Reading operands in place

The list of operands reads fields from an instruction of 32 bytes. The call used to copy that instruction
to the stack. On x86-64 the caller stored a YMM register there and passed its address. On Apple it loaded
and stored a pair of Q registers. Changing the receiver alone still left copies in the liveness, slot
and register walks. Borrowing from the original buffer there let both calls in `Rewriter.walk` pass the
instruction address. The generated driver and its debug information matched on all four targets.

The three build instruction counts on x86-64 were 69.216 to 69.219 G before and 69.160 to 69.162 G after.
The instruction cache missed 401.3 / 407.1 M times on checks of the self-built compiler. Both checks
ran 27.596 G instructions and differed by 0.10% in cycles. The check runs none of these passes.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.133 / 13.146 | 3.737 / 3.766 | 3.595 / 3.607 | 0.104 / 0.112 | 617 / 617 |
| x86-64 build | 69.216 / 69.160 | 40.379 / 40.284 | 4.252 / 4.314 | 14.8 / 14.732 | 0.645 / 0.652 | 1788 / 1782 |
| Apple check | 31.42 / 31.45 | 9.675 / 9.715 | 2.61 / 2.62 | 2.49 / 2.49 | 0.39 / 0.4 | 641 / 641 |
| Apple build | 76.46 / 76.11 | 25.516 / 25.216 | 3.58 / 3.57 | 7.5 / 7.45 | 0.92 / 0.86 | 1530 / 1531 |

## Empty variants

The liveness walk and register allocator called the equality function for the full instruction set
just to distinguish a parameter or an undefined value. Both variants carry no fields. The independent
tests of the tags took the same build instructions as the match in the table to within 0.002 G on
x86-64 and 0.02 G on Apple. The match keeps the three sources of live operands together.

The calls to `Eq.eq<Op>` disappeared in both architectures. The place that looks up an undefined
value was also inlined. The driver and debug information stayed byte-identical on all four targets.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.138 / 13.193 | 3.713 / 3.702 | 3.58 / 3.568 | 0.112 / 0.102 | 617 / 617 |
| x86-64 build | 69.160 / 68.934 | 40.244 / 40.277 | 4.356 / 4.219 | 14.806 / 14.682 | 0.659 / 0.648 | 1788 / 1770 |
| Apple check | 31.47 / 31.48 | 9.704 / 9.718 | 2.62 / 2.62 | 2.49 / 2.49 | 0.4 / 0.4 | 641 / 641 |
| Apple build | 76.3 / 76.01 | 25.396 / 25.264 | 3.58 / 3.57 | 7.46 / 7.42 | 0.91 / 0.91 | 1531 / 1528 |

## Values that are already simple

A constant, a slot address, a name or an undefined value needs no arithmetic simplification. The first
version returned early from the general writer. It still reserved 2,120 bytes for locals on x86-64 and
1,776 on Apple before the first test. Giving the simplifier its own function reduced those amounts to
144 and 128 bytes in the entry point, which now includes the lookup.

Both versions gave the same driver and the same debug information on all four targets.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.197 / 13.13 | 3.716 / 3.706 | 3.585 / 3.58 | 0.108 / 0.105 | 617 / 617 |
| x86-64 build | 68.934 / 68.824 | 40.195 / 40.001 | 4.246 / 4.235 | 14.607 / 14.57 | 0.593 / 0.671 | 1775 / 1787 |
| Apple check | 31.56 / 31.57 | 9.715 / 9.722 | 2.61 / 2.62 | 2.48 / 2.49 | 0.4 / 0.41 | 641 / 641 |
| Apple build | 76.08 / 75.81 | 25.3 / 25.12 | 3.57 / 3.56 | 7.43 / 7.39 | 0.92 / 0.88 | 1528 / 1532 |

## Locations on branches

The six cases of the regression pass the same word along, each with its own value for a local.
A pass that returned false used to leave 26 records in place of six, including unavailable locations.
It now preserves the six, and a later search that actually combines the cases marks their conflicting
values unavailable. The test checks the two ends of the range and the paths on either side.

For the fixed driver the text sections match on all four targets. Only the debug identity, debug
checksum or signature changes in the executables. The x86-64 ELF location lists grew by eight bytes.
The instruction counts are within noise.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.122 / 13.105 | 3.728 / 3.728 | 3.593 / 3.599 | 0.107 / 0.107 | 617 / 617 |
| x86-64 build | 68.823 / 68.826 | 39.996 / 39.876 | 4.194 / 4.185 | 14.557 / 14.501 | 0.65 / 0.654 | 1781 / 1770 |
| Apple check | 31.56 / 31.56 | 9.732 / 9.731 | 2.58 / 2.62 | 2.44 / 2.49 | 0.4 / 0.41 | 641 / 641 |
| Apple build | 76.04 / 76.04 | 25.432 / 25.351 | 3.56 / 3.58 | 7.42 / 7.42 | 0.95 / 0.94 | 1530 / 1533 |

## Counting operands

A 32-bit count beside three 32-bit value identifiers and a pair of list indices cut the result from
32 bytes to 24. Both machines used a narrower store for the count. The function still took 1,760
bytes on x86-64 and 2,112 on Apple. The driver and debug files matched on all targets.
Neither the cycles nor the instructions cleared the noise floor.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.112 / 13.155 | 3.697 / 3.718 | 3.542 / 3.57 | 0.11 / 0.111 | 617 / 617 |
| x86-64 build | 68.825 / 68.823 | 40.059 / 40.135 | 4.418 / 4.307 | 14.806 / 14.75 | 0.643 / 0.666 | 1796 / 1790 |
| Apple check | 31.53 / 31.53 | 9.715 / 9.726 | 2.6 / 2.62 | 2.48 / 2.49 | 0.4 / 0.4 | 641 / 641 |
| Apple build | 76.1 / 76.06 | 25.413 / 25.429 | 3.59 / 3.59 | 7.41 / 7.43 | 0.96 / 0.95 | 1531 / 1533 |

## Word constants in a scope

A test of two words establishes one for the comparison and zero for its negation. The old writer
hashed each constant and looked for it in the same bucket array as every other instruction. Both
processors now check the operation, the word and its class before the call to the hash function and
read the value by index. The table's scope mark also holds those two entries. A sibling block cannot
read a value first defined in its sibling. The driver and all debug files agree on the four targets.

The first Apple checks differed by 0.16% in instructions. With four more pairs in reverse order the
eight-run medians were 31.6179 and 31.6256 G instructions and 9.7543 and 9.7448 G cycles. The
corresponding builds took 76.156 and 75.777 G instructions.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.119 / 13.133 | 3.698 / 3.692 | 3.565 / 3.565 | 0.111 / 0.105 | 617 / 617 |
| x86-64 build | 68.825 / 68.400 | 39.902 / 39.985 | 4.411 / 4.193 | 14.759 / 14.625 | 0.64 / 0.653 | 1775 / 1780 |
| Apple check | 31.57 / 31.62 | 9.724 / 9.741 | 2.6 / 2.63 | 2.46 / 2.49 | 0.4 / 0.41 | 641 / 641 |
| Apple build | 76.16 / 75.76 | 25.455 / 25.402 | 3.59 / 3.6 | 7.43 / 7.4 | 0.96 / 0.97 | 1533 / 1530 |

## Selected operands

The first pass counts reads. Keep the inputs it decodes there, replacing them with the instruction
when an address is folded, or with the address inputs when an instruction does a load. The liveness
walk, register allocator and emitter on both machines lost their calls to `Op.operands`. The driver
and debug files still agree byte for byte on all four targets.

### Parallel buffers

A second buffer per worker cut instructions on x86-64. The Apple result and the first x86-64
wall time gave no clear advantage.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.139 / 13.141 | 3.739 / 3.731 | 3.59 / 3.599 | 0.106 / 0.106 | 617 / 617 |
| x86-64 build | 68.401 / 68.214 | 39.831 / 39.704 | 4.255 / 4.461 | 14.676 / 14.829 | 0.638 / 0.633 | 1796 / 1784 |
| Apple check | 31.58 / 31.59 | 9.658 / 9.717 | 2.6 / 2.62 | 2.49 / 2.49 | 0.39 / 0.41 | 641 / 641 |
| Apple build | 75.39 / 75.43 | 25.074 / 25.276 | 3.56 / 3.58 | 7.4 / 7.39 | 0.87 / 0.94 | 1531 / 1532 |

### One record per instruction

Reserving a single buffer for the function brought median allocation counts during encoding from
10,464 to 10,365 on x86-64 and from 12,247.5 to 12,144.5 on Apple.
The difference in x86-64 wall time shrank on eight more interleaved pairs, with medians of
4.434 and 4.482 s. CPU time in encoding was 3.444 and 3.448 s. Across both orders the Apple
build medians were 75.713 and 75.489 G instructions and 25.341 and 25.295 G cycles.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.099 / 13.139 | 3.678 / 3.67 | 3.536 / 3.539 | 0.098 / 0.11 | 617 / 617 |
| x86-64 build | 68.401 / 68.207 | 39.908 / 39.829 | 4.093 / 4.201 | 14.451 / 14.56 | 0.655 / 0.648 | 1781 / 1797 |
| Apple check | 31.6 / 31.56 | 9.725 / 9.681 | 2.62 / 2.6 | 2.48 / 2.49 | 0.41 / 0.4 | 641 / 641 |
| Apple build | 75.68 / 75.45 | 25.323 / 25.254 | 3.58 / 3.58 | 7.37 / 7.36 | 0.95 / 0.95 | 1531 / 1533 |

## Block ending operands

### A record per block

Only a conditional branch uses its direct operands. Keeping a record alongside every block's
requirements saved less than 0.1% of build instructions on x86-64 and none on Apple.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.145 / 13.152 | 3.732 / 3.717 | 3.601 / 3.587 | 0.11 / 0.109 | 617 / 617 |
| x86-64 build | 68.209 / 68.172 | 39.801 / 39.668 | 4.183 / 4.301 | 14.497 / 14.591 | 0.663 / 0.64 | 1782 / 1768 |
| Apple check | 31.63 / 31.55 | 9.743 / 9.718 | 2.6 / 2.62 | 2.47 / 2.49 | 0.41 / 0.4 | 641 / 641 |
| Apple build | 75.29 / 75.43 | 25.056 / 25.296 | 3.56 / 3.58 | 7.37 / 7.4 | 0.88 / 0.94 | 1530 / 1529 |

### Separate paths

Splitting branches from returns and jumps in the allocator and liveness walk removed the latter's
empty operand lists. This also saved less than 0.1% of the instructions on x86-64, and none on Apple.
Both experiments reproduced the driver and its debug files on all targets.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.189 / 13.134 | 3.727 / 3.693 | 3.592 / 3.559 | 0.106 / 0.109 | 617 / 617 |
| x86-64 build | 68.207 / 68.189 | 39.581 / 39.792 | 4.178 / 4.184 | 14.468 / 14.563 | 0.653 / 0.644 | 1791 / 1775 |
| Apple check | 31.61 / 31.58 | 9.723 / 9.726 | 2.61 / 2.62 | 2.47 / 2.49 | 0.41 / 0.41 | 641 / 641 |
| Apple build | 75.32 / 75.47 | 25.101 / 25.254 | 3.57 / 3.58 | 7.37 / 7.39 | 0.9 / 0.94 | 1529 / 1531 |

## Scopes at the end of a walk

A saved scope undoes the facts learned under a block for the first block outside its subtree.
If the interval reaches the end of the traversal there is no such block. The output and its debug
locations depend only on the values already written. Neither needs the earlier facts. The call
to `leave` with the largest 32-bit number disappeared from `walk` on both machines.

A second rewrite reused the same buffers after skipping an unreachable loop. The test of 12,000
random functions passed and the driver and its debug files matched on all four targets.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.103 / 13.115 | 3.702 / 3.707 | 3.562 / 3.551 | 0.101 / 0.111 | 617 / 617 |
| x86-64 build | 68.207 / 68.117 | 39.548 / 39.720 | 4.276 / 4.136 | 14.547 / 14.499 | 0.668 / 0.657 | 1789 / 1782 |
| Apple check | 31.63 / 31.66 | 9.731 / 9.732 | 2.62 / 2.62 | 2.49 / 2.49 | 0.41 / 0.41 | 641 / 641 |
| Apple build | 75.44 / 75.24 | 25.217 / 25.058 | 3.58 / 3.57 | 7.38 / 7.37 | 0.93 / 0.89 | 1531 / 1532 |

## Dominance for debug locations

Only a variable fragment with a definition in a single block and no home needs to know which later
blocks that definition dominates. The first block dominates all the rest. An absent value is absent
on both paths. Where there is no later block in scope, the query would have an empty range.

The driver and debug output were identical on all four targets, including the location lists.
| Before / after | Instructions (G) | Cycles (G) | Wall (s) | User (s) | Kernel (s) | Peak (MB) |
| --- | --- | --- | --- | --- | --- | --- |
| x86-64 check | 27.596 / 27.596 | 13.116 / 13.126 | 3.72 / 3.714 | 3.567 / 3.561 | 0.107 / 0.095 | 617 / 617 |
| x86-64 build | 68.119 / 68.029 | 39.710 / 39.613 | 4.154 / 4.227 | 14.454 / 14.491 | 0.648 / 0.643 | 1787 / 1766 |
| Apple check | 31.66 / 31.66 | 9.742 / 9.762 | 2.61 / 2.63 | 2.47 / 2.49 | 0.41 / 0.41 | 641 / 641 |
| Apple build | 75.41 / 75.18 | 25.218 / 25.045 | 3.58 / 3.57 | 7.37 / 7.36 | 0.93 / 0.89 | 1530 / 1531 |
