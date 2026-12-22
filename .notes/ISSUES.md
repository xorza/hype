# Open issues

- `hype_driver`'s `run` and `run_native` tests take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- `build` of the compiler in Hype panics, `hype.link/src/object.hype:171:9: panic: assertion failed`, where a program
  runs code of two packages that declare one name, and `check` of both compilers says nothing of them. The one in Rust
  builds it, with functions of one name.
- `cargo gate-self` takes 29 to 33 seconds, about the 30 a suite may take: what is left is the compiler in Hype, whose
  code is not optimized, compiling itself for each target and checking the library again for every executable.
