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
- **An external function on macOS is called by Apple's rule, a function of Hype by one of its own**: the
  first packs what it passes on the stack.
- **A float is held as its bits in a general register** and moved for each operation, so every scalar has
  one kind of slot, load and store.
- **Each check branches to code of its own past the function's last block**, which hands on the line to
  print. Refused: one tail a function, with an instruction more on the path that does not panic.
- **A float is held to an integer's range before it is converted**: `fcvtzs` saturates and `cvttsd2si`
  gives the least integer, and an `i64` cannot tell `2^63` from its largest value afterwards.
- **A frame over a page touches every page as it grows**, so none steps over the guard below the stack.
- **A frame under 16 MiB and a function under 1 MiB, each an error that names the function.** Refused:
  offsets built in a register and branches through islands, for sizes no written function has.
- **Only what `main` reaches is compiled, in the order first named**, so two builds give the same bytes.
- **A slot of a table is a distance from the table**, as in Swift's metadata. Refused: addresses, each a
  fixup for the loader in an executable that lies anywhere.
- **The linker writes ELF and Mach-O itself, the signature too**, as Go's does. Refused: Apple's linker
  and `codesign`, which no other system has, so no other machine could build for macOS.
- **On macOS the program calls `libSystem`**, never the kernel, whose calls are no interface Apple keeps.
- **A Mach-O file declares macOS 12**, the first whose loader reads chained fixups. Refused: the newest SDK,
  a number to raise with each system; the older binding opcodes, a second way to bind.
- **The ELF file is not position-independent.** Cost: no randomization of its addresses.
