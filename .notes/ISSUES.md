# Open issues

- `hype_driver`'s `run` and `run_native` tests take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
