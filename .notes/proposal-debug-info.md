# Debug info

A debugger stops at a line of a Hype file and steps by line, on all four targets. Locals and their types come
later, in plain DWARF and with no scripts for each debugger, which would follow every change of the library. Facts and sources are in [`research/`](research/2026-12-22-fmt-port-debug-info.md).

```
$ hype build
$ gdb build/x86_64-linux/pong
(gdb) break src/main.hype:12
```

## Decisions

- **`hype build` always writes it; `--strip` leaves it out**, as `DESIGN.md` has it. The symbol table stays, so a
  stack still has names, as with Go's `-w`. Refused: a flag that asks for it, which is missing on the day of the
  crash. `--strip` is the first option with no value.
- **It is DWARF 5 in the executable itself, on every system.** On macOS that is a `__DWARF` segment, as Go
  writes for executables, with no compression, which LLDB does not read there. Refused: a `dSYM`, a second
  file.
- **Windows gets a PDB as well, beside the executable**: Visual Studio reads nothing else, and gdb reads the
  DWARF. Refused: DWARF alone, which leaves Visual Studio with no lines; a PDB alone, which leaves gdb with
  none. Cost: a second writer, and a second file, which is not needed to run the program. `--strip` writes
  none.
- **The DWARF sections of a PE file have long names through the string table**, as the GNU and LLVM linkers
  write them. Microsoft's format has none in an executable; the loader maps sections and reads no name.
- **A source is named as a panic names it**: `src/main.hype`, `std/src/vec.hype`, relative to `.`. So two
  machines build the same bytes, and no folder's name leaves the machine. Refused: absolute paths. Cost: a
  debugger starts in the package's folder, and is told where a dependency lies.
- **The executable names its PDB by the file's name alone, and both carry an id made from their content**, for
  the same reasons. Refused: a random id or a time.
- **One unit for the program and one entry a function**, with the name the symbol table has. Refused: a unit a
  module, which splits the generic functions of one module across the places they are used.
- **A row stands where a statement of `Mir` begins, with its line and column**, and the first past the frame's
  setup is marked as the prologue's end, so a breakpoint finds the arguments in place. Code that no source
  line wrote has line 0, as DWARF asks.
- **The backend gives rows with no format in them**: offset, file, line, column. `hype_link` writes DWARF in one
  file and the PDB in another. Refused: DWARF from the backend, which would know each file format.

## Plan

Each batch ends green, its lines of `DESIGN.md` and of the `AGENTS.md` files with it.

- [ ] **5. The PDB**: the container of streams; the module with its functions and lines; public symbols and
  their hash; the CodeView record. Written after LLVM's documents and, for the hashes, its source. Tests: a
  reader for the streams; two builds with the same bytes.
- [ ] **6. The debuggers themselves, in CI**: gdb on Linux and lldb on macOS are done, `cargo gate-debug`. On Windows a script asks the system's `dbghelp.dll` for the line of an address. A debugger that is
  missing fails the step.

Done when batch 6 passes on every lane.

## Risks

- **The PDB is the largest batch and the least documented.** It stands last of the writers, so the other systems
  do not wait for it.
- **Visual Studio itself is not in CI.** `dbghelp.dll` reads the same file, but stepping there is tried by hand
  once.
