# Roadmap

What is not built, in the order it is recommended to be taken in. What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## In order

The bugs of the [log](ISSUES.md) come before all of this list, and a new one before the next item is begun. Then comes what makes the compiler quicker, and its programs, as all later work is built and tested with it: the time of an edit, a build and a test is what the work waits for. Then comes what breaks the programs and manifests there are, so that as few as may be are written anew. The order is the user's choice.
Refused: what breaks first, by which each of those steps is built at today's pace. Cost: their code is written in today's syntax and rewritten with the rest.

1. **Slots that are never of use at once share their memory**, which [`codegen`](../compiler/hype/codegen/AGENTS.md) refuses until it lands. The user's choice. It is built in the stash "Slots that share memory", on `5b036916`, and needs a small port.
   Measured with that port on the compiler of 2026-12-29, on an x86-64 laptop: a check of the compiler takes 1.2% fewer cycles with 13% fewer misses of the first data cache, and the executable is 0.9% smaller; a build takes 1.5% more processor time, 2% more memory and some 4% more
   wall time. The test "what a function reads of its memory is what it wrote there" fails in the port, and is to be explained first. Refused: memory of its own for each slot, which builds faster.
2. **Functions that are the same machine code are written once**, which `codegen` refuses until it lands. The user's choice. 1,597 of the 5,449 functions of the compiler could go, 188 KB or 2.8% of its code, most of them `Vec.grow`, `sort.merge` and `Map.insert` of types of one shape.
   gold has it as [`--icf`](https://research.google/pubs/safe-icf-pointer-safe-and-unwinding-aware-identical-code-folding-in-gold/). Cost: a frame of `Vec.grow<A>` may be shown as `Vec.grow<B>`, with its variables as that one's.
3. **Moves and borrows are checked on several threads**, the rest of the check on one, which [the architecture](../compiler/hype/ARCHITECTURE.md) refuses until it lands. The user's choice. They only read the program, so it takes no `unsafe`, and the check is [at most 1.36 times as fast](research/2026-12-28-check-on-threads.md), or
   1.08 times where the walk over the instances still checks a body as it meets it, so that walk is to hand them on first. It gets a proposal. Refused: all of the check, at most 5.7 times as fast on 8 threads, where what is missed is wrong quietly.
4. **[The language and its tools are simplified](proposals/simplify.md)**, all of which is decided. It breaks most programs there are, and its first batch makes the gate quicker.
6. **[Files embedded in a program](proposals/embed.md)**, which change the hash of a package that has them.
7. **[A `Date` is a day, and a `DateTime` a day and a clock time](proposals/time-zones.md)**, batch 1 there, by which `time.date()` becomes `time.in_utc()`.
8. **A command that makes a new package**, whose manifest a person writes by hand now.
9. **An earlier `hype` builds the next one too**, and what that builds is held to what the bootstrap leads to, byte for byte. It is a way that no C compiler
   has a part in, by [diverse double compiling](https://dwheeler.com/trusting-trust/). Until then the ways are the C compilers that CI has: TinyCC, GCC, Clang and Visual Studio's.
10. **[Time zones](proposals/time-zones.md)**, from batch 2 on, so a program shows a person the hour of their own clock.
11. **A handle of the system is a type that must be closed, not a number.** The `unsafe` code of `library/` that asks the system holds files, sockets, pipes and Windows' handles as an `i32`, an `isize` or a `usize`, so
   nothing tells of one that a failure leaves open. A small `@must_close` type around the number makes that an error, as it is for a `File`. No leak is known, but not every function was read for one.
12. **[What the compiler knows by name](proposals/special-cases.md)**: what is left there to mend.
13. **[`gpu fn`](proposals/gpu-fn.md)**. Its batch 0, `test_assert`, needs none of the rest and may come at any time.
14. **[Files that a package names by address](proposals/package-files.md)**, and then **[SQLite](proposals/sqlite.md)**, the first to need them.
15. **[Unicode's rules for text](proposals/unicode-text.md)**, in a package `hype.unicode`: where a text may be cut, normal forms, and text from right to left. Fonts and text layout stand on it.

## Declined

- **Which values that need each other are told is not held the same in both compilers where several circles share a wrong type.** 4 of 60,000 random programs made of such circles still differ, each refused by both, with a circle that is there. What a computation reaches through a type that
  another found wrong is not known any more, so a full answer needs a graph of what every value and type asked for, kept by both compilers through every check, for programs that nobody writes.
- **The code of a dependency's functions is made in each build, and not kept as its bodies are.** The rule by which one function goes into another looks at the whole program: held to a package it makes programs [up to 64% larger](research/2026-12-26-compiler-cache.md#what-the-code-of-dependencies-would-save). To keep the rule, an entry has what each function calls before
  anything goes into it, and code is taken only where every such choice is the same as in the build that left it. That needs a written form of all there is after the `Mir`, the form, the machine code and what a debugger reads, and one thing left out gives a wrong program and no error. It would save 0.05 to 0.3 s of a build that takes 0.15 to 0.5, and little for an
  edit of the compiler itself. Taken up again where a program's build after an edit waits for code by seconds. The tests that an edit does not reach are found by the same keys, and so wait with it.
