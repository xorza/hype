# Roadmap

What is not built, in the order it is recommended to be taken in, then what waits and for what. What is decided of an item is in
[`DESIGN.md`](DESIGN.md) or here; the facts and sources are in [`research/`](research/2026-12-21-compiler-architecture.md). An item gets a
proposal when it is next, which takes over what stands here, and it leaves this file when it lands.

## In order

1. **What a later version could change only by breaking programs is settled first**, as it shapes the library: whether a parameter may
   have a [default value](DESIGN.md#not-decided-yet), and whether the rule for
   [memory changed behind a shared reference](#memory-changed-behind-a-shared-reference-and-layouts) has to be there from the first
   release.
2. **What an ordinary program asks of the library, and does not find**, before others build on it:
   - of numbers, `abs`, `pow`, `round`, and what goes by a table or a series, as `sin` and `ln`;
   - of a `Vec`, a value put in or taken out in the middle, and a search of a sorted one; of a `Str`, a part replaced;
   - of an `Iterator`, whether it is mapped, filtered, numbered, walked backwards or beside another, or a `for` does all of that;
   - a set, a queue of two ends and a map in order, each of which a program writes by itself now;
   - of `Fs`, a file's size and the time it was changed; of `Clock`, the time of day, where it has a time to measure from alone;
   - random numbers, an effect `DESIGN.md` lists among those that reach the system. What asks the system for some is private to the lookup
     of a name.
3. **The first release**, the tag `v0.1.0` by which a program elsewhere takes the library, with a rule for a version before
   `1.0.0` that breaks, and executables of `hype` to download, which CI builds on each system.
4. **VS Code starts `hype lsp`**, as Zed does, by the `hype` that a release has.
5. **A guide for who starts**: how to install it, a first program, and what is unlike other languages, as effects, a `defer` and a value
   that must be closed. There are `DESIGN.md`, which gives reasons, and two examples. With it a command that makes a new package, whose
   manifest a person writes by hand now, the line that allows `std` its `unsafe` code among it.
6. **Documentation made from a package**, in Markdown, of what it exports.
7. **The language server offers to write what is missing**, as the `use` of a name or an arm for each variant left out, **and finds a name
   in the whole workspace**.
8. **Parameters, locals and their types in the debug info.**

## Waits for closer research

### Memory changed behind a shared reference, and layouts

What is known of it is [measured](research/2026-12-24-linking-layouts-two-compilers.md#layouts).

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
