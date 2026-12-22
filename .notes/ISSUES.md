# Open issues

- `hype_driver`'s `run` and `run_native` tests take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- Two functions of an executable have one name where a type argument is of two modules that name a type alike:
  `std/slice.[T].iter[Branch]` is twice in the compiler in Hype, whose modules declare two `Branch`. A debugger told
  the name stops at one of them.
- `cargo gate-self` takes about 50 seconds, over the 30 a suite may take: most of it is the compiler in Hype, whose code
  is not optimized, checking the library again for every case.
