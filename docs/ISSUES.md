# Open issues

- **A bound on an associated type that writes a reference is met by a type that takes one alone**: with
  `trait Has { type Out: Put[&i64] }`, an `impl` gives `type Out = Slot[&i64]`, which keeps what is put in it, and a function
  of `H: Has` puts a reference to its own local in an `H.Out` and returns it. Nothing is reported, and the caller reads what ended.
