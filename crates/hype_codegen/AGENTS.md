# hype_codegen

Decisions of the backend, and of the files `hype_link` writes for it.

- **One pass over the `Mir`, every local in a slot of the stack**: no SSA form and no register allocator,
  which are the optimizing backend's. Cost: slow code, several times a register allocator's.
- **One `Emitter` for every architecture, over a `MacroAssembler` trait that each implements**, as
  [Winch](https://bytecodealliance.org/articles/winch-aarch64-support) parts one single pass from its
  architectures. A register is asked for by its part, as `LHS` or `TO`. Refused: an emitter an
  architecture, where each new `Mir` operation is written in all of them.
- **aarch64 came first**: one set of instructions serves Linux, whose static executable is the simplest
  format, and macOS. Refused: x86-64 Linux, after which macOS needs a second backend and a second format.
- **One calling convention an architecture, the same on every system: AAPCS64's for scalars and System
  V's**, a two-word reference in two registers and any other aggregate as the address of a copy the
  caller owns. The address of a result in memory goes in a register no argument takes, `x8` and `r10`.
  Refused: the rules of either for small aggregates, as no struct crosses to C by value; System V's
  `rdi` for that address, which moves every argument by one.
- **On x86-64 a call keeps `rsp` and `rbp` alone**, where System V keeps five more: the emitter needs
  eight registers beside those that pass arguments, and holds nothing in one across a call. Refused:
  saving the five in each function that uses them, which is every one.
- **On x86-64 every branch takes 32 bits.** Refused: short ones where they reach, a second pass over the
  function, which is the optimizing backend's.
- **SSE2 is x86-64's floor**, which every processor of it has. Refused: x86-64-v2 or v3, for instructions
  this backend would not use.
- **An external function is called by its system's rule, a function of Hype by one of its own.** Apple's
  packs what it passes on the stack; Microsoft's passes four arguments, by position, and leaves the callee
  32 bytes.
- **On x86-64 every function starts with `push rbp; mov rbp, rsp` and ends with `lea rsp, [rbp]; pop rbp;
  ret`**, those of the runtime for Windows too: the frame record has the shape of aarch64's, and the end is
  one [Windows unwinds](https://learn.microsoft.com/en-us/cpp/build/prolog-and-epilog). So all functions
  share one unwind record, which `hype_link` writes and holds each to. Refused: a record a function.
- **An atomic operation is of 8 bytes and sequentially consistent, and there are three: a load, a store and a
  compare-and-swap**; the library makes the others of them. aarch64 has the last as a loop of `ldaxr` and `stlxr`,
  which every processor of it runs. Refused: Armv8.1's `casal`, faster where many threads meet, which the
  first aarch64 processors lack; a form of 4 bytes, as a system that waits on 4 is given the low half.
- **A new thread's first instructions are the backend's**: on Linux those after the `clone` call, as the thread has no
  stack to return on, and on macOS and Windows a function that system calls by its own convention. Both run the
  library's `runtime_thread` and end the thread. Refused: a function type of C's in the language, for one use.
- **A float is held as its bits in a general register** and moved for each operation, so every scalar has
  one kind of slot, load and store.
- **Each check branches to code of its own past the function's last block**, which hands on the line to
  print. Refused: one tail a function, with an instruction more on the path that does not panic.
- **A float is held to an integer's range before it is converted**: `fcvtzs` saturates and `cvttsd2si`
  gives the least integer, and an `i64` cannot tell `2^63` from its largest value afterwards.
- **A frame over a page touches every page as it grows**, so none steps over the guard below the stack.
  Refused: Windows' `__chkstk`, a function for what the loop does.
- **A frame under 16 MiB and a function under 1 MiB, each an error that names the function.** Refused:
  offsets built in a register and branches through islands, for sizes no written function has.
- **Only what `main` reaches is compiled, in the order first named**, so two builds give the same bytes.
- **A slot of a table is a distance from the table**, as in Swift's metadata. Refused: addresses, each a
  fixup for the loader in an executable that lies anywhere.
- **The linker writes ELF, Mach-O and PE itself, the signature too**, as Go's does. Refused: each system's
  own linker, which no other system has, so no other machine could build for it.
- **On macOS the program calls `libSystem`**, never the kernel, whose calls are no interface Apple keeps.
- **A Mach-O file declares macOS 12**, the first whose loader reads chained fixups. Refused: the newest SDK,
  a number to raise with each system; the older binding opcodes, a second way to bind.
- **On Windows the program calls `kernel32.dll`**, and an `unsafe extern fn` names a function of it. Refused:
  `ntdll.dll`, whose entry points Microsoft does not promise to keep.
- **The PE file is moved as it is loaded and has no relocation table**, as nothing in it is an address.
- **The PE file names its functions in `.pdata`**, so a debugger walks the stack, and in a COFF symbol table,
  as the other two formats have them.
- **Its stack is 8 MiB**, as the other systems' and the interpreter's, so recursion reaches as deep.
- **The ELF file is not position-independent.** Cost: no randomization of its addresses.
- **The backend gives rows with no format in them**, an offset, a file, a line and a column, and `hype_link`
  writes each format's debug info from them. Refused: DWARF from the backend, which would know the file
  formats.
- **A row stands where a step of the `Mir` begins, and the second of a function is where its body does**, so a
  breakpoint at the function finds the arguments in place. A jump has none and is of the step before it, or an
  `if` would seem to run again as each of its ways ends. What ends a block, its drops and the return, stands at
  its brace, as rustc has it.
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
- **One unit for the program and one entry a function.** Refused: a unit a module, which splits the generic
  functions of one module across the places they are used.
- **Every string of the DWARF stands where it is used.** Refused: the string sections, which share a text that is
  here never written twice but for the first file's name.
