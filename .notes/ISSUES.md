# Open issues

- The `run` test of the `driver` in Rust takes 1.4 seconds, over the second a test may take: it is 145 runs of the compiler,
  which checks the whole library in every one.
- A reference may outlive what it refers to where the header of an impl has one type parameter in two places: with
  `trait Own[T] { fn own(self: &Self, a: T) -> T }` and an `impl[X] Own[X] for V[X]` whose body gives back a copy of its own
  `X`, `held = V(x: &near).own(&far)` is accepted and `held` read after `near` has ended. It is so through a bound
  `P: Own[T]` too.
- An impl of an effect with a generic parameter, which is not checked yet, has a second error that contradicts itself: "`Choose`
  takes 1 generic argument, and 1 is written".
