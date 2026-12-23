# Names for types, `unreachable()` and `not_implemented()`

Two small additions to the language, in both compilers. The facts are in
[`research/`](research/2026-12-23-aliases-and-unreachable.md).

## Why

- **`Id[…]` is written 2095 times in the compiler in Hype**, `Id[TyKind]` 514 of them, where the compiler in Rust says `TyId`.
  A named tuple, as `(name: Id[Str], local: Local)`, is written out in every signature that takes one.
- **A function of the library cannot say where it was called**, so neither `unreachable()` nor `not_implemented()` can be written
  in a program.

## Decisions: names for types

- **`comptime TyId = Id[TyKind]` in a module names a type.** `DESIGN.md` has a `comptime` binding name `f.type` so, and Zig writes
  every type's name so. Refused: `type TyId = …`, as Rust and Go, a second way to name what is known at compile time, and a word
  that says "associated type" in a trait and in its impl.
- **It is the same type, not a new one**, as in Rust, Kotlin and Go's `=`: a `TyId` is taken wherever an `Id[TyKind]` is. A type
  told from another is a struct of one field. Cost: a name keeps nothing apart that the type does not.
- **Which binding is a type is told by names alone, before anything is computed**: what is written is a type where the first name
  in it is one, under any `&`, `*`, `[ ]`, `( )`, `fn` and `dyn`. `&LIMIT` is a value and `&Player` a type. One that states a
  type, `comptime X: i32 = …`, is a value, and so is `()`. Refused: a type as a value that runs compute, as Zig's, by which a
  struct could not be read before the program is run.
- **It stands wherever the type would**, in a signature, a field, a generic argument and an `impl`, and it is imported, made `pub`
  and marked `@deprecated` as any binding.
- **A value is made by it, `PlayerId(index: 1)`, and taken apart by it**, and it stands before a dot, `PlayerId.first()`,
  `Tile.Wall`: with the arguments it holds, as `Self` does. Refused: as Rust, whose alias makes no value of a tuple struct, one
  name in two halves.
- **No parameters**, `comptime Table[T] = Map[Id[T], T]`, until a program needs one. Rust, Kotlin and Go have them.
- **In a module alone.** In a body a name of a type stands for one as `T` does, known by its traits and what reflection reads, so
  `F(x: 1)` is refused there. A type written out in a body is an error that says where its name goes. Kotlin has none in a
  body either. Refused: both there, by which one spelling gives two kinds of name.
- **An error says the type, `Id[TyKind]`**, and not the name it was written by. Refused: the name, which has to be carried through
  every type that inference makes.
- **What it names is checked where it is declared, used or not**: a private type in a `pub` one, a trait or an effect, a generic
  type with an argument missing, one that needs itself.

## Decisions: `unreachable()` and `not_implemented()`

- **Both are intrinsics of `std.panic`, `fn() -> Never`**, that panic at the line that calls them with a fixed text, as a built-in
  check does: `reached unreachable code`, `not implemented`. So neither makes a `Fmt`, and at compile time each is an error.
  Refused: a marker that has any function report its caller, as Rust's `#[track_caller]`, a hidden argument for two functions.
- **Neither takes a text.** `panic("a field's node is its declaration")` says why, and stays the way to say it. `unreachable()` is
  for where the lines around it show why. Refused: a text that may be left out, which waits for whether a parameter may have a
  default.
- **`unreachable()` is checked in every build.** Refused: Zig's, which a fast build takes as never reached, so where one is
  wrong the program does anything at all, in code without `unsafe`.
- **One name for code not written.** Refused: Rust's two, `todo!` and `unimplemented!`, which differ in what they promise; `todo`,
  which reads as a note.
- **Each call of `not_implemented()` in the package being built is a warning**,
  `` `not_implemented` is called: a run that comes here ends ``, by the rules of a deprecated use: none in a
  dependency, none for a `use`, and the command ends as it would. It is the second warning there is. Refused: an error in
  `hype build`, by which a half-written program cannot be tried.

## Plan

Each batch is in both compilers, with its cases in `tests/` and its rules in `DESIGN.md`, and ends with the whole gate. The first
two change no grammar, formatter or editor: every type is read after `comptime NAME =` today.

1. **`unreachable()` and `not_implemented()`.** Two intrinsics, two kinds of panic beside the one of a heap with no memory, so
   the interpreter and both back ends print them as they are. The warning goes through the list the deprecated uses are kept
   in, which then holds two kinds.
   - Cases: each at run time, in the interpreter and at compile time, with its line and the status 101; an arm of each type; the
     warning in the package, in a test, in a dependency and in a deprecated function.
   - The compiler and the library: `unreachable()` for each `panic` whose text says no more, as `panic("matched above")`.
2. **Names for types.** The type a binding names is read once, the first time it is asked for, in the module that declares it.
   Then each place that asks what a name stands for takes it: a written type, the callee of a value, the name before a dot,
   a pattern, an `impl`.
   - Cases: each form of a type; a name of a name; one through a `use`; a value, a pattern, a function and a variant by it; a
     struct that holds itself through one; each error above; a value that looks like one, `&LIMIT`.
3. **The names in the compiler in Hype**: `TyId`, `DefId`, `ExprId` and the rest, those of the compiler in Rust and in the same
   modules, by a script. `NodeId` and `TokenId` stay structs. The build is timed before and after.

With the last batch this file is deleted, and the roadmap's items with it.
