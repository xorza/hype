# codegen

Decisions of how the form of [`ir`](../ir/AGENTS.md) becomes machine code, which this compiler alone does so. What both
compilers share, the runtime, the data and the systems' conventions, is
[`codegen`](../../rust/crates/codegen/AGENTS.md)'s of the one in Rust.

- **What an architecture asks is one trait, `Machine`**, and nothing outside its folder names a register or an instruction.
- **Selection stands beside the form.** `Selected` says which instructions are left and what each asks of the registers, and
  `Plan` where each value is. So the form knows no machine, and `ir` holds it to one set of rules.
- **One walk over the blocks gives registers**, and frees the one whose value is read farthest ahead, a loop counting as
  far, as [Go's](https://go.dev/src/cmd/compile/internal/ssa/regalloc.go). A value that leaves its register is written to
  memory once, where it is given, and the ways between blocks move what differs. Refused: spilling first and registers
  after, as [SSA form lets](https://compilers.cs.uni-saarland.de/projects/ssara/), which gives a value loaded again a new
  name, so the form is rewritten; [regalloc2](https://cfallin.org/blog/2022/06/09/cranelift-regalloc2/)'s search over ranges
  it splits and evicts, better where registers are short and far more to write; graph coloring, to which
  [QBE](https://c9x.me/compile/) calls its own way "simpler and faster".
- **A constant and an address are made again and never spilled.**
- **A call keeps `rbx` and `r12` to `r15` on x86-64, and `x19` to `x28` on aarch64**, as each system's own rule. Refused:
  none, as [Go](https://go.googlesource.com/go/+/refs/heads/master/src/cmd/compile/abi-internal.md), "at some performance
  cost". What a system calls, a thread's start, saves all that its system asks.
- **A call that does not return loses no register**, as nothing is read after it: the last one of a block that ends so, and
  no other in that block.
- **Every function keeps its frame record**, and saves registers below it, so Windows goes on unwinding all by one record.
  Cost: there a debugger shows a caller's saved registers wrong, which no local names yet.
- **A float is in a float's register**, and no longer its bits in a general one.
- **Functions and loops begin at multiples of 16 bytes on x86-64**, as
  [LLVM has them](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Target/X86/X86ISelLowering.cpp), or a change here
  makes a loop there slower by a third. On aarch64 functions alone, as no such processor was measured.
- **The blocks are written in the form's order.** Refused, as
  [measured](../../../.notes/research/2026-12-23-optimizing-backend.md#what-was-left-after-inlining): those that panic after
  all others, for no gain, and a loop's test after its body, for 0.5%.
- **On x86-64 every branch takes 32 bits here too.** Refused: short ones where they reach, a second pass over the bytes, the
  links and the rows of a function, for 5% of the code's size, until a program measures a need.
- **`build --verify` runs a function's steps on the names of its values**, as [Cranelift's
  checker](https://cfallin.org/blog/2021/03/15/cranelift-isel-3/), and the gate sets it. It takes what an instruction asks of
  the registers for true, so that is held by tests of its own.
