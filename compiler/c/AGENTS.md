# The compiler in C

**The C compiler serves only `build` and `check`.** `bootstrap-c` builds the first `hype` from source and independently compiles the full [language](../../docs/DESIGN.md#implementation) for every target. The shared suites compare `check --dump hir` and `check --dump mir` on both compilers, including test and benchmark bodies.

- **Compile from local source on every invocation.**
- **Emit machine code directly from MIR.**
- **Take every source file whole.** Removing a file or part of one by the tokens in it hides syntax errors, changes name resolution and prevents an independent check of the library.
- **`interpret` and `texts` are for the tests alone.** The harness checks program behavior against the MIR interpreter and syntax against the parser. The compiler keeps the MIR evaluator for `comptime`. `interpret --build` also writes the executable of the program that it runs, as `build` does, so a case is checked once for both.
- **`driver/files.c` stands between a program's packages and the disk**, so that `check --stdin`, which no help names, and `interpret --stdin` take packages as one text on the standard input, in the [form of a case](../../tests/AGENTS.md). The files that are given are all that the current folder holds, and what lies outside it, as the library, is read of the disk. The thousands of changed packages that the harness checks and runs are so written nowhere.
- **Touch each page of the stack that a function takes, and the last word, on every system**, so that no step is over the page that guards the stack's end. GCC does so under [`-fstack-clash-protection`](https://gcc.gnu.org/onlinedocs/gcc/Instrumentation-Options.html).
  - Refused: only on Windows, which needs it to grow the stack.
- **Use the C99 subset shared by TinyCC, GCC, Clang and MSVC.** [TinyCC](https://bellard.org/tcc/tcc-doc.html) has its own assembler and linker and a [bootstrap from source](https://github.com/fosslinux/live-bootstrap/blob/master/parts.rst). Keep it in both Linux lanes. TinyCC 0.9.27 on Arm64 skips copying a structure argument where the last argument is an `&&`, an `||` or a conditional whose two results are each 0, 1 or a comparison, as [its jumps are joined after the copy](https://repo.or.cz/tinycc.git/commit/b5d4b908), and an enum constant is such a 0 or 1 too. It also writes one over the address of another argument where the call is itself an argument of calls that hold many values. Compute the conditional, or the inner call, before the call. It also miscompiles bit-fields on both architectures: pack a word by arithmetic. An array whose structs are given by calls states its length, as 0.9.27 counts such a struct as one field.
- **A value is whole from where it is declared**, so a mistake gives the same wrong answer on every run and on every compiler, or none at all. A local variable has an initializer; a pointer with no target is `NULL`; a struct is given its fields by name, as C sets the rest to zero, or is `{0}`. What the arena gives is written by the next statement: one object by an assignment of all of it, an array by a loop or `memset`. Room for more than there is yet, with a count of what is, is written as the count grows, and is not read past it. Two are exempt: the rows of the generated `width.inc`, and an `extern` declaration.
  - Refused: an arena that clears all it gives, by which a forgotten field is a zero that no tool can tell from a meant one.
- **The arena of the program only grows, and what a pass works on lies in one of its own**, on the stack of who runs it. A type, and the arguments of one, lie with the program, as others may keep them. What takes back to a mark is a `Scratch`, which no function that keeps anything is given.
- **Where zero is a value, what is absent is `SIZE_MAX`**, as the slot of a local, whose zero is the result, or a place in the image, and it is looked at before use. `placed` in [`image.c`](src/codegen/image.c) does so for every address that is written into code, in every build, as a program with a wrong one builds and runs. Zero stays for what is never zero, as the slot of a binding.
- **Declarations are read with the names of values in place of these, and each value is computed where a type first needs it**, as in Hype, whose [`settle.hype`](../hype/sema/src/drive/settle.hype) is the same step. A field, a name for a type and the default of a parameter are all read so, by `declared_as`. One read otherwise is computed too early, by which a wrong program was accepted.
- **Only the host C library and system APIs.** Keep the compiler buildable directly from the checked-in C sources. Fetch nothing, and generate no required source at configure time.
- **A manifest with `Git(…)` or `pins` is refused, on purpose**, as this compiler is there to build `hype`, whose packages all lie in folders, and to fetch one takes TLS, HTTP and the format of `git`.
- **A `gpu fn` is checked, and no shader is written**: a build that comes to one says so. What this compiler is there to build is `hype`, which has none.
- **The driver owns I/O.** As in the [compiler in Hype](../hype/AGENTS.md#packages), each stage operates on data in memory.
- **What a file uses it includes itself, and a header declares what the file of its name defines**, so the includes of a file say what it needs. clang-tidy holds the one and the harness the other.
  - A header names each by its path from `src`, and a source one of its own folder by its file alone. A name alone in a header is [looked for on Windows](https://learn.microsoft.com/en-us/cpp/preprocessor/hash-include-directive-c-cpp) beside each file that led to the header too, and two folders may have a file of one name.
- **The folders of `src` stand in an order, and each includes from those before it**, which `a_folder_includes_from_those_before_it` of the harness holds, so no two need each other. What a lower one needs of a higher one is handed to it, as the answers to system calls are to `interpret`.
- **The folders of `src/sema` have the names of the modules of `sema` in Hype**, so a change made in both is found in both by one name. They stand in an order as well, held by the same test.
  - Against it goes what a type needs as it is met, which the language has as a circle: a type names a value, a function computes it, and a function has types. So every folder may include two headers, `resolve/on_demand.h`, by which a declaration is read, and `drive/compute.h`, by which a value is computed.
  - Refused: function pointers in `Checked` that a higher folder fills in. No include would go up, and the one thing a reader has to know would be hidden.
- **A part of `sema` has the shape that it has in Hype, where nothing speaks against it**, as the two are held to the same words. A reader of one finds the other, and a place where they differ shows.
  - Refused: types that are interned, an index of impls and a table of names, which Hype has. A check of the compiler in Hype takes 2 s here and spends a few percent on each, for changes at hundreds of places.
- **An instruction of the MIR holds its type, its operands and its data by itself.**
  - Cost: it takes 112 bytes where 64 would do, by which a build of the compiler in Hype peaks at 1,303 MiB and not at 1,219.
- **Each emitter walks the MIR by itself, and a rule that both follow is in [`code.h`](src/codegen/code.h)**, as how a value is passed or what a check that fails says.
  - Refused: one walk for both. It needs a table of some 22 functions, and what differs is most of each.
- **The format of an executable converts an address once**, into `Sites`, which are as far from the code as in memory, so no emitter knows where a file keeps the data.
- **Keep diagnostics on the `checks` target and promote warnings in the presets.** A plain build can use another compiler version without a new warning breaking it, as [OpenSSF recommends](https://best.openssf.org/Compiler-Hardening-Guides/Compiler-Options-Hardening-Guide-for-C-and-C++.html).
- **Round once at the requested width.** Use whole numbers for [decimal input](../../library/core/src/decimal.hype) and the [rounding interval](../../library/core/src/float_text.hype) for output as in core.
- **Keep a single MIR for each async body through checking.** Lay out what survives each wait before turning waits into ordinary instructions for the interpreter and both emitters. This keeps the [shared MIR](../../tests/AGENTS.md) independent of the machine and gives every execution the same frame.
- **A check releases a concrete body after checking its calls.** Keep the templates, the bodies that determine frame layouts and what the interpreter needs. The [memory limits](../../tests/harness/tests/hype/limits.rs) cover a check of the whole library.
- **Embed only the source bytes of `core` and `std` at build time.** Use the library in the checkout so changes reach the executable without keeping another copy.
- **Read `std` where some package may need it**, by [the same rule](../hype/packages/AGENTS.md) as the compiler in Hype, and again with it to say which `use` brings a name.
- **Use UTF-8 inside the driver.** The [Windows argument list](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-commandlinetoargvw) and file names cross the host boundary as UTF-16 so a source path need not fit a code page.
- **Write the executable in memory.** Sign a Mach-O file with an [ad hoc CodeDirectory](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/cs_blobs.h) so a cross build requires no host signing tool.
- **Lower checked expressions once for execution and code generation.** Using the same basic blocks keeps evaluation order and cleanup independent of the target. `interpret` runs a whole program on them, answering the calls it makes of the system, which holds the backend to the checker's meaning.
- **An interpreted program has 8 MiB of stack, as a built one**, so one that calls itself without end is told of by both.
  - Cost: a program that is near the end of its stack may pass the one and not the other, as their frames differ in size.
- **The bodies of `core` and `std` are checked as they are reached** where nobody asks for the two, as the compiler in Hype has it for a [dependency that is known to be right](../hype/driver/AGENTS.md#what-the-compiler-made). An error in one would be of the compiler. To read what a function takes and gives reaches nothing: a call does, and what the backend needs of the runtime where there is a program to start.
  - Refused: a cache, by which this compiler would no longer start from source.

## Verification

Run from this folder, for each change:

```sh
find src tests tools -type f \( -name '*.c' -o -name '*.h' \) -exec clang-format --dry-run -Werror {} + &&
(cd ../../tests/harness && cargo gate-test)
```

`cmake --workflow native` builds with the platform's default compiler. Each workflow configures and builds in `build/c/<preset>` of the repository, and the [harness](../../tests/harness/AGENTS.md) tests what it built. On Windows, select Ninja for TinyCC with `cmake --preset tcc -G Ninja` before the first `cmake --workflow tcc`. Use `release-dev` for quick optimized builds and `release`, for measurements, both of Clang.

- **The harness alone tests this compiler**, by the same functions as the one in Hype. What is written in C, `units` and, with a sanitizer, `arena_test`, are programs that it starts, as they look at what no command line reaches. `HYPE_BOOTSTRAP` names another build to test: `HYPE_BOOTSTRAP=$PWD/../../build/c/asan/bootstrap-c cargo gate-test`. The user's choice.
- **A machine judges the `native` build before a push, and CI TinyCC's**, as this compiler is there to shorten the chain of trust, and TinyCC is the link before it. CI judges Clang's `asan` and `msan` too, each in a job, and in another, `checks-c`, runs clang-tidy over `debug` and holds what `release` writes to what TinyCC's build does, on every push. The user's choice. For a change that may hang on it, run `cmake --workflow debug`, the harness on it and `run-clang-tidy -p ../../build/c/debug` first.
  - Cost: what only another compiler or clang-tidy finds is told after the push. TinyCC's build is asked before one by `cmake --workflow tcc` and `HYPE_BOOTSTRAP=$PWD/../../build/c/tcc/bootstrap-c cargo gate-test`.
- **A new feature takes a [case](../../tests/AGENTS.md) for both compilers**, and a new form of an instruction a row in [`units`](tests/units/), which holds each to bytes that an assembler gave: by `llvm-mc -show-encoding`, and not by what the compiler writes.
- **CI pins its compilers.** It takes clang-format and clang-tidy 23 of [LLVM's packages](https://apt.llvm.org), as each release judges anew. Both clang-tidy and clangd read the Clang debug compilation database. On Windows it takes both of [LLVM's archive](https://github.com/llvm/llvm-project/releases), at a version and held to a hash, and gives clang-tidy the two sources that are for Windows alone. It uses [Ubuntu's TinyCC package](https://packages.ubuntu.com/resolute/tcc) on both Linux architectures, and its last release on Windows, with the headers of `winapi-full-for-0.9.27.zip`, which it is released beside, in its `include`.
- **`--metrics`, which no help names, ends what a command says with what each stage took**, in the lines and by the names that the one in Hype has. The harness [collects them](../../tests/harness/AGENTS.md#where-the-time-goes).

### Sanitizers and warnings

- **`asan` finds bad addresses and undefined behavior.** Run `cmake --workflow asan` and the harness on it, with `ASAN_OPTIONS=exitcode=99 UBSAN_OPTIONS=exitcode=99`. CI also has that build compile the compiler in Hype, and holds what it writes to what TinyCC's and Clang's builds write.
- **`msan` finds reads of memory that nothing wrote**, by Clang's [MemorySanitizer](https://clang.llvm.org/docs/MemorySanitizer.html), on Linux. Run `cmake --workflow msan` and the harness on it, with `MSAN_OPTIONS=exitcode=99`. CI does with that build what it does with `asan`'s.
- **The arena tells both sanitizers what it gives and takes back**, as LLVM's [own does](https://github.com/llvm/llvm-project/blob/main/llvm/include/llvm/Support/Allocator.h).
- **MemorySanitizer tells where a value is read and not where it was made.**
  - Refused: `-fsanitize-memory-track-origins`, by which a check of the compiler in Hype takes 11.1 s of processor time and not 7.0.
- **Every build of GCC and Clang has `-fstrict-flex-arrays=3`**, as UBSan else takes [any array that ends a struct](https://clang.llvm.org/docs/ClangCommandLineReference.html#cmdoption-clang-fstrict-flex-arrays) for one of no fixed length and checks no index into it.
- **Clang has `-Weverything`, less what [`checks.cmake`](cmake/checks.cmake) names with its reason**, so a new check of it is met and then taken or refused. The user's choice.
  - Cost: a new version of Clang may fail a build of the presets, for which LLVM [advises against it](https://clang.llvm.org/docs/UsersManual.html#enabling-all-diagnostics).
- **No other analyzer runs.**
  - Refused: GCC's `-fanalyzer` and MSVC's `/analyze`, some 30 each, nearly all of pointers that are never null; `-fsanitize=integer`, which ends at a hash that wraps as it is meant to; TypeSanitizer, for which memory that the arena gives a second time keeps the type of its first object; AddressSanitizer's pairs of pointers, which end at a loop that compares none.
- **`-Wconditional-uninitialized` is on beside the sanitizer**, as each finds what the other does not: the one a path that no case takes, the other a read through a pointer. Neither can tell a zero that is wrong.
- **No lane checks for data races**, as the compiler works on one thread.
