# What a dependency may use

The program says in its manifest which package may use which effect, `Fs` or `Net`, beside `allow_unsafe`. What was tried and how others do it is
[measured](research/2026-12-24-what-a-dependency-may-use.md).

A signature tells its caller already. It does not tell the program: where `main` uses `Fs` and `Net`, a new version of a JSON library that sends what
it parses compiles with no word wherever its callers have `Net`, and no list shows that a package far down does. `allow_unsafe` says who may go around
the effects, and this says who may go through them.

## Decided one by one

- **`allow_effects` has a list of packages for each effect**, in the form of `allow_unsafe`, so it answers who may use the network. Refused: a line for
  each package, as [Cackle](https://github.com/cackle-rs/cackle/blob/main/CONFIG.md), by which effects are texts and who uses the network is found by
  reading every line; the dependency's entry, as [Blood](https://github.com/anomalyco/blood/blob/dev/docs/guide/packages.md), where a package further
  down has none and needs a list too. Cost: a package with three effects stands in three lists, and a name covers each effect of that name in the
  build, whichever package declares it.

  ```
  allow_unsafe = ["hype.std"]
  allow_effects = (
      Fs: ["mona.toml"],
      Net: ["mona.http", "mona.dns"]
  )
  ```
- **Every effect of another package is listed**, `Clock` and `Threads` too, so nothing has to say which are harmless. Of the 13 libraries here two
  would be. Refused: those alone that reach data, which takes a mark on an effect that its author sets. Cost: an HTTP client is listed for `Tasks`
  beside `Net`, and lists too long are not read.
- **A package in `allow_unsafe` is listed for its effects too**, so a new version that openly starts to use `Net` stops the build. Refused:
  `allow_unsafe` for all effects, by which the list for `Net` leaves out a package that says it uses it. Cost: the list promises nothing of such a
  package, as `unsafe` code goes around it.
- **It is built before the first release**, as after it each program with such a dependency stops compiling until that is listed.

## Decided by the language as it is

- **What counts is each use the checker finds in a package's code**: an operation, a call of a function or a `fn` that uses the effect, a function
  named as a value, and a call through a reference. All go through one function, `in_force`. Refused: the effects its functions declare, as Blood
  reads them, by which a closure written for another package's type [uses one with no `uses` in its
  package](research/2026-12-24-what-a-dependency-may-use.md#what-bounds-a-package-with-no-unsafe-code); what the program reaches, as Cackle, by which
  an edit of the program asks for a new grant and a library checked alone has no answer. Cost: a package is listed for a function nobody calls.
- **A use under a `with` counts too**, as a handle asks the implementation that made it. Cost: a package that computes with a fake of its own outside
  its tests is listed.
- **An effect a package declares itself does not count for it**, so `hype.std` stands in no list of effects.
- **A dependency's `test` does not count**, as nobody else runs it. What stands under `@when(test)` does, and so does code for another system or an
  option that is off, so the answer is the same on each machine and for each command.
- **No package says in its own manifest what it uses**, as it does with `unsafe`: the code says it, and a second place would have to be held to the
  first.
- **The rest is as `allow_unsafe` has it**: it is read in the file of what is built alone, the workspace's for a member; the members are not listed; a
  package reached through others is; one that is not listed is an error; and a grant holds for a package that is fetched only where a member, the
  workspace or a pin names its repository.
- **The error stands at the list and shows the first use**, and `hype add` grants nothing:

  ```
  package.hype:4:17: error: `mona.toml` uses `Fs`, which this file allows only to the packages it lists, as `Fs: ["mona.toml"]`
  mona.toml@v1.4.0/src/load.hype:12:5: note: it is used here
  ```
- **A grant is of the whole effect.** Refused: a folder or an address in the list, which the implementation would have to check as the program runs.
- **It is built in the compiler in Hype alone**, as the compiler's own packages are one workspace and list nothing.

## Mine, to be refused

- **A listed package that is in the build and does not use the effect is a warning**, as the grant waits for a version that does. `allow_unsafe` says
  nothing of one today.

## What it does not promise

- **`Fs` and `Processes` are each as good as everything**: who writes files can write a start-up script, or on Linux the program's own memory.
- **Nothing is said of what a package computes**: a wrong result, a loop with no end, or an address it hands to a package that may use `Net`.
- **An implementation that reaches the system is given out by no package**, which each with `unsafe` code answers for, as `std` does.

## Batches

1. `allow_effects` in the manifest and the workspace's file, with its errors.
2. The uses kept by the checker, the first of each package and effect, and held to the lists after the last body. The cases: each row of the table
   that ran, a package through another, a repository only others name, a `test`.
3. The warning, and the language server, which shows both.
4. `DESIGN.md`, the README, and the entry leaves the [release roadmap](release-roadmap.md).
