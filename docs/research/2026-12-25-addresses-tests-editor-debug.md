# Random addresses, made values, simulated tasks, code actions and debug info

What was read and tried on 2026-12-25 for the items of the [roadmap](../roadmap.md) that had no proposal. The times are of a high-end x86-64 laptop
processor on Linux, and each trial was thrown away after it.

## An executable at a random address, on Linux

- A static executable that is position-independent has no loader: Linux puts it where it puts mapped files, ["loaders (i.e. static PIE: ET_DYN without
  PT_INTERP)"](https://github.com/torvalds/linux/blob/v6.12/fs/binfmt_elf.c), and it moves its own addresses as it starts. Zig's start code [does
  so](https://github.com/ziglang/zig/blob/0.14.1/lib/std/os/linux/pie.zig).
- Debian says of it ["There is some amount of performance loss, but only due to the -fPIE"](https://wiki.debian.org/Hardening), which is code that
  Hype already makes: it links to the same bytes at two bases but for the headers.
- RELR is a table of the places to move that takes [less than 3%](https://maskray.me/blog/2021-10-31-relative-relocations-and-relr) of the room of the
  older form.

The trial took executables of Hype, made them `ET_DYN`, and put start code before theirs that adds the base to each address and then makes them
read-only.

| | at a fixed address | at a random one |
| --- | --- | --- |
| least start of `hello` | 67.8 µs | 77.3 µs |
| least start of the compiler, `help` | 81.3 µs | 90.9 µs |
| page faults of `hello` | 7 | 10 |
| the compiler checks itself, median of 25, one core | 6.386 G cycles | 6.348 G cycles |
| bytes added to `hello`, to the compiler | | 192, 616 |

- The compiler has 970 addresses to move, 54 words of RELR, in 26 KB of data. 300 starts gave 300 addresses. It built itself 20 times to the same
  bytes, with all its threads.
- gdb stops at the right line in both. Not tried: aarch64, and an executable that loads a library.

## Tests by properties

- **Making a failure smaller.** QuickCheck shrinks by type, with a [`shrink`](https://github.com/BurntSushi/quickcheck) for each, which [breaks what
  the maker of a value promises](https://hypothesis.works/articles/integrated-shrinking/). Hypothesis records the choices that made the value and
  makes *them* smaller: ["You can shrink outputs by shrinking inputs"](https://hypothesis.works/articles/compositional-shrinking/). Proptest attaches
  it to the strategy, and is ["up to an order of magnitude slower"](https://proptest-rs.github.io/proptest/proptest/vs-quickcheck.html).
- **How many cases**: 100 in Hypothesis and [MoonBit](https://github.com/moonbitlang/quickcheck), which has a fixed seed of 37. Hypothesis's profile
  for CI is [`derandomize`](https://hypothesis.readthedocs.io/en/latest/reference/api.html).
- **Go's [fuzz tests](https://go.dev/doc/security/fuzz/)** take the values as parameters, `f.Fuzz(func(t *testing.T, s string) { })`. A plain `go
  test` runs only the ones that are kept in files.

The trial wrote a trait with a default by reflection, derived it for a struct with a list of texts and for an enum that holds itself, and made each
failure smaller by leaving out runs of the recorded numbers and lowering each. **The language needed no change.**

| rule that is wrong | first failure | made smaller to | tries |
| --- | --- | --- | --- |
| a list is the same backwards | 72 to 112 letters | `[1, 0]` | 1,534 to 2,728 |
| a list has fewer than 3 different numbers | the same | `[1, 2, 0]` or `[1, -1, 0]` | 4,951 to 6,212 |
| a number at a place picked in the list is below 1000 | 16 to 119 | `[1000] at 0` | 1,603 to 1,926 |
| no price below 0 with a tag past 2 bytes | 92 to 108 | `Order(id: 0, tags: [aé], price: -1)`, or up to 7 tags more | 8,473 to 14,711 |
| a sum with no `0` written as a divisor divides by none | 192 to 48,811 | `Divide(left: Number(0), right: Add(left: Number(0), right: Number(0)))` | 11,713 to 14,840 |

A try is a process, 0.35 to 3.2 ms with a file for the numbers. Each began with 4,000 numbers, most of which the case never asked for.

## Tasks in an order made by chance

- Go's [`testing/synctest`](https://pkg.go.dev/testing/synctest) has a clock from 2000-01-01 that goes on once every goroutine waits. A wait on the
  network does not count, and nothing decides the order. [Tokio's `pause`](https://docs.rs/tokio/latest/tokio/time/fn.pause.html) jumps to the next
  timer on one thread.
- [turmoil](https://github.com/tokio-rs/turmoil) has a network in memory with delays, cuts and a seed. [Shuttle](https://github.com/awslabs/shuttle)
  picks the next thread by chance and prints a schedule to run again.
- [FoundationDB](https://apple.github.io/foundationdb/testing.html) simulates a whole cluster in one thread, "tens of thousands of simulations every
  night".
- TigerBeetle [draws the odds of each choice](https://tigerbeetle.com/blog/2025-04-23-swarm-testing-data-structures/) by chance too, for each run.

The trial changed a copy of `std`: one worker, which takes one of the tasks that are ready by a seed, and a time that jumps to the first timer when
all wait. It took some 40 lines in `scheduler.hype`, `worker.hype` and `clock.hype`.

- Five tasks that each sleep an hour and then write their number: 2,000 seeds gave **all 120 orders**, 0.5 ms a run. One seed gave one order in 300
  runs of 300.
- The same program on the scheduler as it is, with a sleep of 50 ms: 165 of 200 runs gave the one order 1 2 3 4 5.

## What a language server offers

- `textDocument/codeAction` has the [kinds](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/) `quickfix`,
  `refactor.extract`, `refactor.inline`, `refactor.rewrite`, `source.organizeImports` and `source.fixAll`. There is none for a move, and no standard
  way to ask the person for a name.
- [gopls](https://go.dev/gopls/features/transformation) names what it takes out `newFunction` and `newVar`. Its inliner holds that "All effects must
  occur the same number of times, and in the same order", and writes a `var` where it cannot tell. "Extract and Inline are prone to losing comments."
- [Gleam](https://gleam.run/documentation/language-server-reference) lists 38 actions,
  [rust-analyzer](https://rust-analyzer.github.io/book/assists.html) far more.

## Locals and types in the debug info

**What a debugger prints.** gdb 18.1 over one program from rustc, with only the number of its language changed:

| value | Rust's number | C11's, C99's, Roc's, or one that nobody has |
| --- | --- | --- |
| a struct | `t::Vec2 {x: 1, y: 2.5}` | `{x = 1, y = 2.5}` |
| an enum | `t::Shape::Rect{w: 3, h: 4}` | `{2, Rect = {w = 3, h = 4}}` |
| an `Option` | `core::option::Option<&i64>::Some(0x7ffd…)` | `{140737488343744, Some = {__0 = 0x7ffd…}}` |
| a text | `"héllo"` | `{data_ptr = 0x402038 "héllo", length = 6}` |
| a slice | `&[i32] [1, 2, 3]` | `{data_ptr = 0x402040, length = 3}` |
| a letter | `233 'é'` | `233 '\351'` |

LLDB [reads the variants of an enum](https://github.com/llvm/llvm-project/blob/main/lldb/source/Plugins/SymbolFile/DWARF/DWARFASTParserClang.cpp) only
where the language is Rust. A language asks the [DWARF committee](https://dwarfstd.org/languages.html) for a number.

**How large it is.** The compiler in Rust, by rustc, with the same 2.4 MB of code:

| | lines alone | variables and types too |
| --- | --- | --- |
| the executable | 17.6 MB | 48.5 MB |
| `.debug_info` | 5.2 MB | 12.6 MB |
| `.debug_str` | 3.9 MB | 10.0 MB |
| `.debug_loc`, where each variable is | none | 16.0 MB |

The compiler in Hype has 8.4 MB of code and 9.0 MB of debug info, all of it lines and calls.

The same compiler for `x86_64-linux` as it was built, on a high-end desktop processor of 24 cores:

| | lines and calls | the marks in `ir` too | variables and types too |
| --- | --- | --- | --- |
| the debug file | 10.8 MB | 10.9 MB | 25.0 MB |
| `.debug_info` | 4.4 MB | 4.4 MB | 12.5 MB |
| `.debug_rnglists`, the code of each call and block | 2.9 MB | 2.9 MB | 4.5 MB |
| `.debug_loclists`, where each variable is | none | none | 4.4 MB |
| a build | 2.38 s | 2.56 s | 3.05 s |

The code is the same byte for byte. It has 526,000 variables, 423,000 of them parameters and most in calls that were put in place. 401,000 have a place
somewhere, and by `llvm-dwarfdump --statistics` 62% of all the bytes of code in which a variable's name is known have one for it. The 95,000 blocks and
the 211,000 calls have one or two runs of code, but for 24,000. Of the blocks 21,600 have the code of what is around them, so leaving these out would
save 2% of the file.

The same for `x86_64-windows`, whose code differs by the ids alone:

| | lines and calls | variables and types too |
| --- | --- | --- |
| the PDB | 11.3 MB | 31.2 MB |
| the symbols and lines of the one module | 8.9 MB | 26.9 MB |
| the types | none | 1.4 MB |
| the rules for how an enum is shown | none | 0.4 MB |
| a build | 2.96 s | 3.13 s |

It has 521,000 locals of a place or of none, 66,000 that are a number and 27,600 blocks. Some 7 MB say where the locals are.

**What Windows' own engine makes of a PDB**, `dbgeng.dll` of version 10.0.26100, tried with programs of a few functions:

- Of two locals of one name in one scope it takes the first, also where that is gone and the second is there. Locals of a block are found before those around it.
- It finds none in a block that stands in a call that was put in place, and all that stand in the call itself.
- Of a parameter larger than a register whose parts are in registers it takes the first register for the address of the whole. The same local is shown right.
- A part of a structure that is in no register and no memory is "Unable to read memory", and the rule of an enum whose tag is so shows no variant.
- A rule for a type with a word of C++ in its name, as `hype::core::float::Kind`, is refused.
- Once it has shown an `i8` whose type is `T_INT1` or `T_CHAR`, a text's bytes are numbers to it, and `text` is `97` and not `"abc"`. With `T_RCHAR`, C's
  `char`, it is not so.
- `bp` stops at the first instruction of a function, before what makes its frame.

**What LLDB makes of the DWARF.** It has no plugin for Rust and names a number's type in C, `(long) sum = 2`. It shows all variants of an enum side by side, and
the tag of each [at the start of the enum](https://github.com/llvm/llvm-project/issues/233456), where it is not.

**In a file beside the executable.** Split by `objcopy` and `strip`, `examples/tour` goes from 59 KB to 24 KB, and the compiler from 18.2 MB to 9.0 MB
with a file of 9.2 MB. gdb and `perf` find the file by themselves and show what they did before. Without it they show addresses.

- gdb looks for the name that [`.gnu_debuglink`](https://sourceware.org/gdb/current/onlinedocs/gdb.html/Separate-Debug-Files.html) gives beside the
  executable, and compares a checksum. By a build id it looks in the system's folders alone.
- LLDB follows the same link [once the executable has an
  id](https://github.com/llvm/llvm-project/blob/main/lldb/source/Plugins/SymbolVendor/ELF/SymbolVendorELF.cpp), and on macOS takes a [`.dSYM` beside
  the executable](https://github.com/llvm/llvm-project/blob/main/lldb/source/Plugins/SymbolLocator/DebugSymbols/SymbolLocatorDebugSymbols.cpp).
- Microsoft's PDB is [beside the executable](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/debugging-with-symbols) and matched by a GUID.
- Go puts it [inside, compressed](https://go.dev/doc/gdb), and Cargo [by the system](https://doc.rust-lang.org/cargo/reference/profiles.html).

**A value that is gone.** LLVM asks its passes to [end a variable's place](https://llvm.org/docs/HowToUpdateDebugInfo.html) rather than show a wrong
value.
