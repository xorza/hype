# Faster code: bytes read as words

One place is left where the compiler in Hype writes worse code than it could. It was tried as a prototype first, and the numbers are [measured](../research/2027-01-01-faster-code-measured.md).

| | Today | What changes | What it brings |
|---|---|---|---|
| [Bytes read as words](#bytes-read-as-words) | joined, but not at `b[at + 1]` | joined there too | a third less time in such a loop |

All of it is in the compiler in Hype and in `core`. The bootstrap has no optimizer and stays as it is.

## Decisions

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

It is a commit of its own, with `code_sizes.txt` and the dumps in `tests/cases/ir/` beside it. It has no times on AArch64 yet, so it is timed there before it lands.

1. **Bytes read as words.** `joined_loads.hype` gets an unknown index in both orders, two that are not the same, and a write between two of the bytes.

The rule of joined loads goes to `ir/AGENTS.md`. The list "Faster code" in `todo.md` goes with the last.
