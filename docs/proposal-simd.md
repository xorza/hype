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

- **A type of the language's library for every target, typed by its parts**, as Rust's
  [`Simd<T, N>`](https://doc.rust-lang.org/std/simd/struct.Simd.html). Refused: one type of 128 bits with the parts in each operation's name, as
  WebAssembly's, by which a mix of kinds compiles; the processor's own types, as Go's [`archsimd`](https://pkg.go.dev/simd/archsimd), written once for
  each.

## Mine, to be refused

- **It is `core.simd`, not `std`'s**, as it asks the system for nothing and the compiler has to know the type, so each package has it. `std` is what
  asks the system.
- **`N` is a power of two from 2 to 64, whatever the processor has**, and a value larger than a register is several. So `Simd[u8, 32]` is one register
  on x86-64 and two on aarch64, with the same result, and one size serves both. Refused: 128 bits at most, half the speed where registers have 256;
  the number of parts the machine has, as Go's and Highway's, by which a sum of floats depends on the machine, against
  [`DESIGN.md`](DESIGN.md#numbers)'s one result. Cost: where registers are of 512 bits a program does not use them.
- **`T` is a number of 8, 16, 32 or 64 bits.**
- **It is an ordinary value**, `Copy`, with no `unsafe` and no question to the processor, and computed at compile time too. It lies in memory as
  `Array[T, N]` does, aligned as it, and `from` and `to_array` go between them. An external function takes none.
- **`+`, `-` and `*` are a float's alone.** On integers they panic where a result does not fit, which these instructions do not tell, so an integer
  has `wrapping_add` and its like, as a number has them, and `saturating_add`. Refused: a `+` that wraps, as Rust's, one operator with two meanings;
  one that is checked, slower than the loop it replaces. Division is a float's.
- **`==` gives one `bool`, as of any value, and `a.eq_each(&b)` and `a.lt_each(&b)` a `Mask[T, N]`**, which has `any`, `all`, `count`, `to_bits`, `&`,
  `|`, `!` and `select(x, y)`. It is its own type, as a processor holds it in different ways.
- **Where processors differ there is one answer, WebAssembly's**: an index out of range gives 0, and the least of a number and a NaN is the NaN.
  `a.mul_add(b, c)` is rounded once, as a number's. A shift past the width is a panic, as it has one count for all parts.
- **`a.shuffled[[1, 2, 3, 0]]()` has its places at compile time**, and `a.lookup(places)` of bytes at run time.
- **`a.sum()` of floats adds the halves, then their halves**, stated, so it is one number everywhere.
- **What not every processor has is a method of a value that proves it**: `Aes.find()` gives an `Option[Aes]`, and AES's rounds and the product
  without carries are its methods, on `Simd[u8, 16]` and `Simd[u64, 2]`. So code that would stop at an unknown instruction does not compile. Refused:
  an `unsafe fn` with a condition, as Rust's; a function that does it by itself where the instruction is missing, which hides the table-free way, some
  fifteen times slower.
- **Loops are not made into vectors by the compiler**, as is [decided](../compiler/hype/codegen/AGENTS.md). Who wants one writes it.

The first version has what cryptography, a search in text and a sum need, and [`f16`](proposal-f16.md) where the type is there. Gathering from many
addresses and lanes by a number known at run time wait.

## How

- **A register's value is a third kind in `ir`**, of 128 and of 256 bits, in the registers that floats have. On x86-64 the backend writes AVX and AVX2
  already for copies. A function of C may change the upper half of each, so none lives across such a call there.
- **The interpreter does a part at a time**, and holds the backend to its results on made values, each operation on each `T` and `N`.
- **The one in Rust compiles no use of it**, as it needs none, and checks the declarations.

## Batches

1. The type, `load`, `store`, `&`, `|`, `^`, the arithmetic, in the interpreter and on both processors.
2. Comparisons, masks and shuffles. The search for a byte in `core` goes through it where that is measured to gain.
3. `Aes`, for [`hype.crypto`](proposal-crypto-and-tls.md).
