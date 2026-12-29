# link

Decisions of the files of the three systems, and of the debug info and the libraries a program names, which this compiler alone writes.

## The files

- **The linker writes ELF, Mach-O and PE itself, the signature too**, as Go's does. Refused: each system's
  own linker, which no other system has, so no other machine could build for it.
- **A Mach-O file declares macOS 12**, the first whose loader reads chained fixups, or a later one that a package of the program states. Refused: the newest SDK,
  a number to raise with each system; the older binding opcodes, a second way to bind.
- **A PE file whose data has no address has no relocation table**, and is moved as it is loaded all the same.
- **A program with windows is one of a console that Windows opens none for**, by a manifest among its resources, and not of the subsystem for
  windows, by which it would write nothing in a terminal.
- **The stack of a PE file is 8 MiB**, as the other systems', so recursion reaches as deep.

## The debug info

- **The backend gives rows with no format in them**, an offset, a file, a line and a column, and `link`
  writes each format's debug info from them. Refused: DWARF from the backend, which would know the file
  formats.
- **A row stands where a step of the `Mir` begins, and the second of a function is where its body does**, so a
  breakpoint at the function finds the arguments in place. A jump has none and is of the step before it, or an
  `if` would seem to run again as each of its ways ends. What ends a block, its drops and the return, stands at
  its brace, as rustc has it.
- **What stands in the place of a call is told of as that call**: a row is of the innermost one, whose name, place and
  lines both formats have, so a debugger shows a frame for each and stops at the function wherever it is. Refused: its
  code as lines of the caller, where a panic's stack and a breakpoint would miss it. Cost: some 7 MB
  of the 10 MB of the compiler's debug file.
- **Variables and types are shown as a debugger that knows Rust shows them**: the unit is said to be of that language, and what gdb knows by its name
  or its fields has these, a text `&str` and a slice `&[T]` with `data_ptr` and `length`, an enum a structure with a variant part. So an enum reads
  as its variant, a text as a text and a slice as a list, with no script. Refused: a number of its own, by which gdb shows an enum as
  `{2, Rect = {…}}` and LLDB leaves its variants out. Cost: a person asks in Rust's syntax.
- **A type has the name that the symbol of a function has it by**, `main.Point` and `hype.core/vec.Vec<i64, hype.core/alloc.Heap>`, so no two are of one
  name. It is written once a program, and only if a variable or a field has it. `Vec`, `String` and `Box` are the structs they are. Refused: `Vec<i64>`,
  short and that of any package's `Vec`; a script for each debugger.
- **The type of what a variant holds stands right in its enum**, not in the variant: gdb reads the fields of no type that is in there. The variant that
  holds a hidden tag has no number, which a debugger takes where no other fits.
- **A value that is gone is "optimized out"**, as the code is the same as if no debugger were ever to look. Refused: each kept to its block's end, by
  which every program that ships is slower.
- **Each `let` opens a block up to the end of the one it is in**, as [rustc](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/block.rs)
  has it, so the later of two locals of one name is shown. What a call was given and what a closure captured are known in all its code. A name that no
  code is after is left out.
- **Where a variable is, is told of by its bytes**, as the backend knows each part of an `Option<&T>` apart, and composed as a format is written.
- **The entries of the functions are written by several threads**, each a part of them, and put together in their order. An offset in another section
  is mended then. Cost of all that is told of variables: [a file 2.3 times as large and a fifth of the time of a
  build](../../../docs/research/2026-12-25-addresses-tests-editor-debug.md#locals-and-types-in-the-debug-info).
- **The code of a call is a list of runs, in a section of lists**, as the ways that panic are written past the rest.
  Refused: a start and a length where it is one run, a second form to save a few bytes.
- **A function that is both called and put in the place of calls has two entries that do not name each other**, against
  the advice of [DWARF 5](https://dwarfstd.org/doc/DWARF5.pdf), 3.3.8.3. gdb, LLDB and LLVM read either alone.
- **A function starts its body no later than at the end of its first block**, or one whose first step is a loop would
  stop a debugger at each turn.
- **Debug info is in a file beside the executable, on every system**, DWARF 5 for Linux and macOS and a PDB for Windows. Refused:
  [Go's](https://github.com/golang/go/issues/62577) way, all of it in the executable; DWARF for gdb on Windows too, a second file with the same,
  written and tested twice. Cost: gdb there shows no lines of Hype.
- **Each file is found as its system's debuggers look.** gdb goes by the name and the checksum of
  [`.gnu_debuglink`](https://sourceware.org/gdb/current/onlinedocs/gdb.html/Separate-Debug-Files.html), LLDB follows the same [once there is a build
  id](https://github.com/llvm/llvm-project/blob/main/lldb/source/Plugins/SymbolVendor/ELF/SymbolVendorELF.cpp), and on macOS takes the bundle beside
  the executable by its UUID. A PE file names its PDB by the file's name alone, so no folder is named.
- **The id is a hash of the executable and of its debug file**, made with the places of the id and the checksum zero, so two machines build the same
  bytes. The checksum of the finished debug file goes into the executable next, and the signature of a Mach-O file last. Refused: a random id or a
  time, as Microsoft's linker has.
- **The id hashes each MiB by XXH64 on a thread of its own, and those hashes by SHA-256**, as LLD's [`--build-id=fast`](https://github.com/llvm/llvm-project/blob/main/lld/ELF/Writer.cpp) hashes pieces by XXH3: it
  only has to tell builds apart that nobody made to be alike. Refused: SHA-256 for the pieces too, [4% of the processor time of a build](../../../docs/research/2026-12-29-backend-measured.md#the-id-and-the-checksum); the hash of `core`'s maps, by which
  changes that lie a word apart can undo each other. The checksum is of pieces too, joined as zlib's [`crc32_combine`](https://github.com/madler/zlib/blob/master/crc32.c) does.
- **A debug file repeats the headers of the executable's segments and sections, in their order and at their addresses, with no bytes**, as
  `objcopy --only-keep-debug` and `dsymutil` write one, and has a symbol a function. Valgrind [takes no
  file](https://sourceware.org/git/?p=valgrind.git;a=blob;f=coregrind/m_debuginfo/readelf.c) without the segments. A Mach-O executable keeps the symbols of its imports.
- **The DWARF has a table of addresses**, `.debug_aranges`, which says what its one unit does: LLDB [asks no
  unit](https://github.com/llvm/llvm-project/blob/main/lldb/source/Plugins/SymbolFile/DWARF/DWARFDebugInfo.cpp) of a `dSYM` for its code, and showed no
  line without it.
- **What a caller's registers held is stated for every instruction**, so a debugger shows its locals: in `.debug_frame`, and on Windows by an unwind
  record for each way of saving them, 32 at most and a few for what Windows calls, which the executable has. Refused: `.eh_frame`, the same in the
  executable, which nothing there reads. Nothing is said of the function that a handler of a signal returns to: the system's frame is above it, whose
  layout is no promise.
- **The debug file is written first, then the executable, each moved into place whole.** Between the two a debugger finds another id and shows no
  lines. Nothing in it is compressed: it stays at home.
- **A PDB is written after LLVM's [description](https://llvm.org/docs/PDB/index.html)** and, for the hashes, its source.
- **In a PDB a type has its name in C++'s form**, `main::Shape` and `ref$<slice$<i32> >`, with a `$` in what C++ has no word for, as rustc's: a rule for
  how a type is shown [matches no other](https://github.com/rust-lang/rust/issues/36503). The language it states is C. Refused: the name that
  DWARF has.
- **In a PDB an enum is a union of what its variants hold, and of its tag**, and the rules that show the one it is, a slice and a text stand [in the PDB
  itself](https://learn.microsoft.com/en-us/cpp/build/reference/natvis-add-natvis-to-pdb), so no one installs them. Refused: rules for `Vec`, `String`
  and `Box`, until someone asks.
- **A block with several runs of code is as many blocks of a PDB**, whose form has one run for each, and each says where its variables are in its own. The
  blocks of a call that was put in place are none, as Windows' debuggers find nothing in one: their variables are the call's, the innermost first.
  Refused: the same for every block, as [LLVM has it](https://github.com/llvm/llvm-project/blob/main/llvm/lib/CodeGen/AsmPrinter/CodeViewDebug.cpp),
  where the first of two locals of one name is taken wherever the code is.
- **What a PDB has no form for is "optimized out" there**: a part of a variable that is a number, a number for a while alone, an address of data. So the
  tag of an enum in registers is often gone, and nothing is said of which variant it is. Refused: a guess at it.
- **A parameter that takes more than a register is a local of a PDB**: a debugger takes the register of such a parameter for its address, as C++
  passes one.
- **What a function was given in a register is there from its first instruction on**, where WinDbg stops at a function, and not from its body on.
- **A line of the PDB has no column**, as Clang [leaves it out](https://github.com/llvm/llvm-project/blob/main/clang/lib/Driver/ToolChains/Clang.cpp):
  Microsoft's debuggers ask for the end of a column too, which no row knows.
- **One unit for the program, and in it an entry a function.** Refused: a unit a module, which splits the generic
  functions of one module across the places they are used.
- **Every string of the DWARF stands where it is used.** Refused: the string sections, which share a text that is written
  twice. Most names are nearly as short as the four bytes of an offset to one, so they would take 5 % off
  `.debug_info` of the compiler, for a second place to look in.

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
