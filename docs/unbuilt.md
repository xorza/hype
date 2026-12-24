# What is decided and not built

The reasons behind rules `DESIGN.md` already states, or gives as to come, for work with no proposal yet.
A proposal takes its section over and deletes it here. The facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md).

## Memory changed behind a shared reference, and layouts

It waits for closer research. What is known of it is [measured](research/2026-12-24-linking-layouts-two-compilers.md#layouts).

- **Memory changed behind a shared reference has a type the compiler knows, before the optimizer relies on a `&`.** Nothing tells
  it of such storage today: `Mutex` casts a pointer to an ordinary field. As Rust's
  [`UnsafeCell`](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html). All that references promise is worth
  [2%](research/2026-12-23-optimizing-backend.md#what-each-optimization-is-worth), so the
  [backend](../compiler/hype/ir/AGENTS.md) does without.
- **A tag hidden in a value the payload cannot take, and fields moved within a struct not marked `@layout(c)`**, change
  `size_of`, so both compilers change with them. The first makes an `Option[&T]` 8 bytes and not 16. To the compiler it is worth 0.9% of its time
  and 4% of its memory, and moved fields nothing and 1%. No program may rely on a layout, so either can come in any version.
- **To find out**: who may name the type, `core` alone or any package with `unsafe` code; and whether its rule has to come before the first release, as a
  package written without the rule may break by it. A tag is never hidden in such memory, as another thread may write there while it is read.

## Names with nothing behind them

- **Random numbers have no effect in the library**, which `DESIGN.md` lists among those that reach the system: what asks the
  system for some is private to the lookup of a name. It waits for a program that needs them.

## The network

- **TLS, HTTP, the options of a socket and a signal to wait for, as Ctrl-C, are not in `std`**, until a program needs one.

## Benches

- **A bench is `bench "name" fn(heap: Heap) { }`, as a test is written**, and `bench` in a condition is whether they are built.
  It waits for the first who needs one. Refused: a function under a marker, a second form for what a test already has.

## More targets

- **No target is planned past the four there are.** Refused: WebAssembly, where a raw pointer and `syscall` mean nothing.
- **A path of 260 characters or more fails on Windows** without a `\\?\` before it: an `IoError` until a program
  meets one.
- **A 32-bit target brings the target to `layout`**, which takes none today.
- **An executable at a random address waits for research.** None on Linux is, one that loads a library included, and C's code is what it
  would protect most. To find out: what it costs one that loads nothing, which would move its own data as it starts. The code needs no change.
