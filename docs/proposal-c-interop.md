# The rest of C

A struct passed by value, to a function of a library, of [one that C calls](DESIGN.md#unsafe-code), and back. Facts and sources are
[here](research/2026-12-24-c-musl-paths-case-bench.md#a-struct-passed-by-value). Not here, until a program needs it: a union, which by pointer is an
array of its size, and a library written in Hype that C loads.

## Decided

- **It is built.** Refused: once a library needs it, by which raylib and its like take a wrapper in C. Cost: a rule for each of the four targets.

## A struct by value

- **A struct with `@layout(c)` is a parameter and a result of an external function and of one that C calls**, by the rules of System V, Windows,
  AAPCS64 and macOS. Not past a `...`, until a program needs it.
- **Where each part goes is worked out once, in `codegen`**, as a list of registers and places on the stack that both directions read.
- **It is held to a C compiler**: structs made at random, passed to C and back on each target, their bytes compared. `cc` compiles them, as for the
  test of a library today, and on Windows, which has none, `rustc` does, with `#[repr(C)]` and `extern "C"`.

It is built in the compiler in Hype alone. The one in Rust parses it, and leaves out each file that has it, as it does one that names a library.
