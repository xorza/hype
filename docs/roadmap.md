# Roadmap

What is not built, in the order it is recommended to be taken in, then what waits and for what. What is decided of an item is in
[`DESIGN.md`](DESIGN.md) or here; the facts and sources are in [`research/`](research/2026-12-21-compiler-architecture.md). An item gets a
proposal when it is next, which takes over what stands here, and it leaves this file when it lands.

## In order

1. **What an ordinary program asks of the library, and does not find**, before others build on it: functions of numbers, what an `Iterator` does, a set, a
   queue of two ends and a map in order, the time of day, a file's size and random numbers. By its [proposal](proposal-library.md).
2. **A tag hidden in a value the payload cannot take, and fields the compiler orders**, by its [proposal](proposal-layouts.md). That a raw pointer is never
   null comes with it, before the first release, as unsafe code relies on it.
3. **What a dependency may use**, `Fs` or `Net`, stated in the manifest beside `allow_unsafe`, by its [proposal](proposal-dependency-effects.md). Before the
   first release, as it stops a program from compiling until its list is written.
4. **A `with` answers only for what is made under it**, so a function that uses its caller's file says so, by its [proposal](proposal-handles.md).
   Before the first release, as it refuses programs that are taken today.
5. **The first release**, the tag `v0.1.0` by which a program elsewhere takes the library, with a rule for a version before
   `1.0.0` that breaks, and executables of `hype` to download, which CI builds on each system.
6. **VS Code starts `hype lsp`**, as Zed does, by the `hype` that a release has.
7. **A guide for who starts**: how to install it, a first program, and what is unlike other languages, as effects, a `defer` and a value
   that must be closed. There are `DESIGN.md`, which gives reasons, and two examples. With it a command that makes a new package, whose
   manifest a person writes by hand now, the line that allows `std` its `unsafe` code among it.
8. **Documentation made from a package**, in Markdown, of what it exports.
9. **The language server offers to write what is missing**, as the `use` of a name or an arm for each variant left out, **and finds a name
   in the whole workspace**.
10. **Parameters, locals and their types in the debug info.**
11. **Tests by properties**: a rule held to many made values, and a failing one made smaller. The values are made by reflection, as `Show`
   is derived.
12. **A scheduler of tasks that runs by a seed**, with a clock that is not real, so a test repeats an order exactly. `Tasks` and `Clock` are
   effects, so a test gives its own.

## Waits for closer research

### An executable at a random address, on Linux

- **None there is, one that loads a library included**, and C's code is what it would protect most. To find out: what it costs one that
  loads nothing, which would move its own data as it starts. The code needs no change.

## Waits for a program that needs it

- **TLS, HTTP, the options of a socket and a signal to wait for, as Ctrl-C**, in `std`.
- **A bench, `bench "name" fn(heap: Heap) { }`, as a test is written**, and `bench` in a condition is whether they are built.
  Refused: a function under a marker, a second form for what a test already has.
- **A path of 260 characters or more on Windows**, which fails without a `\\?\` before it, by an `IoError`.
- **A program for Linux with musl's C library**, and of C on any system a function of Hype that it calls back, a struct passed by value and
  a library's data, none of which [there is](DESIGN.md#unsafe-code).
- **Upper and lower case of all of Unicode**, which takes [tables](../library/AGENTS.md): a `char` has them for ASCII alone.

## Not planned

- **A target past the four there are.** Refused: WebAssembly, where a raw pointer and `syscall` mean nothing. A 32-bit one would bring the
  target to `layout`, which takes none today.
