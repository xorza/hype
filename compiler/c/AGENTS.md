# The C bootstrap

Develop and test the C bootstrap only on the `bootstrap-c` branch. Leave this directory
untouched on `master` and other branches, even if the C bootstrap fails to build or pass tests.

`bootstrap-c` explores building the compiler in Hype from a small C toolchain.
The [language design](../../docs/DESIGN.md#implementation) still names Rust as the reference.

- **Use the C99 subset shared by TinyCC, GCC, Clang and MSVC.** [TinyCC](https://bellard.org/tcc/tcc-doc.html)
  has its own assembler and linker and a [bootstrap from source](https://github.com/fosslinux/live-bootstrap/blob/master/parts.rst).
  Keep it in both Linux lanes. TinyCC 0.9.27 on Arm64 can skip copying a structure argument
  when a later argument is a conditional expression. Compute the conditional before the call.
- **Only the host C library and system APIs.** Keep the compiler buildable directly from the checked-in C sources.
  Fetch nothing, generate no required source at configure time and use CTest for the driver.
- **Add a stage with its first implementation.** As in the [reference](../rust/AGENTS.md#crates),
  the driver owns I/O and a stage operates on data in memory.
- **Keep diagnostics on the `checks` target and promote warnings in the presets.**
  [CMake 4.5](https://cmake.org/cmake/help/v4.5/release/4.5.html) also diagnoses directory-wide
  directives. A plain build can use another compiler version without a new warning breaking it,
  as [OpenSSF recommends](https://best.openssf.org/Compiler-Hardening-Guides/Compiler-Options-Hardening-Guide-for-C-and-C++.html).

- **Round once at the requested width.** Use whole numbers for [decimal input](../../library/core/src/decimal.hype)
  and the [rounding interval](../../library/core/src/float.hype) for output as in core.
  A conversion through a host double can round an f32 twice.

- **Embed only the source bytes of `core` at build time.** As in the [Rust driver](../rust/crates/driver/build.rs),
  use the library in the checkout so changes reach the executable without keeping another copy.
  The small host tool builds with the same C compiler as the driver.
- **Use UTF-8 inside the driver.** The [Windows argument list](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-commandlinetoargvw)
  and file names cross the host boundary as UTF-16 so a source path need not fit a code page.
- **Write the executable in memory.** As in the [reference](../rust/crates/codegen/AGENTS.md),
  the compiler owns its assembler and linker. The [PE loader](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format)
  takes base relocations and the [Mach-O loader](https://github.com/apple-oss-distributions/dyld/blob/main/include/mach-o/fixup-chains.h)
  takes chained fixups. Sign the latter with an [ad hoc CodeDirectory](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/cs_blobs.h)
  so a cross build requires no host signing tool.
- **Lower checked expressions once for execution and code generation.** As in the
  [reference](../rust/ARCHITECTURE.md), using the same basic blocks keeps evaluation order
  and cleanup independent of the target.

## Verification

Run from this folder. Each workflow configures, builds and tests in `build/<preset>`.
Use clang-format 23. Both clang-tidy and clangd read the Clang debug compilation database.
CI uses [Ubuntu's TinyCC package](https://packages.ubuntu.com/resolute/tcc) on both Linux architectures.
Use `cmake --workflow native` with the platform's default compiler. On Windows, select Ninja for TinyCC
with `cmake --preset tcc -G Ninja` before the first `cmake --workflow tcc`.

```sh
find src tests tools -type f \( -name '*.c' -o -name '*.h' \) -exec clang-format --dry-run -Werror {} + &&
cmake --workflow tcc &&
cmake --workflow gcc &&
cmake --workflow debug &&
run-clang-tidy -p build/debug &&
cmake --workflow release
```

For the full shared corpus, configure with `cmake --preset debug -B build/parity -DHYPE_FULL_CORPUS=ON`,
then run `cmake --build build/parity` and `ctest --test-dir build/parity`. This includes cases the C
compiler still fails. As in the [Rust gate](../rust/AGENTS.md#verification), the compiler in Hype
alone runs cases with a file the bootstrap leaves out.

The driver tests also run directly against C. In `compiler/rust`, run
`HYPE_TEST_BOOTSTRAP="$PWD/../c/build/debug/bootstrap-c" cargo test --package driver --test hype --all-features`.

To start the [self-hosting suite](../rust/AGENTS.md#verification) at the C compiler on a supported
host, run `HYPE_BOOTSTRAP_C="$PWD/../c/build/debug/bootstrap-c" cargo gate-self` from `compiler/rust`. This
bypasses the kept compiler, runs the tests with the result, and compares its bytes with the build
started by Rust. A failed C build fails the suite.

Run `cmake --workflow asan` for Clang's address and undefined behavior checks and
`cmake --workflow tsan` for data races. The two runtimes need separate executables.
Use `release-dev` for quick optimized builds and `release` for measurements. Both use LLD.
