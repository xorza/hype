# More of a checked package is kept

A build [takes](../../compiler/hype/sema/AGENTS.md#the-bodies-of-a-dependency-that-is-right) the bodies of its dependencies from the program that checked them. What it still makes anew of them each time is the instances of functions that reflect, and the code of all. The
measurements are [here](../research/2026-12-26-compiler-cache.md#with-the-bodies-of-dependencies).

| ms, after an edit | `echo` | `server` | the compiler |
|---|---|---|---|
| Today | 151 | 487 | 1,895 |
| Also the code of dependencies, my estimate | 115 | 370 | 1,450 |

Nothing of it is seen by a person but the time.

## Decided

- **The code of a dependency's functions is named by the package's key, the function's path and its arguments, and comes after the bodies.** Where the arguments are of packages that are kept too, that says all its code is made of, with no form of it built or hashed, and the instance's `Mir` is not made either. What goes
  into a function of it is of those packages as well. Refused, as this cache's first plan had it: every function by a hash of its form, for which each is built first and hashed in each build, to save 20% of the compiler's build at the most, and 31% on four cores; machine code alone kept so, 6 and 11%.
- **How often a function is called must not change its code then**, for a function of a kept package: today one that is called once goes into its caller [whatever its size](../../compiler/hype/ir/AGENTS.md#inlining), which only the whole program says.
- **It is held as the cache is now**: a build with everything kept gives the bytes of one with nothing kept, for each program of the repository, for each case of `tests/cases/run/` and after each change of the harness's.

## Open

- **How is the last call into a function of a dependency treated?** The rule of one call has to end at the edge of what is kept, or the bytes would depend on what is.
  - **Counted within a package (my pick)**: a function that its own package alone names, and once, goes into its caller, and one that others can name goes by its size. The same with a cache and without. Cost: some programs get larger, which is measured on a copy first.
  - As now, and a function whose callers differ is a miss. Cost: the key needs the count of calls of each function it could take in, so the forms again.
- **Are bodies decoded by several threads?** The names in them become ids of one table, by one thread, as those of the files do. Reading them is 2% of the compiler's build with one, so not before that is most of what is left.

## The plan

Each step is measured by the table above, and one that does not pay is not taken further.

1. **The instances of functions that reflect**, by the function and its arguments, where all of these are of packages that are kept: 311 ms of the compiler's, 35 of `server`'s.
2. **The code of a dependency's functions**, after the open question on calls is answered.
3. **Tests that passed, by the code they reach**, once functions have keys: an edit would run those tests alone that reach it. To judge anew then: the tests of a package take 0.1 to 0.5 s of the 1 to 2 that a change of it takes, so today it is the build that one waits for.
