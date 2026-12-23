# The processor's floor, a library in two, and what a source file may hold (2026-12-23)

Facts for what [`DESIGN.md`](../DESIGN.md) says of the processor a program needs, of `core` and of what a source file holds,
and for the code of [`codegen`](../../compiler/hype/codegen/AGENTS.md).

## x86-64-v3

- **It adds AVX, AVX2, BMI1, BMI2, F16C, FMA, LZCNT, MOVBE and OSXSAVE** to v2, and counts only where the system keeps the
  wide registers ([psABI](https://gitlab.com/x86-psABIs/x86-64-ABI)).
- **Intel has it since Haswell (2013), AMD since Excavator (2015), Intel's Atom line since Gracemont (2021)**, with Atoms
  without AVX released in 2022 and 2023
  ([Red Hat](https://developers.redhat.com/articles/2024/01/02/exploring-x86-64-v3-red-hat-enterprise-linux-10)).
- **[RHEL 10 requires it](https://access.redhat.com/solutions/7066628).** Windows on Arm
  [emulates it](https://learn.microsoft.com/windows/arm/apps-on-arm-program-compat-troubleshooter) from 24H2 on.
- **A Go program built for v3 asks the processor as it starts**, and prints "This program can only be run on AMD64 processors
  with v3 microarchitecture support" ([source](https://github.com/golang/go/blob/master/src/runtime/asm_amd64.s)).
- **Worth 4% of the time, by LLVM**: `bootstrap check` over the compiler in Hype, five runs each on a high-end x86-64 laptop
  CPU, takes 6.32 G cycles built for v1 and 6.08 G for v3, and 21.8 G instructions against 21.4 G.
- **In `hype` itself**, of 1,176,565 lines of its disassembly 67,612 move 16 bytes, and 8,000 shift.

## What each use of it is worth

`check` of the compiler in Hype by itself, five to nine runs in turn on one performance core of a high-end x86-64 laptop CPU, the
median, each step against the one before:

| Step | Cycles | Instructions | Executable |
|---|---|---|---|
| A shift by any register | −1.2% | −1.5% | the same |
| Floats by three registers | 0.0% | 0.0% | the same |
| Copies of 32 bytes | −0.5% | −1.2% | −1.6% |
| All of them | −1.7% | −2.6% | −1.5% |

- **The compiler has next to no floats.** A program of nothing else, five bodies and a recurrence, takes 11% fewer
  instructions and 0.9% fewer cycles by three registers.
- **A copy past 128 bytes is a loop.** One for each 32 of up to 256 bytes gives nothing more: −0.3% where 128 gave −0.5%.

## ARMv8.1

- **It adds atomics of one instruction** where v8.0 has a loop. Linux tells of them by
  [`HWCAP_ATOMICS`](https://www.kernel.org/doc/html/latest/arch/arm64/elf_hwcaps.html).
- **Go stays at v8.0 by default** ([`GOARM64`](https://go.dev/wiki/MinimumRequirements)).

## A program without the library

- **It builds and runs today**: numbers and their checks, arrays, slices, closures, structs. One that prints by a system call
  it declares `@intrinsic` is 1,592 bytes.
- **It lacks `Option`, `==` on what is no number, ranges, `Copy`, `Destroy` and `${…}`**, which are items of the library.
- **Two packages that each mark an item `@lang(option)` are no error**: one takes the other's place, and the errors are in the
  library's files.

## The library in two

- **37 of the 65 modules of `std`, 4,366 of its lines, reach no module that asks the system**, by their `use` lines.
- **What the language names needs 31 of them**, 3,549 lines, `vec` and `string` among them. What is left is `arena`, `io_error`,
  `map`, `path`, `platform.atomic` and `sync`.
- **`heap_alloc` is declared in seven files of `std`.**
- **74 files of `tests/` declare lang items of their own.**
- **[Gleam's prelude](https://github.com/gleam-lang/gleam/blob/main/compiler-core/src/type_/prelude.rs) is in its compiler, and
  its [standard library](https://tour.gleam.run/standard-library/standard-library-package/) is an ordinary package.** Roc's
  [builtins](https://github.com/roc-lang/roc/blob/main/src/build/builtin_compiler/main.zig) are compiled into its compiler.
- **[Rust's `core`](https://doc.rust-lang.org/core/) comes with the compiler and knows of no heap**, and `std` exports its names
  again.

## What a source file holds

- **`hype fmt` refuses a file that is not UTF-8, writes `\n` for `\r\n`, and ends a file with one line end.** An empty file
  stays empty.
- **A byte order mark is `no token starts with this character`**, with nothing to see at the place. Go's
  [specification](https://go.dev/ref/spec#Source_code_representation) lets a compiler skip one, and
  [Rust](https://github.com/rust-lang/rust/blob/master/compiler/rustc_span/src/lib.rs) and
  [Zig](https://github.com/ziglang/zig/blob/0.14.1/lib/std/zig/tokenizer.zig) do.
- **Characters that turn the direction of text pass in comments and texts**, by which code
  [reads as other code](https://trojansource.codes/trojan-source.pdf). Rust
  [denies them](https://github.com/rust-lang/rust/blob/master/compiler/rustc_lint_defs/src/builtin.rs) by default.
- **So does a NUL in a comment, and a lone `\r` counts as white space.** Zig refuses control characters.
