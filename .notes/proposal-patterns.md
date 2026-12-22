# Fields, patterns and other forms of the language

What the [audit](research/2026-12-22-language-audit.md) recommends. The foundation stays: effects, ownership, explicit moves,
checked numbers, modules. What changes most is how named fields are built, matched and tested. All of it
is settled but what stands under "To settle".

```
enum Shape { Circle(r: f32), Rect(w: f32, h: f32), Empty }

let shape = Shape.Rect(w:, h: 2.0)

match shape {
    .Circle(r) => 3.14 * r * r,
    .Rect(w:, h:) => w * h,
    .Empty => 0.0,
}

if ty is TyKind.Int(..) { … }
if world.find(id) is Some(p) && p.hp > 0 { … }
match a, b { .Int(x), .Int(y) => x == y, _, _ => false }
let config = load(path) catch _ { default_config() }
for byte in 0..=255_u8 { … }

fn get(map: &Map, key: &Str) -> &Value from map
```

## Decisions

- **`w:` is short for `w: w`, in a value and in a pattern, and `..` stands for the fields a pattern leaves out**, as in
  [Gleam](https://gleam.run/news/supercharged-labels/). A value and its pattern are then one text. Refused: `Rect(w, h)`
  for both, where a value reads as a call; no `..`, where 692 patterns name every field to use none; today's `Rect(h, w)`
  in a pattern alone, which reads as positions and is none. Cost: a field added is not seen where a `..` stands.
- **`..` stands for no field private to another module**, so a must-close value is still taken apart by its own module alone.
  Refused: Rust's `..`, which hides [private fields](https://doc.rust-lang.org/error_codes/E0451.html) too: with it a file
  could be taken apart anywhere and left open. It can be allowed later, and not taken back.
- **`x is pattern` is a `bool`, and what it binds holds after `&&` and in the branch**, in an `if` and a `while`. It takes the
  place of `if let`, a second way to say `is Some(p)`. Refused: a test that binds nothing, where any variant but an
  `Option`'s and a `Result`'s takes a `match` to open; `if let` with any pattern, by which `if let p = find(id)` means two
  things. Cost: 281 `if let` are rewritten, and `x is Os.Linux` stands beside `x == Os.Linux`.
- **`is` binds as a comparison does**, above `&&` and below `|`, as C#'s [relational operators](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/operators/#operator-precedence)
  have it, so `a && x is A | B` takes no parentheses. Refused: tighter than arithmetic, as Kotlin's, where `n + 1 is 2` tests `1`.
- **`x == Os.Linux` compares and `x is Shape.Circle(_)` opens**, and the compiler takes `is` for both. Refused: an error for
  `is` with a variant of no field, as a type with no `Eq` has no other test.
- **A name that `is` binds and nothing can read is an error**, and what it binds ends with the branch it guards, before the
  `else`, as in Rust's [2024 edition](https://doc.rust-lang.org/edition-guide/rust-2024/temporary-if-let-scope.html).
- **A variant of one field is written without its name, `Circle(r)`, and in no other way**, so `Some`, `Ok` and `Err` are no
  exception, and a derived `Show` of an `Option` is `Some(3)`. A `comptime for` in a variant's value names the fields still,
  as how many there are is not known where it is written. Refused: structs too, which are read by their fields' names;
  both forms, as Blood has. Cost: a variant that gains a field is written another way.
- **A `pub enum` may be marked as one that grows, and a `match` in another package then needs a `_`**, as Rust's
  [`#[non_exhaustive]`](https://doc.rust-lang.org/reference/attributes/type_system.html#the-non_exhaustive-attribute). Its own
  package covers every variant. Such a `_` is no arm that nothing reaches. Refused: every `pub enum` so, where callers
  lose the check on most; a new package for each variant, where `std` never adds an `IoError`. Cost: an author has to think of
  it before the first release.

- **A variant is declared in parentheses, `Circle(r: f32)`**, as it is built and matched, and as Swift declares a case. A struct
  keeps its braces, as an item with members. Refused: `struct Vec2(x: f32, y: f32)`, where a long struct with `pub`, text and
  attributes a field reads worse; braces for both, two shapes for each variant.
- **`match a, b { x, y => … }` matches several values, a pattern for each**, as Gleam's
  [multiple subjects](https://tour.gleam.run/flow-control/multiple-subjects/). Refused: a tuple made to be matched, whose
  names nobody reads, 81 times. Cost: a comma parts patterns in an arm, and arms.
- **A pattern may name a variant by `.Circle`**, as what is matched says the type. Refused: in an expression too, as Swift, where
  a line that starts with `.` continues the one before; the type always. Cost: a search for `Shape.Circle` misses these.
- **A `match` arm may have a guard, `Some(n) if n > 0 => …`, and then does not count toward covering**, as in Rust and
  [Kotlin](https://kotlinlang.org/docs/control-flow.html#guard-conditions-in-when-expressions), which meets the reason
  `DESIGN.md` gives against guards. A guard reads what the pattern binds and takes nothing. Refused: `is` with `&&` alone,
  where a `match` with one arm under a condition writes its fallback twice.

- **`else` takes an `Option` alone, and a `Result` takes `catch e { … }`**, or `catch _ { … }`, which drops the error where one
  sees it, as [Zig](https://ziglang.org/documentation/master/) has `orelse` and `catch`. Refused: `else` for both, where a
  file with a mistake in it reads as a file that is not there. Cost: a default for a `Result` is longer.
- **`uses Fs, Out`, with `dyn` written where the implementation is reached through a table**, as `T: Trait` is the plain form of a
  bound. A function type's effect stays `dyn` and says so, which is what tells its list from the parameters after it.
  Refused: `impl` at each effect, the one form the library and the compiler use. Cost: that a function is compiled for
  each implementation is not said.
- **One `assert`, which prints both sides of a comparison written in it**, and says so where a side has no `Show`, as Blood's
  and as Swift Testing's [`#expect`](https://developer.apple.com/documentation/testing/expectations). It takes the place of
  `assert_eq` and its five kin. Refused: seven functions, where the shortest says least; `assert(a == b)` as an error, with
  which a type with no `Show` is not compared. Cost: the compiler looks into the comparison.
- **`unwrap_or` goes, and an `Err(…)` written as what a function returns is an error**: `else` and `fail` do both. A whole `Result`
  is still handed on. Cost: a default in a chain of calls takes parentheses.

- **`a..=b` is a range with its end, and in an index `a..` and `..b` leave an end out**, as in Rust. Refused: `a..=b` alone, where a
  slice to the end names the list twice; ranges in patterns, until somebody needs them.
- **`a..=b` is a type of its own, `RangeInclusive`, a start and an end**, and `for` asks whether a value is the end before it adds
  one, so `0..=255_u8` counts to its end. Both compilers parse the form today and refuse it. As the type Rust is
  [moving to](https://rust-lang.github.io/rfcs/3550-new-range.html). Refused: `a..b + 1` in its place, which overflows there; one
  type with a mark for both, which each reader of its end has to ask.
- **Any expression stands in `${…}`, one with a text in it too**, as in [Python](https://peps.python.org/pep-0701/) since 3.12.
  Cost: the lexer and the grammars of the editors count what is open, and a quote that is missing is told less exactly.
- **`-> &V from map` names the parameters a result borrows from**, as Blood's, where a function's result is else held to all of its
  reference parameters. It names parameters and no lifetime, and a body that gives back anything else is an error. Refused: to
  wait for a need, as 6 functions of the library and the compiler have two such parameters. Cost: a clause that function
  types and the methods of traits have to have too.
- **The package being built lists the packages of its build that may have `unsafe` code**, those it reaches through others too, and
  any other with `unsafe = true` is an error. An effect touches the world in `unsafe` code alone, so the list is of all that
  does. In a workspace it is the workspace's, as `pins` are. Refused: a grant in each entry, by which a dependency
  trusts for its user; the package's own word alone, which an update may change unseen. Cost: a dependency that is new
  far down stops a build until it is listed, and a program lists `hype.std`.

## To settle

- **How `from` reads**: `from` is a method's name, `i32.from(x)`, so it is a word only after a result's type. A `fn` type's
  parameters have no names for it to name. Whether it lets a function store one parameter in another is a further question.
- **How several names after `from` are written**, as a comma ends a parameter where the type is a `fn`.
- **Whether `hype fmt` writes each pattern's variant short**, `.Circle`, so there is one form again.
- **The word that marks an enum that grows, and the key of the list of `unsafe` packages.**

## What it takes back in `DESIGN.md`

No guards; an `assert` that looks into its comparison; a bare `uses Net` as an error; `else` for a `Result`; no text in a
substitution; "there is no lifetime syntax", which `from` narrows to no lifetime names.

## Plan

The compiler in Hype is to use these forms, so the one in Rust learns them too, but for the last step. In each step both
compilers take the new form beside the old, a rewrite over the tree changes the library, the compiler, the examples and the
cases of `tests/`, and the old form goes, with its error naming the new one. The grammars in `editors/` follow in the same step.

- [ ] **3. `match`**: several values, `.Circle`, guards, enums that grow. The check that every case is covered changes once.
- [ ] **4. Errors**: `else` and `catch` parted, `unwrap_or` and `return Err(…)` gone.
- [ ] **5. `uses Out`**, and **6. one `assert`**.
- [ ] **7. Ranges**, and **8. a text in a substitution**.
- [ ] **9. `from`**, in signatures and the borrow check.
- [ ] **10. The list of `unsafe` packages**, before a package can be fetched.

Steps 3 and 10 come before [packages](proposal-packages.md): an enum published without its mark cannot be given one later, as
that breaks who matches on it.
