# Simplify the language and its tools

What is left to do of an audit of 2026-12-29, in which every decision of the language and its tools was held to the code at `87c34493`, 354,000 lines in Hype. Every item is decided. [`DESIGN.md`](../DESIGN.md) states the rules of the language as they will be, with their reasons and what was refused. This file says what changes for them, and holds the decisions that are of the tools and the library.

It is carried out together with the reviews of the [C compiler](../reviews/bootstrap-c.md) and of the [library](../reviews/library.md), and the [order](#order) here is that of all three.

An item leaves this file when it lands. A missing number is of one that was refused or is done. Counts are by search, so near and not exact.

## Less in the library

21. **What `hype.crypto` does with a private key runs in `even_timing` by itself.** The two writes of the bit are measured beside an Ed25519 signature on ARM before it lands. The package's README says that a cipher, a MAC and a hash go without.

## What a program meets first

## Documents and decisions

32. **Decisions of `std` whose reason is an older bootstrap are judged again**, as it takes every file now and links any library: the compiler's own temporary folder by `TempFolder`; the reasons of `sleep` and `Screens` rewritten, whose other reasons hold.
33. **The functions of the library leave `DESIGN.md`** for the notes of `core` and `std`, as each section is next changed.

## Changed

- **What allocates takes any allocator (2), but for three kinds of functions that stay on the `Heap`**, which the notes of the [library](../../library/AGENTS.md) name with their reasons: what hands its heap on to an operation or a `dyn`, what is read into a type of the program's by a derived trait, and what a connection of `tls` or `http` holds.

## Decisions

- **`x.field<name>()` is the language's before what the type has of the name.** A function that reflects is written for types it does not know, and a derive would break on a struct with a field named `field`. Refused: the type's own first, as `attr` has it, by which `@derive(Eq)` failed for two structs of the compiler.
- **A branch whose condition binds names and does not hold is not checked**, though every other branch is: nothing gives the names a value there. Refused: a stand-in value of the type, as there is none for every type, and what is computed of it would be wrong or an error. They hold in no member of a struct either, which is read once for all types, where `f.default is Some(_)` says all a member needs.
- **`&mut f.attr<X>()` is no error of its own**, as it gives a new `Option` and is no name of a constant. What a `comptime if` finds in it is one, and is not changed.
- **The type of a value parameter is written by the language's own name.** A program's name for a type is an error that says so, as it reads as a bound; it can be taken later with no program changed.

## Found

## Order

This is the one order of three documents. C9 is batch 9 of the review of the [C compiler](../reviews/bootstrap-c.md#2-plan), L4 that of the [library](../reviews/library.md#2-plan), and a bare number an item of this file.

Each batch changes both compilers, the shared cases, `hype fmt` and the grammars of `editors/` where it touches them, and leaves the gate green.

Two parts are left, 9a and 9b, which share no source file:

- **The library**: L15; then 21 and the rest of 32.
- **The insides of the C compiler**: C9 to C17, which keep what it does.

## Looked at, and to stay

- **`.await()`**: no rule needs it, but it alone shows where a task may stop.
- **Two commits of one package are compared by history.** That is one question to git, in `hype` alone, and without it each program whose packages name two commits of a third needs a pin.
- **The seven channels of one that serve as turns to read or write get no type**, as no path was found that keeps a turn, and a stopped task gives it back without a wait today.
- **Not taken, as each changes much for little**: `&self`, `Circle(f32)`, `==` refused for variants, a separate program for the hidden options.
