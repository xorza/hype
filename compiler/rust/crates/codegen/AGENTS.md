# codegen

Decisions of the backend, and of the files `link` writes for it.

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
- **The floor is the language's, x86-64-v3 and ARMv8.1 with AES**, and a program of this backend does not ask the processor for
  it, as it runs where the compiler is developed. Cost: on an older one it ends by a signal, or `lzcnt` counts wrong.
- **An external function is called by its system's rule, a function of Hype by one of its own.** Apple's
  packs what it passes on the stack; Microsoft's passes four arguments, by position, and leaves the callee
  32 bytes.
- **On x86-64 every function starts with `push rbp; mov rbp, rsp` and ends with `lea rsp, [rbp]; pop rbp;
  ret`**, those of the runtime for Windows too: the frame record has the shape of aarch64's, and the end is
  one [Windows unwinds](https://learn.microsoft.com/en-us/cpp/build/prolog-and-epilog). So all functions
  share one unwind record, which `link` writes and holds each to. Refused: a record a function.
- **An atomic operation is of 8 bytes and sequentially consistent, and there are four: a load, a store, a swap and a
  compare-and-swap**; the library makes the others of them. Refused: a form of 4 bytes, as a system that waits on 4
  is given the low half; an addition and the like, until a program measures the loop of a compare-and-swap.
- **A new thread's first instructions are the backend's**: on Linux those after the `clone` call, as the thread has no
  stack to return on, and on macOS and Windows a function that system calls by its own convention. Both run the
  library's `runtime_thread` and end the thread. Refused: a function type of C's in the language, for one use.
- **`random_word` gives one number and `fault_entry` gives 0 here**, so a program this compiler builds has the same key for each `Map` and ends by the
  system's own way where its stack is full. It builds the compiler in Hype, whose own backend has both. Refused: what each needs of three systems,
  written a second time.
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
- **A table holds a slot for the table of a trait it builds on only where the program takes one `dyn` as the
  other**, as the whole program is compiled at once. So a program with none pays nothing. Refused: in every
  table.
- **The linker writes ELF, Mach-O and PE itself, the signature too**, as Go's does. Refused: each system's
  own linker, which no other system has, so no other machine could build for it.
- **On macOS the program calls `libSystem`**, never the kernel, whose calls are no interface Apple keeps.
- **A Mach-O file declares macOS 12**, the first whose loader reads chained fixups. Refused: the newest SDK,
  a number to raise with each system; the older binding opcodes, a second way to bind.
- **On Windows the program calls `kernel32.dll`**, and an `unsafe extern fn` that names no library is a function of it. Refused:
  `ntdll.dll`, whose entry points Microsoft does not promise to keep.
- **Data that refers to data holds addresses**, which the program reads as pointers of its own, so an array
  of `&Str` is one of any `&Str`. The loader moves them in the Mach-O and the PE file, by the chain that
  binds the imports and by a relocation table, and the ELF file does not move. Refused: distances, of which
  a `&Str` in a table is no `&Str`.
- **A PE file with no such data has no relocation table**, and is moved as it is loaded all the same.
- **The PE file names its functions in `.pdata`**, so a debugger walks the stack, and in a COFF symbol table,
  as the other two formats have them.
- **Its stack is 8 MiB**, as the other systems' and the interpreter's, so recursion reaches as deep.
- **The ELF file is not position-independent**, but for that of the compiler in Hype, which
  [moves its own addresses](../../../hype/link/AGENTS.md#the-address-of-a-program-for-linux). What this one builds is that compiler
  and its tests. Cost: no randomization of their addresses.
