# Open issues

- A closure passed as `&fn(&A) -> B` to a generic function may give a reference to its own argument
  for `B`, which the function then gives out past the argument's end: with
  `fn apply[A, B](a: A, f: &fn(&A) -> B) -> B { f(&a) }`, `*apply(5_i64, |x| x)` is accepted by
  `hype check` and reads a value that ended.
