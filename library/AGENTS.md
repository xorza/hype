# Library

`std`, an ordinary package, kept beside the compiler as the items the compiler finds in it change with
it, as Rust and Zig keep theirs. It moves out when packages are fetched.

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
  cases are what Linux and macOS both number, and `Other(code)`.
- **`VarError` and `ArgsError` are types of their own**: neither is a failure of I/O.
- **Time is an `i64` of nanoseconds**, `Instant` and `Duration` alike, as Go's
  [`Duration`](https://pkg.go.dev/time#Duration): 292 years. Refused: Rust's unsigned pair, where `a - b`
  the wrong way round panics.
- **`print` takes any value with `Show`, hands on 512 bytes at a time and keeps nothing after it
  returns.** Refused: a buffer kept between calls, global state to flush at every way a program ends.
- **A panic's message is written the same way, from the stack**: the heap may be what ran out.
- **`Writer.write` takes a `Fmt`, not a `T: Show`**: given a `T`, it could keep it, so the borrow check
  would hold every value to the writer.
- **A float is written with whole numbers of any size, as
  [Steele and White](https://dl.acm.org/doi/10.1145/93542.93559) do**: exact, with no table and no heap.
  Refused: [Ryū](https://dl.acm.org/doi/10.1145/3192366.3192369), faster, for ten kilobytes of tables in
  each program that prints a float.
- **An error's text is short, in lower case, with no full stop**, as it follows `error: `.
