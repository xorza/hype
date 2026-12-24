# Long paths on Windows

A path of 260 units or more fails there and nowhere else. How others do it is
[here](research/2026-12-24-c-musl-paths-case-bench.md#long-paths-on-windows).

Mine, to be refused:

- **A path that is long, or relative, is made whole by `GetFullPathNameW`, and gets `\\?\` before it where the whole has 248 units or more**,
  `\\?\UNC\` where it is a share's. As [Rust](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/path/windows.rs) does, by documented
  calls alone. A short path from a drive's root goes as it is.
  - Refused: Go's bit in the process's own block, "not documented"; the manifest's `longPathAware`, which works only where the machine's owner has set
    the registry too; the prefix on every path, by which `/` and `..` mean something else.
  - Cost: a call for each relative path, which asks no disk.
- **It stands in the one place that makes a path UTF-16**, `new_wide_path`, so every operation has it, and a program sees nothing of it: no path that
  `Fs` gives has a prefix.
- **A path that begins with `\\?\` is left as it is.**
- **A child's `folder` keeps the system's limit** if Windows does not take the prefix there, and is then an `InvalidPath`. That, and a child's
  `program`, are tried on Windows first, as nothing here was.

One batch, with a case of `tests/run/` that makes, writes, lists, renames and removes a path of 300 characters, whole and relative, on each system.
