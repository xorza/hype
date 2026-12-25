# An executable at a random address, on Linux

Every executable for Linux is put at another address each time it starts, as those for macOS and Windows are already, so whoever finds a memory bug
does not know where the code lies. It costs some 10 µs a start, 616 bytes in the compiler, and nothing that shows once a program runs, as
[measured](research/2026-12-25-addresses-tests-editor-debug.md#an-executable-at-a-random-address-on-linux).

## Decided one by one

- **Every one, with no option**, a static one as much as one that loads a library. As Rust builds a [static one for
  musl](https://github.com/rust-lang/rust/blob/1.80.0/compiler/rustc_target/src/spec/targets/x86_64_unknown_linux_musl.rs). Refused: only those that
  load a library, a second kind of executable, by which a server with `unsafe` code of its own stays where everyone knows; none.

## Mine, to be refused

- **The program moves its own addresses, in both kinds**, by the first code that runs, before glibc's start where there is one. The loader then does
  no more than it does today, the addresses of a library's functions. Zig's [start
  code](https://github.com/ziglang/zig/blob/0.14.1/lib/std/os/linux/pie.zig) does so in a static one. In one with a loader it is our own. Refused: the
  loader's relocations where there is a loader, a second way to the same data.
- **The places are a table of RELR's form**, 54 words for the compiler's 970 addresses. Its name in the loader's table is left out, or the loader
  would move them once more. Refused: an address and a number for each, 24 bytes in the place of 8 and less. It has a section, `.relr.dyn`, which no
  loader reads.
- **The code names one thing more, the table, by its distance as all else.** `link` writes it among the headers: its own address in the file, where
  the moved data starts and how long that is, how many words follow, and the words. How far the program was moved is where the table lies less the
  address it holds. Addresses in the file start at 0, as GNU ld has them. Refused: the program's headers by the kernel's list, as Zig, a search for
  what `link` knows.
- **One that loads a library has a `PT_PHDR` before its other segments**, the only thing by which
  [glibc's](https://github.com/bminor/glibc/blob/glibc-2.41/elf/rtld.c#L1129) and
  [musl's](https://github.com/bminor/musl/blob/v1.2.5/ldso/dynlink.c#L1843) loaders learn how far it was moved, and `DF_1_PIE` in its table, by which
  a tool tells it from a library. The moved data stays out of `PT_GNU_RELRO`, which the loader makes read-only before the first code of the program
  runs.
- **The addresses are read-only before `main`**, by one `mprotect`. Their segment is mapped writable and starts at a page of 64 KiB, the largest there
  are, with whatever of the file stands before them in that page, so the file has no padding. The system rounds the end up itself. One that fails
  prints a line and ends the program with 101, as a processor that lacks what is needed does.
- **A datum is aligned to 4 KiB at most**, where it was 16, as Linux before [6.11](https://github.com/torvalds/linux/blob/v6.11/fs/binfmt_elf.c) puts
  a static one at any page. Nothing asks for more.
- **The compiler in Hype alone does it.** What the one in Rust builds stays at a fixed address, as it builds the compiler and its tests alone.
- **The start code sets the frame record to zero**, so a debugger's stack ends at `_start`. The trial did not, and showed two frames too many. It does
  so once, first, and no longer before glibc's start.
- **It is written by `codegen` for each processor, as the start of a program is now.** Refused: a function of `std`, which could read an address that
  is not yet moved.

Cost: 10 µs a start and three page faults. gdb turns the random address off for what it starts itself, so its addresses repeat.

## One batch

`link` writes `ET_DYN` and the table, and `codegen` the start code, on x86-64 and aarch64. A test starts one executable twice and finds its code at
two addresses, one writes to the moved data and ends by a signal, and one reads `.relr.dyn` for both processors and finds each address of the data in
it. The tests' mark of an ELF file is then one for each compiler, and their reader of the loader's table knows `PT_PHDR` and `DF_1_PIE`. The cases of
`tests/run/` hold the rest, on both processors in CI, those that load a library among them, which the trial did not try. `link/AGENTS.md` takes the
decisions over, and `codegen/AGENTS.md` says that its ELF file, which does not move, is that of the compiler in Rust.
