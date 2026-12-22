# Open issues

- `editors/check_grammars.py` fails 8 files: the grammars of a `.hir` and a `.mir` do not read a function's full name,
  `corpus.lib/main.f` or `main.<main.Loud as main.Destroy>.destroy`, as in `tests/check/tests.hir` and `tests/mir/effects.mir`.
- The `run` and `run_native` tests of the `driver` in Rust take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- `cargo gate-self` takes 40 seconds on a high-end x86-64 laptop, over the 30 a suite may take, 7 of them for the tests of
  the repository's packages. It is bound by the processor: the compiler in Hype, whose code is not optimized, compiles
  itself for each target and checks the library again for every executable.
- A pattern that names a `comptime` binding in scope, `x is .Variant(variant: ABSENT, ..)`, binds a new `ABSENT` that every
  value matches, and nothing says so.
