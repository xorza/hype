# The C bootstrap

`bootstrap-c` explores building the compiler in Hype from a small C toolchain.
The [language design](../../docs/DESIGN.md#implementation) still names Rust as the reference.

- **Use the C99 subset shared by TinyCC, GCC and Clang.** [TinyCC](https://bellard.org/tcc/tcc-doc.html)
  has its own assembler and linker and a [bootstrap from source](https://github.com/fosslinux/live-bootstrap/blob/master/parts.rst).
  Its support for C99 is partial, so keep it in the gate alongside the stricter diagnostics of the other two.
- **Only the host C library.** Keep the compiler buildable directly from the checked-in C sources.
  Fetch nothing, generate no required source at configure time and use CTest for the driver.
- **Add a stage with its first implementation.** As in the [reference](../rust/AGENTS.md#crates),
  the driver owns I/O and a stage operates on data in memory.
- **Keep diagnostics on the `checks` target and promote warnings in the presets.**
  [CMake 4.5](https://cmake.org/cmake/help/v4.5/release/4.5.html) also diagnoses directory-wide
  directives. A plain build can use another compiler version without a new warning breaking it,
  as [OpenSSF recommends](https://best.openssf.org/Compiler-Hardening-Guides/Compiler-Options-Hardening-Guide-for-C-and-C++.html).

- **Embed only the source bytes of `core` at build time.** As in the [Rust driver](../rust/crates/driver/build.rs),
  use the library in the checkout so changes reach the executable without keeping another copy.
  The small host tool builds with the same C compiler as the driver.
- **Lower checked expressions once for execution and code generation.** As in the
  [reference](../rust/ARCHITECTURE.md), using the same basic blocks keeps evaluation order
  and cleanup independent of the target.

## Verification

Run from this folder. Each workflow configures, builds and tests in `build/<preset>`.
Use clang-format 23. Both clang-tidy and clangd read the Clang debug compilation database.
CI uses [Ubuntu's TinyCC package](https://packages.ubuntu.com/resolute/tcc) alongside the runner's GCC and Clang.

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

Run `cmake --workflow asan` for Clang's address and undefined behavior checks and
`cmake --workflow tsan` for data races. The two runtimes need separate executables.
Use `release-dev` for quick optimized builds and `release` for measurements. Both use LLD.
