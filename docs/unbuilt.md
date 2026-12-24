# What is decided and not built

The reasons behind rules `DESIGN.md` already states, or gives as to come, for work with no proposal yet.
A proposal takes its section over and deletes it here. The facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md).

## The compiler in Rust, cut down

`DESIGN.md` says what it is for. The sizes are [measured](research/2026-12-22-compiler-in-rust-sizes.md): more than half of it
is the check, the borrow check and comptime, which the compiler in Hype needs to be built, so what is saved is mostly
what is never written there.

- **Every target stays**, so each system builds the compiler from source. Refused: one target, by which every other system
  is first built for from a machine of that one.
- **The borrow check, the texts of the errors and `interpret` stay while it is the reference.** `interpret` is what a
  backend is tested against, and it checks `unsafe` code. Whether any of them goes after that is asked then.

## What the optimizer may learn

- **A tag hidden in a value the payload cannot take, and fields moved within a struct not marked `@layout(c)`**, change
  `size_of`, so both compilers change with them.
- **Memory changed behind a shared reference has a type the compiler knows, before the optimizer relies on a `&`.** Nothing tells
  it of such storage today: `Mutex` casts a pointer to an ordinary field. As Rust's
  [`UnsafeCell`](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html). All that references promise is worth
  [2%](research/2026-12-23-optimizing-backend.md#what-each-optimization-is-worth), so the
  [backend](../compiler/hype/ir/AGENTS.md) does without.

## Names with nothing behind them

- **Random numbers have no effect in the library**, which `DESIGN.md` lists among those that reach the system: what asks the
  system for some is private to the lookup of a name. It waits for a program that needs them.
- **`Type` is a name of the language that no value or function can use.** Reflection is done with `comptime for` and what a
  type is asked of, and what a function over `Type` would add is not known yet.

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
- **An external function on Linux waits for dynamic linking**, and one of a library other than the system's
  on macOS likewise. A position-independent executable comes with the first.
