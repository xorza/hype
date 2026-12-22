# Open issues

- `hype_driver`'s `run` and `run_native` tests take about 1.5 seconds each, over the second a test may take: each
  is 400 runs of the compiler, which checks the whole library in every one.
- A mismatch of two types whose arguments are different types of one name, as `Id[a.Block]` and `Id[b.Block]`, is told as "found one that reads the same, of another `fn`".
- The compiler panics on some wrong programs:
  - "a field is of a struct whose fields are read": `struct Watch { 6: &i32 }`, `impl Destroy for Watch { … }` and
    `fn watch(w: Watch) { }`.
  - "a type that a body holds has its fields' types": `match message { Message.Move(to: Point(x, y: 0 | 1)) => … }`
    on a `&mut Message`, whose `Move { to: y }` names a type that is not declared.
  - "a function of a program with no error has its signature": the impl of `Show` for `&T` states `self: &usize`, and a
    `&&T` stands in a `${…}`.
  - A variant of the library's `Result` that holds a type by the name of a variant, as `Err { error: Err }`, is an index out
    of bounds, and `Some { value: Some }` of `Option` a stack overflow.
- `editors/__pycache__/textmate.cpython-314.pyc`, a file Python makes, is in the repository.
