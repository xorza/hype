# Open issues

- `hype_driver`'s `run` and `run_native` tests take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- `cargo gate-self` takes 40 seconds on a high-end x86-64 laptop, over the 30 a suite may take, 7 of them for the tests of
  the repository's packages. It is bound by the processor: the compiler in Hype, whose code is not optimized, compiles
  itself for each target and checks the library again for every executable.
- An executable for Linux that writes to a pipe nobody reads is ended by the system's `SIGPIPE`, status 141 in a shell, with
  no word: `Out.write` never gives the `IoError.BrokenPipe` it declares, and `print` does not panic. `bootstrap interpret` gives
  the error and the panic for the same program. macOS has the same signal, and is not tried.
- `DESIGN.md` says `Option` and `Result` have no `Show`, under Attributes. The library implements it for both, and
  `library/AGENTS.md` records it as decided.
- `a..=b` is lexed and parsed by both compilers, and then refused with `the compiler does not check this yet`. `DESIGN.md`
  has no such form.
