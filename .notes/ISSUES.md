# Open issues

- The `run` and `run_native` tests of the `driver` in Rust take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- An impl of a trait's function whose result is the trait's own type parameter may not give back an argument of that type
  where a reference is put in for it: with `trait Pick[T] { fn pick(a: T, b: T) -> T }`, the body `{ a }` of
  `impl Pick[&Str] for First { fn pick(a: &Str, b: &Str) -> &Str { a } }` is refused with "a trait's associated type depends
  on what `self` refers to alone".
- A `{` that nothing closes has an error at each item below it, "an item cannot stand inside a body", and one more at each of
  their docs: 125 where one is missing in the middle of `compiler/hype/sema/src/program.hype`.
