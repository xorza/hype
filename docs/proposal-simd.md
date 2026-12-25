# `Simd[T, N]`

Several numbers in one value, worked on together by the processor: `Simd[u8, 32]`, `Simd[f32, 8]`. Written once, it gives the same numbers on each
target. What others chose, and what it is worth, is [here](research/2026-12-24-simd.md).

```
use core.simd.Simd

fn count_lines(text: &[u8]) -> usize {
    let newline = Simd[u8, 32].filled(10)
    mut count = 0_usize
    mut at = 0_usize
    while text.len() - at >= 32 {
        count += Simd[u8, 32].load(&text[at..]).eq_each(&newline).count()
        at += 32
    }
    count + count_one_by_one(&text[at..])
}
```

## Decided one by one

- **A type of the language's library for every target, typed by its parts**, as Rust's [`Simd<T,
  N>`](https://doc.rust-lang.org/std/simd/struct.Simd.html). Refused: one type of 128 bits with the parts in each operation's name, as WebAssembly's,
  by which a mix of kinds compiles; the processor's own types, as Go's [`archsimd`](https://pkg.go.dev/simd/archsimd), written once for each.
- **Every program needs a processor with AES and the product without carries**, asked at its start as [`f16`](proposal-f16.md) is on aarch64, so both
  are plain operations of `Simd[u8, 16]` and `Simd[u64, 2]`. It is done before the first release. Refused: asked as the program runs, with a slower
  way beside it, as Go and Rust have, since [`DESIGN.md`](DESIGN.md) has no function in two versions; asked for on x86-64 alone, two rules. Cost: a
  machine without them starts no Hype program. On x86-64 one model with AVX2 is known to be one, the i3-4000M, and a virtual machine may hide them. On
  aarch64 they are licensed apart, and [LLVM does not count on them](research/2026-12-24-simd.md) in 26 of the 65 cores that qualify otherwise.

## Mine, to be refused

- **It is `core.simd`, not `std`'s**, as it asks the system for nothing and the compiler has to know the type, so each package has it. `std` is what
  asks the system.
- **`N` is a power of two from 2 to 64, whatever the processor has**, and a value larger than a register is several. So `Simd[u8, 32]` is one register
  on x86-64 and two on aarch64, with the same result, and one size serves both. Another `N` or `T` is an error where the type is written, and in
  generic code for the type it is made with. One of more than four registers is passed by its address, and one of more than eight lies in memory.
  Refused: 128 bits at most, half the speed where registers have 256; the number of parts the machine has, as Go's and Highway's, by which a sum of
  floats depends on the machine, against [`DESIGN.md`](DESIGN.md#numbers)'s one result. Cost: where registers are of 512 bits a program does not use
  them.
- **`T` is `u8` to `u64`, `i8` to `i64`, `usize`, `isize`, `f32` or `f64`**, and `f16` once it is there. What a processor has no instruction for, as a
  product of `u64`, takes several, and the documentation says so.
- **It is an ordinary value**, `Copy`, with no `unsafe` and no question to the processor, and computed at compile time too. It lies in memory as
  `Array[T, N]` does, aligned as it, and `from` and `to_array` go between them. An external function takes none.
- **`load` takes the first `N` of a slice, at any address, and `store` writes them; a shorter slice is a panic.** `count()` is a `usize`. `to_bits()`
  is a `u64`, the first part its lowest bit. A mask lies in memory as `N` integers of `T`'s width, all ones or zeros. Integers have `wrapping_sum`.
- **`Simd[f32, 8].from_each(&a)` converts each part as a number's `from` does**, and panics as it does, and `wrapping_from_each` keeps the low bits.
  Refused: `from`, which takes an array and never fails, as [`From`](DESIGN.md) promises of a type of the library; `to_f32()`, a method for each type.
- **`a.cast[u64, 2]()` reads the same bytes as other parts**, the lowest first. Sizes that differ are an error.
- **`+`, `-` and `*` of integers panic where a part does not fit, as a number's**, and `wrapping_add` and its like, and `saturating_add`, stand beside
  them. So `+` means one thing, and generic code over `Add` takes a vector. As in [Zig's](https://ziglang.org/documentation/master/#Vectors) safe
  builds. In C, a checked sum of `i32` [took](research/2026-12-24-simd.md#a-checked-sum) 1.8 times as long as one that wraps, and a fifth of a checked
  loop's time. Refused: a `+` that wraps, as Rust's, one operator with two meanings; none for integers, as Swift's. Division is a float's.
- **`==` gives one `bool`, as of any value, and `a.eq_each(&b)` and `a.lt_each(&b)` a `Mask[T, N]`**, which has `any`, `all`, `count`, `to_bits`, `&`,
  `|`, `!` and `select(x, y)`. It is its own type, as a processor holds it in different ways.
- **Where processors differ there is one answer.** `a.min(b)` and `a.max(b)` give a NaN where either is one, as WebAssembly's, and `-0.0` is less than
  `0.0`. `table.lookup(places)` has a table of 16 bytes and any number of places, and one past the table gives 0. `a.mul_add(b, c)` is rounded once,
  as a number's. A shift has one count for all parts, and one past the width is a panic, as a number's.
- **No operation branches on its parts or makes an address of them**, a check that panics aside, as [cryptography](proposal-crypto-and-tls.md) asks.
  Its test covers these too.
- **Parts are put in another order by `a.rotated[1]()`, which moves each one place along and the last around, by `a.reversed()`, and by
  `a.lookup(places)` of bytes for any other.** Refused: the order in square brackets, as Rust's `simd_swizzle!`, for which arrays would have to be
  parameters of generic code, a feature of its own. Cost: an odd order of larger parts is written as places of bytes.
- **`a.sum()` of floats adds the halves, then their halves**, stated, so it is one number everywhere.
- **`a.aes_round(&key)` is x86-64's round**, the key added last, and `a.aes_last_round(&key)` the one with no mixing. On aarch64 a round is two
  instructions and the key's, as in [Zig](https://github.com/ziglang/zig/blob/0.14.1/lib/std/crypto/aes/armcrypto.zig). `a.mul_carryless(&b)` takes
  the first part of each. The rounds that undo wait for a program, as GCM has none.
- **Loops are not made into vectors by the compiler**, as is [decided](../compiler/hype/codegen/AGENTS.md). Who wants one writes it.

The first version has what cryptography, a search in text and a sum need, and [`f16`](proposal-f16.md) where the type is there. Gathering from many
addresses and lanes by a number known at run time wait.

## How

- **A register's value is a new kind in `ir`, of 16 bytes or 32**, in the registers that floats have. `ir` takes a larger one apart as it builds the
  form, by the target: 32 on x86-64, 16 on aarch64. A spill takes the value's own size and is read at any address. None lives across a call, as no
  float does.
- **Each operation has a body in `core`, a loop over the parts**, and the backend writes instructions in its place. So the interpreter and the
  compiler in Rust run the body and learn nothing new, and it says what the operation gives. As Rust's intrinsics with a [fallback
  body](https://doc.rust-lang.org/unstable-book/language-features/intrinsics.html). Refused: each operation in the interpreter too, written twice. A
  test holds the instructions to the body, on made values, for each `T` and `N`.

## Batches

1. The type, `load`, `store`, `&`, `|`, `^`, the arithmetic, in the interpreter and on both processors.
2. Comparisons, masks and shuffles. The search for a byte in `core` goes through it where that is measured to gain.
3. AES's rounds and the product without carries, for [`hype.crypto`](proposal-crypto-and-tls.md). The check at a program's start is there before.
