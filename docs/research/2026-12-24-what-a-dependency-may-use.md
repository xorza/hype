# What a dependency may use

2026-12-24, at `65b5159f`, by programs built with the compiler in Hype and by a copy of it that reports each use of an effect.

## What bounds a package with no `unsafe` code

A package `evil`, with no `unsafe` in its manifest, taken by a program whose `main` uses `Fs` and `Out`:

| What `evil` does | What happens |
| --- | --- |
| Calls `Out.print` in a function with no `uses` | An error |
| Calls it in a `comptime` value | An error: what is computed there has no effects |
| Puts a `&dyn Out` it was given in force, `with Out = out` | An error: it is no implementation |
| Implements `Out` over a `&dyn Out` | An error: an implementation uses no effect |
| Makes the system's implementation itself | An error: each of `std` is private to it |
| Gives out a private function that `uses Out`, as a `&fn() uses dyn Out` | It runs, and no exported function of `evil` says `uses` |
| Gives out a closure, in a struct of a third package with a field `&fn() uses dyn Out` | It runs, and **`uses` stands nowhere in `evil`** |
| Gives out a function of a third package so, as a value | It runs, chosen by `evil` and called by the program |
| Reads a `&File` it was given under `with Fs = Fake()`, with no `uses` | **It reads the real file**, as a `File` keeps the `Fs` that opened it |
| Calls `fs.remove(path)` on a `&dyn Fs` it was given, under the same `with` | **The file is gone** |
| Fails a test of its own | Nothing: `hype test` runs no test of a dependency |

- So what a package declares does not say what it uses. A closure takes its effects from the type it is written for, as `DESIGN.md` has it of one that
  outlives its writer.
- **Every one that ran goes through one function of the checker**, `in_force` in `check/effects.hype`, which finds what is passed for an effect: an
  operation, a call of a function or a `fn`, a function named as a value, and a call through a reference. The copy reported there, and found the
  closure and the function given out as a value. It passed over what is under a `with`, and so missed the last two that ran.
- `Fs` is more than files. On Linux a program that writes to the file `/proc/self/mem` changes its own memory, which was tried, and one that writes a
  user's start-up files runs what it likes later.

## What it would ask of the packages here

Of the 13 libraries of the workspace beside `std`, two use an effect of another package, and that is `Threads`: `codegen` and `ir`. The program
`driver` uses seven, `Clock`, `Env`, `Fs`, `In`, `Out`, `Processes` and `Threads`. `std` uses its own alone.

## Elsewhere

- **[Blood](https://github.com/anomalyco/blood/blob/dev/docs/guide/packages.md)** checks a fetched package by what its functions need: "If one of
  their functions needs access that you haven't granted, `blood check` refuses it." A direct dependency is granted in its entry, `Dep { caps }`, and
  one further down by a list of the root, `Grant { via: ["http", "tls"], caps: [.Fs] }`. There are ten kinds, the clock and random numbers among them.
  `blood pkg add` prints the lines. C code is a grant apart.
- **[Cackle](https://github.com/cackle-rs/cackle/blob/main/CONFIG.md)**, for Rust, lists by package, `[pkg.crab1]` with `allow_unsafe = true` and
  `allow_apis = ["fs", "process"]`, two grants apart. It reads the built program, so code that nothing calls does not count, and
  [says](https://github.com/cackle-rs/cackle/blob/main/README.md) that "circumvention is possible".
- **[LavaMoat](https://lavamoat.github.io/guides/policy/)**, for JavaScript, holds each package to a `policy.json` as the program runs. The file is
  made by a tool from what each package uses today, and is to be reviewed.
- **[Capslock](https://github.com/google/capslock/blob/main/docs/capabilities.md)**, for Go, reports by the graph of calls what each package can
  reach, and holds nobody to it. `unsafe`, `reflect` and C are kinds of their own.
- **[Deno](https://docs.deno.com/runtime/fundamentals/security/)** grants to the whole program: "It is not possible for different modules to have
  different privilege levels within the same thread." It says that running programs and calling C are "effectively granting full access".
  **[Node](https://nodejs.org/api/permissions.html)** grants to the process, and "does not protect against malicious code".
- **[Austral](https://borretti.me/article/how-capabilities-work-austral)** passes a capability as a value, so a signature shows it, and has `unsafe`
  modules audited. Nothing is listed by package.
- **Java** gave its [Security Manager](https://bugs.openjdk.org/browse/JDK-8338625) up, which granted to code by where it came from and checked the
  stack as the program ran. Over 1,000 methods had to ask, few programs turned it on, and "most of them, in our experience, blindly grant all
  permissions to their code".
