# The rest of the compiler in Hype

`compiler/` goes on from the parser until it builds itself, on every target, into the same bytes the compiler in Rust
makes of it. Facts and measurements are in [`research/`](research/2026-12-22-threads-and-self-hosting.md).

```
$ hype build compiler                                   # the one in Rust builds the one in Hype
$ compiler/build/x86_64-linux/compiler build compiler   # which builds itself: the same bytes
```

About 45,000 lines of code are left to port, against 4,300 for the lexer and the parser.

## Decisions

- **By hand, module by module, with the Rust compiler's modules and names**, as the parser was. Refused: a translator, as
  Go's: it pays off for code whose every form has a counterpart, and here some 1,200 places have none, most of them
  iterator chains, guards and `matches!`.
- **The one-pass backend is ported too, before the optimizing one.** Its output is compared byte for byte, which finds
  a wrong stage anywhere before it. Refused: the optimizing backend at once, where a wrong program has two possible
  causes. Cost: `emitter.rs`, about 1,000 lines, may go once the optimizing backend stands.
- **A stage is done when it gives what the Rust one gives**, on the suites of `tests/`, on the packages of this
  repository, and on changed copies of the cases, as the parser is held already. The program prints each form for that
  under `--dump hir` and `--dump mir`, which `--help` does not name.
- **The Rust compiler builds it, always**, so no binary is kept in the repository, where Zig keeps one. It may use any
  feature the Rust one has.
- **From its first batch on, a change to a stage already ported is made in both.** It is the cost of a reference
  compiler, and why threads and other changes of the language come before.
- **The library grows by what the port needs**: `Map`, `Hash`, sorting, and files' folders.
- **`Map` keeps the order its keys came in**, as Python's `dict` and the compiler's own `IndexMap`, as a function's
  result may not depend on a random seed. Refused: no stated order, where a loop over a map gives what the hash happens to
  give. Cost: removing a key leaves a gap that is closed later.
- **No table of its own where the library has one**: `hype_collections` keeps its interners, id tables and list pools,
  and its map is the library's.
- **What needs 128 bits is a sign and 64 bits**, in the one module that compares numbers of all types.
- **`run` and `test` wait for `async`**: both wait for a child process, which `DESIGN.md` gives to `async` alone. So does
  `interpret`, for another reason: it is there to test a backend and `unsafe` code, which the reference does. The
  interpreter itself is ported, as comptime runs in it. Until then `hype` is the Rust compiler, and the one in Hype has
  `check`, `build` and `fmt`.
- **`fmt --stdin` stays in the reference**, whose editors' extensions call it: `DESIGN.md` states no way for a program
  to read its standard input, and what the library offers for it is not the compiler's to decide.
- **A layout holds a comma as a step of its own, and no other fixed text**, where the reference has any `&'static str`: the
  one text it writes is a comma, and the language has no way to keep a borrowed text in what a method reaches.
- **Threads in the compiler have one place**, a function's machine code over the `&Program` that `check` leaves, in the
  last batch and in the one in Hype alone. The pieces are joined in the order the functions were first named, so the
  bytes are the same.
- **What the comparison costs gets a lane of its own, `cargo gate-self`**, in the gate and in CI. Each case checks the
  whole library, an estimated quarter of a second in this compiler. Refused: in `gate-test`, which has 30 seconds.

- **The comparison asks both compilers the same question on the command line**, `check --dump hir|mir`, and holds the
  output, the errors and the status to be the same. As rustc's `-Z unpretty`, an option the help leaves out. Refused:
  expected files the reference writes, a second copy of what it says.
- **A float and a character have one text in both**, the library's `Show`: the reference writes a float in a dump as
  `std` does, and escapes by the same rule. Refused: Rust's own `Debug`, whose tables a port would copy.
- **The machine has no host side here**: what answers an external call is `interpret`'s, which stays in the reference.

## Plan

Each batch ends green, with the comparison for its stage. Lines are the Rust ones it ports.

- [ ] **11. Machine code on several threads**, and the time and memory of the whole, by stage, for the optimizing backend
  to start from.

Done when the comparisons pass on every lane.

## Risks

- **The stack.** Every local has a slot, so a frame is larger than Rust's, and 8 MiB must hold the deepest nesting the
  check takes. A thread with a larger stack is the way out.
- **It is slow**: an estimated 15 to 18 s to build itself. That is once in CI, and what the optimizing backend is for.
- **The language may turn out to lack something.** That goes to the user, and no rule is added for the compiler's sake.
