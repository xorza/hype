# Open issues

- The `run` and `run_native` tests of the `driver` in Rust take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- `cargo gate-self` takes 40 seconds on a high-end x86-64 laptop, over the 30 a suite may take, 7 of them for the tests of
  the repository's packages. It is bound by the processor: the compiler in Hype, whose code is not optimized, compiles
  itself for each target and checks the library again for every executable.
- Both compilers take a program that uses freed memory. The rule that a function's result depends on its reference
  parameters is applied to a `fn` type after a type's arguments are put in, so of `f: &fn(&Str, T) -> &Str` with a `&Str`
  for `T`, `|a, t| t` is taken, where the generic body holds the result to the first alone. An impl of
  `trait Make[T] { fn make(a: &i64, t: T) -> &i64 }` for `&i64` may give back `t` likewise.
