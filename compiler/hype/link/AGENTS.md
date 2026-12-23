# link

Decisions of the debug info, which this compiler alone writes. How an executable is written otherwise is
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
