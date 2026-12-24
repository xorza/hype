# Debug info in a file of its own, with locals and types

A build gives a small, clean executable and one file beside it that a debugger reads: the lines and the calls it has today, then the names of
functions, and to come the parameters, the locals and their types. What debuggers do with each choice, and the sizes, are
[here](research/2026-12-25-addresses-tests-editor-debug.md#locals-and-types-in-the-debug-info).

| system | the executable | beside it | they find each other by |
| --- | --- | --- | --- |
| Linux | `pong` | `pong.debug`, ELF with DWARF | the file's name, a checksum and an id |
| macOS | `pong` | `pong.dSYM`, a folder that holds a Mach-O file with DWARF | an id |
| Windows | `pong.exe` | `pong.pdb` | the file's name and an id |

## Decided one by one

- **All of it is beside, always, and `--strip` goes.** One ships the first file and keeps the second. The compiler is 9.0 MB in the place of 18.2.
  Refused: the names of functions inside, 0.26 MB; the info inside, with an option for a file, two forms to test on each system. Cost: an executable
  without its file shows addresses alone, in a debugger and in `perf`.
- **A PDB alone on Windows.** Refused: DWARF for gdb too, a second file with every type and local written and tested twice. Cost: gdb there shows no
  lines of Hype. It takes the place of what `link/AGENTS.md` decides today, as the first does of what it says of a `dSYM`.
- **The language is named as Rust**, until gdb and LLDB know Hype. So an enum reads as its variant, a text as a text and a slice as a list, with no
  script. Refused: a number of its own, by which gdb shows an enum as `{2, Rect = {…}}`, and LLDB leaves its variants out. Cost: a person asks in
  Rust's syntax.
- **A value that is gone is "optimized out".** The code is the same as if no debugger were ever to look. Refused: each kept to its block's end, by
  which every program that ships is slower.

## Mine, to be refused

### The file

- **The id is a hash of the executable and of its debug info**, as the PDB has it today, so two machines build the same bytes. gdb on Linux goes by
  the name and the checksum, and LLDB looks only where there is an id.
- **It goes where the executable goes**, `--output out/p` with `out/p.debug`, and one of the last build is written over. `hype test` writes one too,
  and so a failure can be looked at.
- **Nothing in it is compressed.** Go does so in its executables. A file that stays at home is not worth the time.

### Types

- **A type has the name that Hype gives it**, `world.Shape` and `Vec[i64]`, but for those that a debugger knows by their name: a text is `&str` and a
  slice `&[T]`, with fields `data_ptr` and `length`. Refused: Rust's names for all, `Option` in `core::option`.
- **An enum in DWARF is a structure with a variant part**, whose tag is where the [layout](proposal-layouts.md) puts it, in what a field never holds
  too. In a PDB it is a union with a line for each variant, and the rules that show the right one stand [in the PDB
  itself](https://learn.microsoft.com/en-us/cpp/build/reference/natvis-add-natvis-to-pdb), so no one installs them.
- **A type is written once a program**, and only if a local, a parameter or a field has it.
- **`Vec`, `String` and `Box` are shown as the structs they are.** Refused: a script for gdb and one for LLDB. A PDB's rules may show them well at
  little cost, which waits until someone asks.

### Locals

- **`ir` keeps, beside the instructions, which value a named local has from where on.** A mark is no use of the value, so nothing is kept alive for
  it. Each step that writes a function again carries them: a value that is replaced takes its marks along, and one that goes ends them. Refused: an
  instruction for it, as LLVM had, which each step has to look past.
- **`codegen` says for each run of code where the value is**: a register, a place in the frame, a constant that is made again, or nowhere. A local of
  several values, as an `Option[&T]`, has a place for each.
- **Where a function saves its caller's registers is stated**, by `.debug_frame` in DWARF, and on Windows by an unwind record for each way of saving
  in the place of the one that all functions share. Without it a caller's local that lies in a register shows a wrong value, as `codegen/AGENTS.md`
  notes.
- **A local of a call that was put in place is that call's.** A name the compiler made is left out, and what a closure captured is shown by its name.
- **In a function that waits, a local that lies in the frame of its run is shown from there**, once it goes on.

**How large it gets is not known.** For the compiler in Rust, variables and types make the executable 2.7 times as large, by rustc's names. The third
batch measures it here before the locals come.

## Batches

1. **The file beside, on each system**, and `--strip` gone. It stands alone, and is best done before the first release, which would else ship an
   option that goes. The debuggers' tests in CI hold it, LLDB's on Linux among them if a machine there has it.
2. **The saved registers**, and the same stack as before in each debugger.
3. **Types and parameters**, right where a function starts, and the size measured. After [hidden tags](proposal-layouts.md).
4. **Locals in DWARF**: the marks in `ir`, and the places from `codegen`. The bytes of the code are held to be those of the batch before.
5. **The same in the PDB.**

`DESIGN.md` states the file and what is shown, and `link/AGENTS.md`, `ir/AGENTS.md` and `codegen/AGENTS.md` take the rest over.
