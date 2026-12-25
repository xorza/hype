# musl, structs passed to C, long paths, letters' case, signals and benches

2026-12-24, at `305651cc`, on a high-end laptop CPU with x86-64 Linux. Nothing here was run on macOS or Windows.

## musl

- **A program that loads `libc.so.6` runs on musl once it names musl's loader.** One that calls `puts` and has two threads that each call `malloc` and
  `free` 200,000 times gave the right sums in 200 of 200 runs, after `/lib64/ld-linux-x86-64.so.2` was replaced in the file by
  `/lib/ld-musl-x86_64.so.1`. So musl answers to the names `libc.so.6` and `libpthread.so.0`, and has each function `std` asks for.
- The same file, unchanged and given to musl's loader as an argument, crashed after its first line in each of 12 runs. Why was not looked into, as no
  program is started so. By the loader it names it ran right in each of 3.
- By its [own list](https://wiki.musl-libc.org/functional-differences-from-glibc.html): a thread's stack is 128 KiB where none is asked for, and `std`
  asks for one; `dlclose` does nothing.

## A struct passed by value

| | In registers | Else |
| --- | --- | --- |
| [System V](https://gitlab.com/x86-psABIs/x86-64-ABI) | 16 bytes at most, each 8 in the kind of register of what they hold | On the stack |
| [Windows](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention) | 1, 2, 4 or 8 bytes, as an integer | A pointer to a copy |
| [AAPCS64](https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst) | 16 bytes at most, or up to four floats of one type, each in a register | A pointer to a copy |
| macOS on aarch64 | As AAPCS64, but for what is [packed on the stack](https://github.com/rust-lang/rust/blob/1.84.0/compiler/rustc_target/src/callconv/aarch64.rs) | |

A result that does not fit is written where the caller says: by the first argument on x86-64, by `x8` on aarch64.

## Long paths on Windows

- **The limit is 260 units with the zero at the end, and 248 for a folder that is made.** With `\\?\` before it a path has some 32,767, but is taken
  as it is written: no `/`, no `.` or `..`, and not relative
  ([Microsoft](https://learn.microsoft.com/en-us/windows/win32/fileio/maximum-file-path-limitation)).
- The manifest's `longPathAware` works only where the machine's registry says so too, by the same page.
- **Rust** asks `GetFullPathNameW` for the whole path and puts `\\?\` or `\\?\UNC\` before it, from 248 units on, in
  [`get_long_path`](https://github.com/rust-lang/rust/blob/1.84.0/library/std/src/sys/path/windows.rs). A relative path always goes that way, as it
  may grow.
- **Go** sets a bit in the process's own block, in `runtime/os_windows.go`, "not documented, but it's known to be used by Windows", and falls back to
  the prefix.

## Upper and lower case

By Unicode 18.0.0's `UnicodeData.txt`, `SpecialCasing.txt` and `CaseFolding.txt`:

- 1,525 characters have another in upper case and 1,508 in lower, in 213 and 195 runs of one distance, every character or every other: 3.3 KB at 8
  bytes a run.
- 104 become several, whatever stands around them, 103 in upper case, as `ß`, and `İ` in lower. 16 depend on what does or on the language: the final
  sigma, Turkish, Azeri and Lithuanian.
- The final sigma asks which characters are `Cased`, 163 runs, and `Case_Ignorable`, 468 runs. 330 characters are both.
- The whole folding is the lower case of the upper case for all but 174 characters in 5 runs: `ı`, `ẞ` and Cherokee.
- As built, 2026-12-25: a program that uses none of it keeps its size to the byte. One that prints its arguments grows from 42.1 KB to 51.2 with
  `to_upper`, 54.5 with `to_lower`, 54.7 with `fold_case` and 61.4 with all three, where `to_ascii_lower` takes it to 44.9. A check of one line
  takes 0.7 ms more, of 126. 1,601 characters have another in upper case in this version, 103 of them several, one of those past 16 bits.
- **Two characters that are a pair of cases stay one, and [folding](https://www.unicode.org/policies/stability_policy.html) is stable; the mappings
  may change.**

## A request to end

| | Asked by | What waits |
| --- | --- | --- |
| Linux | `SIGINT`, `SIGTERM` | [`signalfd`](https://man7.org/linux/man-pages/man2/signalfd.2.html), which asks that every thread hold the signal back, or a handler |
| macOS | The same | `EVFILT_SIGNAL` of [kqueue](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/man/man2/kqueue.2), which sees one that is ignored too |
| Windows | Ctrl-C, Ctrl-Break, the console closed, the user logged off, the machine shut down | A [function it calls](https://learn.microsoft.com/en-us/windows/console/handlerroutine), on a thread it makes. After the last three it ends the program in some 5 s |

- [Tokio](https://docs.rs/tokio/latest/tokio/signal/fn.ctrl_c.html) takes the signal for the rest of the program at the first call: "the default
  platform behavior will NOT be reset". [Go's `NotifyContext`](https://pkg.go.dev/os/signal#NotifyContext) has a function that gives it back.

## Benches

- **Go's `b.N` loop needed care that people did not take**: setup in the time, work the compiler removed.
  [`b.Loop`](https://go.dev/blog/testing-b-loop) mends both, by a rule of the compiler for that loop.
- **Rust's [`Bencher::iter`](https://doc.rust-lang.org/nightly/unstable-book/library-features/test.html),
  [Criterion](https://bheisler.github.io/criterion.rs/book/analysis.html) and
  [MoonBit](https://docs.moonbitlang.com/en/latest/language/benchmarks.html) take a closure**, and the first two count what it gives as used.
- **The noise of a run only adds**, so [the least](https://github.com/JuliaCI/BenchmarkTools.jl/blob/main/docs/src/manual.md) is a sound estimate, and
  the mean is moved by what is not the program's.
- [benchstat](https://pkg.go.dev/golang.org/x/perf/cmd/benchstat) compares medians by the Mann-Whitney test, asks for 10 runs at least, and advises
  that old and new run in turns.
