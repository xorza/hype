# codegen

Decisions of how the form of [`ir`](../ir/AGENTS.md) becomes machine code, and of the runtime, the data and the systems'
conventions, which the [bootstrap](../../c/AGENTS.md) shares.

## The code

- **What an architecture asks is one trait, `Machine`**, and nothing outside its folder names a register or an instruction.
- **Selection stands beside the form.** `Selected` says which instructions are left and what each asks of the registers, and
  `Plan` where each value is. So the form knows no machine, and `ir` holds it to one set of rules.
- **Keep the selected operation and its inputs in one record.** [Cranelift](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/codegen/src/machinst/vcode.rs#L106-L115) records inputs for allocation too. [Decoding them again](../../../docs/research/2026-12-29-compiler-passes.md#selected-operands) at each use costs instructions, and a separate vector grows in lockstep with the operations.
- **A register set yields the lowest remaining bit**, as [Go](https://go.dev/src/cmd/compile/internal/ssa/regalloc.go#L188) picks a register. A cursor that checks the intervening bits
  [costs time in sparse sets](../../../docs/research/2026-12-29-compiler-passes.md#register-sets), and the order of the registers affects the plan.
- **One walk over the blocks gives registers**, and frees the one whose value is read farthest ahead, a loop counting as
  far, as [Go's](https://go.dev/src/cmd/compile/internal/ssa/regalloc.go). A value that leaves its register is written to
  memory once, where it is given, and the ways between blocks move what differs. Refused: spilling first and registers
  after, as [SSA form lets](https://compilers.cs.uni-saarland.de/projects/ssara/), which gives a value loaded again a new
  name, so the form is rewritten; [regalloc2](https://cfallin.org/blog/2022/06/09/cranelift-regalloc2/)'s search over ranges
  it splits and evicts, better where registers are short and far more to write; graph coloring, to which
  [QBE](https://c9x.me/compile/) calls its own way "simpler and faster".
- **A constant and an address are made again and never spilled.**
- **The assembler makes what an instruction does not reach**, a far offset or a large number. Refused: `ir`
  that keeps them short, which would know each processor.
- **On x86-64 a test does the load that it alone reads**, by a comparison with memory, where nothing between the two may write there, as
  [Go](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/_gen/AMD64.rules) has it by `canMergeLoad`: most checks of an index compare it with a length in memory. That is
  [1.7% of the code and 3.5% of the instructions](../../../docs/research/2026-12-29-backend-measured.md#loads-that-a-test-does) of the compiler. The search looks 16 instructions back.
  Cost: a debugger shows a variable that only such a test reads as "optimized out".
- **Arithmetic on x86-64 can read a load under the same conditions as a comparison**, as in
  [Go](https://github.com/golang/go/blob/go1.27.5/src/cmd/compile/internal/ssa/_gen/AMD64.rules). A separate load [costs a register and an instruction](../../../docs/research/2026-12-29-integer-code.md#arithmetic-with-memory), but subtraction keeps the order of its operands and every access retains its width.
- **A comparison can read a narrow operand from memory** where the other is already extended the same way.
  Sign extension preserves both orders, zero extension only unsigned order, so [a separate extending load and full comparison](../../../docs/research/2026-12-29-integer-code.md#comparisons-with-memory) are needed where the proof fails.
- **A call keeps `rbx` and `r12` to `r15` on x86-64, and `x19` to `x28` on aarch64**, as each system's own rule. Refused:
  none, as [Go](https://go.googlesource.com/go/+/refs/heads/master/src/cmd/compile/abi-internal.md), "at some performance
  cost". A thread's start, which a system calls, saves for macOS all that it asks, and nothing for Windows, as it ends the
  thread there and never returns.
- **A function that C calls gives back what its system's rule asks for, and is else like any other.** On
  [Windows](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention#callercallee-saved-registers) that is `rdi`, `rsi` and `xmm6` to
  `xmm15` too, saved where it uses one or calls anything. The compiler's own calls of it go by C's rule, so it has one entry. Refused: a second
  function around a plain one, a jump and a move of each argument for each call. A thread's start and the handler of a fault are
  no such functions and stay the backend's.
- **On x86-64 a function gives its frame back by a sum**, and not by an address from the frame pointer, after which the processor waits for the stack pointer: [25% of `fib`](../../../docs/research/2026-12-26-optimizer-measured.md#the-steps-as-they-landed). So nothing else in a function moves the stack pointer.
- **On x86-64 a place of the frame is named from the frame pointer**, but where only the stack pointer reaches it by an offset of a byte: the encoding of the stack pointer takes a byte more. That is [3.7% of the code](../../../docs/research/2026-12-29-backend-measured.md) and costs no time. Refused: from
  the stack pointer alone, as Go and LLVM have it where a function has no frame pointer; every function here has one.
- **Each slot has memory of its own**, also where two are never alive at once: to share it would save [1.1% of the code at the most](../../../docs/research/2026-12-26-optimizer-measured.md#what-was-counted-and-not-built). Refused too: functions that are the same written
  once, 1.1 to 2.5% of the code and two names for one place in a debugger.
- **What a frame holds lies by how often it is named for its size**, the most near the frame pointer, the next near the stack pointer: [1.5% of the compiler's code](../../../docs/research/2026-12-29-backend-measured.md). Refused: the smallest first, which brought no more of them near.
- **A call that does not return loses no register**, as nothing is read after it: the last one of a block that ends so, and
  no other in that block.
- **Every function keeps its frame record, and saves registers right below it**, those of floats too, so where each is from the
  frame pointer is no matter of the frame's size, and [what is said of them](../link/AGENTS.md) is the same for all functions that save alike. The one
  that prints a panic saves the two it writes to, though it never returns, as a debugger shows its caller by them.
- **The plan holds the predecessors of its blocks.** Allocation and debug locations use the same edges, so finding them twice
  [repeated the work](../../../docs/research/2026-12-29-compiler-passes.md#predecessors-for-debug-locations). As with [LLVM analyses](https://llvm.org/docs/NewPassManager.html), a new graph needs a new result.
- **Debug locations track occupied registers in a mask**, as [Go](https://go.dev/src/cmd/compile/internal/ssa/debug.go#L158) does for a variable.
  Keeping the values by register [avoids growing lists for side edges](../../../docs/research/2026-12-29-compiler-passes.md#registers-in-debug-locations), and walking the set in order preserves the choice among copies.
- **Where a variable is as the code runs is found once the code is written**: `Locator` runs the plan's steps on the names of the values, as the
  checker of a plan does, and what the marks say of a value is where that value is. So neither the registers nor the assembler know of it. It is in the
  value's memory where that has it, as it stays there over a call.
- **Build the debug dominator tree only for a single definition that may reach a later block.** The entry dominates every block, so [finding its subtree](../../../docs/research/2026-12-29-compiler-passes.md#dominance-for-debug-locations) gives no information. A value that has already gone stays unavailable.
- **What each variable is as a block starts is kept where that differs from the end of the block before it**, so the memory grows with the
  function's length. The time takes each variable's blocks once, 0.1 s for a function of 2,000 locals.
- **What a step writes is lost one byte into it**, so a debugger that stands at the instruction shows what was there, and one that looks for a caller's
  variables, a byte before where it goes on, does not show what the call lost.
- **In the code that panics a variable is where it was at the check, if a call keeps that**: a constant, memory, or a register that is given back. Of
  moves that stand apart from the blocks nothing is said, as no debugger stops there.
- **A float is in a float's register**, and no longer its bits in a general one.
- **Functions and loops begin at multiples of 16 bytes on x86-64**, as
  [LLVM has them](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Target/X86/X86ISelLowering.cpp), or a change here
  makes a loop there slower by a third. On aarch64 functions alone, as no such processor was measured.
- **A program asks the processor before any code written in Hype runs**, `cpuid` for AES and each part of x86-64-v3, or Linux for AES, the atomics
  of ARMv8.1 and the arithmetic of 16-bit floats, and says what is lacking, by instructions every processor of the kind has.
  macOS is asked nothing, as every Mac that runs the program has them.
- **A program for Linux that loads a library goes through
  [`__libc_start_main`](https://refspecs.linuxbase.org/LSB_5.0.0/LSB-Core-generic/LSB-Core-generic/baselib---libc-start-main-.html)**,
  which sets the libraries up, calls the program's `main` as C's and ends it by `exit`. On macOS a program ends by `exit` too. A panic
  ends by the system call, and by `_exit`.
- **The rest is code for that floor**, each choice [measured](../../../docs/research/2026-12-23-processor-core-source-text.md):
  a shift by a register takes any, by `shlx` and its like, and no longer `rcx`; a copy goes 32 bytes at a time on x86-64 and 16 on
  aarch64, and ends with [a chunk that may hold some bytes of the one before](../../../docs/research/2026-12-23-optimizing-backend.md#the-end-of-a-copy-on-aarch64); an atomic
  operation on aarch64 is one instruction, `casal` or `swpal`. Refused: loops made into vectors, for nothing in a compiler.
- **On x86-64 end a copy with the smallest chunk that covers the remaining bytes.** Reading across two recent stores can [stall a load](../../../docs/research/2026-12-29-copies.md#the-last-chunk-on-x86-64).
  A loop keeps a vector for the last chunk where it still needs its counter for the address.
- **A vector is in a float's register, 16 bytes or 32, and is spilled at its own size**, read at any address. So none lives across a
  call, as no float does, and a move says of which class it is, as one through a general register would lose most of it.
- **The instructions of a vector's operation are held to its body in `core`** by `tests/cases/run/simd_instructions.hype`, for each type and several
  numbers of parts, which every compiler and the interpreter run.
- **Every float instruction on x86-64 has the form with three registers**, so none waits for the upper half of a register
  that a copy wrote. One, from an integer, keeps the upper half of its result, which is cleared before it. Only what goes to C, by a call or a return, clears those halves first. Refused: clearing them before every
  call and return, as [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Target/X86/X86VZeroUpper.cpp) does for
  callers that may have the older form, which no function here has.
- **On AArch64 use W registers for `u32` sums, differences and wrapping products.**
  [The width](https://www.scs.stanford.edu/~zyedidia/arm64/adds_addsub_shift.html) sets the carry for the sum and clears the upper half of the result, saving [a test or an extension](../../../docs/research/2026-12-29-integer-code.md#unsigned-arithmetic-on-aarch64).
- **Only the field naming a byte can require an empty REX prefix on x86-64.** [Intel, volume 2](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html) changes registers 4 through 7 from high to low bytes in its presence.
  Testing the memory base or the destination of a zero extension too [wasted a byte](../../../docs/research/2026-12-29-integer-code.md#byte-registers-on-x86-64).
- **On x86-64 a 32-bit sum or difference uses 32-bit operands**, including negation for division by minus one.
  [The arithmetic flags](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html) give the exact overflow or borrow, and widening first would [add a range check](../../../docs/research/2026-12-29-integer-code.md#sums-on-x86-64).
- **A number of 32 bits or fewer is divided by the instruction of 32 bits on x86-64**, and what a sign needs spread over the register after:
  [40% less time](../../../docs/research/2026-12-23-optimizing-backend.md#numbers-on-x86-64) in a loop of divisions.
- **The blocks are written in the form's order.** Refused, as
  [measured](../../../docs/research/2026-12-23-optimizing-backend.md#what-was-left-after-inlining): those that panic after
  all others, for no gain, and a loop's test after its body, for 0.5%.
- **A check that fails does two instructions, the address of its line and a call**: how long the line is stands in the 4 bytes before it, and what prints it reads them there. It is 3% of the compiler's code. Refused: a call alone, by whose place in the code the line is found, as
  [Go's](https://github.com/golang/go/blob/master/src/runtime/panic.go) in a table, or by a number after the call. It saves 1.3% more, and each architecture would have its own way to it; one place that panics for the checks alike in a function, which is
  [5% smaller](../../../docs/research/2026-12-26-optimizer-measured.md#what-small-changes-gave), and of which a debugger would show any of them, as `link` tells of [each call that was put in place](../link/AGENTS.md#the-debug-info).
- **A comparison that only asks whether a number has a bit from one on is a shift of it**, as that with 2^61 - 1 before a list grows, where no instruction holds the number: on x86-64 7 bytes for 13, and [0.2% of the compiler](../../../docs/research/2026-12-29-backend-measured.md#what-is-known-of-numbers). LLVM does
  [so](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CodeGen/SelectionDAG/TargetLowering.cpp) too.
- **On x86-64 a zero is an `xor`**, which changes the flags. So nothing makes a constant between a comparison and what reads its flags.
- **Branch straight to the destination of an empty jump.** As in [LLVM](https://llvm.org/doxygen/BranchFolding_8cpp_source.html#l01613), reversing the fall-through can [save a jump](../../../docs/research/2026-12-29-branches.md#a-branch-over-a-jump).
  The emitter knows which edges move values, so it can leave those alone and keep each block's position for the debugger.
- **A branch on x86-64 takes 2 bytes where that reaches, and one to what follows it none**, 6% of the compiler's code. All are written long, and once the function is whole each is taken for short, those that do not reach grow, and again until none does. One that grew stays long, so it ends; after 16 rounds, my own number, all are left
  long. What fills up before a loop is as long as each round asks. The bytes move once, and each place that is held with them. Refused: short from the start and written again where one does not reach, which selects and encodes a function several times.
- **`build --verify` runs a function's steps on the names of its values**, as [Cranelift's
  checker](https://cfallin.org/blog/2021/03/15/cranelift-isel-3/), and the gate sets it. It takes what an instruction asks of
  the registers for true, so that is held by tests of its own.
- **A float is held to an integer's range before it is converted**: `fcvtzs` saturates and `cvttsd2si`
  gives the least integer, and an `i64` cannot tell `2^63` from its largest value afterwards.
- **A frame over a page touches every page as it grows**, so none steps over the guard below the stack.
  Refused: Windows' `__chkstk`, a function for what the loop does.
- **A frame under 16 MiB and a function that a branch reaches across, each an error that names the function**: 128 MiB
  for aarch64 and 2 GiB for x86-64. Refused: offsets built in a register, for a frame no written function has.
- **A function that a conditional branch of aarch64 does not reach across, 1 MiB, is written once more, each such branch as
  one over a `b`**, by the same plan, so only that function pays. Refused: that form for the branches alone that need it, as
  [LLVM](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CodeGen/BranchRelaxation.cpp) finds them, a pass repeated until none
  grows, for a function only a generator writes.
- **Only what `main` reaches is compiled, in the order first named**, so two builds give the same bytes.

## The systems

- **An external function is called by its system's rule, a function of Hype by one of its own.** Apple's
  packs what it passes on the stack; Microsoft's passes four arguments, by position, and leaves the callee
  32 bytes.
- **An atomic operation is of 8 bytes and sequentially consistent, and there are four: a load, a store, a swap and a
  compare-and-swap**; the library makes the others of them. Refused: a form of 4 bytes, as a system that waits on 4
  is given the low half; an addition and the like, until a program measures the loop of a compare-and-swap.
- **A new thread's first instructions are the backend's**: on Linux those after the `clone` call, as the thread has no
  stack to return on, and on macOS and Windows a function that system calls by its own convention. Both run the
  library's `runtime_thread` and end the thread. Refused: a function type of C's in the language, for one use.
- **On macOS the program calls `libSystem`**, never the kernel, whose calls are no interface Apple keeps.
- **On Windows the program calls `kernel32.dll`**, and an `unsafe extern fn` that names no library is a function of it. Refused:
  `ntdll.dll`, whose entry points Microsoft [does not promise to keep](../../../docs/research/2026-12-22-x86-64-and-windows.md).

## The data

- **A slot of a table is a distance from the table**, as in Swift's metadata. Refused: addresses, each a
  fixup for the loader in an executable that lies anywhere.
- **A table holds a slot for the table of a trait it builds on only where the program takes one `dyn` as the
  other**, as the whole program is compiled at once. So a program with none pays nothing. Refused: in every
  table.
- **Data that refers to data holds addresses**, which the program reads as pointers of its own, so an array
  of `&Str` is one of any `&Str`. The loader moves them in the Mach-O and the PE file, by the chain that
  binds the imports and by a relocation table, and [the program itself](../link/AGENTS.md#the-address-of-a-program-for-linux)
  in the ELF file. Refused: distances, of which a `&Str` in a table is no `&Str`.
