# `Simd[T, N]`

What the type gives is in [`DESIGN.md`](DESIGN.md#several-numbers-at-once). Here is what is left: the instructions.

## Decided one by one

- **Every program needs a processor with AES and the product without carries**, asked at its start as [`f16`](proposal-f16.md) is on aarch64, so both
  are plain operations of `Simd[u8, 16]` and `Simd[u64, 2]`. It is done before the first release. Refused: asked as the program runs, with a slower
  way beside it, as Go and Rust have, since [`DESIGN.md`](DESIGN.md) has no function in two versions; asked for on x86-64 alone, two rules. Cost: a
  machine without them starts no Hype program. On x86-64 one model with AVX2 is known to be one, the i3-4000M, and a virtual machine may hide them. On
  aarch64 they are licensed apart, and [LLVM does not count on them](research/2026-12-24-simd.md) in 26 of the 65 cores that qualify otherwise.

## How

- **A register's value is a new kind in `ir`, of 16 bytes or 32**, in the registers that floats have. `ir` takes a larger one apart as it builds the
  form, by the target: 32 on x86-64, 16 on aarch64. A spill takes the value's own size and is read at any address. None lives across a call, as no
  float does.
- **Each operation has a body in `core`, a loop over the parts**, and the backend writes instructions in its place. So the interpreter and the
  compiler in Rust run the body and learn nothing new, and it says what the operation gives. As Rust's intrinsics with a [fallback
  body](https://doc.rust-lang.org/unstable-book/language-features/intrinsics.html). Refused: each operation in the interpreter too, written twice. A
  test holds the instructions to the body, on made values, for each `T` and `N`.

## Batches

1. `load`, `store`, `&`, `|`, `^` and the arithmetic, on both processors.
2. Comparisons, masks and shuffles. The search for a byte in `core` goes through it where that is measured to gain.
3. AES's rounds and the product without carries, for [`hype.crypto`](proposal-crypto-and-tls.md). The check at a program's start is there before.
