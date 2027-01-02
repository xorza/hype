# Short blocks written again, 2027-01-02

By [`tests/timing`](../../../../tests/AGENTS.md), on top of what [`block-order.md`](../../../research/2027-01-02-block-order.md) says of the order of blocks.

## Which jumps are left

Of all that a check of the compiler does that leads elsewhere than to the next instruction, by the processor's record of it:

| | Share |
|---|---:|
| A branch forward that is taken | 42% |
| Calls and returns | 29% |
| A jump that is always taken | 19% |
| A branch back, as a loop has | 10% |

Of the jumps that are always taken, 7.3 in 19 lead to a return of at most 12 instructions, and 8.8 to a branch after at most 6 and no call.

## What others do

- **LLVM** copies a block into those before it as it [places blocks](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CodeGen/MachineBlockPlacement.cpp): up to 2 instructions, and 4 at `-O3`.
- **GCC** [does so](https://github.com/gcc-mirror/gcc/blob/master/gcc/bb-reorder.cc) up to 8 times the length of a jump where code is made for speed, which is 40 bytes on x86-64, and up to one jump where it is made for size.
- **.NET** copies a [short test](https://github.com/dotnet/runtime/blob/main/src/coreclr/jit/fgopt.cpp) after a block that gives what it tests a constant.

## What was tried

| | Instructions of a check | Jumps it takes | Size of the compiler |
|---|---:|---:|---:|
| Returns of up to 3 steps | −0.2% | −2.5% | +0.1% |
| Returns of up to 6 steps | −0.5% | −5.5% | +1.2% |
| Returns of up to 10 steps | −0.6% | −5.8% | +1.3% |
| Tests where any jump leads to one | −0.2% | −0.4% | +1.7% |

These were counted with the blocks that are [rare by what they mean](../../../research/2027-01-02-block-order.md#what-is-rare-after-all-else) apart, whose returns were left as they are. Without that it is 1.5% for returns of up to 10 steps.

- **Tests that a jump forward leads to are refused.** Most branches that stand there are checks, which may panic and so are left in one place. What remains saves little for its bytes.
- **Returns of up to 3 steps cost next to nothing**, and give less than half of the gain.
