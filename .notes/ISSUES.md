# Open issues

- The `run` and `run_native` tests of the `driver` in Rust take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- `cargo gate-self` takes 40 seconds on a high-end x86-64 laptop, over the 30 a suite may take, 7 of them for the tests of
  the repository's packages. It is bound by the processor: the compiler in Hype, whose code is not optimized, compiles
  itself for each target and checks the library again for every executable.
- An impl of a trait's function whose result is the trait's own type parameter may not give back an argument of that type
  where a reference is put in for it: with `trait Pick[T] { fn pick(a: T, b: T) -> T }`, the body `{ a }` of
  `impl Pick[&Str] for First { fn pick(a: &Str, b: &Str) -> &Str { a } }` is refused with "a trait's associated type depends
  on what `self` refers to alone".
