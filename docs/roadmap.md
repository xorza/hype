# Roadmap

What is not built, in the order it is recommended to be taken in. What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here. An item gets a proposal when it is next, which takes over what stands here, and it leaves this file when it lands.

## In order

The order is the user's choice:

- **The bugs of the [log](ISSUES.md) first**, and a new one before the next item is begun.
- **Then what makes the compiler and its programs quicker**, as all later work is built and tested with it.
- **Then what else breaks the programs and manifests there are**, so that as few as may be are written anew.

1. **Moves and borrows are checked on several threads**, the rest of the check on one, which [the architecture](../compiler/hype/ARCHITECTURE.md) refuses until it lands. The user's choice. They only read the program, so it takes no `unsafe`, and the check is [at most 1.36 times as fast](research/2026-12-28-check-on-threads.md), or 1.08 times where the walk over the instances still checks a body as it meets it, so that walk is to hand them on first. It gets a proposal. Refused: all of the check, at most 5.7 times as fast on 8 threads, where what is missed is wrong quietly.
2. **[Files embedded in a program](proposals/embed.md)**, which change the hash of a package that has them.
3. **[A `Date` is a day, and a `DateTime` a day and a clock time](proposals/time-zones.md)**, batch 1 there, by which `time.date()` becomes `time.in_utc()`.
4. **[`std` is optional](proposals/std-optional.md)**, which changes the manifest of nearly every package.
5. **[A `Result` is given by `return v` and `fail e`](proposals/returns.md)**, which changes nearly every function that returns one or an `Option`.
6. **[Arrays of several dimensions](proposals/arrays.md)**, and a grid whose sizes are known as the program runs.
7. **A command that makes a new package**, whose manifest a person writes by hand now.
8. **[Time zones](proposals/time-zones.md)**, from batch 2 on, so a program shows a person the hour of their own clock.
9. **A handle of the system is a type that must be closed, not a number.** The `unsafe` code of `library/` that asks the system holds files, sockets, pipes and Windows' handles as an `i32`, an `isize` or a `usize`, so nothing tells of one that a failure leaves open. A small `@must_close` type around the number makes that an error, as it is for a `File`. No leak is known, but not every function was read for one.
10. **[What the compiler knows by name](proposals/special-cases.md)**: what is left there to mend.
11. **[`gpu fn`](proposals/gpu-fn.md)**. Its batch 0, `test_assert`, needs none of the rest and may come at any time.
12. **[Files that a package names by address](proposals/package-files.md)**, and then **[SQLite](proposals/sqlite.md)**, the first to need them.
13. **[Unicode's rules for text](proposals/unicode-text.md)**, in a package `hype.unicode`: where a text may be cut, normal forms, and text from right to left. Fonts and text layout stand on it.

## Postponed

- **An earlier `hype` builds the next one too**, and what that builds is held to what the bootstrap leads to, byte for byte. It is a way that no C compiler has a part in, by [diverse double compiling](https://dwheeler.com/trusting-trust/). Until then the ways are the C compilers that CI has: TinyCC, GCC, Clang and Visual Studio's. It waits for a release: it needs an earlier `hype` that is kept, and the compiler's source could then use only what that one knows of the language.
- **Executables of `hype` to download**, which CI builds on each system.
- **Documentation made from a package**, in Markdown, of what it exports.
- **A guide for who starts**: how to install it, a first program, and what is unlike other languages, as effects, a `defer` and a value that must be closed.
- **VS Code starts `hype lsp`**, as Zed does.
- **LLDB shows an enum right, with no script.** By its source it may take the wrong tag where that is not the first field, not tried. By a form that gdb reads too, one of its own for a `dSYM`, a script that comes with `hype`, or a change of LLDB.
