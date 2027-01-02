# The order of blocks, 2027-01-02

For the [roadmap of generated code](../codegen-roadmap.md), by [`tests/timing`](../../tests/AGENTS.md) at `b80cb39e8`, with 12 orders of the functions on each side. Blocks were written each after one that leads to it, and those that lead only to a stop last. Each loop tests at its top whether it goes on, and what follows a loop could stand in its midst.

## What others do

- **LLVM** builds [chains](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CodeGen/MachineBlockPlacement.cpp) from the innermost loop out, so the blocks of a loop lie together. It then turns the loop so that it ends with the block that leaves it most often, unless that costs the way in more than it saves. It copies short blocks where that saves a jump.
- **Go** orders by [what is left to lead to a block](https://github.com/golang/go/blob/master/src/cmd/compile/internal/ssacompile/layout.go), and then [turns each loop](https://github.com/golang/go/blob/master/src/cmd/compile/internal/ssacompile/looprotate.go): the block that jumps back goes before the one that tests, and the loop is entered by a jump to the test.
- **.NET** copies [the test of a loop before it](https://github.com/dotnet/runtime/blob/main/src/coreclr/jit/optimizer.cpp), so it is entered without a jump, and orders the blocks by what they are [known or guessed to run](https://github.com/dotnet/runtime/blob/main/src/coreclr/jit/fgopt.cpp).
- **GCC** grows [traces](https://github.com/gcc-mirror/gcc/blob/master/gcc/bb-reorder.cc) from the likely ways and copies blocks to connect them.
- **Cranelift** keeps [the order of a walk](https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/codegen/src/machinst/blockorder.rs), which is what Hype had.

## The blocks of a loop together

What stands in a loop and is none of it goes after the loop. That is the least of what all but Cranelift do, and needs no guess of what runs. The change in percent:

| | Intel | AMD | Apple |
|---|---:|---:|---:|
| Check of the compiler | +0.1, −0.2 to +0.3 | 0.0, −0.4 to +0.4 | **−0.3**, −0.6 to −0.1 |
| The ten kernels together | −0.3, −1.0 to +0.4 | **−4.4**, −7.3 to −1.5 | **−2.2**, −2.6 to −1.9 |
| The benches of the library together | **−0.6**, −0.9 to −0.3 | **−0.5**, −1.0 to −0.1 | **−0.3**, −0.5 to −0.2 |
| Of them the sieve | **−2.2**, −3.5 to −0.9 | **−11.2**, −15.8 to −6.2 | **−11.1**, −12.8 to −9.3 |
| The product of matrices | **−1.0**, −1.7 to −0.2 | **−21.5**, −27.6 to −14.8 | **−2.8**, −3.4 to −2.2 |
| A heap sort | −0.6, −1.4 to +0.2 | −0.4, −2.0 to +1.2 | **+1.6**, +0.5 to +2.6 |
| A JPEG read | −0.8, −1.9 to +0.2 | **+1.2**, +0.4 to +2.0 | **−2.0**, −2.2 to −1.7 |
| Zstandard unpacked | **−4.7**, −5.3 to −4.0 | **−3.7**, −4.6 to −2.6 | **−0.9**, −1.1 to −0.8 |
| Lines read from JSON | +1.4, −0.1 to +3.0 | +0.6, −2.3 to +3.7 | **+1.6**, +1.3 to +2.0 |

A check takes 2.7% fewer jumps, the compiler is 0.3% smaller, and a build costs no more.

- **Where it is done matters.** As the last step of the form, so that the allocator sees the loop as a whole too. Written in that order by the emitter alone, the library did not gain.
- **It needed [what is held at a call](2027-01-02-moves.md#values-that-only-seem-to-be-held-at-a-call) to be exact.** Without that the compiler ran 0.3% more instructions, as the way out of a loop then stands after the calls in it.

## Loops turned

The same, with each loop that ends by a jump back turned so that it ends with its first way out, and entered by a jump to its beginning, as Go has it. Against the loops together alone:

| | Intel | Apple |
|---|---:|---:|
| Check of the compiler | **+0.8**, +0.6 to +1.0 | **+1.1**, +1.0 to +1.3 |
| The ten kernels together | **+0.7**, 0.0 to +1.5 | −0.5, −1.7 to +0.8 |
| The benches of the library together | **+1.0**, +0.7 to +1.4 | **+0.6**, +0.5 to +0.8 |
| Of them the sieve | **+1.7**, +0.8 to +2.6 | 0.0, −0.4 to +0.3 |
| A heap sort | +0.1, −0.7 to +0.9 | **−4.5**, −5.5 to −3.6 |
| Zstandard unpacked | +0.5, −0.4 to +1.4 | **−1.1**, −1.3 to −0.8 |
| Lines read from JSON | **+10.4**, +8.5 to +12.4 | **+5.2**, +4.9 to +5.6 |

A check runs 1% fewer instructions, and takes longer. A likely reason, not proven, is that many loops of a compiler run few turns, where the jump into the loop costs what the turns save. It is refused. On AMD it was not measured.

## The test written again

What ends by a jump back to a short test ends by that test itself, and the loop is entered as before, by the test at its top. So each turn has one jump fewer and no way in costs more. .NET copies the test before the loop to the same end, which needs each value of the test a second time in the form. Here the emitter writes the block again from the plan it has, as each way to a block leaves the registers alike. A test that may panic or write is left alone, as is one of more than 6 steps. Against the loops together alone:

| | Intel | AMD | Apple |
|---|---:|---:|---:|
| Check of the compiler | **−1.5**, −1.7 to −1.3 | **−2.1**, −2.4 to −1.8 | **−1.0**, −1.1 to −0.9 |
| The ten kernels together | **−0.8**, −1.5 to −0.1 | −1.7, −4.7 to +1.5 | **−1.2**, −1.5 to −0.8 |
| The benches of the library together | **−0.7**, −1.0 to −0.3 | **−0.6**, −1.0 to −0.2 | **−0.5**, −0.6 to −0.3 |
| Of them Fannkuch | −2.0, −5.3 to +1.3 | **−3.7**, −5.2 to −2.2 | **−13.2**, −15.4 to −10.9 |
| The product of matrices | **−6.2**, −7.0 to −5.4 | −5.6, −11.8 to +1.0 | **−4.8**, −5.4 to −4.1 |
| A sum of bytes | **+7.5**, +5.7 to +9.4 | −0.1, −26.1 to +35.2 | **+9.7**, +8.6 to +10.8 |
| A log packed by DEFLATE | −0.7, −1.4 to 0.0 | −0.1, −0.6 to +0.4 | **+1.7**, +1.4 to +2.0 |
| Lines read from JSON | **−3.1**, −4.6 to −1.6 | −2.4, −5.0 to +0.3 | **−4.1**, −4.7 to −3.6 |

A check runs 1.8% fewer instructions and takes 4.4% fewer jumps. The compiler is 0.5% larger, and a build costs no more.

- **The sum of bytes loses** though its loop has an instruction fewer. It runs at one turn a cycle before and after, which is as often as these processors jump, so there is nothing to gain. On Intel more of it then comes from the cache of decoded instructions and not from the loop buffer. Whether that is the cause is not proven.
- **Only in loops without a call** it gained a check 0.3% on Intel, 0.8% on AMD and 0.4% on Apple: most of the gain is in loops that call.
- **A limit of 3, 6 or 12 steps makes no difference**, as hardly a test has more than three.
- **What follows the test is where a turn begins**, so the filling to 16 bytes stands there and no longer before the test. A loop with a call gets none: a check then runs 0.3% fewer instructions, and the compiler is 0.5% smaller.
