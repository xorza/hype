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

Both compilers build a program without `std` today, but only by that workspace. One that may panic, as by an overflow, or that asks its `Heap` for memory fails with an error that names no place: ``an executable's `panic_text` calls a function of the standard library``.

## Decisions

- **Whether `std` is read and whether the program holds it are two questions.** Every command checks the tests of the packages it is given, and a test needs `std`: what runs it, and often what it names. So `std` is read where a package of the build has the entry or a package being checked has a test or a bench. A program holds it where a package of the build has the entry, and that of `hype test` and `hype bench` always.
  - Refused: the entry for whoever has a test, by which nearly no library is without `std`.
  - Cost: the check of a package without the entry takes the time of `std` where it has tests.
- **A `use` of `std` is held to the entry by what reads it**, as the warning for a `use` that nothing reads is. In a dependency, whose tests nobody checks, one that only tests read is looked up nowhere.
- **`Compiler` is one more place an entry comes from**, beside `Path`, `Workspace` and a repository, and `std` has no other.
  - A member of a workspace that lists a `std` of its own writes `std: Compiler` too, and gets that one. This is the one name for which a member need not write `Workspace`: a package fetched from that repository would else ask for the repository's `std`, and not for the compiler's.
  - A workspace's own `dependencies` do not take it, as `Workspace` is no shorter to write.
- **What the compilers do for `std` by its name in `set_options` goes**, as it is among the dependencies.
- **A panic with no `@lang(runtime_panic)` is the processor's trap**, `ud2` and `brk`, and neither its text nor what writes it is in the program. The interpreter tells of it as of any.
- **`hype add` and `hype update` leave the entry as it is**, and `hype add` of a package named `hype.std` says which line to write. The error for a dependency named `core` or `std` says that `core` takes no entry and `std` takes `Compiler`.

## The plan

1. **`hex`, `base64`, `percent`, `lossy` and `text_error` move from `std` to `core`**, as they ask the system for nothing. A commit of its own, with no change in what they do. The benches of `base64` go to `std/src/bench/`, where those of the containers of `core` are.
2. **Both compilers take the entry**, and `std` is still there without it. A panic in a program that does not hold `std` traps, and `main` is held to what is there. Tests: a program without `std` that ends with a status, one that panics, one that overflows, one with an effect of its own; a `Heap`, an `async fn`, an error and a `Result` in `main`, each an error at `main`; `Compiler` for another name, and another place for `std`.
3. **Every manifest that needs it gets the entry**: those of the repository, of the cases and of what the harness writes, each whose code names `std` or whose `main` needs it. A commit of its own.
4. **A `use` of `std` with no entry is an error**, that shows the entry, and so is a `main` that needs `std`. The program holds `std` by the entries alone. The editor offers to add one. Tests: a `use` in a package without the entry, whose dependency has it; a test, a bench and an `@when(test)` item that need none, in the package and in a dependency; a `std` of the workspace in the compiler's place.
5. **The size of `fn main() {}` without `std` is held by a test.** The root's `AGENTS.md` and the notes of `core` and `std` say what every program has, and this file is deleted.
