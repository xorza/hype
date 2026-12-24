# An executable at a random address, on Linux

Every executable for Linux is put at another address each time it starts, as those for macOS and Windows are already, so whoever finds a memory bug
does not know where the code lies. It costs some 10 µs a start, 616 bytes in the compiler, and nothing that shows once a program runs, as
[measured](research/2026-12-25-addresses-tests-editor-debug.md#an-executable-at-a-random-address-on-linux).

## Decided one by one

- **Every one, with no option**, a static one as much as one that loads a library. As Debian and Gentoo build. Refused: only those that load a
  library, a second kind of executable, by which a server with `unsafe` code of its own stays where everyone knows; none.

## Mine, to be refused

- **The program moves its own addresses, in both kinds**, by the first code that runs, before glibc's start where there is one. The loader then does
  no more than it does today, the addresses of a library's functions. As Zig's [start
  code](https://github.com/ziglang/zig/blob/0.14.1/lib/std/os/linux/pie.zig). Refused: the loader's relocations where there is a loader, a second way
  to the same data.
- **The places are a table of RELR's form**, 54 words for the compiler's 970 addresses. Its name in the loader's table is left out, or the loader
  would move them once more. Refused: an address and a number for each, 24 bytes in the place of 8 and less.
- **The addresses are read-only before `main`**, by one `mprotect` over whole pages of 64 KiB, the largest there are. One that fails ends the program.
- **The start code sets the frame record to zero**, so a debugger's stack ends at `_start`. The trial did not, and showed two frames too many.
- **It is written by `codegen` for each processor, as the start of a program is now.** Refused: a function of `std`, which could read an address that
  is not yet moved.

Cost: 10 µs a start and three page faults. gdb turns the random address off for what it starts itself, so its addresses repeat.

## One batch

`link` writes `ET_DYN` and the table, and `codegen` the start code, on x86-64 and aarch64. A test starts one executable twice and finds its code at
two addresses, and one writes to the moved data and ends. The cases of `tests/run/` hold the rest, those that load a library among them, which the
trial did not try, nor aarch64. `link/AGENTS.md` takes the decisions over.
