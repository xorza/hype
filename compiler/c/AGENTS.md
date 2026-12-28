# The compiler in C

**The C compiler serves only `build` and `check`.** `bootstrap-c` builds the first `hype` from source and
independently compiles the full [language](../../docs/DESIGN.md#implementation) for every target.
Keep the two compilers in agreement on source files, diagnostics and program behavior.
The shared suites compare `check --dump hir` and `check --dump mir` on both compilers, including test and benchmark bodies.

- **Compile from local source on every invocation.** The compiler in Hype owns package fetching and editing,
  running programs, tests and benchmarks, formatting, the language server, debug information and compiler caches.
  Keeping these tools in one implementation limits the cost of maintaining the independent compiler.
- **Emit machine code directly from MIR.** The optimizer, its IR dump and its verification belong to the compiler in Hype.
  Comparing results with simple code gives an independent check on optimization. Both decisions follow [Implementation](../../docs/DESIGN.md#implementation).
- **Take every source file whole.** Removing a file or part of one by the tokens in it hides syntax errors, changes name
  resolution and prevents an independent check of the library. The [shared cases](../../tests/AGENTS.md) apply to both compilers.
- **Build `interpret` and `texts` only for tests.** The harness checks program behavior against the MIR interpreter
  and syntax against the parser. A build with `HYPE_TEST_TOOLS=OFF` omits both tools. The compiler keeps
  the MIR evaluator for `comptime`. `interpret --build` also writes the executable of the program that it runs, as `build` does, so a case is checked once for both.
- **`driver/given.c` stands between a program's packages and the disk**, so that `check --stdin`, which no help names, and `interpret --stdin` take packages as one text on the standard input, in the
  [form of a case](../../tests/AGENTS.md). The files that are given are all that the current folder holds, and what lies outside it, as the library, is read of the disk. The thousands of changed packages
  that the harness checks and runs are so written nowhere. Go's [`-overlay`](https://pkg.go.dev/cmd/go#hdr-Compile_packages_and_dependencies) and rustc's
  [`FileLoader`](https://doc.rust-lang.org/beta/nightly-rustc/rustc_span/source_map/trait.FileLoader.html) stand at the same place. Refused: the files given laid over those of the disk, by which what is left in a folder
  is read too; an argument, which Windows bounds at [32,767 characters](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw).
- **Touch each page of the stack that a function takes, and the last word, on every system**, so that no step is
  over the page that guards the stack's end. GCC does so under
  [`-fstack-clash-protection`](https://gcc.gnu.org/onlinedocs/gcc/Instrumentation-Options.html). Refused: only
  on Windows, which needs it to grow the stack; only frames past a size, as a callee can stand below the page.
- **Use the C99 subset shared by TinyCC, GCC, Clang and MSVC.** [TinyCC](https://bellard.org/tcc/tcc-doc.html)
  has its own assembler and linker and a [bootstrap from source](https://github.com/fosslinux/live-bootstrap/blob/master/parts.rst).
  Keep it in both Linux lanes. TinyCC 0.9.27 on Arm64 can skip copying a structure argument
  when a later argument is a conditional expression, and writes one over the address of another argument
  where the call is itself an argument of calls that hold many values. Compute the conditional, or the
  inner call, before the call. It also
  miscompiles bit-fields on both architectures: pack a word by arithmetic.
- **A value is whole from where it is declared**, so a mistake gives the same wrong answer on every run and on every compiler, or none at all.
  A local variable has an initializer; a pointer with no target is `NULL`; a struct is given its fields by name, as C sets the rest to zero, or is `{0}`.
  What the arena gives is written by the next statement: one object by an assignment of all of it, an array by a loop or `memset`. Room for more than there is yet, with a count of what is, is written as the count grows, and is not read past it.
  Two are exempt: the rows of the generated `width.inc`, and an `extern` declaration. Refused: an arena that clears all it gives, by which a forgotten field is a zero that no tool can tell from a meant one.
- **Where zero is a value, what is absent is `SIZE_MAX`**, as the slot of a local, whose zero is the result, or a place in the image, and it is looked at before use.
  `placed` in [`image.c`](src/codegen/image.c) does so for every address that is written into code, in every build, as a program with a wrong one builds and runs. Zero stays for what is never zero, as the slot of a binding.
- **Declarations are read with the names of values in place of these, and each value is computed where a type first needs it**, as in Hype, whose [`settle.hype`](../hype/sema/src/drive/settle.hype) is the same step.
  A field, a name for a type and the default of a parameter are all read so, by `declared_as`. One read otherwise is computed too early, by which a wrong program was accepted. Refused: an order of the structs that is found first, as what a value needs is known only as it is computed.
- **Only the host C library and system APIs.** Keep the compiler buildable directly from the checked-in C sources.
  Fetch nothing, generate no required source at configure time and use CTest for the driver.
- **The driver owns I/O.** As in the [compiler in Hype](../hype/AGENTS.md#packages), each stage operates
  on data in memory.
- **A folder of `src` includes from the folders that the harness lists for it**, in `a_folder_includes_from_what_is_listed_for_it`, and no two need each other. What a lower one needs of a higher one is
  handed to it, as the answers to system calls are to `interpret`. Refused: a library of CMake for each, by which a call or an include
  of a higher one still builds, as all share one folder of includes and are linked into one program; a root of includes for each, as `src/base/base/arena.h`, by which some 200 files move for what the test holds.
- **The folders of `src/sema` have the names of the modules of `sema` in Hype**, so a change made in both is found in both by one name. Refused: an order held between them, or a project for each, as nearly all
  of `sema` is one cycle: to check a type may run a function, which is checked first.
- **Keep diagnostics on the `checks` target and promote warnings in the presets.**
  [CMake 4.5](https://cmake.org/cmake/help/v4.5/release/4.5.html) also diagnoses directory-wide
  directives. A plain build can use another compiler version without a new warning breaking it,
  as [OpenSSF recommends](https://best.openssf.org/Compiler-Hardening-Guides/Compiler-Options-Hardening-Guide-for-C-and-C++.html).

- **Round once at the requested width.** Use whole numbers for [decimal input](../../library/core/src/decimal.hype)
  and the [rounding interval](../../library/core/src/float_text.hype) for output as in core.
  A conversion through a host double can round an f32 twice.

- **Keep a single MIR for each async body through checking.** Lay out what survives each wait before turning
  waits into ordinary instructions for the interpreter and both emitters. This keeps the [shared MIR](../../tests/AGENTS.md)
  independent of the machine and gives every execution the same frame.
- **A check releases a concrete body after checking its calls.** Keep the templates, the bodies that determine frame layouts
  and what the interpreter needs. The [memory limits](../../tests/harness/tests/hype/limits.rs) cover a check of the whole library.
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

- **`--proven <package>`, which no help names, has what a dependency of that name reaches checked, and no more of it**, as `core` is and as the compiler in Hype has it for a [dependency that is known to be right](../hype/driver/AGENTS.md#what-the-compiler-made).
  The [harness](../../tests/harness/AGENTS.md) asks it of `hype.std` for its cases, most of whose cost was a check of it whole. The compiler takes nobody's word but the caller's, keeps nothing and knows no name. Refused: a cache, by which this compiler would no longer
  start from source; a check of many cases as one program, by which the executable of each is not made as `build` makes it. Cost: the functions of a program stand in another order.

## Verification

Run from this folder. Each workflow configures and builds in `build/c/<preset>` of the repository, and the [harness](../../tests/harness/AGENTS.md) tests what it built.
CI takes clang-format and clang-tidy 23 of [LLVM's packages](https://apt.llvm.org), as each release judges anew. Both clang-tidy and clangd read the Clang debug compilation database.
On Windows it takes both of [LLVM's archive](https://github.com/llvm/llvm-project/releases), at a version and held to a hash, and gives clang-tidy the two sources that are for Windows alone.
CI uses [Ubuntu's TinyCC package](https://packages.ubuntu.com/resolute/tcc) on both Linux architectures,
and its last release on Windows, with the headers of `winapi-full-for-0.9.27.zip`, which it is released beside, in its
`include`.
Use `cmake --workflow native` with the platform's default compiler. On Windows, select Ninja for TinyCC
with `cmake --preset tcc -G Ninja` before the first `cmake --workflow tcc`.

```sh
find src tests tools -type f \( -name '*.c' -o -name '*.h' \) -exec clang-format --dry-run -Werror {} + &&
(cd ../../tests/harness && cargo gate-test)
```

A new feature takes a [case](../../tests/AGENTS.md) for both compilers.

- **The harness alone tests this compiler**, by the same functions as the one in Hype. What is written in C, `encoding_test`, `float_test`, `intern_test`, `path_test` and, with a sanitizer, `arena_test`, are programs that it starts,
  as they look at what no command line reaches. `HYPE_BOOTSTRAP` names another build to test: `HYPE_BOOTSTRAP=$PWD/../../build/c/asan/bootstrap-c cargo gate-test`. The user's choice. Refused: `ctest`, with a second reader of the cases in CMake. Cost: its tests need cargo.
- **`--metrics`, which no help names, ends what a command says with what each stage took**, in the lines and by the names that the one in Hype has. All arenas take from one `Memory`, which counts: a block is what one asks of an arena, and the heap is the chunks that they have. The harness [collects them](../../tests/harness/AGENTS.md#where-the-time-goes).

- **TinyCC's build is the one that a machine judges before a push**, as this compiler is there to shorten the chain of trust, and TinyCC is the
  link before it. CI judges Clang's `debug`, `asan`, `msan` and `release`, each in a job, and runs clang-tidy in another, `checks-c`, on every push. The user's choice. Refused: all of them on each machine, where the same cases ran five times, some 90 s
  [of the gate](../../docs/research/2026-12-28-gate.md). Cost: what only another compiler or clang-tidy finds is told after the push. For a change that may hang on it, run `cmake --workflow debug`, the harness on it and
  `run-clang-tidy -p ../../build/c/debug` first.

`encoding_test` holds each instruction of both processors to bytes that an assembler gave, on any host. A new form
takes a row there, its bytes by `llvm-mc -show-encoding` and not by what the compiler writes.

Run `cmake --workflow asan` and the harness on it, with `ASAN_OPTIONS=exitcode=99 UBSAN_OPTIONS=exitcode=99`, for Clang's address and undefined behavior checks. CI also has that build compile the compiler in Hype, and holds what it writes to what
TinyCC's and Clang's builds write.

Run `cmake --workflow msan` and the harness on it, on Linux, with `MSAN_OPTIONS=exitcode=99`, for reads of memory that nothing wrote, by Clang's [MemorySanitizer](https://clang.llvm.org/docs/MemorySanitizer.html). CI does with that build what it does with `asan`'s.

- **The arena tells both sanitizers what it gives and takes back**, as LLVM's [own does](https://github.com/llvm/llvm-project/blob/main/llvm/include/llvm/Support/Allocator.h). Without it what a second object leaves unwritten reads as the first one's bytes, which were written. `arena_test` holds it to that.
- **MemorySanitizer tells where a value is read and not where it was made.** Refused: `-fsanitize-memory-track-origins`, by which a check of the compiler in Hype takes 11.1 s of processor time and not 7.0. To look for one, add it by `CFLAGS` in a build folder of its own.
- **Every build of GCC and Clang has `-fstrict-flex-arrays=3`**, as UBSan else takes [any array that ends a struct](https://clang.llvm.org/docs/ClangCommandLineReference.html#cmdoption-clang-fstrict-flex-arrays) for one of no fixed length and checks no index into it.
- **Clang has `-Weverything`, less what [`checks.cmake`](cmake/checks.cmake) names with its reason**, so a new check of it is met and then taken or refused. The user's choice. Refused: a list of what is on, by which nobody hears of a new one.
  Cost: a new version of Clang may fail a build of the presets, for which LLVM [advises against it](https://clang.llvm.org/docs/UsersManual.html#enabling-all-diagnostics).
- **No other analyzer runs.** Of what they told of this compiler, none that was looked into was a mistake. Refused: GCC's `-fanalyzer` and MSVC's `/analyze`, some 30 each, nearly all of pointers that are never null;
  `-fsanitize=integer`, which ends at a hash that wraps as it is meant to; TypeSanitizer, for which memory that the arena gives a second time keeps the type of its first object; AddressSanitizer's pairs of pointers, which end at a loop that compares none.
- **`-Wconditional-uninitialized` is on beside the sanitizer**, as each finds what the other does not: the one a path that no case takes, the other a read through a pointer. Neither can tell a zero that is wrong.
- **No lane checks for data races**, as the compiler works on one thread. ThreadSanitizer comes with the second one.

Use `release-dev` for quick optimized builds and `release` for measurements. Both use LLD.
