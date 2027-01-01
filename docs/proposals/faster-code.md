# Faster code: fills, failing asserts, `le_each`, bytes read as words

Four places where the compiler in Hype writes worse code than it could. Each was tried as a prototype first, and the numbers are [measured](../research/2027-01-01-faster-code-measured.md).

| | Today | What changes | What it brings |
|---|---|---|---|
| [Fills](#fills) | 16 small stores, then copies of them | one instruction of the form | 2 to 6 times as fast; ML-KEM 3 to 5% |
| [Failing asserts](#failing-asserts) | their code stands inside the loop | it stands after the function | the compiler checks in 1.4% fewer cycles |
| [`le_each`](#le_each) | a `<`, then an inversion | the `<=` of the processor | 6 instructions become 2 for `u8` on x86-64 |
| [Bytes read as words](#bytes-read-as-words) | joined, but not at `b[at + 1]` | joined there too | a third less time in such a loop |

All of it is in the compiler in Hype and in `core`. The bootstrap has no optimizer and stays as it is.

## Decisions

### Fills

`*to = Array.filled(0)` of 256 bytes writes 16 single bytes into a local, doubles them by copies, and copies the whole to `to`. The wide loads wait for the narrow stores before them.

```
// today                            // then
Store[u8](s0, 0)                    Fill[u8, 256](v0, 0)
…  15 more, 4 copies in s0
Copy[256](v0, s0)
```

**A fill is one instruction of the form**, beside `Copy`:

```
/// Stores a scalar again and again from an address on, over `size` bytes: a multiple of the scalar's, and 9 or more.
Fill(access: Access, to: ValueId, value: ValueId, size: u64),
```

It is a `Store` that repeats, so it says what it stores by the same `Access`. That tells a `bool`, a pointer and an `i8` apart, and a load by the same access gives the value back. The verifier refuses another `size`, as `WrongNumber`.

**What is known of memory knows a fill.** So a copy of filled bytes is a fill of its own, the local is never written, and a load gives the number. LLVM turns a [`memcpy` of what was just set](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/Scalar/MemCpyOptimizer.cpp) into a `memset` in the same way.

```
enum Has  { Value(..), Copied(..), Fresh(..), Filled(access: Access, value: ValueId, size: u64) }
enum Part { Value(..), Copied(..), Fresh(..), Filled(offset: i32, access: Access, value: ValueId, size: u64) }
```

**What is left of a fill counts only where it is a fill.** A write into the middle leaves two runs, and a copy may take a part of one. A run that begins or ends inside a scalar, or has less than 9 bytes, is not known, and the copy of it stays a copy.

```
Building.repeat       one scalar an element, more than 8 of them -> Op.Fill
Writer.simplified     .Fill -> append, Memory.learn_filled
                      .Copy -> Memory.parts -> Part.Filled -> Op.Fill
Memory.load           by the same access, a multiple of its bytes into the fill -> the value
X64Assembler.fill     the scalar in every lane of FP_TEMP, then stores of 32 bytes
A64Assembler.fill     the same by 16
```

- **These places take an unknown instruction in silence, and have to learn of it**: `written_slot` in `live`, or an idle fill is never left out; `Tracker.wrote`, or a debugger shows a variable whose fill is gone; `Sharer.gather`, or its slot shares with none; `Frame.gather`, and `needs` of both assemblers.
- **The instruction has the scalar, not a vector that holds it.** The assembler spreads it over the register that copies go through, so a fill takes no other, and the form does not learn how wide a processor's registers are.
- **The last store overlaps the one before it**, and 9 to 15 bytes are two of 8. Up to 8 stores stand one after another, 256 bytes on x86-64 and 128 on AArch64, and more are a loop. The 8 is my own number.
- **An array of up to 8 values stays apart**, as today, so each can be in a register.
- **An element of several values is still written once and doubled.** Those are a handful, against hundreds of `filled(0)`.
- **The inliner counts a fill as 20 instructions**, about what it is today. As 1, functions with a buffer go into their callers, and `tour` grows by 2.9%. As 20 it shrinks by 2.4%. 20 is my own number.
- Refused: `for one in to { *one = 0 }` as a fill. It would be a loop made into vectors, which [`ir` refuses](../../compiler/hype/ir/AGENTS.md).

Secrets stay wiped: `wipe_at` hides the address after the write, which counts as reading it, for a fill as for a store.

### Failing asserts

A failed check of an index is two instructions after the function. A failed `assert(a < b)` is a block, as it puts both sides into memory and calls what prints them. That block stands where the `assert` does, so each turn of a loop jumps over some 70 bytes.

```
b3: branch v2 <=u 2, b4, b5         b3: branch v2 <=u 2, b9, b4
b4: Store…  Store…  Call  stop      b4: the rest of the loop
b5: the rest of the loop            …
                                    b9: Store…  Store…  Call  stop
```

**A block that leads only to a stop is written after all others.** The user's choice. It holds for `panic`, `unreachable` and `check_failed_at` as well, since the rule asks how a block ends and not what it calls. Go orders its [blocks](https://go.dev/src/cmd/compile/internal/ssa/layout.go) like this.

**This takes back a refusal.** `codegen` refuses it "for no gain", by a measurement of 23 December. That one was 8.5 G cycles for 8.6, and it is 18.38 for 18.64 now, where two runs of one compiler differ by 0.3%. The instruction cache misses 9% less.

- Cost: 0.17% more code on x86-64, where a jump to a far block takes 6 bytes and not 2. On AArch64 the size is the same.
- Refused: such a block after the other way of its own branch alone. It is a smaller change, but the block may still stand in an outer loop, and it brings 1.0% in place of 1.4%.
- What it does not bring: an asserted loop by itself is no faster. The gain is in large programs, whose code does not fit the cache.

**`Placer` sets the order, as the last step that writes a function.** It already writes the calls of checks that name their caller "after all else". An earlier step can't: the rewriter walks by dominators, and would pull each block back to where it branches from.

```
pub struct Placer {
    …
    /// Whether each block leads only to a stop, by its index.
    is_ending: Vec<bool>,
    /// The blocks as they are written: first those that are not.
    order: Vec<BlockId>,
}

program.finish
    hoist, search, rewrite
    Placer.place            writes the function anew where a check is placed or a block moves
        Placer.find_order   one walk from the last block to the first
    Sharer.share
```

- **A loop that ends only in a panic stays where it is**, as the walk has not met its first block when it comes to its last.
- The file `placed_checks.hype` becomes `placer.hype`, as it has the order of the blocks too.
- Refused: taking an `assert` that is the same in each turn before the loop. A loop of no turn would panic, and the processor guesses the jump right.

### `le_each`

The library writes `<=` of integers as `!(b < a)`, as the form has `Le` for floats alone. On x86-64 `<` of `u8` is itself an inversion, so there are two.

**`simd_le` is for every number, and each processor does what it can.** The `comptime if` in `le_each` goes:

```
export fn le_each(self: Self, other: Self) -> Mask<T, N> {
    Mask(parts: simd_le<T, T.Bits, N>(self, other))
}
```

| | Today | Then |
|---|---|---|
| AArch64 | `cmgt` or `cmhi`, and the inversion | `cmge` or `cmhs` |
| x86-64, up to 32 bits | 3 instructions with a sign, 6 without | `vpmin`, `vpcmpeq`: `min(a, b) == a` |
| x86-64, 64 bits | the inversion | the same, as AVX2 has neither a `min` nor a `<=` of them |

LLVM writes [the same two](https://github.com/llvm/llvm-project/blob/main/llvm/test/CodeGen/X86/vec_setcc.ll) for numbers without a sign. `ge_each` is `le_each` turned around, and gains with it.

**The PNG filter takes it.** Nothing in the repository calls `le_each` of integers today, but `Paeth` writes it by hand twice, as `by_up.min(by_both).eq_each(by_up)`. That becomes `by_up.le_each(by_both)`: the same code on x86-64, and one instruction less on AArch64.

### Bytes read as words

This is [built](../research/2026-12-29-backend-measured.md#words-read-by-bytes) since 29 December for `b[0] | b[1] << 8 | …`. What is left is an index that is not known:

```
u32.from(b[at]) | u32.from(b[at + 1]) << 8 | …      // four loads today, one then
```

The address of `b[at + 1]` is `b + (at + 1)` and that of `b[at]` is `b + at`, so they look unrelated.

**It is joined at any index**, though it helps none of what a step of the form is [measured by](../../compiler/hype/ir/AGENTS.md). The user's choice: what is promised of joined bytes then holds wherever they lie.

**`JoinedLoad` takes the known number out of the sum**, where it compares two addresses, as Go's [`splitPtr`](https://go.dev/src/cmd/compile/internal/ssa/memcombine.go) does. Sums of addresses wrap, so the order never changes the result.

```
/// An address as `base + past + offset`. The form has no other index until `select`.
struct Split { base: ValueId, past: Option<ValueId>, offset: i64 }
```

The load is from the address of the piece that lies lowest, so no sum is made for it.

- Refused: the same as a rule for every sum. It joins the same loads, and makes the compiler 0.1% larger on AArch64 for nothing else.
- **The checks of each index stay**, as the first that fails has to be the one that panics. `u32.from_le(&b[at..])` has two of them for four, so `zstd`'s `states.hype` takes that.
- **It reaches three places of the library and moves no time there**: the numbers that ML-KEM samples, a length in TLS and a table of `zstd`. ML-KEM takes the same with it and without. No other code grows or shrinks.
- Not built: a loop over the bytes, which would have to be unrolled, and bytes joined by `+` or of a type with a sign, which nobody here writes. Nor are bytes *written* one by one joined, as `put_le` and `put_be` write a word.

## Plan

Each is a commit of its own, in this order, with `code_sizes.txt` and the dumps in `tests/cases/ir/` beside it. Fills come first, as they bring most. AArch64 has no times yet, so each is timed there before it lands.

1. **Fills.** Measured by a check and a build of the compiler, the kernels, `crypto` and the size. Cases in `tests/cases/run/`: each size from 9 to 300 for scalars of 1, 2, 4 and 8 bytes, with the bytes beside them unchanged; a known number, one that is not, `-1_i8`, `true` and a float. A fill that is written into and then read; one copied in whole, from inside a scalar on, and by less than 9 bytes. The verifier's test takes a wrong size, `variables.hype` a fill that is left out, and the tests of both assemblers the sizes at each limit.
2. **`placed_checks.hype` becomes `placer.hype`**, and nothing else changes.
3. **Failing asserts.** Measured as the fills are. Cases in `tests/cases/ir/`: an `assert` in a loop in a loop, a `panic` behind two branches, a function that only panics, a loop that ends only in one. In `codegen/AGENTS.md` the half of the refusal that is about panics becomes the rule, and the half about a loop's test stays.
4. **`le_each`.** `operator` in `build/vector.hype` has `.Le` for every type, and the comments "Of floats" on `VectorOp.Le` and `simd_le` go. `simd_instructions.hype` holds `<=` to every type already and gets `>=`. The encodings of `cmge` and `cmhs` go to the assembler's test. `Paeth` takes it, timed by the bench of `image` on AArch64.
5. **Bytes read as words.** `joined_loads.hype` gets an unknown index in both orders, two that are not the same, and a write between two of the bytes.

The rules of fills and of joined loads go to `ir/AGENTS.md`. The list "Faster code" in `todo.md` goes with the last.
