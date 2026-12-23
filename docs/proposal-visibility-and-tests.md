# Who sees an item, tests, and code under a condition

Five questions: a mark on functions that run as the program is compiled, `no_std` in the compiler in Rust, tests written `test
"name" { }`, modules inside a file that a flag turns on, and more kinds of `pub`. The facts are in [the
research](research/2026-12-23-visibility-tests-comptime.md). Every rule here is decided.

## The whole of it

```
// package.hype
options = (audio: false, tracks_max: 8_usize)

// src/world/map.hype
use options

fn row_of(at: usize) -> usize { ... }               // this module
pub(parent) fn load_row(...) { ... }                // the module `world` and those under it
pub fn load(...) { ... }                            // this package
export struct Map { export name: String, pub seed: u64, rows: Vec[Row] }    // every package

test "a row is as wide as the map"(heap: Heap) { assert(sample(heap).width() == 8) }

test fn sample(heap: Heap) -> Map { ... }           // there for tests alone
test impl Map {
    export fn row_count(self: &Self) -> usize { self.rows.len() }   // for the tests of another package too
}

@when(options.audio)
fn play(track: &Track) { ... }                      // there where the option is on

fn enter(map: &Map) {
    play(&map.track)                                // an error, whichever way the option is set
    comptime if options.audio { play(&map.track) }  // allowed
}
```

## 1. Who sees an item

- **`pub` is the package's and `export` everyone's.** Half of the `pub` items of this repository are named by no other package,
  and a version only adds, so what is exported by mistake stays for good. A forgotten `export` is an error at the first use, a
  forgotten `pub(package)` is told to nobody. Refused: `pub(package)` beside a `pub` for everyone, as Rust, whose own RFC says
  the longer word is left out; the package as the default with a word for private, as Swift, by which nothing in a file says
  what others use; a folder `internal`, as Go. Cost: `pub` means less than it does in Rust and Zig, and 867 items or more, and
  their fields and methods, change their word.
- **`pub(parent)` is the module above and all under it**: from `world/map.hype`, `world`, `world.map` and every `world.*`. 419
  items of 1,920 need no more. In a module at the top of `src/` it is an error, as there it is `pub`. Refused: `pub(in
  world.map)`, a path to keep right when a file moves; `pub(super)`, a word that is nowhere else in the language.
- **What an item's declaration names is seen at least as widely as the item**, which is today's rule for `pub` at each level:
  `export fn spawn() -> Map` is an error where `Map` is `pub`.
- **A field, a method, an operation of an effect and a `comptime` binding take the same words.** A variant is seen as its enum
  is.
- **No level for the workspace**, as Swift's `package`: its members are packages so that each has an edge.

## 2. Tests

- **`test "a row is as wide as the map" { }` is a test**, in place of `@test fn`. The names are sentences already, no code calls
  one, and none takes a name of the module's. It has what `main` has, as now: `(heap: Heap)`, a `Result` of nothing, and `uses`,
  each left out where there is none. The name is a literal with no `${}`, not empty, on one line, and one of a kind in its
  module. Refused: `@test fn`; `@test("…") fn name`, as Swift Testing, two names for one test; no parameters, as Zig, by which a
  heap comes from nowhere.
- **A test is named `world.map: a row is as wide as the map`** in what `hype test` prints, in `--only` and in the argument of
  the executable.
- **`test` is a word of the language only at the start of an item**, before a text or an item, and in a condition, so `use
  std.test` stays.
- To come: `bench "name" { }`, with its first user, and `bench` in a condition with it.

## 3. Code under a condition

- **`@when(condition)` before an item says where it is there, and all of it is checked in every build.** An item under a
  condition is named only where the condition is known to hold: in an item under the same one or a narrower one, or in the
  branch of a `comptime if` or the arm of a `comptime match` that asks for it. Anything else is an error, on every machine and
  however the options are set, as Swift does with
  [availability](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/controlflow/#Checking-API-Availability).
  So no combination is left untested by the check, and none has to be tried. Refused: Rust's `#[cfg]`, where what is off is not
  read, and which needs a build for each combination.
- **A condition is made of `test`, the package's options that are a `bool`, and `target().os` and `target().arch` beside a
  variant, by `==`, `!=`, `!`, `&&` and `||`.** Whether one holds wherever another does is then found by trying each case, 16
  names in two conditions at most. Refused: any `comptime` value, about which that cannot be told.
- **`test fn` is `@when(test) fn`**, and so for `struct`, `enum`, `trait`, `comptime` and `impl`; `@when(test)` alone is an
  error that says so, which leaves one spelling. `@when(test && options.audio)` is written out.
- **`test` holds in the whole of what `hype test` builds**, its dependencies among it, so an `export test fn` is for the tests
  of every package.
- **An `impl` of a trait takes no condition of its own**: it is there where its trait and its type are. So a bound never holds
  in one build and not in another, and `impl Clock for Fake` of a `test struct Fake` is the tests' alone. Cost: an `impl` for an
  option alone needs a type or a trait under that option.
- **A name is still declared once.** Two items of one name under conditions that exclude each other are an error.
- **A whole file is put under a condition by its first line, `@when(target().os == Os.Windows) module`**, after its doc comment.
  Refused: the condition at each of its items, 40 times in a file for Windows; a file's name, as Go's `_windows.go`, a second
  way to say it; a list in the manifest, by which nothing in the file says so.
- **A body may ask for `test` too**, `comptime if test { … }`, for a counter, a check more or a shorter wait, as Rust's
  `cfg!(test)`. Refused: an error, by which each such thing needs a parameter, an effect or a method of the tests. Cost: a test
  can pass on code that no user runs, a dependency's among it, as `test` holds in the whole build.
- **A function for each system stays a `comptime match`**, whose arms are now all checked, and each arm makes known the
  condition of the module it calls. Refused: a type chosen once under a trait, `comptime System: Platform = comptime match …`, a
  new kind of binding; a function declared once for each system, as Kotlin's `expect` and `actual`, by which a name has several
  places. Cost: about 40 matches in `platform/system.hype`, and as many in a program's own such layer.
- **No module inside a file.** `mod internals { }` is there in Rust to hold what a condition turns on, which stands before each
  item here. Refused, as a path in a `use` would no longer say which file, and a file would have several places for `use`.

## 4. Options

- **A package declares its options in its manifest, `options = (audio: false, tracks_max: 8_usize)`**, each with its default, a
  `bool` or a number, whose type it has.
- **They are read as the module `options`**: `use options`, then `options.audio`, a `comptime` value, and of a dependency `use
  json.options`. So no name is taken from a program that has none. A package with options and a file `src/options.hype` is an
  error.
- **Only the package that is built, or its workspace, sets those of a dependency**, as with pins: `dependencies = (json: (path:
  "../json", options: (comments: true)))`. In a dependency's manifest that is an error. Refused: Cargo's union of what each user
  asks for, by which a flag may only add and a build depends on all of them. Cost: a library cannot turn on what it needs of
  another, and says so to its user, or stands under `@when(json.options.comments)` itself.
- **No option on the command line**: the manifests alone say what is built. Cost: tests with an option on are a package of the
  workspace that sets it.
- **A dependency is fetched and checked whatever the options are.** Refused: a dependency under a condition, whose code could
  not be checked. Cost: it is fetched by who never uses it, though none of it is in their program.

## 5. Functions that run as the program is compiled

- **No mark.** Rust's `const fn` promises what its signature does not show. Here a signature shows effects and a `Heap`, so one
  with neither may run so, but for `unsafe` code that asks the system. Whoever promises it has a binding beside the function:
  `comptime CHECKED = table()`. Refused: `comptime fn` for one that may, which repeats the signature; `comptime fn` for one that
  runs in no program, as C++'s `consteval`, until a function needs it.

## 6. `no_std` in the compiler in Rust

- **It stays.** It is what makes a file read, a clock or a thread in a stage an error of the build, as effects do in the
  compiler in Hype, and it leaves out `HashMap`, whose order changes from run to run, in a compiler that has to write the same
  bytes. Refused: a list of `disallowed-types` for clippy, which names each and misses the next. Cost: 204 lines.

## Plan

Each part is in both compilers, as the library and the compiler in Hype use it, but for what `hype test`, `hype add` and `hype
lsp` do.

3. **`test "…"`** (2): both parsers, `hype test`, `--only`, the outline of `hype lsp`; 273 tests and the cases by a script, each
   `_` of a name a space, read by hand after; `@test` goes.
4. **Conditions** (3): `@when` over `target()` and `test`, `test` before an item, what a branch makes known, and the first line
   of a file. Then the library's files of one system stand under theirs, and the helpers of the tests are the tests'.
5. **Options** (4): the manifest, the module, `@when` over them, and who sets them.
6. **The documents**: each decision to `DESIGN.md`, 6 to `compiler/rust/AGENTS.md`, `todo.md` without what is settled, and this
   deleted.

## Decisions

- **What is seen no further than a module names whatever the module sees.** Two folders of `pub(parent)` that do not hold each
  other are then no error between a private item and what it names, and are one between two `pub(parent)` items of different
  folders. Refused: the same rule for a private item, which could not then name what its own `use` brought in.
- **`@non_exhaustive` wants `export`**, as the package names every variant of its own enum, so on a `pub` one it says nothing.
- **What reached into the library from a case of `tests/run/` is a test of the library**: the pool's blocks, and how Windows'
  command line is split. Refused: `export` on them, which programs then use; a word that lets the tests of another package past
  the levels. Cost: the interpreter no longer runs them.
