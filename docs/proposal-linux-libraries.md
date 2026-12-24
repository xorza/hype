# Libraries on Linux, and a library other than the system's on macOS

A program on Linux may call a function of a C library, and one on macOS a function of any library. In the compiler in Hype alone, as
`DESIGN.md` has it of a new feature. The facts are
[measured](research/2026-12-24-linking-layouts-two-compilers.md#what-a-c-library-asks-of-the-program-that-loads-it).

```
unsafe extern "libsqlite3.so.0" fn sqlite3_libversion_number() -> i32
```

## Decided one by one

- **An `extern` with no name stays an error on Linux**, which now says to name the library, `"libc.so.6"`. Refused: that name for it, as Linux has no
  one library that is the system's. Cost: a function of both C libraries is declared once for macOS and once for Linux.
- **No executable is put at a random address for now.** [What to find out](unbuilt.md#more-targets) is noted.

## Decided by the facts

- **An executable loads a library only where it reaches a function of it**, as on Windows. Every other one stays static and runs on any
  Linux.
- **One that does is for glibc**, and does not run on Alpine, which has musl. Refused for now: a target `x86_64-linux-musl`, until
  somebody needs one.
- **It starts through `__libc_start_main` and ends through `exit`**, or a library is not set up and what C printed is lost.
- **Its threads start by `pthread_create`**, as a bare one shares `errno` and the allocator's cache with the thread that started it, and
  crashes. The function that starts a thread and the one that waits for it are the backend's, which knows whether the executable
  loads a library. Refused: a `comptime` constant that says so, as whether a function is reached is known after the check; a key of the
  manifest, which a person must remember.
- **`std` asks the kernel as before.** Refused: libc's calls beside, a second way to the same end.
- **A name has no version**, so it is glibc's oldest. Cost: on x86-64 a few functions behave as in 2002. A version in the declaration
  waits for a program that needs one.
- **On macOS the string is the path the loader takes**, `/usr/lib/libsqlite3.dylib` or `@executable_path/libfoo.dylib`, as nothing looks
  a bare name up there. On Linux it is the file's name, or a path, `$ORIGIN/libfoo.so`.
- **`build` does not ask whether a library is there**, as it builds for other machines. The loader says what is missing.

## Not in it

- **A function of Hype that C calls back.** `DESIGN.md` refuses a function type of C's. Without one, what takes a callback, as
  `qsort`, cannot be called.
- **A struct passed by value, and a library's data**, as `stdout`.

## Decisions

- **The loader's tables stand among the headers, in the code's segment**, as they are only read, and what the loader writes is a segment of
  its own up to a page of 64 KiB, which it then makes read-only whole, as
  [`-z relro`](https://sourceware.org/binutils/docs/ld/Options.html) has it. No function is bound at its first call: each address is
  there before the program starts. Refused: a table of jumps, as the code calls through the address itself.
- **The libraries are searched in the order reached, `libpthread.so.0` and `libc.so.6` last**, as a C compiler names them last, so a
  library with its own `malloc` is asked before C's.
- **`std` writes both ways to start a thread and to wait for one, and the backend puts glibc's in the place of the other**, once all that
  the program reaches is known. `platform/linked.hype` has them, by an `extern` as any other. Refused: the backend's own instructions
  for them, twice, as the start of a thread is a call of five functions.
- **They are `libpthread.so.0`'s.** glibc has them in `libc.so.6`
  [since 2.34](https://sourceware.org/pipermail/libc-alpha/2021-August/129718.html) and keeps an empty file of the old name, so one
  name serves both.
- **A function of one name from two libraries is an error of `build` on Linux**, as the loader looks a name up in every library and one
  would run for both. Refused: the first one's for both, which nobody would see.
- **A panic ends the program by a system call, as before**, and what C holds of its files is lost, as C's own `abort` leaves it. Refused:
  `exit`, which runs what the libraries have for the end while other threads still use them.
- **The one in Rust knows the two functions that are replaced**, as it reads the same `std`, and nothing more.
- **A program on macOS ends by `exit` too, and by `_exit` only where it panics**, as C's functions are called there by any program. It
  ended by `_exit` before, and what `printf` had for a pipe was lost.
- **An executable for macOS loads 240 libraries at most**, as
  [the loader reads a larger number as one below zero](https://github.com/apple-oss-distributions/dyld/blob/main/include/mach-o/fixup-chains.h).
  Refused: the format with 16 bits for it, a second one to keep.

## Batches

5. A library built in a test, with a constructor, a call from several threads and one that prints to a pipe. Then `DESIGN.md`.
