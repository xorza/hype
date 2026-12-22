# Open issues

- `DESIGN.md` does not say what the `else if` after a `comptime if` is. In a list of fields or arms it is chosen
  at compile time (`tests/run/derived_types.hype`); in a block it is an `if` of the running program, so both
  its branches are checked for every instance.
