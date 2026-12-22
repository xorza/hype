# Library

`std`, an ordinary package, kept beside the compiler as the items the compiler finds in it change with
it, as Rust and Zig keep theirs. It moves out when packages are fetched.

- **A private part is tested beside its code**, by a `@test`; what a program sees of the library is a case
  of `tests/run/`, which every compiler is held to and the interpreter runs too. `hype_driver`'s
  `the_library_passes_its_tests` runs `hype test` on it.
- **The allocator is a pool of size classes over runs of 64 KiB**, a free list threaded through each, and
  pages of its own for what is larger, as [mimalloc](https://github.com/microsoft/mimalloc) keeps small
  sizes. Its pages come from a trait, so it is tested in the interpreter as any code. Refused: one that
  joins freed neighbours, until a program measures a need.
- **An `Arena` keeps where it is behind a pointer**, as it allocates through `&`.
- **The containers are written in Hype over raw pointers.** Refused: a list the compiler knows, more for
  each compiler to write.
- **`Box` is reached through two functions the compiler finds**, so the pointer and its `unsafe` stay
  here.
- **`Fs` names an open file by a number, and `File` is a struct over it.** Refused: an effect that gives a
  `File`, which only the library could implement, or whose `pub` field lets any code end a file unclosed.
- **`File.close` gives no error**, so `defer f.close()` stands alone, as Rust's `File` ignores it too. A
  `sync` that says so comes with its first user.
- **An operation that may fail returns an `IoError`, `Out.write` too**, or a full disk goes unseen. Its
  cases are the same on every system, and `Other(code)` holds the system's own number: Windows gives one
  for a path below a file and one below no folder, so there the library asks again.
- **`VarError` and `ArgsError` are types of their own**: neither is a failure of I/O.
- **Time is an `i64` of nanoseconds**, `Instant` and `Duration` alike, as Go's
  [`Duration`](https://pkg.go.dev/time#Duration): 292 years. Refused: Rust's unsigned pair, where `a - b`
  the wrong way round panics.
- **`print` takes any value with `Show`, hands on 512 bytes at a time and keeps nothing after it
  returns.** Refused: a buffer kept between calls, global state to flush at every way a program ends.
- **A panic's message is written the same way, from the stack**: the heap may be what ran out.
- **`panic`, `assert` and `assert_eq` are supplied by the compiler, so each is placed where it is called**:
  a call of `panic` and of `assert_eq` becomes one of the library's `panic_at` and `assert_eq_at` with the
  place. Refused: a hidden parameter, as Rust's
  [`#[track_caller]`](https://rustc-dev-guide.rust-lang.org/backend/implicit-caller-location.html), a rule
  of the language for three functions.
- **`Writer.write` takes a `Fmt`, not a `T: Show`**: given a `T`, it could keep it, so the borrow check
  would hold every value to the writer.
- **A float is written with whole numbers of any size, as
  [Steele and White](https://dl.acm.org/doi/10.1145/93542.93559) do**: exact, with no table and no heap.
  Refused: [Ryū](https://dl.acm.org/doi/10.1145/3192366.3192369), faster, for ten kilobytes of tables in
  each program that prints a float.
- **Windows is asked through `kernel32.dll` alone**, so a program loads nothing else. The library splits the
  command line itself. Refused: `CommandLineToArgvW`, which loads `shell32.dll` into every program that
  reads its arguments.
- **A program's arguments and environment are made UTF-8 on Windows at the first use of `Env`**, into the
  words the start of a program writes on the other systems, so `Env` is one code. Half a surrogate pair is
  the three bytes that are not UTF-8, which `ArgsError` and `VarError` then report, as in Rust's
  [WTF-8](https://simonsapin.github.io/wtf-8/).
- **`Env.var` ignores the case of a name on Windows**, as the system decides what a variable's name is and
  usually writes `Path`. Cost: a program may find there what it does not find on Linux. Refused: case that
  counts everywhere, by which `var("PATH")` finds nothing on most Windows machines.
- **An open file's number on Windows is its handle's low 32 bits**, which is the
  [whole handle](https://learn.microsoft.com/en-us/windows/win32/winprog64/interprocess-communication). 1 and
  2 stay the standard streams: a handle is a multiple of 4.
- **A text goes to a Windows console through `WriteConsoleW` and anywhere else as its UTF-8 bytes**, as
  Rust's `std` does. Refused: `SetConsoleOutputCP`, which changes the console for the programs after this one.
- **A panic's message is written by the library in every executable**, by `runtime_panic`, which the
  compiler's `panic_text` calls. The line of a failed check, in a program that may have no library, is
  written by the backend, as bytes.
- **An error's text is short, in lower case, with no full stop**, as it follows `error: `.
