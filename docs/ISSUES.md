# Open issues

- **Both compilers crash where a `comptime` value asks the size of a struct that has an error**, and print no error at all: "a type
  in a checked body has a layout", of `machine.hype` and of `machine/mod.rs`. `struct S { c: Missing }` with
  `comptime W: usize = size_of[S]()` is enough. `size_of[S]()` in a function's body gives the error of the field.
- **A test of `cargo gate-self` that runs an executable another test has just written may fail by "Text file busy"**, the `unwrap` of
  `ended` in `tests/hype/run.rs`: a process that a third test starts holds the file open for writing until it runs its own program.
