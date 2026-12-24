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

## Verification

Run from this folder. Each workflow configures, builds and tests in `build/<preset>`.
Use clang-format 23. Both clang-tidy and clangd read the Clang debug compilation database.
CI uses [Ubuntu's TinyCC package](https://packages.ubuntu.com/resolute/tcc) alongside the runner's GCC and Clang.

```sh
find src tests -type f \( -name '*.c' -o -name '*.h' \) -exec clang-format --dry-run -Werror {} + &&
cmake --workflow tcc &&
cmake --workflow gcc &&
cmake --workflow debug &&
run-clang-tidy -p build/debug &&
cmake --workflow release
```

Run `cmake --workflow asan` for Clang's address and undefined behavior checks and
`cmake --workflow tsan` for data races. The two runtimes need separate executables.
Use `release-dev` for quick optimized builds and `release` for measurements. Both use LLD.
