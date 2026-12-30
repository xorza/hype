# Simplify the language and its tools

What is left to do of an audit of 2026-12-29, in which every decision of the language and its tools was held to the code at `87c34493`, 354,000 lines in Hype. Every item is decided. [`DESIGN.md`](../DESIGN.md) states the rules of the language as they will be, with their reasons and what was refused. This file says what changes for them, and holds the decisions that are of the tools and the library.

It is carried out together with the reviews of the [C compiler](../reviews/bootstrap-c.md) and of the [library](../reviews/library.md), and the [order](#order) here is that of all three.

An item leaves this file when it lands. A missing number is of one that was refused or is done. Counts are by search, so near and not exact.

## Large

2. **What allocates takes any allocator, `<A: Alloc>(alloc: A)`**, in each `export fn` of the library, and a type that holds memory has `A: Alloc = Heap` last. Some 1,000 signatures of `library/` change, and the types they fill.
   - What is shared between threads asks `A: Alloc + Send + Sync`.
   - An operation of an effect has no type parameters, so it keeps `Heap`, or fills a buffer of its caller's where it can.
   - The other proposals here were written before and name `Heap`. Each takes the rule when its turn comes.

## Less in the language

15. **Every operation of an effect takes `self: &Self`.** One of 19 effects has another, `Desktop`. Some 430 lines of checks go from both compilers, and 32 of 84 of their cases are written again.
   - **`Desktop.connect` panics in all but the task of `main` on the first thread**, on every system alike, as that is a mistake of the program and no failure of the system. The thread alone does not do: another task may be on it by chance and go on on another. `tasks/task.hype` knows which one stays.
19. **Reflection has one form of each thing.** `T.variants` of a struct and of a tuple holds one, so the 11 derived functions of the library lose their second body. `has_default` and `has` go, as `f.default` and `attr<X>()` are `Option`s.
   - `f.default` and `attr<X>()` give an `Option`, and `has_default` and `has` go with their errors; then `T.variants` of a struct and of a tuple holds one, whose pattern `v(a)` takes the whole value.
21. **What `hype.crypto` does with a private key runs in `even_timing` by itself.** The two writes of the bit are measured beside an Ed25519 signature on ARM before it lands. The package's README says that a cipher, a MAC and a hash go without.

## What a program meets first

24. **One call for the common case.** 12 helpers for files and 4 loops over a child were written by hand.
   - `Fs.read_text(alloc, path)`, `Fs.read_all(alloc, path)` and `Fs.write_all(path, bytes)`, as Go, Rust and Python have; `Out.print_error(value)`; `map.get_or_make(key, || made())`, which gives a `&mut V`.
   - `Command(…).output(alloc, bytes_max)?` runs a program to its end and gives how it ended, its output and its errors, as Rust's [`Command::output`](https://doc.rust-lang.org/std/process/struct.Command.html#method.output). One that writes more than `bytes_max` to either is stopped, which is an error of its own. `Child` stays for what serves beside.
26. **The library has one word for one thing.**
   - **`Stream` and `Listener` for TCP and Unix**, so `hype.tls` and `hype.http` work over both, as Go's [`net.Conn`](https://pkg.go.dev/net#Conn). `Stream.peer()` gives `Peer.Tcp(Address)` or `Peer.Unix`. What TCP alone has, as `keep_alive`, does nothing over the other, and its documentation says so. The enum `Listener` of `http`, which kept room for this, goes, and `terminal.Stream` is named `StandardStream`, as in Rust's [`termcolor`](https://docs.rs/termcolor/latest/termcolor/struct.StandardStream.html).
   - **`insert` of `Map` and `OrderedMap` gives nothing, and `replace` the old value**, as 237 of 382 calls drop it. `Set.insert` goes on to say whether the value is new, which 71 of 121 calls read.
   - **The call that ends a digest or an encoder is `finish`**, the most bytes that a call takes are `bytes_max`, limits are given by value, and a wait that is stopped or late is the one `WaitError`.

## Documents and decisions

32. **Decisions of `std` whose reason is an older bootstrap are judged again**, as it takes every file now and links any library: the compiler's own temporary folder by `TempFolder`; the reasons of `sleep` and `Screens` rewritten, whose other reasons hold.
33. **The functions of the library leave `DESIGN.md`** for the notes of `core` and `std`, as each section is next changed.

## Decisions

- **`x.field<name>()` is the language's before what the type has of the name.** A function that reflects is written for types it does not know, and a derive would break on a struct with a field named `field`. Refused: the type's own first, as `attr` has it, by which `@derive(Eq)` failed for two structs of the compiler.
- **A branch whose condition binds names and does not hold is not checked**, though every other branch is: nothing gives the names a value there. Refused: a stand-in value of the type, as there is none for every type, and what is computed of it would be wrong or an error. They hold in no member of a struct either, which is read once for all types, where `f.default is Some(_)` says all a member needs.
- **The type of a value parameter is written by the language's own name.** A program's name for a type is an error that says so, as it reads as a bound; it can be taken later with no program changed.

## Found

- **`hype` takes a refused constant for the variant of its name.** Of `enum Mode { On }` and `impl Mode { comptime On = 1_u8 }`, whose second is an error, `Array<u8, Mode.On>` is held to the constant, where the first declared of a name stands, as in the bootstrap.

## Order

This is the one order of three documents. C9 is batch 9 of the review of the [C compiler](../reviews/bootstrap-c.md#2-plan), L4 that of the [library](../reviews/library.md#2-plan), and a bare number an item of this file.

```
                                3 … 8 the language ─┬─> 9a the library: 2, L13, 24, 26, L14, L15, 21, 32
                                                  └─> 9b the insides of the C compiler: C9 … C17
```

Each batch changes both compilers, the shared cases, `hype fmt` and the grammars of `editors/` where it touches them, and leaves the gate green.

**A rule that refuses what was right before lands in one batch by three steps**, as the bootstrap has to build the compiler at each: the compilers take the new form, the code is written again, and the old form becomes an error.

7. **Compile time**: 19.
8. **Effects**: 15.
9. Two parts that share no source file:
   - **The library**: 2; L13; 24 and 26 with L14 and L15, whose new functions take an `A: Alloc` from the start; then 21 and the rest of 32.
   - **The insides of the C compiler**: C9 to C17, which keep what it does. They come this late as batches 3 to 8 delete some of what they move and split.
     - Cost: batches 3 to 8 are written into the C compiler as it is laid out today.

## Looked at, and to stay

- **`.await()`**: no rule needs it, but it alone shows where a task may stop.
- **Two commits of one package are compared by history.** That is one question to git, in `hype` alone, and without it each program whose packages name two commits of a third needs a pin.
- **The seven channels of one that serve as turns to read or write get no type**, as no path was found that keeps a turn, and a stopped task gives it back without a wait today.
- **Not taken, as each changes much for little**: `&self`, `Circle(f32)`, `==` refused for variants, a separate program for the hidden options.
