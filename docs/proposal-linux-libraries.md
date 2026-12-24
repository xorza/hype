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

## Batches

1. The conventions of System V on x86-64 and of Arm on Linux, whose variadic calls are not Apple's.
2. The ELF file: the loader's path, the libraries, the names and their hash, and the table of addresses the loader fills.
3. The start, the end and the threads.
4. macOS: a library by the path in the string, whose error of `build` goes.
5. A library built in a test, with a constructor, a call from several threads and one that prints to a pipe. Then `DESIGN.md`.
