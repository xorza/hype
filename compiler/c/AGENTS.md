# The C bootstrap

`bootstrap-c` builds the compiler in Hype independently of Rust. It implements the same
[bootstrap language and commands](../../docs/DESIGN.md#implementation) as
[`bootstrap`](../rust/AGENTS.md). Keep the two in agreement on every branch. A change to either
belongs in both when it affects the language, diagnostics, dumps or program behavior.

- **Use the C99 subset shared by TinyCC, GCC, Clang and MSVC.** [TinyCC](https://bellard.org/tcc/tcc-doc.html)
  has its own assembler and linker and a [bootstrap from source](https://github.com/fosslinux/live-bootstrap/blob/master/parts.rst).
  Keep it in both Linux lanes. TinyCC 0.9.27 on Arm64 can skip copying a structure argument
  when a later argument is a conditional expression. Compute the conditional before the call.
- **Only the host C library and system APIs.** Keep the compiler buildable directly from the checked-in C sources.
  Fetch nothing, generate no required source at configure time and use CTest for the driver.
- **The driver owns I/O.** As in the [reference](../rust/AGENTS.md#crates), each stage operates
  on data in memory.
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

Each workflow runs the [shared corpus](../../tests/AGENTS.md). Hype alone runs cases with
`allow_effects` or files outside the bootstrap language.

Run the driver tests and [self-hosting suite](../rust/AGENTS.md#verification) from `compiler/rust`.
Use the absolute path of the C executable. For the Clang debug preset the commands are

```sh
c="$PWD/../c/build/debug/bootstrap-c"
HYPE_TEST_BOOTSTRAP="$c" cargo test --locked --all-features --package driver --test hype &&
HYPE_BOOTSTRAP_C="$c" cargo --locked gate-self
```

The second command starts with C even when a previous build of `hype` is available. It compares
the resulting compiler byte for byte with the one started by Rust and runs the self-hosting
tests with it. A failed C build fails the suite.

Run `cmake --workflow asan` for Clang's address and undefined behavior checks and
`cmake --workflow tsan` for data races. The two runtimes need separate executables.
Use `release-dev` for quick optimized builds and `release` for measurements. Both use LLD.
