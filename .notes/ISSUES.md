# Open issues

- The `run` and `run_native` tests of the `driver` in Rust take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- `cargo gate-self` takes 40 seconds on a high-end x86-64 laptop, over the 30 a suite may take, 7 of them for the tests of
  the repository's packages. It is bound by the processor: the compiler in Hype, whose code is not optimized, compiles
  itself for each target and checks the library again for every executable.

- In a function generic over `I: Iterator`, `I.IntoIter` is not taken for `I`: what a call of a function generic over
  `J: IntoIterator` gives of `J.IntoIter` stays a type of its own there.
- The generated parser of `editors/tree-sitter-hype` overflows a 16-bit index: since the grammar reads `from`,
  `ts_field_map_slices` holds indices up to 67928 where `TSMapSlice` takes 65535, so 189 forms of a `fn` get the fields of
  other nodes. Each is a function with eleven or more of its optional parts at once, and the C compiler only warns.
