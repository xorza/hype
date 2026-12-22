# Open issues

- `DESIGN.md` states as built that an executable carries a line table for a debugger and that
  `hype build --strip` leaves it out: neither exists.
- The module comment of `hype_codegen`'s `aarch64/runtime/mod.rs` names two external functions "a program
  has until a library can print", which are gone.
