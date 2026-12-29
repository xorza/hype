# Performance journal of `perf-hype`

What was tried on the compiler, with what it gave. The measurements of the changes that were kept are in
[`research/2026-12-29-backend-measured.md`](research/2026-12-29-backend-measured.md), and what was decided is in the `AGENTS.md` of its folder.

## Hosts and noise

- **A high-end x86-64 laptop**: a check of the compiler's driver, pinned to one performance core. Instructions repeat to 0.1%, cycles to
  0.5%, misses of the first data cache to 2%. A whole build on all cores: 3% of its wall time, 1% of its processor time.
- **An Apple laptop processor**: the least of four checks in turn. Instructions repeat to 0.1%, cycles to 0.5%.
- **Memory**: a build of the compiler takes 1.8 GB at the most.

For the series starting at `879b5e0e`, [two runs of the same compiler](research/2026-12-29-compiler-passes.md#repetition)
differed by 0.08% in cycles of a check on x86-64 and 0.31% on Apple. Build wall time differed by 2.3% and 0% respectively.
Peak resident size on x86-64 reached 1,803 MB.
The largest change in a [kernel median](research/2026-12-29-integer-code.md#repetition) with the same executable was 0.81% on x86-64 and 0.22% on Apple.
The largest [copy and refill differences](research/2026-12-29-copies.md#repetition) in the same test were 4.03% and 0.50% on x86-64 and 0.85% and 0.54% on Apple.
The largest [row selection differences](research/2026-12-29-copies.md#a-row-selected-from-a-saved-pair) were 1.87% on x86-64 and 0.52% on Apple.
The largest difference between [branch workload medians](research/2026-12-29-branches.md#repetition) with the same binary was 0.47% on x86-64 and 1.60% on Apple.

## What counts

A change is kept where one number is better beyond the noise and none is worse. The peak of memory is the exception: it may grow where a build is faster, its code better or
fewer files are read and written, and is told with the change. The user's choice, as memory is there to be used.

## From `879b5e0e`

| Measure | Start | Now |
| --- | ---: | ---: |
| x86-64 check, instructions (G) | 28.144 | 27.563 |
| x86-64 check, cycles (G) | 13.386 | 13.129 |
| x86-64 build, instructions (G) | 75.263 | 67.958 |
| x86-64 build, cycles (G) | 44.047 | 39.529 |
| x86-64 build, wall (s) | 4.399 | 4.298 |
| x86-64 build, user (s) | 16.398 | 14.627 |
| x86-64 build, peak (MB) | 1791 | 1771 |
| x86-64 compiler (bytes) | 8,809,032 | 8,730,288 |
| Apple check, instructions (G) | 31.78 | 31.68 |
| Apple check, cycles (G) | 9.793 | 9.755 |
| Apple build, instructions (G) | 81.49 | 75.18 |
| Apple build, cycles (G) | 26.818 | 25.082 |
| Apple build, wall (s) | 3.66 | 3.57 |
| Apple build, user (s) | 8.01 | 7.36 |
| Apple build, peak (MB) | 1542 | 1532 |
| Apple compiler (bytes) | 7,879,922 | 7,863,410 |

## Earlier series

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
- [repeat the dominator walk](research/2026-12-29-compiler-passes.md#dominator-passes) only for a changed parent behind it, saving 1.18% of build instructions on x86-64 and 0.76% on Apple
- [hash each new instruction once](research/2026-12-29-compiler-passes.md#available-values), saving 0.14% of build instructions on x86-64 and 0.40% on Apple
- [fill the dominator tree once](research/2026-12-29-compiler-passes.md#dominator-storage), saving about 1,400 allocations per build
- [use 32-bit sums on x86-64](research/2026-12-29-integer-code.md#sums-on-x86-64), saving 0.45% of check instructions and 0.54% of build instructions
- [compare narrow loads in memory on x86-64](research/2026-12-29-integer-code.md#comparisons-with-memory), saving 8,096 bytes in the driver and 0.15% of check instructions
- [use W registers for unsigned 32-bit arithmetic on AArch64](research/2026-12-29-integer-code.md#unsigned-arithmetic-on-aarch64), saving 0.64% of build instructions on Apple
- [fold arithmetic loads on x86-64](research/2026-12-29-integer-code.md#arithmetic-with-memory), saving 1.30% of check instructions and 1.90% of build instructions
- [reuse the predecessors for debug locations](research/2026-12-29-compiler-passes.md#predecessors-for-debug-locations), saving 8 M x86-64 build instructions and one pair of growing lists per worker
- [skip missing registers](research/2026-12-29-compiler-passes.md#register-sets), saving 0.35% of x86-64 build instructions and 0.33% on Apple
- [track occupied registers for debug locations](research/2026-12-29-compiler-passes.md#registers-in-debug-locations), saving 2.01% of x86-64 build instructions and 2.08% on Apple
- [reuse scratch entries written before reading](research/2026-12-29-compiler-passes.md#scratch-tables), saving 0.18% of x86-64 build instructions and 0.39% on Apple
- [use the smallest last chunk of a copy](research/2026-12-29-copies.md#the-last-chunk-on-x86-64), saving 38% of blocked store forwards in an x86-64 check and 8,464 bytes in the driver
- [prefix only byte registers that need it](research/2026-12-29-integer-code.md#byte-registers-on-x86-64), saving 1,664 bytes in the x86-64 driver
- [omit a write back to the same bytes](research/2026-12-29-copies.md#the-same-bytes), saving 76% of the time to keep a row on x86-64 and 61% on Apple
- [forward a copy from a constant offset](research/2026-12-29-copies.md#returning-a-subrange), saving 59% of the time to return a row on x86-64 and 22% on Apple
- [remake constants while mapping operands](research/2026-12-29-compiler-passes.md#operand-order), saving 0.63% of x86-64 build instructions and 0.66% on Apple
- [defer reader analysis until a jump can be threaded](research/2026-12-29-compiler-passes.md#jump-threading), saving 0.69% of x86-64 build instructions and 0.80% on Apple
- [look for a second test before finding predecessors](research/2026-12-29-compiler-passes.md#chains-of-tests), saving 243 median optimizer allocations on x86-64 and 190 on Apple
- [borrow instructions in the operand walks](research/2026-12-29-compiler-passes.md#reading-operands-in-place), saving 0.08% of x86-64 build instructions and 0.46% on Apple
- [match the two empty instruction variants directly](research/2026-12-29-compiler-passes.md#empty-variants), saving 0.33% of x86-64 build instructions and 0.38% on Apple
- [skip simplification for constants and addresses](research/2026-12-29-compiler-passes.md#values-that-are-already-simple), saving 0.16% of x86-64 build instructions and 0.35% on Apple
- [keep locations on unmerged branches](research/2026-12-29-compiler-passes.md#locations-on-branches) without changing any target’s machine code
- [keep zero and one with the scoped comparison facts](research/2026-12-29-compiler-passes.md#word-constants-in-a-scope), saving 0.62% of x86-64 build instructions and 0.53% on Apple
- [keep machine operands with their instruction](research/2026-12-29-compiler-passes.md#selected-operands), saving 0.28% of x86-64 build instructions and 0.30% on Apple
- [save only the facts that a later block can need](research/2026-12-29-compiler-passes.md#scopes-at-the-end-of-a-walk), saving 0.13% of x86-64 build instructions and 0.27% on Apple
- [defer the dominator walk for debug locations](research/2026-12-29-compiler-passes.md#dominance-for-debug-locations), saving 0.13% of x86-64 build instructions and 0.30% on Apple
- [fall through past an empty jump](research/2026-12-29-branches.md#a-branch-over-a-jump), saving 2.80% on shuffled bytes on x86-64 and 8.58% on Apple

## Decisions

- **Keep the value id and hash in the scoped table.** [LLVM's EarlyCSE](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/Scalar/EarlyCSE.cpp) also keys by the instruction.
  A second copy cost half the row and an extra hash. [`spike-known`](research/2026-12-29-compiler-passes.md#available-values)
  cut build instructions from 75.264 to 75.152 G on x86-64 and 80.76 to 80.36 G on Apple.
- **Store the tree in one array.** As in [LLVM](https://llvm.org/doxygen/GenericDomTree_8h_source.html), keep the parent and depth with the interval.
  [`spike-dominators`](research/2026-12-29-compiler-passes.md#dominator-storage) cut build instructions from 74.373 to 74.125 G on x86-64 and 79.91 to 79.74 G on Apple.
  Pushing one node at a time saved less on both.
- **Use the width of the sum for its overflow flag.** [Intel, volume 2](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html) defines the carry, borrow and overflow at the operand width.
  [`spike-sums`](research/2026-12-29-integer-code.md#sums-on-x86-64) cut build instructions from 74.273 to 73.872 G on x86-64. On Apple they were 79.58 and 79.45 G with identical output.
- **Compare the original width when both operands extend the same way.** [`spike-cmp`](research/2026-12-29-integer-code.md#comparisons-with-memory) took 28.017 / 27.974 G check instructions on x86-64 and 31.01 / 30.95 G on Apple.
  [Intel's `cmp`](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html) sets flags at that width. A comparison with the wrong signedness could reverse the order.
- **Use the [A64 size flag](https://www.scs.stanford.edu/~zyedidia/arm64/adds_addsub_shift.html) for unsigned 32-bit results.** [`spike-armadd`](research/2026-12-29-integer-code.md#unsigned-arithmetic-on-aarch64) took 79.59 / 78.96 G build instructions on Apple and 74.023 / 74.025 G on x86-64.
  Keeping signed sums in X registers avoids a dependency on sign extension after a successful check.
- **Select the load with its single reader.** [Go's x86-64 rules](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/_gen/AMD64.rules) also check that a load can move to the operation.
  [`spike-alu`](research/2026-12-29-integer-code.md#arithmetic-with-memory) took 73.515 / 72.158 G build instructions on x86-64 and 79.58 / 79.56 G on Apple.
  Copying over a base or index would lose the address, so a commutative operator reads into that register first.
- **Keep predecessors with the plan while the graph is unchanged.** [LLVM](https://llvm.org/docs/NewPassManager.html) also reuses analyses that a pass preserves.
  [`spike-preds`](research/2026-12-29-compiler-passes.md#predecessors-for-debug-locations) took 73.513 / 73.476 G build instructions on x86-64 and 79.15 / 79.19 G on Apple.
  A second pass for the debug file collected the same edges.
- **Enumerate set bits in register order.** [Go's register allocator](https://go.dev/src/cmd/compile/internal/ssa/regalloc.go#L188) also finds the first register by counting trailing zeros.
  [`spike-bits`](research/2026-12-29-compiler-passes.md#register-sets) took 72.114 / 71.863 G build instructions on x86-64 and 79.27 / 79.01 G on Apple.
  Shifting one position per turn spent work on absent registers.
- **Save the occupied mask with the values on a side edge.** [Go](https://go.dev/src/cmd/compile/internal/ssa/debug.go#L158) also uses a register mask for debug locations.
  [`spike-located`](research/2026-12-29-compiler-passes.md#registers-in-debug-locations) saved lists of occupied registers. It took 71.862 / 70.429 G build instructions on x86-64 and 79.10 / 77.25 G on Apple but grew an extra buffer.
  [`spike-snapshot`](research/2026-12-29-compiler-passes.md#registers-in-debug-locations) took 71.862 / 70.417 G and 79.18 / 77.53 G with room for the edges up front.
- **Keep existing storage for tables whose old values cannot be read.** [`Vec.resize`](../library/core/src/vec.hype) initializes new elements as [Rust's](https://doc.rust-lang.org/std/vec/struct.Vec.html#method.resize) does.
  [`spike-written`](research/2026-12-29-compiler-passes.md#scratch-tables) took 70.417 / 70.288 G build instructions on x86-64 and 77.53 / 77.23 G on Apple. Clearing first made the initializer write the whole table.
- **Fit the last load and store to the remaining bytes on x86-64.** [Intel](https://perfmon-events.intel.com/platforms/alderlake/core-events/p-core/) counts blocked store forwards, which an overlapping pair can cause.
  [`spike-tail`](research/2026-12-29-copies.md#the-last-chunk-on-x86-64) took 187.868 ns for 64 chained copies of 20 bytes, down from 575.789 ns. The Apple executable was identical.
- **Stop at the original destination when following a copy.** [LLVM](https://llvm.org/doxygen/MemCpyOptimizer_8cpp_source.html#l01931) also removes a copy to itself.
  [`spike-back`](research/2026-12-29-copies.md#the-same-bytes) took 9.599 / 2.341 ns to keep a row on x86-64 and 5.211 / 2.054 ns on Apple. Writing over only part still requires a temporary.
- **Rebuild a constant displacement when forwarding a copy.** The [copy rule](../compiler/hype/ir/src/inst.hype) applies to the actual ranges, so the earlier source must still be apart.
  [`spike-offset`](research/2026-12-29-copies.md#returning-a-subrange) took 6.490 / 2.632 ns to return a row on x86-64 and 2.386 / 1.855 ns on Apple.
- **Map each operand as it is visited.** [LLVM](https://llvm.org/doxygen/ValueMapper_8cpp_source.html#l00979) likewise remaps an instruction operand by operand.
  [`spike-mapping`](research/2026-12-29-compiler-passes.md#operand-order) took 70.255 / 69.810 G build instructions on x86-64 and 77.60 / 77.09 G on Apple.
- **Build jump-threading facts only as needed.** [LLVM](https://llvm.org/doxygen/JumpThreading_8cpp_source.html) also rules out blocks by their predecessors.
  [`spike-lazy`](research/2026-12-29-compiler-passes.md#jump-threading) took 69.811 / 69.639 G build instructions on x86-64 and 76.78 / 76.69 G on Apple.
  [`spike-readers`](research/2026-12-29-compiler-passes.md#jump-threading) took 69.810 / 69.669 G build instructions on x86-64 and 77.06 / 76.83 G on Apple.
  [`spike-selective`](research/2026-12-29-compiler-passes.md#jump-threading) took 69.810 / 69.329 G build instructions on x86-64 and 77.09 / 76.47 G on Apple.
- **Look for the same value in the next test before building predecessor lists.** [Joining cases](../compiler/hype/ir/src/search.hype) needs at least three such tests.
  [`spike-chains`](research/2026-12-29-compiler-passes.md#chains-of-tests) took 69.329 / 69.217 G build instructions on x86-64 and 76.36 / 76.39 G on Apple.
- **Borrow the instruction all the way from its owner.** [rustc](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/mir/visit/trait.Visitor.html#method.visit_rvalue) also visits an rvalue by reference.
  [`spike-borrowed`](research/2026-12-29-compiler-passes.md#reading-operands-in-place) changed the receiver alone, taking 69.217 / 69.176 G build instructions on x86-64 and 76.3 / 76.33 G on Apple.
  [`spike-inspect`](research/2026-12-29-compiler-passes.md#reading-operands-in-place) took 69.216 / 69.160 G build instructions on x86-64 and 76.46 / 76.11 G on Apple.
- **Match the variant when it has no fields.** [Derived equality](../library/core/src/cmp.hype) compares the tag and then every field.
  [`spike-inplace`](research/2026-12-29-compiler-passes.md#empty-variants) borrowed operands and matched only the parameter tag, taking 69.217 / 68.988 G build instructions on x86-64 and 76.51 / 76.05 G on Apple.
  [`spike-tags`](research/2026-12-29-compiler-passes.md#empty-variants) tested each tag separately, taking 69.159 / 68.933 G build instructions on x86-64 and 76.33 / 76.03 G on Apple.
  [`spike-direct`](research/2026-12-29-compiler-passes.md#empty-variants) took 69.160 / 68.934 G build instructions on x86-64 and 76.3 / 76.01 G on Apple.
- **Send remade instructions directly to the scoped table.** The [simplifier](../compiler/hype/ir/src/simplify.hype) always returns `Same` for these instructions.
  [`spike-simple`](research/2026-12-29-compiler-passes.md#values-that-are-already-simple) kept the large frame and took 68.934 / 68.840 G build instructions on x86-64 and 75.98 / 75.76 G on Apple.
  [`spike-split`](research/2026-12-29-compiler-passes.md#values-that-are-already-simple) took 68.934 / 68.824 G build instructions on x86-64 and 76.08 / 75.81 G on Apple.
- **Forget a location only when its case is used.** The [shared block](../compiler/hype/ir/src/function.hype) must describe every path that reaches it. Each original path can still carry its own value until then.
  [`spike-marks`](research/2026-12-29-compiler-passes.md#locations-on-branches) took 68.823 / 68.826 G build instructions on x86-64 and 76.04 / 76.04 G on Apple.
- **Keep the operand count in the index type.** [The three operand slots](../compiler/hype/ir/src/inst.hype) fit a 32-bit count, but each use then widens it to take a slice.
  [`spike-smallops`](research/2026-12-29-compiler-passes.md#counting-operands) took 68.825 / 68.823 G build instructions on x86-64 and 76.10 / 76.06 G on Apple.
- **Keep both word constants in each scope mark.** [LLVM](https://llvm.org/doxygen/LLVMContextImpl_8h_source.html#l01772) also indexes zeroes and ones separately. Each scope here restores its parent's values, preserving the original instructions and origins.
  [`spike-truth`](research/2026-12-29-compiler-passes.md#word-constants-in-a-scope) took 68.825 / 68.400 G build instructions on x86-64 and 76.16 / 75.76 G on Apple.
- **Keep operands with the selected operation.** [Cranelift](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/codegen/src/machinst/vcode.rs#L106-L115) likewise records operands during selection. Hype has room for all three inline.
  [`spike-picked`](research/2026-12-29-compiler-passes.md#parallel-buffers) kept separate buffers and took 68.401 / 68.214 G build instructions on x86-64 and 75.39 / 75.43 G on Apple.
  [`spike-together`](research/2026-12-29-compiler-passes.md#selected-operands) took 68.401 / 68.207 G build instructions on x86-64 and 75.68 / 75.45 G on Apple.
- **Derive the operands of block endings on demand.** [Only a conditional branch has direct inputs](../compiler/hype/ir/src/function.hype), and neither a cache nor separate paths per ending paid for itself.
  [`spike-endinputs`](research/2026-12-29-compiler-passes.md#block-ending-operands) took 68.209 / 68.172 G build instructions on x86-64 and 75.29 / 75.43 G on Apple.
  [`spike-skipend`](research/2026-12-29-compiler-passes.md#block-ending-operands) took 68.207 / 68.189 G build instructions on x86-64 and 75.32 / 75.47 G on Apple.
- **Skip restoration after the last dominated block.** The [dominance intervals](../compiler/hype/ir/src/dominators.hype) tell which subtrees reach the end of the walk. The next function clears the entire table.
  [`spike-outer`](research/2026-12-29-compiler-passes.md#scopes-at-the-end-of-a-walk) took 68.207 / 68.117 G build instructions on x86-64 and 75.44 / 75.24 G on Apple.
- **Compute debug dominance at the first query.** [One block's description](../compiler/hype/codegen/src/locate.hype) needs no tree if it ends there or the block is the entry. A location that is already unavailable is unavailable on every path.
  [`spike-locdom`](research/2026-12-29-compiler-passes.md#dominance-for-debug-locations) took 68.119 / 68.029 G build instructions on x86-64 and 75.41 / 75.18 G on Apple.
- **Fold the jump after allocating registers.** Only then does the compiler know which paths move values. [LLVM](https://llvm.org/doxygen/BranchFolding_8cpp_source.html#l01613) also uses the position of the following block.
  [`spike-over`](research/2026-12-29-branches.md#a-branch-over-a-jump) took 68.029 / 67.958 G build instructions on x86-64 and 75.38 / 75.18 G on Apple.

## Refused

- **The slow ways of the heap in functions of their own**: no gain in size or cycles.
- **The smallest slots first and the spilled values near the frame pointer**: 0.1% of the size, no cycles.
- **To know apart what each part of the larger holds, for locals made where they go**: it finds 3,000 more, all arguments of panics; no gain, 1.6% more misses of the first instruction cache.
- **Four sizes of a larger block for each power of two**: 185 MB less at the peak on Linux, nothing on macOS but 5% more of the system's time.
- **More bytes kept in each pool**: with chunks, nothing.
- **The body of a function kept as it was built, not copied into lists of its size**: 0.8% fewer cycles of a check on x86-64, 1% more on Apple's, and 7% more memory at the peak of a build.
- **Narrower operand counts.** The smaller temporary gave no repeatable reduction in build time or instructions.
- **Storing block operands and special casing jumps and returns.** Neither matched the saving from keeping the operands of instructions.

## Open

- Slots that share memory, functions that are the same written once, and moves and borrows on threads: decided, items 2 to 4 of the [roadmap](roadmap.md).
- Loads that still wait for narrower stores, [46 M in a check](research/2026-12-29-copies.md#the-last-chunk-on-x86-64).
- Jump tables; the registers a function saves, saved only on the ways that need it.
- Instances of `Map.insert`, `sort.merge`, `Vec.truncate` and `Drain`: some 430 KB.
- SHA-256 by the instructions for it, for the names of kept packages.
- What a build reads again or writes and then reads, and what each stage makes anew that the one before had: memory may hold it.
- Short register comparisons on x86-64 and jumps to shared blocks that only jump again.
