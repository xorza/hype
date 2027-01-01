# `std` is optional

A package that uses `std` names it, and every package has `core`:

```
Package(
    name: "mona.app",
    dependencies: (std: Compiler, json: Path("../json")),
)
```

The rules are in [`DESIGN.md`](../DESIGN.md#packages), "Every package has `core`, and `std` is optional" and "A program without `std` has what `core` has".

## Why

`std` is in every program, asked for or not. On x86-64 Linux `fn main() {}` is 40,312 bytes, and 1,784 where a workspace has a `core` of its own and no `std`. A check of it takes 0.06 s and 0.025 s. Nothing says of a library that it asks the system for nothing, so nobody can count on it for a kernel or a small device.

Both compilers build a program without `std` today, but only by that workspace. One that calls `panic` with a message, or that asks its `Heap` for memory, fails with an error that names no place: ``an executable's `panic_text` calls a function of the standard library``. One that overflows is told of, as the code for that is the compiler's own.

## Decisions

- **Whether `std` is read and whether the program holds it are two questions.** Every command checks the tests of the packages it is given, and a test needs `std`: what runs it, and often what it names. So `std` is read where a package of the build has the entry or a package being checked has a test or a bench. A program holds it where a package of the build has the entry, and that of `hype test` and `hype bench` always.
  - Refused: the entry for whoever has a test, by which nearly no library is without `std`.
  - Cost: the check of a package without the entry takes the time of `std` where it has tests.
- **A `use` of `std` is held to the entry by what reads it**, as the warning for a `use` that nothing reads is. In a dependency, whose tests nobody checks, one that only tests read is looked up nowhere.
- **`Compiler` is one more place an entry comes from**, beside `Path`, `Workspace` and a repository, and `std` has no other.
  - A member of a workspace that lists a `std` of its own writes `std: Compiler` too, and gets that one. This is the one name for which a member need not write `Workspace`: a package fetched from that repository would else ask for the repository's `std`, and not for the compiler's.
  - A workspace's own `dependencies` do not take it, as `Workspace` is no shorter to write.
- **`set_options` still takes `std` by its name**, with no entry of `dependencies` by it in a workspace, whose file has none for `std`. In a package it asks for the entry.
- **A panic with no `@lang(runtime_panic)` is written by what the backend has for a failed check**, which prints and ends with the status 101 without the library today. The start of the process and its end are the backend's too.
- **The entry is no `Dependency`**, as it has no place to find: a manifest has it beside them, so what goes over the dependencies meets nothing it cannot open.
- **`hype add` and `hype update` leave the entry as it is**, and `hype add` of a package named `hype.std` says which line to write. The error for a dependency named `core` or `std` says that `core` takes no entry and `std` takes `Compiler`.

## The plan

1. **Every manifest that needs it gets the entry**: those of the repository, of the cases and of what the harness writes, each whose code names `std` or whose `main` needs it. A commit of its own.
2. **A `use` of `std` with no entry is an error**, that shows the entry, and so is a `main` that needs `std`. The program holds `std` by the entries alone. The editor offers to add one. Tests: a program of `core` alone that ends with a status, one that overflows, one with an effect of its own, and each of a `Heap`, an `async fn` and an error in its `main`; a `use` in a package without the entry, whose dependency has it; a test, a bench and an `@when(test)` item that need none, in the package and in a dependency; a `std` of the workspace in the compiler's place.
3. **The size of `fn main() {}` without `std` is held by a test.** The root's `AGENTS.md` and the notes of `core` and `std` say what every program has, and this file is deleted.
