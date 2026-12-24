# Open issues

- **Both compilers crash where a `comptime` value asks the size of a struct that has an error**, and print no error at all: "a type
  in a checked body has a layout", of `machine.hype` and of `machine/mod.rs`. `struct S { c: Missing }` with
  `comptime W: usize = size_of[S]()` is enough. `size_of[S]()` in a function's body gives the error of the field.
