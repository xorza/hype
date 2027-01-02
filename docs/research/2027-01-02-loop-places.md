# Where small loops begin, 2027-01-02

For the [roadmap of generated code](../codegen-roadmap.md), by [`tests/timing`](../../tests/AGENTS.md) at `1495ed1f2`, with 12 orders of the functions on each side. Loops begin at a multiple of 16 bytes on x86-64, and [where among 64](2027-01-02-placement.md) decides up to half of their time on AMD.

## What others do

- **GCC puts a loop that fits on one line of the cache on one**, by [a pass of its own](https://github.com/gcc-mirror/gcc/blob/master/gcc/config/i386/i386-features.cc), however many bytes that takes. It leaves out a loop with a call, with a jump inside that is always taken, or with two conditional ones besides the last.
- **LLVM begins every loop at 16 bytes** on x86-64, and lets [a flag](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Target/X86/X86ISelLowering.cpp) ask for more of innermost ones. On AArch64 it goes by the processor: [32 bytes for most of Arm's own, 4 for others](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Target/AArch64/AArch64Subtarget.cpp), with a limit of what it fills.
- **.NET begins a loop of at most 96 bytes at 32**, and [not where it already lies on as few blocks as it can](https://github.com/dotnet/runtime/blob/main/src/coreclr/jit/emit.cpp), or where filling up takes more than 15 bytes.
- **Go aligns only what a profile says is hot**, to 64 bytes where less than half a line is left, and [not on Apple's processors](https://github.com/golang/go/blob/master/src/cmd/compile/internal/ssagen/ssa.go), where it did not help.
- **AMD's guide for Zen 3**, 2.8.3: the processor reads one aligned block of 64 bytes each cycle, a jump to near the end of one gets less, and the prediction of jumps holds two of them for each line entered.

## What was tried

A loop of at most 64 bytes, and the function that holds it, in two ways. The change of time in percent, with its interval:

| | Only where it would lie on two lines, AMD | The same, Intel | Always at the start of a line, AMD | The same, Intel |
|---|---:|---:|---:|---:|
| Sum of bytes | **−16**, −31 to +3 | −0.2 | **−16**, −31 to +3 | +0.3 |
| Product of matrices | −4, −9 to +1 | −0.2 | −4, −8 to +1 | −0.2 |
| Sieve | **+13**, +7 to +20 | **+3.5**, +1.7 to +5.4 | +4, −2 to +10 | −0.8 |
| The ten kernels together | −0.6 | +0.4 | −1.5, −3.6 to +0.5 | −0.2 |
| The benches of the library together | 0.0 | 0.0 | −0.1 | not run |
| Check of the compiler | +2.5, +0.1 to +5.1 | **+0.3**, +0.1 to +0.5 | +1.0, −1.5 to +3.5 | **+0.4**, +0.1 to +0.7 |
| Bytes of the compiler | +0.7 | | +0.9 | |

- **The sum of bytes no longer depends on chance**: 1.00 in all 12 orders, where it was 2.00 in three.
- **The sieve has one time for each place, and its best is not at the start of a line.** By where the loop begins among 64 bytes: 1.00 at 0 and 16, 1.21 at 32 and 1.22 at 48. Rule one put it at 32 in every order. Rule two put it at 0 and took 1.11 in every order, as what was filled in took a jump inside it out of reach of its short form.
- **Each turn of these loops takes two jumps**: one over the way out, which stands between the test and the body, and one back to the top. GCC's pass leaves such a loop alone.
- **A check of the compiler is slower by what is filled in**, which a loop of few turns runs as well.

## What follows

**Loops get their places after their blocks are in the order they run**, as a loop with one jump a turn is another loop: shorter, and with fewer jumps to predict. What is found before then would be found again. Two things are known for it: what is filled in has to be little where a loop may run few turns, and it is settled together with the length of the jumps.
