# x86-64: Linux, then Windows

Two targets, `x86_64-linux` and `x86_64-windows`. The facts and most sources are in
[`research/`](research/2026-12-22-x86-64-and-windows.md). Windows on aarch64 is not part of it.

## Decisions

Those of the backend and the file are in [`hype_codegen`](../crates/hype_codegen/AGENTS.md).

- **An `unsafe extern fn` names a function of `kernel32.dll`, for now.** It holds all that `std` calls. A way to
  name another library comes with its first user, `Net`, which needs `ws2_32.dll`. Refused: an attribute
  now, syntax settled before a program needs it; a list of libraries a name is looked up in, a table to keep,
  where a misspelled name is found only there.
- **`Env.var` ignores the case of a name on Windows**, as the system decides what a variable's name is and
  usually writes `Path`. Cost: a program may find there what it does not find on Linux. Refused: case that
  counts everywhere, by which `var("PATH")` finds nothing on most Windows machines.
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

### x86-64 Windows

- [ ] **8. `platform/windows.hype`**: pages, files, the clock and the errors. The interpreter answers the same
  functions of `kernel32`, so the module is tested on every machine.
- [ ] **9. Arguments and the environment.** Tests: quotes, backslashes before a quote, an empty argument, half
  a surrogate pair, a variable by another case.
- [ ] **10. The console**, for `Out`, a `main` that fails and a panic. No test sees a console: it is checked by
  hand, with text outside ASCII, in a console of a legacy code page.
- [ ] **11. `x86_64-windows` in `TARGETS`**, `.exe`, and the `tests/target/` cases of an external function and
  of a system call there.

Done when CI's Windows lane runs all of `tests/run/` natively.

## Changed

- **The address of a result in memory goes in `r10`**, where the plan had `rdi` before the arguments: with a
  register of its own, as `x8` is, the emitter passes it one way on both architectures.

- **An `Import` does not name its library**: every one is of `kernel32.dll`, as every one on macOS is of
  `libSystem`, so the name is the writer's own constant until a second library comes.
- **The start of a program on Windows writes no words**: `Env` finds them empty and asks the system itself,
  at its first use, so a program that asks for neither arguments nor variables holds none of that code.
- **A failed check calls the panic, where it jumped**, on every system: the panic's frame is aligned as any
  other's, and a debugger sees which function it was.

## Risks

- **Paths of 260 characters or more** fail on Windows without a `\\?\` before them. Not in the plan: they are
  an `IoError` until a program meets one.
- **A scanner may slow or stop executables just written**, which the tests write by the hundred. Rust's own
  tests ran on a Windows 11 machine with no sign of it; batch 7 is the first to show it for ours.
