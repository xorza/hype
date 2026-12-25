# Parameters, locals and types in the debug info

The [file beside an executable](../compiler/hype/link/AGENTS.md) holds the lines, the calls and the names of functions. To come are the parameters, the
locals and their types. What debuggers do with each choice, and the sizes, are
[here](research/2026-12-25-addresses-tests-editor-debug.md#locals-and-types-in-the-debug-info).

## Decided one by one

- **The language is named as Rust**, until gdb and LLDB know Hype. So an enum reads as its variant, a text as a text and a slice as a list, with no
  script. Refused: a number of its own, by which gdb shows an enum as `{2, Rect = {…}}`, and LLDB leaves its variants out. Cost: a person asks in
  Rust's syntax.
- **A value that is gone is "optimized out".** The code is the same as if no debugger were ever to look. Refused: each kept to its block's end, by
  which every program that ships is slower.

## Mine, to be refused

### Types

- **A type has the name that Hype gives it**, `world.Shape` and `Vec[i64]`, but for those that a debugger knows by their name: a text is `&str` and a
  slice `&[T]`, with fields `data_ptr` and `length`. In a PDB it has C++'s form, `world::Shape` and `Vec<i64>`, as Visual Studio's rules [match no
  other](https://github.com/rust-lang/rust/issues/36503). The language there stays C, as today. Refused: Rust's names for all, `Option` in
  `core::option`.
- **An enum in DWARF is a structure with a variant part**, whose tag is where the [layout](../compiler/rust/crates/sema/AGENTS.md#layouts) puts it, in
  what a field never holds too. The variant that holds a hidden tag is the one with no number, which a debugger takes where no other fits. LLDB lists
  every variant, and may take a wrong tag where that is not the first field: it is so on macOS until the [release's
  list](release-roadmap.md#right-after-it) mends it. In a PDB it is a union with a line for each variant, and the rules that show the right one stand
  [in the PDB itself](https://learn.microsoft.com/en-us/cpp/build/reference/natvis-add-natvis-to-pdb), so no one installs them.
- **A type is written once a program**, and only if a local, a parameter or a field has it.
- **`Vec`, `String` and `Box` are shown as the structs they are.** Refused: a script for gdb and one for LLDB. A PDB's rules may show them well at
  little cost, which waits until someone asks.

### Locals

- **`ir` keeps, beside the instructions, which value a named local has from where on.** A mark is no use of the value, so nothing is kept alive for
  it. Each step that writes a function again carries them: a value that is replaced takes its marks along, and one that goes ends them. A local starts
  as a slot and is shown from there. Where a slot becomes values, each write to a piece of it makes a mark, also one that nobody reads and that goes,
  which says "nowhere". At a block's start a local is where all ways to it agree, and else nowhere. `--verify` holds each mark to a value given before
  it on every way. Refused: an instruction for it, as LLVM had, which each step has to look past.
- **`codegen` says for each run of code where the value is**: a register, a place in the frame, a constant that is made again, or nowhere. A local of
  several values, as an `Option[&T]`, has a place for each.
- **Where a function saves its caller's registers is stated**, by `.debug_frame` in DWARF, and on Windows by an unwind record for each way of saving
  in the place of the one that all functions share, 32 at most, one for each set of the five registers, in the executable. Without it a caller's local
  that lies in a register shows a wrong value, as `codegen/AGENTS.md` notes.
- **A local of a call that was put in place is that call's.** A name the compiler made is left out, and what a closure captured is shown by its name.
- **In a function that waits, a local that lies in the frame of its run is shown from there**, once it goes on.
- **A block of the source is one in the debug info, and each `let` opens one up to its block's end**, as
  [rustc](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/block.rs) has it, so the later of two locals of one name
  is shown. A PDB's block is one run of code, so a local of one with several stands in the block around it.

**How large it gets is not known.** For the compiler in Rust, variables and types make the executable 2.7 times as large, by rustc's names. The second
batch measures it here before the locals come.

## Batches

1. **The saved registers.** gdb and LLDB read a register of a caller after `up`, and a program on Windows asks `RtlVirtualUnwind` for the same.
2. **Types and parameters**, right where a function starts, and the size measured.
3. **Locals in DWARF**: the marks in `ir`, and the places from `codegen`. The bytes of the code are held to be those of the batch before.
4. **The same in the PDB**, but for a local that is a constant for part of its life, which the format cannot say: it is "optimized out" there.

`DESIGN.md` states what is shown, and `link/AGENTS.md`, `ir/AGENTS.md` and `codegen/AGENTS.md` take the rest over.
