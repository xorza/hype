# Faster code: fills, failing asserts, `le_each`, bytes read as words

Four places where the compiler in Hype writes worse code than it could. Each was tried as a prototype first, and the numbers are [measured](../research/2027-01-01-faster-code-measured.md).

| | Today | What changes | What it brings |
|---|---|---|---|
| [Fills](#fills) | 16 small stores, then copies of them | one instruction of the form | 2 to 6 times as fast; ML-KEM 3 to 5% |
| [Failing asserts](#failing-asserts) | their code stands inside the loop | it stands after the function | the compiler checks in 1.4% fewer cycles |
| [`le_each`](#le_each) | a `<`, then an inversion | the `<=` of the processor | 6 instructions become 2 for `u8` on x86-64 |
| [Bytes read as words](#bytes-read-as-words) | joined, but not at `b[at + 1]` | joined there too | a third less time in such a loop |

All of it is in the compiler in Hype and in `core`. The bootstrap has no optimizer and stays as it is.

## Fills

`*to = Array.filled(0)` of 256 bytes writes 16 single bytes into a local, doubles them by copies, and copies the whole to `to`. The wide loads wait for the narrow stores before them.

```
// today                            // then
Store[u8](s0, 0)                    Fill[u8, 256](v0, 0)
…  15 more, 4 copies in s0
Copy[256](v0, s0)
```

**A fill is one instruction of the form**, beside `Copy`:

```
/// Writes a part again and again from an address on, over `size` bytes: a multiple of the part's, and 9 or more.
Fill(lanes: Lanes, to: ValueId, value: ValueId, size: u64),
```

**What is known of memory knows a fill.** So a copy of filled bytes is a fill of its own, the local is never written, and a load gives the number. LLVM turns a [`memcpy` of what was just set](https://github.com/llvm/llvm-project/blob/main/llvm/lib/Transforms/Scalar/MemCpyOptimizer.cpp) into a `memset` in the same way.

```
enum Has  { Value(..), Copied(..), Fresh(..), Filled(lanes: Lanes, value: ValueId, size: u64) }
enum Part { Value(..), Copied(..), Fresh(..), Filled(offset: i32, lanes: Lanes, value: ValueId, size: u64) }
```

```
Building.repeat       one scalar an element, more than 8 of them -> Op.Fill
Writer.simplified     .Fill -> append, Memory.learn_filled
                      .Copy -> Memory.parts -> Part.Filled -> Op.Fill
Memory.load           inside a fill, by the access its parts are held by -> the value
X64Assembler.fill     the part in every lane of FP_TEMP, then stores of 32 bytes
A64Assembler.fill     the same by 16
```

- **The instruction has the part, not a vector that holds it.** The assembler spreads it over the register that copies go through, so a fill takes no other, and the form does not learn how wide a processor's registers are.
- **The last store overlaps the one before it**, and 9 to 15 bytes are two of 8. Up to 256 bytes the stores stand one after another, and past that they are a loop. The 256 is my own number.
- **An array of up to 8 values stays apart**, as today, so each can be in a register.
- **An element of several values is still written once and doubled.** Those are a handful, against hundreds of `filled(0)`.
- **The inliner counts a fill as 20 instructions**, about what it is today. As 1, functions with a buffer go into their callers, and `tour` grows by 2.9%. As 20 it shrinks by 2.4%. 20 is my own number, so 5 and 10 are measured too.
- Refused: `for one in to { *one = 0 }` as a fill. It would be a loop made into vectors, which [`ir` refuses](../../compiler/hype/ir/AGENTS.md).

Secrets stay wiped: `wipe_at` hides the address after the write, which counts as reading it, for a fill as for a store.

## Failing asserts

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

The file `placed_checks.hype` becomes `placer.hype`, as it has the order of the blocks too.

- Refused: taking an `assert` that is the same in each turn before the loop. A loop of no turn would panic, and the processor guesses the jump right.

## `le_each`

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

## Bytes read as words

This is [built](../research/2026-12-29-backend-measured.md#words-read-by-bytes) since 29 December for `b[0] | b[1] << 8 | …`. What is left is an index that is not known:

```
u32.from(b[at]) | u32.from(b[at + 1]) << 8 | …      // four loads today, one then
```

The address of `b[at + 1]` is `b + (at + 1)` and that of `b[at]` is `b + at`, so they look unrelated.

**`JoinedLoad` takes the known number out of the sum**, where it compares two addresses, as Go's [`splitPtr`](https://go.dev/src/cmd/compile/internal/ssa/memcombine.go) does. Sums of addresses wrap, so the order never changes the result.

```
/// An address, and the known number in what is added to it.
struct Split { base: ValueId, index: Option<Scaled>, past: Option<ValueId>, offset: i64 }
```

- Refused: the same as a rule for every sum. It joins the same loads, and makes the compiler 0.1% larger on AArch64 for nothing else.
- **The checks of each index stay**, as the first that fails has to be the one that panics. `u32.from_le(&b[at..])` has two of them for four, so `zstd`'s `states.hype` takes that.
- **No program of the repository gets faster by this one.** It is for those that read a format of their own, as the first half was. It costs nothing elsewhere.
- Not built: a loop over the bytes, which would have to be unrolled, and bytes joined by `+` or of a type with a sign, which nobody here writes. Nor are bytes *written* one by one joined, as `put_le` and `put_be` write a word.

## Plan

Each is a commit of its own, in this order, with the sizes in `code_sizes.txt` beside it. Fills come first, as they bring most. Each is measured again on both processors, and AArch64 has no times yet. One that helps nothing there and here is left out.

1. **Fills.** Cases: each size from 9 to 300 for parts of 1, 2, 4 and 8 bytes, with the bytes beside them unchanged; a known number, one that is not, `-1_i8` and a float; a fill that is written into and then read, copied in whole and copied in part. The tests of both assemblers take the sizes at each limit.
2. **Failing asserts.** Cases in `tests/cases/ir/`: an `assert` in a loop in a loop, a `panic` behind two branches, a function that only panics. The refusal in `codegen/AGENTS.md` becomes the rule.
3. **`le_each`.** `simd_instructions.hype` holds `<=` to every type and gets `>=`. The encodings of `cmge` and `cmhs` go to the assembler's test.
4. **Bytes read as words.** `joined_loads.hype` gets an unknown index in both orders, two that are not the same, and a write between two of the bytes.

The list "Faster code" in `todo.md` goes with the last.
