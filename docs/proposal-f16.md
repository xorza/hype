# `f16`

A float of 16 bits, IEEE 754's binary16: half the memory of an `f32` for weights of a model, vertices, colors and samples. It counts as `f32` and
`f64` do, by the processor's own instructions on aarch64 and by its conversions on x86-64, with one result on both. Facts are
[here](research/2026-12-25-f16.md).

```
fn energy(samples: &[f16]) -> f32 {
    mut sum = 0.0_f32
    for sample in samples {
        let wide = f32.from(*sample)
        sum += wide * wide
    }
    sum
}
```

## Decided one by one

- **On aarch64 a program needs a processor that computes on `f16`**, beside ARMv8.1's atomics, and asks for it as it starts, as it does for them. Each
  operation is then one instruction. Refused: ARMv8.1 alone, two ways to write and to test, of which nearly every machine would run the slow one.
  Cost: ThunderX2, ThunderX3 and Saphira, three chips for servers, start no program, not even one with no `f16`.
- **On x86-64 an operation is done in `f32` and rounded to `f16`**, by the conversions that every x86-64-v3 processor has. For `+ - * /` and `sqrt`
  that is the exact result rounded once, tried for every pair there is. Refused: an option for processors with AVX512-FP16, against
  [`DESIGN.md`](DESIGN.md)'s rule that what is tested is what runs; asking while the program runs, a loop written twice for the same numbers. Cost:
  those processors do not use what they have until the floor rises to them.

## Mine, to be refused

- **It is a number like the others, with no rule of its own**: `0.5_f16`, `from`, `checked_from`, `parse`, `Show`, the operators, `sqrt` to `mul_add`,
  and the methods from `abs` to `atan2`. What `f32` may stand in, as a field of `@layout(c)` or a parameter of an external function, it may. Refused:
  a type to store alone, converted by hand at each use, whose results differ from a GPU's; one of the library, as [.NET's
  `Half`](https://learn.microsoft.com/dotnet/api/system.half), with no literals; none, as [Go](https://github.com/golang/go/issues/32022), for want of
  processors, which the floor now answers.
- **Each operation rounds to `f16`.** Refused: `f32` kept through an expression, as [GCC does unless
  told](https://gcc.gnu.org/onlinedocs/gcc/Half-Precision.html), faster on x86-64, by which `a + b + c` differs between processors. Cost: there a sum
  in `f16`, each waiting for the last, takes 2.9 ns a step for `f32`'s 0.4.
- **Its documentation says to store in `f16` and compute in `f32`**, as above, which is exact to convert and nearly as fast on arrays. It is for the
  numbers too: the largest is 65,504, and ones added up in `f16` stop at 2,048.
- **`from` panics where a finite number would become infinite**, as of any float, so `f16.from(70000.0_f32)` does, and `checked_from` gives `None`. An
  operator gives `inf`, as IEEE 754 has it.
- **`mul_add` and the conversion from `f64` round once.** By way of `f32` they round twice and are now and then wrong, so on x86-64 they go through
  `f64`, whose last bits are gathered into one before the only rounding. Cost: `mul_add` takes 2.5 ns for a product's 1.2.
- **`exp`, `sin`, `pow` and the others are `f64`'s, rounded to `f16`**, which is the exact result rounded once for every input and every pair.
  Refused: `f32`'s, wrong for 29 inputs; code of its own, faster, until a program needs it.
- **`Simd[f16, N]` is part of [`Simd[T, N]`](proposal-simd.md) from its first version**, native on aarch64 and through `f32` on x86-64.
  `Simd[f32, 8].from(halves)` widens, and `Simd[f16, 8].from(wide)` rounds and panics as a number's `from`. That loop is what `f16` is for: products
  of two arrays, summed in `f32`, take 1.3 times as long as from `f32`.
- **A register holds its 16 bits, not its `f32`**, so a copy changes no bit of a NaN.
- **No `bf16`**, the upper half of an `f32`. No instruction of the x86-64 floor rounds to it, and a `u16` holds it. It waits for a program.

## How

- **The compiler computes an `f16` with whole numbers and `f64`**, as the machine that builds it may be of either kind, and needs none itself.
- **The one in Rust compiles no use of it**, and checks the declarations in `core`.
- **The start of a program on Linux asks for `HWCAP_FPHP` and `HWCAP_ASIMDHP`** beside the atomics. macOS is asked nothing, as every Mac with Apple's
  processor has it.
- **What takes one number is tested for all 65,536**, and what takes two for some made pairs in the suite, and for all four billion, seconds of work,
  by who changes it.

## Batches

1. aarch64's new floor, [before the first release](release-roadmap.md), as it stops programs on processors that ran them.
2. The type, literals, conversions, text, arithmetic and `mul_add`, in the interpreter and on both processors, with the editors' lists of types.
3. The functions, once `f64` has them.
4. `Simd[f16, N]`, with `Simd`.
