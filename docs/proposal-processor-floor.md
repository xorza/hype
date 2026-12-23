# x86-64-v3 and ARMv8.1

What a processor must have, how a program says that one lacks it, and what the backend does with it. Facts are in
[the research](research/2026-12-23-processor-core-source-text.md). Every rule here is decided.

## 1. The floor

- **x86-64 code is for x86-64-v3 and aarch64 code for ARMv8.1**, with no option for less or more. It is in `DESIGN.md`.
- **The program asks the processor before all else.** An older one gets a line on the standard error and the status of a panic:
  `this program needs an x86-64-v3 processor: Intel since Haswell, AMD since Excavator`, or `this program needs an ARMv8.1
  processor`.
- **On x86-64 it asks `cpuid` for each part of v2 and v3, and `xgetbv` whether the system keeps the wide registers.** The code
  up to there is of instructions every x86-64 processor has.
- **On aarch64 Linux it reads `HWCAP_ATOMICS` among the words the program starts with.** Atomics are all the backend takes of
  ARMv8.1. On macOS nothing is asked, as every Mac that runs the program has them.
- **The compiler in Rust asks nothing**, as it builds the one in Hype alone. Cost: on an older processor that build ends with no
  word.

## 2. Number functions

- **`count_ones`, `leading_zeros` and `trailing_zeros` of every integer type**, as `u32`. Of zero the last two are the type's
  width.
- **`sqrt`, `floor`, `ceil`, `trunc` and `mul_add` of `f32` and `f64`**, each the exact result rounded once, so every target
  gives the same bits.
- **`a.mul_add(b, c)` is one rounding, and `a * b + c` stays two.** Refused: the compiler joining them by itself, by which a sum
  changes with what stands around it.
- **They are intrinsics in both compilers.** The interpreter computes them from integers, as `sema` in Rust has no `std` to ask.
  A test holds it to the processor's on edges and on a fixed run of numbers.

## 3. Code

Each step is measured by `hype check` over the compiler in Hype, and one that gives nothing is dropped with its number.

- **Every instruction on floats takes the three-operand form**, so none of the older form is left and nothing pays for mixing
  the two.
- **A shift by a register takes any register**, by `shlx`, `shrx` and `sarx`, and no longer `rcx` alone.
- **A copy of 32 bytes or more goes 32 at a time.** A function that wrote a wide register clears the upper halves before it calls
  or returns.
- **An atomic on aarch64 is one instruction**: `casal`, and `swpal` for a store that gives what was there.
- Refused: loops made into vectors, worth nothing here as
  [measured](research/2026-12-23-optimizing-backend.md#what-each-optimization-is-worth).

## Plan

1. **The check at the start** (1), in the compiler in Hype. A test runs the check's own function on made-up answers of `cpuid`:
   each part missing alone, and all there.
2. **Number functions** (2): intrinsics, interpreter and backends of both compilers, the library, cases in `tests/run/`.
3. **x86-64** (3): the encodings with their tests, then floats, shifts and copies, a measurement each.
4. **aarch64** (3): the atomics.
5. **The documents**: the rules to `codegen/AGENTS.md` and `library/AGENTS.md`, the measurements to the research, and this
   deleted.
