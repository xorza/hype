# The checked form of a package is kept

The compiler [keeps](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) that a dependency is right, and not what it found: every body of it that a program reaches is checked again in each build. That is a third of a build after an edit, and the largest part that a cache can still take. The
measurements are [here](../research/2026-12-26-compiler-cache.md#what-is-left-of-a-build-after-an-edit).

| ms, after an edit | `echo` | `server` | the compiler |
|---|---|---|---|
| Today | 182 | 714 | 2,663 |
| The bodies read in place of a check, my estimate | 130 | 470 | 2,050 |
| Also what was optimized and written of dependencies, my estimate | 100 | 370 | 1,650 |

Nothing of it is seen by a person but the time.

## The shape

```text
package key -> the package's bodies, by their paths -> read as the program reaches them -> instances
            -> the code of its functions, by path and arguments -> taken as the program needs them -> link
```

- **An entry a package, beside its record that it is right**, written by the command that proves the package. It has each body as its generic `Mir`, or that it has none, reflects, or is of each instance; and each comptime value that a body names.
- **It begins with the list of its bodies**: the path of each, its place and its hash. Only the list and what is reached are read, as a program reaches a part of `std`.
- **The declarations are read from the source as now.** They are 7% of `echo`'s build, and everything else asks for them by id. Refused, until they are most of what is left: declarations in the entry, a second way to make each of the program's tables.

## Decided

- **A body names what is outside of it by path and arguments**, in one table an entry, and never by an id of the program that wrote it, as Clang's [modules](https://clang.llvm.org/docs/PCHInternals.html) and rustc's metadata do. Refused: a picture of the whole `Program`, quicker to read, which only projects with the same
  dependencies in the same order would share.
- **A path that two items share makes neither of them kept.** Whoever writes the entry finds that out, so it cannot be read wrong.
- **Only a package whose check is whole and tells nothing is kept**, by the rule its record has, so no body in it has an error to tell.
- **The code of a dependency's functions is named by the package's key, the function's path and its arguments, and comes after the bodies.** Where the arguments are of packages that are kept too, that says all its code is made of, with no form of it built or hashed, and the instance's `Mir` is not made either. What goes
  into a function of it is of those packages as well. Refused, as this cache's first plan had it: every function by a hash of its form, for which each is built first and hashed in each build, to save 20% of the compiler's build at the most, and 31% on four cores; machine code alone kept so, 6 and 11%.
- **How often a function is called must not change its code then**, for a function of a kept package: today one that is called once goes into its caller [whatever its size](../../compiler/hype/ir/AGENTS.md#inlining), which only the whole program says.
- **It is held as the cache is now**: a build with everything kept gives the bytes of one with nothing kept, for each program of the repository, for each case of `tests/cases/run/` and after each change of the harness's.

## Open

- **How is the last call into a function of a dependency treated?** The rule of one call has to end at the edge of what is kept, or the bytes would depend on what is.
  - **Counted within a package (my pick)**: a function that its own package alone names, and once, goes into its caller, and one that others can name goes by its size. The same with a cache and without. Cost: some programs get larger, which is measured on a copy first.
  - As now, and a function whose callers differ is a miss. Cost: the key needs the count of calls of each function it could take in, so the forms again.
- **Are bodies decoded by several threads?** The names in them become ids of one table, by one thread, as those of the files do. To measure once one thread does it.

## The plan

Each step is measured by the table above, and one that does not pay is not taken further.

1. **The entry of a package**: its bodies and their names written as the package is proved, read as they are reached. First for `std` alone, to see what the names cost.
2. **Comptime values** that a body names, where the profile still has them.
3. **The code of a dependency's functions**, after the open question on calls is answered.
4. **Tests that passed, by the code they reach**, once functions have keys: an edit would run those tests alone that reach it. To judge anew then: the tests of a package take 0.1 to 0.5 s of the 1 to 2 that a change of it takes, so today it is the build that one waits for.
