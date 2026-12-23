# Names for types, `unreachable()` and `not_implemented()`

Two small additions to the language, in both compilers. The facts are in
[`research/`](research/2026-12-23-aliases-and-unreachable.md).

## Why

- **`Id[…]` is written 2095 times in the compiler in Hype**, `Id[TyKind]` 514 of them, where the compiler in Rust says `TyId`.
  A named tuple, as `(name: Id[Str], local: Local)`, is written out in every signature that takes one.
- **A function of the library cannot say where it was called**, so neither `unreachable()` nor `not_implemented()` can be written
  in a program.

## Decisions

Those of the language are in [`DESIGN.md`](../DESIGN.md#names-for-types). Taken as the plan was carried out:

- **A private name for a type stands in nothing that is `pub`**, as a private type does. Refused: Rust's, whose alias is looked
  through, so a signature names what its reader cannot.
- **What is read elsewhere sees no name of the body that asks for it.** A signature that names a module's `N` was read with the
  `N` of the body that called it, in both compilers: found as names for types would meet it more often, and fixed here.

## Plan

Each batch is in both compilers, with its cases in `tests/` and its rules in `DESIGN.md`, and ends with the whole gate. The first
two change no grammar, formatter or editor: every type is read after `comptime NAME =` today.

3. **The names in the compiler in Hype**: `TyId`, `DefId`, `ExprId` and the rest, those of the compiler in Rust and in the same
   modules, by a script. `NodeId` and `TokenId` stay structs. The build is timed before and after.

With the last batch this file is deleted, and the roadmap's items with it.
