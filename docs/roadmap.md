# Roadmap

What is not built, in the order it is recommended to be taken in. What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here. An item gets a proposal when it is next, which takes over what stands here, and it leaves this file when it lands.

## In order

The order is the user's choice:

- **The bugs of the [log](ISSUES.md) first**, and a new one before the next item is begun.
- **Then what makes the compiler and its programs quicker**, as all later work is built and tested with it. What to try in the code that it generates has a [roadmap of its own](codegen-roadmap.md).
- **Then what else breaks the programs and manifests there are**, so that as few as may be are written anew.

1. **Moves and borrows are checked on several threads**, the rest of the check on one, which [the architecture](../compiler/hype/ARCHITECTURE.md) refuses until it lands. The user's choice. They only read the program, so it takes no `unsafe`, and the check is [at most 1.36 times as fast](research/2026-12-28-check-on-threads.md), or 1.08 times where the walk over the instances still checks a body as it meets it, so that walk is to hand them on first. It gets a proposal. Refused: all of the check, at most 5.7 times as fast on 8 threads, where what is missed is wrong quietly.
2. **[A `Date` is a day, and a `DateTime` a day and a clock time](proposals/time-zones.md)**, batch 1 there, by which `time.date()` becomes `time.in_utc()`.
3. **A command that makes a new package**, whose manifest a person writes by hand now.
4. **[Time zones](proposals/time-zones.md)**, from batch 2 on, so a program shows a person the hour of their own clock.
5. **[A handle of the system is a type that must be closed](proposals/system-handles.md)**, not a number, so the compiler tells of a file, a socket or a handle of Windows that a failure leaves open.
6. **[Files that a package names by address](proposals/package-files.md)**, and then **[SQLite](proposals/sqlite.md)**, the first to need them.
7. **[Unicode's rules for text](proposals/unicode-text.md)**, in a package `hype.unicode`: where a text may be cut, normal forms, and text from right to left. Fonts and text layout stand on it.

## Postponed

- **An earlier `hype` builds the next one too**, and what that builds is held to what the bootstrap leads to, byte for byte. It is a way that no C compiler has a part in, by [diverse double compiling](https://dwheeler.com/trusting-trust/). Until then the ways are the C compilers that CI has: TinyCC, GCC, Clang and Visual Studio's. It waits for a release: it needs an earlier `hype` that is kept, and the compiler's source could then use only what that one knows of the language.
- **Executables of `hype` to download**, which CI builds on each system.
- **Documentation made from a package**, in Markdown, of what it exports.
- **A guide for who starts**: how to install it, a first program, and what is unlike other languages, as effects, a `defer` and a value that must be closed.
- **VS Code starts `hype lsp`**, as Zed does.
- **LLDB shows an enum right, with no script.** By its source it may take the wrong tag where that is not the first field, not tried. By a form that gdb reads too, one of its own for a `dSYM`, a script that comes with `hype`, or a change of LLDB.
- **A build uses a profile of an earlier run**, to know which code is rare. It waits for [blocks in the order they run](codegen-roadmap.md#4-blocks-in-the-order-they-run), which take that from the language alone, and is asked again by what is left to gain. A profile takes [4.2%](research/2027-01-02-generated-code.md#what-each-technique-is-worth-to-clang) off the time of clang's code for the C compiler. The form to weigh is a file in the package that a build takes when it is there, as [Go's `default.pgo`](https://go.dev/doc/pgo): no option, and the same bytes for the same files. The file ages with the code, and the program has to count its own runs, as not every system lets one read the processor's record of jumps.
