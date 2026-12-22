# Open issues

- `hype_driver`'s `run` and `run_native` tests take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- `cargo gate-self` takes 29 to 33 seconds, about the 30 a suite may take: what is left is the compiler in Hype, whose
  code is not optimized, compiling itself for each target and checking the library again for every executable.
- An executable for Linux that writes to a pipe nobody reads is ended by the system's `SIGPIPE`, status 141 in a shell, with
  no word: `Out.write` never gives the `IoError.BrokenPipe` it declares, and `print` does not panic. `hype interpret` gives
  the error and the panic for the same program. macOS has the same signal, and is not tried.
