# The C bootstrap

`bootstrap-c` checks, builds and interprets a package, and builds the first
[compiler in Hype](../hype/AGENTS.md) from source. It implements the
[bootstrap language](../../docs/DESIGN.md#implementation), the part of Hype that compiler is written in.
Keep the two in agreement on every branch. A change to either belongs in both when it affects the
shared language, its diagnostics, dumps or program behavior. The forms a program goes through are
[those of Hype](../hype/ARCHITECTURE.md), up to `Mir`.

- **Leave out of its package each file that holds what Hype alone checks**: one of the words `async` and
  `await`, an `extern` with a library's name, a variable of a library, a function that C calls or its
  type, the `@cases` of a test, a `bench`, an `f16`. The tokens tell, and the modules in the file's
  folder go with it, as rustc's library hid what the last compiler lacked behind
  [`cfg(not(bootstrap))`](https://rustc-dev-guide.rust-lang.org/building/bootstrapping/what-bootstrapping-does.html).
  So `std` is one package. Refused: a package of such files, to which `std` would export how it asks the
  system; an older `std` kept beside, each fix made twice. Cost: what one of them declares is an unknown
  name to every other file, and a struct given by value to a function of the system's library, and an `unsafe extern fn`
  named as a value, which no token tells, are errors. The parser takes them all, so `tests/cases/syntax/` holds both compilers to one tree.
- **Read an `impl` of a trait for `f16` as blank**, as it stands in the file of its trait, which the
  compiler needs. Refused: the type here too, for what the compiler does not use; an `impl` that may stand
  elsewhere, a rule of the language bent for a compiler. The files of `core` left out or read in part go
  whole into the compiler that is built.
- **Check `core` and `std` alone of the library**, as the compiler in Hype uses no other package of it.
  Cost: there is no second opinion on the check of `crypto`, `tls` and `http`.
- **Report `allow_effects` as an error**: the packages built here are one workspace, whose members are in no
  list. Refused: the key read and not held to, which would take a program that the language refuses with no
  word.
- **Have no `run`, `test` or formatter, and write no debug info**: the compiler in Hype has them, and is
  built without. Cost: the first `hype` is debugged by its functions' names alone.
- **Generate code in one pass over the `Mir`, every local in the frame**: no SSA form and no register
  allocator, which are Hype's. The result builds one compiler, and its output is what the optimized one is
  checked against. Cost: slow code.
- **Touch each page of the stack that a function takes, and the last word, on every system**, so that no step is
  over the page that guards the stack's end. GCC does so under
  [`-fstack-clash-protection`](https://gcc.gnu.org/onlinedocs/gcc/Instrumentation-Options.html). Refused: only
  on Windows, which needs it to grow the stack; only frames past a size, as a callee can stand below the page.
- **Leave what a program for others needs to Hype's backend.** Here `random_word` gives one number,
  `fault_entry` and `signal_return` give 0, the ELF file stays at one address and no program asks the
  processor for [what it needs](../../docs/DESIGN.md#implementation). Refused: what each takes of three
  systems, written a second time. Cost: on an older processor the first `hype` ends by a signal.

- **Use the C99 subset shared by TinyCC, GCC, Clang and MSVC.** [TinyCC](https://bellard.org/tcc/tcc-doc.html)
  has its own assembler and linker and a [bootstrap from source](https://github.com/fosslinux/live-bootstrap/blob/master/parts.rst).
  Keep it in both Linux lanes. TinyCC 0.9.27 on Arm64 can skip copying a structure argument
  when a later argument is a conditional expression, and writes one over the address of another argument
  where the call is itself an argument of calls that hold many values. Compute the conditional, or the
  inner call, before the call. It also
  miscompiles bit-fields on both architectures: pack a word by arithmetic.
- **Only the host C library and system APIs.** Keep the compiler buildable directly from the checked-in C sources.
  Fetch nothing, generate no required source at configure time and use CTest for the driver.
- **The driver owns I/O.** As in the [compiler in Hype](../hype/AGENTS.md#packages), each stage operates
  on data in memory.
- **Name of another folder of `src` only what stands before one's own**, which `tests/layers.cmake` holds: `base`,
  `source`, `target`, `syntax`, `manifest`, `sema`, `codegen`, `driver`. What a lower one needs of a higher one is
  handed to it, as the answers to system calls are to `interpret`.
- **The folders of `src/sema` have the names of the modules of `sema` in Hype**, so a change made in both is found in both by one name. Refused: an order held between them, or a project for each, as nearly all
  of `sema` is one cycle: to check a type may run a function, which is checked first.
- **Keep diagnostics on the `checks` target and promote warnings in the presets.**
  [CMake 4.5](https://cmake.org/cmake/help/v4.5/release/4.5.html) also diagnoses directory-wide
  directives. A plain build can use another compiler version without a new warning breaking it,
  as [OpenSSF recommends](https://best.openssf.org/Compiler-Hardening-Guides/Compiler-Options-Hardening-Guide-for-C-and-C++.html).

- **Round once at the requested width.** Use whole numbers for [decimal input](../../library/core/src/decimal.hype)
  and the [rounding interval](../../library/core/src/float_text.hype) for output as in core.
  A conversion through a host double can round an f32 twice.

- **Embed only the source bytes of `core` at build time.** Use the library in the checkout so changes reach the executable without keeping another copy.
  The small host tool builds with the same C compiler as the driver.
- **Use UTF-8 inside the driver.** The [Windows argument list](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-commandlinetoargvw)
  and file names cross the host boundary as UTF-16 so a source path need not fit a code page.
- **Write the executable in memory.** As in [Hype](../hype/link/AGENTS.md),
  the compiler owns its assembler and linker. The [PE loader](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format)
  takes base relocations and the [Mach-O loader](https://github.com/apple-oss-distributions/dyld/blob/main/include/mach-o/fixup-chains.h)
  takes chained fixups. Sign the latter with an [ad hoc CodeDirectory](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/cs_blobs.h)
  so a cross build requires no host signing tool.
- **Lower checked expressions once for execution and code generation.** Using the same basic
  blocks keeps evaluation order and cleanup independent of the target. `interpret` runs a whole program on
  them, answering the calls it makes of the system, which holds the backend to the checker's meaning.
- **An interpreted program has 8 MiB of stack, as a built one**, so one that calls itself without end is told of by both. It is blocks of the arena that double, and
  no call of the interpreter's own. Cost: a program that is near the end of its stack may pass the one and not the other, as their frames differ in size.

## Verification

Run from this folder. Each workflow configures, builds and tests in `build/c/<preset>` of the repository.
CI takes clang-format and clang-tidy 23 of [LLVM's packages](https://apt.llvm.org), as each release judges anew. Both clang-tidy and clangd read the Clang debug compilation database.
CI uses [Ubuntu's TinyCC package](https://packages.ubuntu.com/resolute/tcc) on both Linux architectures,
and its last release on Windows, with the headers of `winapi-full-for-0.9.27.zip`, which it is released beside, in its
`include`.
Use `cmake --workflow native` with the platform's default compiler. On Windows, select Ninja for TinyCC
with `cmake --preset tcc -G Ninja` before the first `cmake --workflow tcc`.

```sh
find src tests tools -type f \( -name '*.c' -o -name '*.h' \) -exec clang-format --dry-run -Werror {} + &&
cmake --workflow tcc &&
cmake --workflow gcc &&
cmake --workflow debug &&
run-clang-tidy -p ../../build/c/debug &&
cmake --workflow release
```

Each workflow runs the [shared corpus](../../tests/AGENTS.md). Hype alone runs cases with
`allow_effects` or files outside the bootstrap language, and `CMakeLists.txt` states how many of a suite: what
tells such a file also leaves out the tests that would show it to be wrong.

Then run the [harness](../../tests/harness/AGENTS.md#verification), which builds the `native` preset and
holds the bootstrap to the cases, to the programs it builds and to the compiler in Hype.

`encoding_test` holds each instruction of both processors to bytes that an assembler gave, on any host. A new form
takes a row there, its bytes by `llvm-mc -show-encoding` and not by what the compiler writes.

Run `cmake --workflow asan` for Clang's address and undefined behavior checks. CI also has that build compile the compiler in Hype, and holds what it writes to what
TinyCC's and Clang's builds write. No lane looks for data races, as the
compiler starts no thread.
Use `release-dev` for quick optimized builds and `release` for measurements. Both use LLD.
