# link

Decisions of the debug info and of the libraries a program names, which this compiler alone writes. How an executable is written otherwise is
[`codegen`](../../rust/crates/codegen/AGENTS.md)'s.

- **The backend gives rows with no format in them**, an offset, a file, a line and a column, and `link`
  writes each format's debug info from them. Refused: DWARF from the backend, which would know the file
  formats.
- **A row stands where a step of the `Mir` begins, and the second of a function is where its body does**, so a
  breakpoint at the function finds the arguments in place. A jump has none and is of the step before it, or an
  `if` would seem to run again as each of its ways ends. What ends a block, its drops and the return, stands at
  its brace, as rustc has it.
- **What stands in the place of a call is told of as that call**: a row is of the innermost one, whose name, place and
  lines both formats have, so a debugger shows a frame for each and stops at the function wherever it is. Refused: its
  code as lines of the caller, where a panic's stack and a breakpoint would miss it. Cost: two fifths of the compiler's
  executable, which `--strip` leaves out.
- **The code of a call is a list of runs, in a section of lists**, as the ways that panic are written past the rest.
  Refused: a start and a length where it is one run, a second form to save a few bytes.
- **A function that is both called and put in the place of calls has two entries that do not name each other**, against
  the advice of [DWARF 5](https://dwarfstd.org/doc/DWARF5.pdf), 3.3.8.3. gdb, LLDB and LLVM read either alone.
- **A function starts its body no later than at the end of its first block**, or one whose first step is a loop would
  stop a debugger at each turn.
- **Debug info is DWARF 5 in the executable, on every system**, on macOS in a `__DWARF` segment that is not
  compressed, as [Go](https://github.com/golang/go/issues/62577) writes one. Refused: a `dSYM`, a second file.
- **The DWARF sections of a PE file have long names, through the string table**, as the GNU and LLVM linkers
  write them and gdb reads them. Microsoft's format has none in an executable; its loader reads no name.
- **A PE file with debug info has a PDB beside it too**, as Visual Studio reads nothing else and gdb reads the
  DWARF. Refused: DWARF alone, with no lines in the one; a PDB alone, with none in the other. Cost: a second
  writer, after LLVM's [description](https://llvm.org/docs/PDB/index.html) and, for the hashes, its source.
- **The executable names its PDB by the file's name alone, and the id they share is a hash of both**, so two
  machines build the same bytes and no folder is named. Refused: a random id or a time, as Microsoft's linker has.
- **A line of the PDB has no column**, as Clang [leaves it out](https://github.com/llvm/llvm-project/blob/main/clang/lib/Driver/ToolChains/Clang.cpp):
  Microsoft's debuggers ask for the end of a column too, which no row knows.
- **One unit for the program, and in it an entry a function.** Refused: a unit a module, which splits the generic
  functions of one module across the places they are used.
- **Every string of the DWARF stands where it is used.** Refused: the string sections, which share a text that is
  here never written twice but for the first file's name.

## The address of a program for Linux

- **Every executable is put at another address each time it starts**, a static one as much as one that loads a library, as Rust
  builds a [static one for musl](https://github.com/rust-lang/rust/blob/1.80.0/compiler/rustc_target/src/spec/targets/x86_64_unknown_linux_musl.rs).
  Refused: only those that load a library, by which a server with `unsafe` code of its own stays where everyone knows; an
  option. Cost: some [10 µs a start](../../../docs/research/2026-12-25-addresses-tests-editor-debug.md#an-executable-at-a-random-address-on-linux).
- **The program moves its own addresses, in both kinds**, by the first code that runs, as Zig's
  [start code](https://github.com/ziglang/zig/blob/0.14.1/lib/std/os/linux/pie.zig) does in a static one. Refused: the loader's
  relocations where there is a loader, a second way to the same data; a function of `std`, which could read an address that is
  not yet moved.
- **The places are a table of [RELR's form](https://maskray.me/blog/2021-10-31-relative-relocations-and-relr) that no loader is
  told of**, or it would move them once more. The code names the table by its distance, and it states its own address in the
  file, so where it lies says how far the program was moved. Refused: an address and a number for each place, 24 bytes and not 8
  or less; a search of the program's headers for what `link` knows.
- **The moved data is read-only in the file, and the start code makes it writable while it moves it**, by two calls of `mprotect`. It is
  out of `PT_GNU_RELRO`, which the loader makes read-only before the program's first code. Refused: a segment that is writable in
  the file, a call less, as musl gives [what is left of its pages](https://github.com/kraj/musl/blob/v1.2.5/ldso/dynlink.c#L614) to
  `malloc`. Its segment starts with a page of 4 KiB, the smallest there is, and on aarch64 the start code
  goes down to a page of the size the kernel tells. Refused: a start with a page of 64 KiB, which in a small file holds the
  headers, and then [Linux tells the loader](https://github.com/torvalds/linux/blob/v6.12/fs/binfmt_elf.c#L1178) of those.
- **One that loads a library has a `PT_PHDR`**, the only thing by which
  [glibc's](https://github.com/bminor/glibc/blob/glibc-2.41/elf/rtld.c#L1129) and
  [musl's](https://github.com/kraj/musl/blob/v1.2.5/ldso/dynlink.c#L1837) loaders learn how far it was moved, and `DF_1_PIE`, by
  which a tool tells it from a library.
- **A datum is aligned to 4 KiB at most**, as Linux before [6.11](https://github.com/torvalds/linux/blob/v6.11/fs/binfmt_elf.c)
  puts a static executable at any page. Nothing asks for more.

## Libraries

- **An ELF executable with an import is one that the C library's loader starts, glibc's or musl's, and any other is static**, so a program with none runs on every
  Linux.
- **The loader's tables stand among the headers, in the code's segment**, as they are only read. What the loader writes is a
  segment of its own up to a page of 64 KiB, the largest there is, which it makes read-only whole, as
  [`-z relro`](https://sourceware.org/binutils/docs/ld/Options.html) has it.
- **Every address is there before the program starts.** Refused: a function bound at its first call, by a table of jumps, as the
  code calls through the address itself.
- **For musl, a library in a folder that starts with `$ORIGIN` is named by its file, and the folder is in `DT_RUNPATH`**, as its
  loader [expands that word](https://github.com/kraj/musl/blob/v1.2.5/ldso/dynlink.c#L899) there alone. Refused: the same for glibc,
  whose loader takes the whole path as the name, and then loads that file and no other.
- **The libraries are searched in the order reached, `libpthread.so.0` and `libc.so.6` last**, as a C compiler names them last,
  so a library with its own `malloc` is asked before C's.
- **A Mach-O file loads 240 libraries at most**, as
  [the loader reads a larger number as one below zero](https://github.com/apple-oss-distributions/dyld/blob/main/include/mach-o/fixup-chains.h).
  Refused: the form of an import with 16 bits for it, a second one to keep.
