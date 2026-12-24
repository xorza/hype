# Long paths on Windows

A path of 260 units or more fails there and nowhere else. How others do it is
[here](research/2026-12-24-c-musl-paths-case-bench.md#long-paths-on-windows).

Mine, to be refused:

- **A path that is long, or relative, is made whole by `GetFullPathNameW`, and gets `\\?\` before it where the whole has 248 units or more with the
  zero at its end**, `\\?\UNC\` where it is a share's. As [Rust](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/path/windows.rs)
  does, by documented calls alone. The call takes [a path of any length](https://learn.microsoft.com/en-us/dotnet/standard/io/file-path-formats). A
  short path from a drive's root or that begins with two separators goes as it is, and so does an empty one. Of a long one that begins with `\\.\`,
  `\\?\` takes the place of that. What the call gives with `\\?\` or `\??\` before it gets no second one.
  - Refused: Go's bit in the process's own block, "not documented"; the manifest's `longPathAware`, which works only where the machine's owner has set
    the registry too; the prefix on every path, by which `/` and `..` mean something else.
  - Cost: a call for each relative path, which asks no disk.
- **It stands in the one place that makes a path UTF-16**, `new_wide_path`, so every operation has it, and a program sees nothing of it: no path that
  `Fs` gives has a prefix.
- **A path that begins with `\\?\` or `\??\` is left as it is**, a `/` or `..` in it too.
- **`list` puts `\*` after the path before it is made whole**, as Rust does, so a `/` at its end is no second separator.
- **Whether a name above is a file's is asked from after the root on**, past `\\?\C:\` or `\\?\UNC\server\share\`.
- **The buffer has room for the longest path `Fs` takes, after the longest folder a program runs in**: 4,400 units. What does not fit is an
  `InvalidPath`, and where `GetFullPathNameW` fails, its error is given.
- **A child's `folder` is made whole and never gets the prefix**, which Windows [does not take there](https://bugs.python.org/issue36213). One whose
  whole has more than 258 units is an `InvalidPath`, before the system is asked. Cost: `hype test` runs no test of a package in such a folder.
- **A child's `program` gets the prefix as any path**, as [Bazel](https://bazel.googlesource.com/bazel/+/refs/heads/release-9.2.0rc1%5E%21/) starts
  one. Microsoft's page does not say so, so CI's Windows is the proof.

One batch. The interpreter in Rust answers `GetFullPathNameW` too, by `std::path::absolute`, or each case of `tests/run/` that names a file fails
there. A `test` of `fs.hype`, as the interpreter neither renames nor takes a folder away, makes, writes, lists, renames and removes a path of 300
characters in several names, whole and relative, with a `/` at its end and a `..` in it, and a folder and a file of each length from 240 to 262.
`tests/packages/children` starts a program at such a path, and is told `InvalidPath` for such a folder.
