# x86-64: Linux, then Windows

Two targets, `x86_64-linux` and `x86_64-windows`. The facts and most sources are in
[`research/`](research/2026-12-22-x86-64-and-windows.md). Windows on aarch64 is not part of it.

## To decide

Each with my pick, which the plan below takes.

- **How two architectures share the emitter.** Its walk of the blocks, places, aggregates, calls and checks
  is of no architecture; its arithmetic and encodings are.
  - **Pick: one `Emitter`, generic over a `MacroAssembler` trait** that each architecture implements, as
    Winch has it. Cost: aarch64's emitter is taken apart first.
  - A second emitter in `x86_64/`. Cost: 1,700 lines twice, and each new `Mir` operation written twice.
- **Which library an `unsafe extern fn` names on Windows.** macOS has one system library; Windows has many.
  - **Pick: `kernel32.dll` alone, for now.** It holds all that `std` calls today. A way to name another
    comes with its first user, `Net`, which needs `ws2_32.dll`.
  - An attribute that names the library, now: syntax settled before a program needs it.
  - A list of libraries the compiler looks a name up in: a table to keep, and a misspelled name is found
    only there.
- **Whether `Env.var` tells `PATH` from `Path` on Windows.** The system does not, and it usually writes `Path`.
  - **Pick: case is ignored on Windows**, as the system decides what a variable's name is. Cost: a program
    may find there what it does not find on Linux.
  - Case counts everywhere: `var("PATH")` finds nothing on most Windows machines.

## Decisions

### The backend

- **A function of Hype is called by System V's rule on every x86-64 system**, as aarch64 keeps AAPCS64's on
  macOS: one convention an architecture, and the system's own only for an external function. The address of
  a result in memory goes in `rdi`, before the arguments. Refused: Microsoft's for all on Windows, two
  conventions to test for no gain, as no Windows code calls into Hype.
- **`push rbp; mov rbp, rsp` starts every function and `lea rsp, [rbp]; pop rbp; ret` ends it.** The frame
  record has the shape of aarch64's, and the epilog is one Windows unwinds.
- **SSE2 is the floor**, which every x86-64 processor has. Refused: x86-64-v2 or v3, for instructions this
  backend would not use.
- **Every branch takes 32 bits.** Refused: short ones where they reach, a second pass over the function,
  which is the optimizing backend's.
- **Division checks for -1 before it divides**, as the instruction traps where aarch64's does not. The
  remainder by -1 is 0, with no division.
- **The stack is probed a page at a time, as on aarch64**, which is what Windows' guard page asks too.
  Refused: a `__chkstk` of its own, a function for what the loop does.

### Windows

- **It is asked through `kernel32.dll`.** Refused: `ntdll.dll`, whose entry points Microsoft does not promise
  to keep, as macOS is not asked by system calls.
- **The executable is moved as it is loaded and has no relocation table**, as nothing in it is an address:
  the code is relative to itself, and a table's slot is a distance.
- **Its functions are in `.pdata`, all with one shared unwind record**, so a debugger walks the stack. Their
  names are in a COFF symbol table, as the other two formats have them. A PDB is the debug info's to decide.
- **Its stack is 8 MiB**, as the other systems' and the interpreter's, so recursion reaches as deep.
- **An open file's number is its handle's low 32 bits**, which is the whole handle. 1 and 2 stay the standard
  streams: a handle is a multiple of 4.
- **A text goes to a console through `WriteConsoleW` and anywhere else as its UTF-8 bytes.** Refused:
  `SetConsoleOutputCP`, which changes the console for the programs after this one.
- **A panic's message takes the same way**: `panic_text` calls a `@lang` function of the library there, as
  `heap_alloc` calls `runtime_alloc`. The line of a failed check, in a program that may have no library, is
  written by the backend as bytes.
- **The arguments and the environment are made UTF-8 once, into the words `start_data` gives**, so `Env` is one
  code for every system. Half a surrogate pair is written as the three bytes that are not UTF-8, which
  `ArgsError` and `VarError` then report. The library splits the command line itself, by the
  [rules of Microsoft's C](https://learn.microsoft.com/en-us/cpp/c-language/parsing-c-command-line-arguments).
  Refused: `CommandLineToArgvW`, which loads `shell32.dll` into every program that reads its arguments.
- **`IoError` tells the same cases on every system.** Its numbers are each system's own, so `from_code` moves
  to the system's module; a folder opened as a file, which Windows calls "access denied", is asked about
  again and is `IsAFolder`.
- **The executable is `build/x86_64-windows/<package>.exe`**, as Windows runs no file without the ending. A
  path given to `--output` is taken as written.

## Plan

Each batch ends green, its lines of `DESIGN.md`, `AGENTS.md` and the crates' `AGENTS.md` with it.

### x86-64 Linux

- [ ] **1. Part the emitter from aarch64.** `Symbols`, `Frame`, the walk of `Arguments`, the checks and the
  `Emitter` move out of `aarch64/`; the trait is what they still ask of it. No behavior changes: the
  executables of every `tests/run/` case, for both targets, are the same bytes before and after.
- [ ] **2. The instructions**, `x86_64/inst`, and the assembler with its labels. Tests: each form at both ends
  of its registers and immediates, `r8` and up, and `rsp`, `rbp`, `r12` and `r13` as a base, which encode
  apart. The expected bytes are checked by hand against `llvm-mc`.
- [ ] **3. The linker**: a relocation of 32 bits relative to the next instruction, at any offset, where one is
  held to a multiple of 4 today; the ELF file's machine from the target.
- [ ] **4. The system calls' numbers by architecture**, in the library and in the interpreter's answers. The
  `tests/interpret/` cases name their target, as a system call's number in one now depends on the machine.
- [ ] **5. The code**: arithmetic, conversions, calls, the start and the panic, and `x86_64-linux` in the
  tests' `TARGETS`. Two targets are ELF now, so a file's machine is compared too. Cases to add to
  `tests/run/` where one is missing: the least integer of each width by -1, divided and its remainder; `u64`
  to and from both floats around `2^63`; each float comparison with a NaN; shifts by 0 and by the width less
  one; more than six integer and eight float arguments; a frame of several pages.

Done when the gate runs all of `tests/run/` natively on an x86-64 Linux machine, and CI's x86-64 lane does.

### x86-64 Windows

- [ ] **6. The PE file**: headers, sections, imports, `.pdata` and the symbols. An `Import` names its library.
  Tests: the bytes of a small object with its fields worked out, and `llvm-objdump` over a real one by hand.
- [ ] **7. The backend's part**: the Windows convention for an external function, the start, the write and the
  exit. A program without the library runs, and one that overflows prints its line and ends with 101.
- [ ] **8. `platform/windows.hype`**: pages, files, the clock and the errors. The interpreter answers the same
  functions of `kernel32`, so the module is tested on every machine.
- [ ] **9. Arguments and the environment.** Tests: quotes, backslashes before a quote, an empty argument, half
  a surrogate pair, a variable by another case.
- [ ] **10. The console**, for `Out`, a `main` that fails and a panic. No test sees a console: it is checked by
  hand, with text outside ASCII, in a console of a legacy code page.
- [ ] **11. `x86_64-windows` in `TARGETS`**, `.exe`, and the `tests/target/` cases of an external function and
  of a system call there.

Done when CI's Windows lane runs all of `tests/run/` natively.

## Risks

- **Batch 1 is the largest change to working code.** The comparison of bytes is what makes it safe.
- **Paths of 260 characters or more** fail on Windows without a `\\?\` before them. Not in the plan: they are
  an `IoError` until a program meets one.
- **A scanner may slow or stop executables just written**, which the tests write by the hundred. Rust's own
  tests ran on a Windows 11 machine with no sign of it; batch 7 is the first to show it for ours.
