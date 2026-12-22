# Open issues

- `hype_driver`'s `run` and `run_native` tests take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- The check panics, `a Error is read through` at `check/place.rs:260`, on a compound assignment through a
  closure's parameter whose type is an integer literal's not settled yet: `mut v = [1, 2, 3]`, then
  `each(&mut v, |n| *n *= 2)` of `fn each[T](items: &mut [T], work: &fn(&mut T))`. With `[1_i32, 2, 3]` it passes.
