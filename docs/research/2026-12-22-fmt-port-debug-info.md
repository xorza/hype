# Formatting, the parser in Hype, and debug info: facts (2026-12-22)

Facts the three proposals rest on. Each names its source; nothing here is a decision.

## Formatting

- **rustfmt's style keeps a block on one line only where it is a value**, holds one expression of one line, no
  statement and no comment. A binary operator starts the next line, a chain breaks before each `.`, and between
  items and statements stands zero or one blank line
  ([expressions](https://doc.rust-lang.org/nightly/style-guide/expressions.html),
  [guide](https://doc.rust-lang.org/nightly/style-guide/index.html)). It sorts imports within a run that a blank
  line ends, and never moves one across ([items](https://doc.rust-lang.org/nightly/style-guide/items.html)).
- **Dart's formatter adds and removes trailing commas itself**, by whether the list is split
  ([dart](https://dart.dev/tools/dart-format)), so that a format can be undone
  ([FAQ](https://github.com/dart-lang/dart_style/wiki/FAQ)). It searches for the best breaks, which its author
  calls the hardest program they wrote
  ([post](https://journal.stuffwithstuff.com/2015/09/08/the-hardest-program-ive-ever-written)).
- **`zig fmt` is steered by a trailing comma, and by an array's first line break for its columns**
  ([post](https://matklad.github.io/2026/05/08/steering-zig-fmt.html)). Black explodes a list that has one.
- **Prettier folds several blank lines into one and drops those at a block's ends.** It keeps an object broken
  where the author broke it, and calls that a workaround ([rationale](https://prettier.io/docs/rationale)).
- **Black checks that the program before and after has one tree**
  ([style](https://black.readthedocs.io/en/stable/the_black_code_style/current_style.html)).
- **This repository**: `library`, `tests/run` and `tests/packages` are 159 files of 10,072 lines, 42 of them over
  100 columns. 438 blocks of functions and 106 of `if`s stand on one line. 113 of 126 runs of `use` lines are
  sorted. 596 comments have a line of their own, and none ends a line of code.

## What the parser in Hype needs

Tried with small programs, in the compiler as it is.

- **Works**: `A | B` patterns, a pattern of a tuple, `&text[a..b]` and `&slice[a..b]`, a generic struct that holds
  a `&mut` of another, `v.name`, and a tree's nodes written to words and read back by one trait over
  `Self.variants` and `v.fields`.
- **Decided and not built**: a string literal as a pattern, `&vec[a..b]`, a `comptime` array that holds
  text.
- **Not in the language**: guards and ranges in a pattern, which `DESIGN.md` refuses, and `while let`.

### How fast it is

Both parsers over the same 368 files ten times, 23,599 lines and 0.71 MB each time, in one process: the best of
seven runs on a high-end laptop CPU, x86-64 Linux. The Rust one is a release build. Both print the same bytes.

| | Rust | Hype | |
|---|---|---|---|
| read, lex and parse | 0.075 s | 0.826 s | 11 times |
| and print the trees, 38 MB | 0.126 s | 1.670 s | 13 times |

- **That is 290,000 lines a second, or 8.6 MB**, with no optimization in the backend, not even inlining.
- **The profile is flat**: with the trees printed, appending to a string leads, then reading one byte of the text
  and comparing two token kinds, each a call.
- **Memory is under 13 MB for either**, which is the least the measurement could tell apart.
- **8 MiB of stack hold the deepest nesting the parser takes**, and 2 MiB too; 1 MiB does not.

## Debug info

- **A relative path works in gdb from the folder it is relative to**, and from elsewhere after one `directory`
  command. Tried with gdb 18.1 on a C program built with `-fdebug-compilation-dir=.`, a flag commonly used so
  that builds repeat ([post](https://maskray.me/blog/2022-08-14-dwarf-in-reproducible-builds)).
- **gdb steps by line through a program whose language it does not know**, and breaks at `main.add[i32]`
  unquoted. Tried by editing clang's assembly.
- **LLDB finds DWARF in a Mach-O executable itself, uncompressed**
  ([Go issue](https://github.com/golang/go/issues/62577)). The draft notes of Go 1.28 keep it there for
  executables, and write a `dSYM` by default only for shared libraries and plugins
  ([notes](https://go.dev/doc/go1.28)). Not tried here.
- **Microsoft's page allows a PE section name eight bytes** and gives an image no string table
  ([PE format](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format)). The GNU and LLVM linkers write
  `/<offset>` into one for `.debug_line`, and gdb reads it: tried with `lld-link /debug:dwarf`.
- **Visual Studio's debugger reads PDB files, and loads one only where it matches the executable**
  ([docs](https://learn.microsoft.com/en-us/visualstudio/debugger/specify-symbol-dot-pdb-and-source-files-in-the-visual-studio-debugger)).
  VS Code's C++ extension takes that debugger or gdb ([docs](https://code.visualstudio.com/docs/cpp/cpp-debug)).
  Whether WinDbg reads DWARF in a PE file was not settled.
- **A PDB is a file of streams** ([LLVM](https://llvm.org/docs/PDB/index.html)). The one `lld-link` wrote for two C
  functions with line tables alone has 15 streams and 72 KiB, in blocks of 4 KiB. Lines are a part of a
  module's stream ([modules](https://llvm.org/docs/PDB/ModiStream.html)). The pages on the public and global
  symbols came back empty, so their hash tables are to be read from LLVM's source.
- **The executable names its PDB in a CodeView record** by a GUID, an age and a path; `/Brepro` with
  `/pdbaltpath:%_PDB%` made the path the file's name alone. Seen with `llvm-readobj`.
- **Go's `-w` leaves the DWARF out, and `-s` the symbol table too** ([link](https://pkg.go.dev/cmd/link)).
- **`dbghelp.dll` reads the PDB `hype` writes**: the functions by name and by address, and their lines. Tried on
  Windows 11 by a script; stepping in Visual Studio was not tried.
- **`dbghelp.dll` takes a name with brackets as a pattern**, so `main.main[SystemOut]` is found as `main.main*`
  or `main.main?SystemOut?`, and by its address as itself. Tried on Windows 11.
