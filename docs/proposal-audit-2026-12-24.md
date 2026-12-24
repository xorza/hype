# What the audits of 2026-12-24 found, and what mends it

Two audits, of [soundness and crashes](research/2026-12-24-soundness-and-crash-audit.md) and of
[the language as it reads](research/2026-12-24-language-audit.md), and the open [issues](ISSUES.md). Each cause below was read in the code.
Those marked *shown* were mended in a copy of the compiler in Rust, where each program of the issue then gave the right error or ran.
Paths under `mir/`, `check/`, `program/` and `borrowck/` are of `sema`, and each change of a stage goes into both compilers.

## Decisions

The user has chosen what is marked *decided*, and the options beside it are refused.

### 1. `return` in a value that is computed as the program is compiled

`comptime GONE = { return }` is accepted with the type `Never` and holds a value, so a program with no `unsafe` reads memory nobody wrote.

- **An error, "`return` is outside a function" (*decided*).** *Shown.* As `break` outside a loop is one, and as `?` and `fail` are there already.
  A `comptime` binding that needs an early way out is written `fn(heap: Heap) -> T`, which is a function.
- `return x` gives the binding its value, as `comptime L: i32 = { return 3 }` does today. Then one with no type stated takes the type from
  every `return` in it, a second way for a block to give a value.

### 2. A program that runs out of stack

It ends by a bare SIGSEGV. `DESIGN.md` names no such end.

- **It says so, by a handler on a stack of its own (*decided*)**: ``panic: out of stack`` and the status 101, as every panic, with the place left
  out where it is not known. [Rust](https://doc.rust-lang.org/nightly/src/std/sys/pal/unix/stack_overflow/handler_signal.rs.html) prints
  "has overflowed its stack" so. It costs nothing until it happens, and four systems' code in `std`, with an entry in assembly in both backends.
- A check at the start of each function: a line number for certain, for some instructions in every call.
- `DESIGN.md` says that it ends by the system's signal, and nothing changes.

### 3. Keys chosen to be slow in a `Map`

30,000 chosen `u64` keys take 829 ms to insert, against 2 ms. `library/AGENTS.md` refuses a seed as it asks the system before the first key.

- **A keyed hash once a search goes too far (*decided*)**: past a stated number of places the map asks for a key, once a program, and hashes its
  entries anew by [SipHash](https://en.wikipedia.org/wiki/SipHash). .NET's
  [`Dictionary`](https://raw.githubusercontent.com/dotnet/runtime/main/src/libraries/System.Private.CoreLib/src/System/Collections/Generic/Dictionary.cs)
  starts with a plain hash of a text and changes to a random one so. A `Map` goes through its keys in the order they came, so no result
  changes, and what the refusal is about holds: nothing is asked before it is needed. Cost: a branch in `Hasher.add`, to be measured.
- A seed in every map, as Rust: safe with no rule of when, and each program pays.
- A `SecureMap` beside it, as Blood: the one who needs it has to know.
- As it is, with the numbers written beside the refusal.

### 4. A `-` before a number with a method after it

[Numbers](DESIGN.md#numbers) says that the `-` is part of the literal. The compilers make `-2.5_f64.floor()` be `-(2.5.floor())`, `-2.0`.

- **An error that asks for parentheses (*decided*)**, `(-2.5_f64).floor()` or `-(2.5_f64.floor())`. As JavaScript has it for
  [`-2 ** 2`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Operators/Exponentiation). No file of this repository writes one.
- The rule of the compilers, which is Rust's and [Swift's](https://forums.swift.org/t/gotchas-related-to-prefix-operators/63086), written down
  in place of the sentence, and the formatter shows it by parentheses. A wrong number stays silent until the file is formatted.
- Part of the literal, as the document says: `-x.floor()` then differs from the same with the number put in.

### 5. A field that is called, and a method of its name

`job.run()` calls the field `run` until a library adds a method `run`, or a file adds a `use`: then it calls that, with no word.

- **A field is called in parentheses, `(job.run)()`, and `job.run()` is a method alone (*decided*)**, as in
  [Rust](https://doc.rust-lang.org/book/ch13-01-closures.html). The two never meet, whatever is added later. `(job.run)()` is taken today, and does what the call without them does.
  `job.run()` with a field `run` and no method is an error that names the other spelling. Cost: `button.on_click()` is `(button.on_click)()`. The packages
  that the compiler in Rust reads call a field so in one place, in `core`.
- An error where both fit, as for two methods that do: a version that adds a method stops a file that calls the field.
- As it is, the method first.

### 6. The value out of a `Box`

Nothing gives it: `(*b).move()` is an error and `into_parts` is `pub`. [Destructors](DESIGN.md#destructors) says so with no reason.

- **A method, `b.into_value()`, of a `Box` whose value has a size (*decided*)**, the name `Atomic` has for it. A few lines in `core`, and no rule.
- `(*b).move()`, as [Rust's `*b`](https://doc.rust-lang.org/reference/expressions.html): the compiler then ends a `Box` that holds nothing.
- As it is: `replace`, or a node that is an `Option[Box[T]]`.

### 7. A number too large for a smaller float

`f32.checked_from(1e100_f64)` is `Some(inf)`, where `f32.parse("1e100")` is an error.

- **It does not fit (*decided*)**: `from` panics and `checked_from` gives `None`. What is infinite already stays so, and a small loss is rounded as now.
  So the two ways to read a number agree.
- It rounds to infinity, as Rust's `as` and IEEE 754, and `DESIGN.md` says that `checked_from` takes it.

### 8. A `Result` that is bound and never read

`let ignored = save()` drops an error with no word. [Syntax](DESIGN.md#syntax) has a result dropped by `.drop()` alone.

- **A warning at a binding of a `Result` that nothing reads (*decided*)**, one hidden by a later binding too. `let _ =`, `.drop()` and `catch _`
  say it on purpose. A warning, as what is half written has many.
- An error, as the statement `save()` is.
- A warning at any binding that is not read, as Rust: it is told too of what is kept for its end alone.

### 9. Text of several lines

`"""` opens a second kind of string, with rules of its own: no escapes, so no way to write `${` as text, and quotes counted. It goes.

- **A `"` that ends its line opens a text, and a `"` closes it as a `}` does, at the indentation of the line that opened it (*decided*).** The lines between stand deeper, and what
  white space they share at their start is taken off, as [Nix](https://nix.dev/manual/nix/2.28/language/string-literals) and
  [Julia](https://docs.julialang.org/en/v1/manual/strings/) do. Escapes and `${}` are those of every string. A `"` between needs no escape, as only one at the opening line's
  indentation closes. My own design.

  ```
  let usage = "
      Usage: ${name} "file"
        -h   help
  "
  ```

- A string runs to the next `"` on any line, as in [Rust](https://doc.rust-lang.org/reference/tokens.html): every quote in it is escaped, 166 in the blocks of today, and the indentation
  is part of the text.
- A mark for a raw text beside it: a second kind again, for three blocks.
- `"""` as it is, or `$"""` to substitute.

What follows from it:

- The first line that is not empty and not deeper than the opening line closes the text or is the error, which is told at the opening quote, and reading goes on after that line's end. So a quote
  too many at the end of a line is found a line later at the median and 5 lines at the ninetieth of a hundred, in 3,137 tries on the files here. By Rust's rule the text
  would run 23 and 123.
- There is no line end after the last line, as today: an empty line before the closing quote gives one. Lines that all start with white space of their own write the first as `\x20`.
- A line whose white space is not that of the others, a tab against spaces, is an error, as today. A substitution ends on its line and holds no such text, as today.
- `"""` is an error that says how a text is written now. A string that is open at the end of its line, with text after its quote, is the error it is today.
- All 49 blocks outside `tests/syntax` keep their text, by a model of the rule, with 3 backslashes doubled. The lexers, the formatter, the grammars of `editors/` and the fixtures of the tests change.

### 10. Small rules of the syntax

All three are *decided*:

- **`1..2..(3..4)` takes parentheses at both**, as comparisons that follow one another do.
- **The formatter writes `let mut n` as `mut n`**, which 2,304 lines have and no line of the packages the other.
- **`(read()).await()` is taken as `read().await()`**, as parentheses make no value to hold.

### 11. Three modules whose last names are one

`east.log`, `west.log` and `north.log` cannot all be used in one file. [Modules](DESIGN.md#modules) refuses a new name on import, so that a search finds every use.

- **As it is (*decided*).** No file here meets it, and a new name can be allowed later with no program broken. The document names the way around: an
  item of the module, or a module between.
- `use north.log as north_log`, for a module alone.

### 12. The text of a `Duration`

It has none, and [Attributes](DESIGN.md#attributes) prints one.

- **Several units, as [Go](https://pkg.go.dev/time#Duration.String) (*decided*)**: `1m30s`, `1h30m0s`, and below a second one unit, `350ms`, `12.25us`. Nothing is `0s`. It is exact.
- One unit alone, `90s` and `5400s`: easier to line up, harder to read for a long time.

### 13. What the tests of a program gain first

None is in the language, and Blood has all by its authors' word. These three are *decided*, in this order, and are on the [roadmap](roadmap.md), each with a proposal of its own when it is next:

- **Tests by properties, with a failing input made smaller.** The values are made by reflection, as `Show` is derived.
- **A scheduler of tasks that runs by a seed, with a clock that is not real.** `Tasks` and `Clock` are effects, so a test gives its own.
- **What a dependency may use, `Fs` or `Net`, stated beside `allow_unsafe`.**

Not taken: errors of the compiler as JSON, as an editor reads them by LSP.

## What needs no decision

### The crashes

1. **An associated type that an impl lacks is an error type from the moment the lack is told.** *Shown.* `assoc_value` says "where it is missing, which is reported" and
   gives the same `None` as before it is read, so the type stays open and goes through a body that seems whole.
2. **An instance whose types hold an error is not made.** *Shown.* `instantiate` looks at the arguments alone, and `type Out = Missing` comes in by the body.
3. **The end of what a pattern leaves of a moved value counts as its move.** *Shown.* `if x.move() is Some(p)` drops the rest, and the search for the move
   stops at a drop.
4. **Every statement that reads a place the body names notes where.** *Shown* for `Len` and `Read`, which did not. `Lowered.read` gives the statement's own node where
   none is noted, as three of its neighbours do: a place that is a little wide is better than an end.
5. **`assert` keeps a side that was moved in a local.** *Shown.* It read the operand again in the branch that fails.
6. **A `fn` type names no source past its parameters.** *Shown.* `written_fn` cut the parameters and kept the sources. `let f = lent` is then taken as the closure
   `|n| lent(n)` is, which is still to write.
7. **A pattern of a `Never` value, and each part of it, is of `Never`**, decided where a pattern is entered and not in each kind, as `DESIGN.md` takes `Never` where any
   type is expected. *Shown*, but for a name bound there and read after, which needs its local.

### What finds the next one

- **`Mutator` edits lines**: takes one away, doubles it, swaps two, puts `.move()` after a name, `return` in a block, an unknown type or `Never` for a type. The mutants of today cut at any
  character, and one in seven parses. Line edits found all of the above. The number of mutants stays, so the test takes as long.
- **A mutant with no `unsafe` that ends as `Outcome::Undefined` fails the test.** The outcome is thrown away today. The hole of decision 1 is found so.
- **`hype lsp` is held to the same mutants.**

### The cost of the check

- **What a region holds is kept as runs of points**, as rustc's
  [`SparseIntervalMatrix`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_index/interval/struct.SparseIntervalMatrix.html), which its `RegionValues` has. It is the
  largest of the four tables.
- **A block's state lists what may hold a value there, and no bit for what does not**: the moves of what is moved or ended somewhere, the live locals and the loans in scope. A local out of scope
  costs nothing. All lists lie in one buffer, a range a block. My own choice. Refused: sets in parts that blocks share, which count their holders.
- **A test holds 4,000 formatted writes to a stated number of bytes**, and twice as many to about twice that.

### The library

- **`[T].copy_from` is a copy of bytes the backend writes**, in the pieces it copies a struct by, and `Vec.push_all` and `Vec.filled` go by the like. A loop by `u8` takes 23 ms for 100 MB, by `u64` 9.6 ms, and
  Rust 6.
- **`find` looks for the first byte eight at a time.** 88 ms for 100 MB, against 6.
- **`Vec.reserve` past the address space panics alike everywhere**: `pages_of` asks before it adds.

### `DESIGN.md`

- *Errors*: a panic is not the only thing a signature does not show. A closure and a destructor carry effects of the function that wrote them. *Goals* says what a signature shows: what the caller supplies.
- *Attributes*: a private field read by another module's function is an error, as *Reflection* has it.
- *Syntax*: names are ASCII letters, digits and `_`; the parser takes 256 levels, and a chain of operators by its length; a fallback in a condition takes parentheses.
- *Packages*: a method may be added in a version that breaks nothing, though a call that two then fit is an error, as the call can be written so that it holds in both.
- *Enums*: `A | B if guard` tests the guard once, for the first that matches.
- *Destructors*: `defer` reads its arguments as the block ends, with an example. *Numbers*: `checked_from` drops a fraction and rounds.

### Errors that say more

- `.Off =>` after an arm with no comma: the comma. `let .Ok(n) = s else`: `if s is` or `match`. A `Fmt` kept by a `let`: `String.from`. `return` where a `Result[(), E]` is returned: `return ()`. `defer f()?`: the way out first.
- Signature help shows how a method takes `self`, and `from` and `uses`.

### The examples

- `examples/tour` ends with 0, and the overflow is a program of its own. `examples/echo` returns a `Result` from `main`, so a wrong port ends with 1.

## Stays as it is

- **`None` for an `Option[Option[T]]` is the outer one, and an `Option[T]` is wrapped.** Decided with its reason, and no function here returns one.
- **`T.from` of a number panics where it does not fit.** Decided with its reason. A new name for it would change most files.
- **A body that reflects checks the chosen branch alone.** Decided. The names in the others could be looked up, which waits for a mistake it would have found.
- **A call by a name gives `self` away with no `.move()`**, a guard is tested once, `else` binds loosest, and a `loop` gives no value.
- **A `Vec[&T]` is used where it ends.** What it refers to is declared before it. A promise that a destructor does not look, Rust's `#[may_dangle]`, is `unsafe` for a rare gain, and can come later.
- **`Threads.join` takes no must-close result**, until a program needs one.
- **No types with limits, budgets of the heap or `errdefer`.** No code here asks for one.

## The order

1. Decision 1 and the crashes, with the edits of lines in the tests.
2. The rules that a program written today may break by: decisions 4, 5, 7, 9 and 10.
3. The cost of the check.
4. The library: decisions 3, 6 and 12, the copy and `find`.
5. Decision 2, and the warning of decision 8.
6. The document, the errors and the examples.
