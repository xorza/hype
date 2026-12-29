# Simplify the language and its tools

What is left to do of an audit of 2026-12-29, in which every decision of the language and its tools was held to the code at `87c34493`, 354,000 lines in Hype. Every item is decided. [`DESIGN.md`](../DESIGN.md) states the rules of the language as they will be, with their reasons and what was refused. This file says what changes for them, and holds the decisions that are of the tools and the library.

It is carried out together with the reviews of the [C compiler](../reviews/bootstrap-c.md) and of the [library](../reviews/library.md), and the [order](#order) here is that of all three.

An item leaves this file when it lands. A missing number is of one that was refused or is done. Counts are by search, so near and not exact.

## Large

1. **`std` is in the compiler, as `core` is.** Today a program outside of this repository lists it at the commit its compiler was built from, and allows its `unsafe` code. 24 items of `std` are `@lang`, and 71 of its last 126 commits change the compiler too.
   - In the C compiler it is found as `core` is, by `graph_own`, and is a package of `ROLE_EMBEDDED`.
   - Goes: the sentences on `std` in the root's `AGENTS.md` and in `README.md`; `--proven` of the C compiler with `ROLE_PROVEN`, as the harness gives it for `std` alone.
   - Cost: 1.2 MB of text in each compiler, 224 KB packed; the smallest program, which has no `std` now, is checked in 55 ms after an edit and not in 23.
2. **What allocates takes any allocator, `<A: Alloc>(alloc: A)`**, in each `export fn` of the library, and a type that holds memory has `A: Alloc = Heap` last. Some 1,000 signatures of `library/` change, and the types they fill.
   - What is shared between threads asks `A: Alloc + Send + Sync`.
   - An operation of an effect has no type parameters, so it keeps `Heap`, or fills a buffer of its caller's where it can.
   - The other proposals here were written before and name `Heap`. Each takes the rule when its turn comes.
3. **A module names a set of effects, `effect Web = {Clock, Net, Random, Tasks}`.** 246 of 1,123 signatures and 76 of 561 calls name three effects or more.

## The language says one thing in one way

5. **A success value is wrapped by hand**, `Ok(x)`, `Some(x)`, `Ok(())`. By the ends of functions, some 2,100 change, 480 of them to `Ok(())`, and 830 are so today.
7. **The type of a name is known where it is declared**: `mut names: Vec<String> = Vec.new(heap)`. Some 510 lines change, against 830 that state it today. What "is asked again at the body's end" goes from `sema`, and its like from the C compiler.
   - Five mistakes that were tried need a type that a later line states, and end with it. All are of the C compiler, and the fourth of both. Each input becomes a case that is refused:
     - `mut o = None`, `if o is Some(s)`, and later `o = Some(Counted(…))`: a copy of what is not copyable, ended three times where two exist (`check/pattern.c:643`, `fallible.c:165`).
     - A value captured by `move` whose type comes later is never ended (`closure.c:321`).
     - `"${n}"` before the line that makes `n` a `u8` ends with "the compiler found `main` wrong and tells of nothing" (`format.c:202`).
     - Names that are given their types from the last to the first double a type with each, until the memory is gone (`inference.c`).
     - Such a type past its limit crashes the compiler (`inference.c:909`).
8. **`&Vec<T>` is taken where `&[T]` is stated, and `&String` where `&Str` is**, by `View` and `ViewMut` of `core`, the one name for it that the compiler knows. 3,200 of 5,400 `.as_str()` and `.as_slice()` go; the rest stand before a method, and stay.
9. **17 names of the library need no `use`.** 5,000 `use` lines go, 28%. Twelve of our own files declare a `Writer`, a `String`, a `Hash`, a `Set` or a `From`, which goes before the one of the list.
10. **`.Name` stands for a variant wherever the place states the enum**, at some 4,500 places. A statement does not start with it, as such a line continues the one before.
11. **`let .Trait(at) = parent else { return None }`.** 353 `match`es have one arm that only leaves.
12. **A place is given away only where `.move()` stands**, by a method too: `b.move().open()`. `p.end()` passes today, and becomes an error that shows `p.move().end()`. A `&mut` that a call gives may be left unused, so a builder needs no `.drop()`.
13. **A block of one expression has one spelling, and the other is an error that shows it.** Some 325 places change.

## Less in the language

15. **Every operation of an effect takes `self: &Self`.** One of 19 effects has another, `Desktop`. Some 430 lines of checks go from both compilers, and 32 of 84 of their cases are written again.
   - **`Desktop.connect` panics in all but the task of `main` on the first thread**, on every system alike, as that is a mistake of the program and no failure of the system. The thread alone does not do: another task may be on it by chance and go on on another. `tasks/task.hype` knows which one stays.
16. **`has_unsafe: true` is an error where the package has no `unsafe` code.** Such a package passes today.
17. **`set_options` takes the name `std`**, as by item 1 no `dependencies` has it.
19. **Reflection has one form of each thing.** `T.variants` of a struct and of a tuple holds one, so the 11 derived functions of the library lose their second body. `x.get<f>()`, `has_default` and `has` go.
20. **`<T, ROWS: usize>` takes no `comptime`, and `comptime _ = assert(…)` checks with no name.** 145 parameters lose the word, and some 30 invented names like `HELD` go.
21. **What `hype.crypto` does with a private key runs in `even_timing` by itself.** The two writes of the bit are measured beside an Ed25519 signature on ARM before it lands. The package's README says that a cipher, a MAC and a hash go without.

## What a program meets first

23. **An error for a missing name says which `use` brings it**, in both compilers: `` `use core.deque.Deque` brings it ``. It names each public item of that name in `core`, `std` and the packages of the manifest, three at most, and for a trait's method the trait. The language server has the same list for its fix.
24. **One call for the common case.** 12 helpers for files and 4 loops over a child were written by hand.
   - `Fs.read_text(alloc, path)`, `Fs.read_all(alloc, path)` and `Fs.write_all(path, bytes)`, as Go, Rust and Python have; `Out.print_error(value)`; `map.get_or_make(key, || made())`, which gives a `&mut V`.
   - `Command(…).output(alloc, bytes_max)?` runs a program to its end and gives how it ended, its output and its errors, as Rust's [`Command::output`](https://doc.rust-lang.org/std/process/struct.Command.html#method.output). One that writes more than `bytes_max` to either is stopped, which is an error of its own. `Child` stays for what serves beside.
25. **All the grants that are missing are one error, which gives the lines to paste.** `examples/server` outside of the workspace has 15 errors today. `hype add` and `update` show the same for what they wrote, and a person puts the lines in.
26. **The library has one word for one thing.**
   - **`Stream` and `Listener` for TCP and Unix**, so `hype.tls` and `hype.http` work over both, as Go's [`net.Conn`](https://pkg.go.dev/net#Conn). `Stream.peer()` gives `Peer.Tcp(Address)` or `Peer.Unix`. What TCP alone has, as `keep_alive`, does nothing over the other, and its documentation says so. The enum `Listener` of `http`, which kept room for this, goes, and `terminal.Stream` is named `StandardStream`, as in Rust's [`termcolor`](https://docs.rs/termcolor/latest/termcolor/struct.StandardStream.html).
   - **`insert` of `Map` and `OrderedMap` gives nothing, and `replace` the old value**, as 237 of 382 calls drop it. `Set.insert` goes on to say whether the value is new, which 71 of 121 calls read.
   - **The call that ends a digest or an encoder is `finish`**, the most bytes that a call takes are `bytes_max`, limits are given by value, and a wait that is stopped or late is the one `WaitError`.

## Documents and decisions

32. **Decisions of `std` whose reason is an older bootstrap are judged again**, as it takes every file now and links any library: `NtOpenFile` for a name in an open folder, the option that the entry itself calls Rust's and Go's; `RtlGetLastNtStatus` for why a file is refused; the compiler's own temporary folder by `TempFolder`; the reasons of `sleep` and `Screens` rewritten, whose other reasons hold. The first two come with batch 7 of the library's review, which rewrites the same functions.
33. **The functions of the library leave `DESIGN.md`** for the notes of `core` and `std`, as each section is next changed.

## Order

This is the one order of three documents. C4 is batch 4 of the review of the [C compiler](../reviews/bootstrap-c.md#2-plan), L4 that of the [library](../reviews/library.md#2-plan), and a bare number an item of this file.

```
2 what is wrong: ┬─> C4 … C8 ──┬─> 3 … 8 the language ─┬─> 9a the library: 2, L13, 24, 26, L14, L15, 21, 32
                 └─> L1 … L12 ─┘                       └─> 9b the insides of the C compiler: C9 … C17
```

Each batch changes both compilers, the shared cases, `hype fmt` and the grammars of `editors/` where it touches them, and leaves the gate green.

**A rule that refuses what was right before lands in one batch by three steps**, as the bootstrap has to build the compiler at each: the compilers take the new form, the code is written again, and the old form becomes an error.

2. **What is wrong today**: C4 to C8, L1 to L12, and [below](#wrong-today-whatever-is-decided).
   - The two reviews share no source file, only the harness and the cases, so they may go side by side.
   - C8 ends the C compiler's part: it holds each text of an error in C to a test, those of the next batches too. L12 has the examples of each README checked, so none keeps an old form.
3. **Packages**: 1, then 17, 16 and 25. They stand on the `Graph` and the `Role` of C7. L6 to L9 come before them, as each edit of `std` rebuilds the compilers from then on.
4. **Names**: 9, then 23, whose note leaves out the names of the list. In C both go into `read_path`: the list is `PATH_LANG`, and the note is told of a `PATH_UNDECLARED`.
5. **What a line shows**: 7, 5, 12, 13. Each only asks for more or for one spelling, and what a program does stays.
6. **What a line may leave out**: 8, 10, 11 and 3. 10 comes after 5, as an `Ok(.Red)` starts no statement with a dot.
7. **Compile time**: 20, then 19.
8. **Effects**: 15.
9. Two parts that share no source file:
   - **The library**: 2, as 7 and 9 have changed the lines it touches; L13; 24 and 26 with L14 and L15, whose new functions take an `A: Alloc` from the start; then 21 and the rest of 32.
   - **The insides of the C compiler**: C9 to C17, which keep what it does. They come this late as batches 3 to 8 delete some of what they move and split.
     - Cost: batches 3 to 8 are written into the C compiler as it is laid out today.

## Found

- The two compilers part on a few programs with one token changed, found by mutating the cases:
  - `err_patterns`: the place of `mut x`, a binding of an unknown field, a name bound on one side of `|`, what an assignment has on its left, and a moved value of a struct with a wrong field.
  - `err_variants`: `a.get<f()`. `err_matches`: `export enum Unit { }`, and a column in `[[1_u8], [2,] [3]]`.
  - `err_values_in_associated_types`: `comptime SIZE = size_of<P()`, where only Hype tells that `N` needs its own value.
  - A module named `src/main./` is nested too deep for the C compiler alone.

## Wrong today, whatever is decided

- `.hon` is "a value as it stands in Hype", and leaves the enum of a variant out, which Hype refuses until item 10 lands.

## Looked at, and to stay

- **`.await()`**: no rule needs it, but it alone shows where a task may stop.
- **Two commits of one package are compared by history.** That is one question to git, in `hype` alone, and without it each program whose packages name two commits of a third needs a pin.
- **The seven channels of one that serve as turns to read or write get no type**, as no path was found that keeps a turn, and a stopped task gives it back without a wait today.
- **Not taken, as each changes much for little**: `&self`, `Circle(f32)`, `==` refused for variants, patterns after `let` beyond item 11, a separate program for the hidden options.
