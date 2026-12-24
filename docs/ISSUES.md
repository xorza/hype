# Open issues

- Two impls for a bare type parameter whose associated types are stated by each other end the compiler by a stack overflow: with traits `A` and `B` of
  a `type Out` each, `impl[T: B] A for T { type Out = T.Out … }` and `impl[T: A] B for T { type Out = T.Out … }`, where `fn f[T: A](t: T) -> T.Out` is
  called with an `i32`.
- An operator on a type with no impl of it is told of twice: `fn plus[T](t: T, u: T) -> T { t.move() + u.move() }` says that `T` does not implement
  `Add[T]` as well as that a `T.Output` is no `T`.
