# Open issues

- `DESIGN.md` does not say what the `else if` after a `comptime if` is. In a list of fields or arms it is chosen
  at compile time (`tests/run/derived_types.hype`); in a block it is an `if` of the running program, so both
  its branches are checked for every instance.
- A temporary in the head of a `for` ends before the loop, where `DESIGN.md` has it live to the end of its
  statement: `for x in &make() { ... }` is an error, and so is a loop over what a call gives that refers to a
  temporary. The value of a `with` block is made the same way.
- `hype_driver`'s `run` test takes 5 to 6 seconds, over the second a test may take, where its slowest case,
  `parse_floats`, takes one alone; `run_native` takes 1.4.
