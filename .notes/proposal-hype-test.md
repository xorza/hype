# `hype test`

Runs the tests of a package. What a test is stands in [`DESIGN.md`](../DESIGN.md) already: a function marked
`@test`, of `main`'s shape, in any module. Today the marker is an error. The facts and sources are in
[`research/`](research/2026-12-22-tests-and-text.md).

```
$ hype test
test main.adds_numbers ... ok
test world.map.reads_a_row ... failed
    src/world/map.hype:31:5: panic: not equal
      left:  4
      right: 5

1 of 2 tests failed
```

## Decisions

### What the user sees

- **What a test writes is hidden, and printed under its name where it fails**, as Cargo does. Both streams, in
  one piece each. Refused: all of it shown as it comes, where the one failure is lost among what passed.
- **As many tests run at once as the machine has processors, and are reported in the order they are written**:
  modules by path, then as in the file. `--jobs <count>` sets another number, 1 for tests that share a file or
  a port. Refused: one at a time, as Go's default within a package, where the slowest tests add up. Cost: two
  tests that write one file fail now and then.
- **`--only <text>` runs the tests whose name holds the text**, as Cargo's filter. A name is the module's path
  and the function's, `world.map.reads_a_row`. Refused: the text with no option, which stands where the
  package does; a regular expression, an engine for what a part of a name does.
- **A text that no test's name holds is an error**, as a misspelled one would pass. A package with no tests is
  none: `0 tests`, and status 0.
- **The status is 0 where every test passed and 1 where one failed.**
- **A test runs in the package's folder**, as with Go and Cargo, so it finds its files wherever `hype` was
  started.
- **No test is stopped for its time; one that runs for 60 s is named, once.** Refused: a limit, which a slow
  machine passes with nothing wrong.
- **Only the tests of the package named are run**, for this machine, as `hype run`. A package needs no `main`
  for it.
- **`assert_eq(a, b)` panics where two values are not equal, and prints both**: they have `Eq` and `Show`.
  Refused: `assert` that looks into the comparison written in it, which says less with no word of it where a
  type has no `Show`. Cost: two texts that differ by a space at the end look alike.

### How it is built

- **Each test runs in a process of its own**, as nextest's: its output, its status and its crash are its own,
  with no protocol. This replaces the one noted in `unbuilt.md`, one process started again after a panic,
  whose tests' outputs a protocol must part. Cost: 3 ms a test on Windows.
- **One executable holds the tests, and its one argument is the name of the test to run**, so a debugger is
  given the same: `build/x86_64-linux/pong.test world.map.reads_a_row`. No package's name holds a `.`, so no
  program is written over. Refused: an executable a test, each linked anew; a number, which nobody can type.
  Cost: a test that reads `Env.args()` finds the name there.
- **What it starts at is a body of the compiler's, as a `main` that fails has one**: it asks the library's
  `@lang(is_test)` for each name in turn and calls the test it is true for. The library reads the arguments,
  so no backend learns a new thing. A name of no test is an error it prints.
- **The check finds the tests with the entries and makes that body for the package being built, whichever
  command runs**, as nothing changes a program after its check. `hype build` reaches none of it, so no program
  holds a test. Refused: a check told which command it is for.
- **The interpreter runs no tests.** Refused, as noted: it tests no code that ships.
- **A test is called as any function is.** Refused: an error at a call of one, a rule with nothing behind it.

## Plan

Each batch ends green, its lines of `DESIGN.md` and of the `AGENTS.md` files with it.

- [ ] **1. The marker.** `entries` finds tests beside `main` by one rule for both shapes, except that a test
  returns no `u8`. `@test` is an error on what is no function of a module, on a generic or an `unsafe` one,
  and twice on one. Tests: `tests/check/`, a case for each error and one with every shape that is right.
- [ ] **2. The body the tests start at**, and `is_test` in the library. Tests: its `.mir`; a program without
  the library that has a test is told what is missing.
- [ ] **3. The command**: its options, the build, the runs, the report. Each line is printed once those before
  it are. Tests in `hype_driver`: packages whose tests pass, panic, return an error, overflow and print before
  they fail; `--only` with one, several and none; `--jobs`; no tests; a dependency's test left out; the folder
  a test runs in; the order, where the first test is the slowest.
- [ ] **4. `assert_eq`**, placed where it is called, as `assert` is. Tests: `tests/run/`, numbers, texts and a
  struct; a comptime value that calls it.
- [ ] **5. The library's own tests.** Those of its private parts, which `tests/run/` cannot reach, go beside
  the code: `float`, `pool`, `utf16`, `windows_start`. The gate runs `hype test library/std`. What each
  compiler must print stays in `tests/run/`.

Done when CI runs the library's tests on every lane.

## Risks

- **A test that ends with status 0 before its end would pass.** Nothing in the language ends a program so
  today; an `exit` in the library has to come with an answer to this.
- **Starting many processes at once on macOS is not measured.** The first run in CI will tell.
