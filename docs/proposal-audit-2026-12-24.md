# What the audits of 2026-12-24 found, and what mends it

Two audits, of [soundness and crashes](research/2026-12-24-soundness-and-crash-audit.md) and of
[the language as it reads](research/2026-12-24-language-audit.md), and the open [issues](ISSUES.md). Each cause below was read in the code.
Paths under `mir/`, `check/`, `program/` and `borrowck/` are of `sema`, and each change of a stage goes into both compilers.

## Decisions

The user has chosen what is marked *decided*, and the options beside it are refused.

### 2. A program that runs out of stack

It ends by a bare SIGSEGV. `DESIGN.md` names no such end.

- **It says so, by a handler on a stack of its own (*decided*)**: ``panic: out of stack`` and the status 101, as every panic, with the place left
  out where it is not known. [Rust](https://doc.rust-lang.org/nightly/src/std/sys/pal/unix/stack_overflow/handler_signal.rs.html) prints
  "has overflowed its stack" so. It costs nothing until it happens, and four systems' code in `std`, with an entry in assembly in both backends.
- A check at the start of each function: a line number for certain, for some instructions in every call.
- `DESIGN.md` says that it ends by the system's signal, and nothing changes.

### 8. A `Result` that is bound and never read

`let ignored = save()` drops an error with no word. [Syntax](DESIGN.md#syntax) has a result dropped by `.drop()` alone.

- **A warning at a binding of a `Result` that nothing reads (*decided*)**, one hidden by a later binding too. `let _ =`, `.drop()` and `catch _`
  say it on purpose. A warning, as what is half written has many.
- An error, as the statement `save()` is.
- A warning at any binding that is not read, as Rust: it is told too of what is kept for its end alone.

### 11. Three modules whose last names are one

`east.log`, `west.log` and `north.log` cannot all be used in one file. [Modules](DESIGN.md#modules) refuses a new name on import, so that a search finds every use.

- **As it is (*decided*).** No file here meets it, and a new name can be allowed later with no program broken. The document names the way around: an
  item of the module, or a module between.
- `use north.log as north_log`, for a module alone.

### 13. What the tests of a program gain first

None is in the language, and Blood has all by its authors' word. These three are *decided*, in this order, and are on the [roadmap](roadmap.md), each with a proposal of its own when it is next:

- **Tests by properties, with a failing input made smaller.** The values are made by reflection, as `Show` is derived.
- **A scheduler of tasks that runs by a seed, with a clock that is not real.** `Tasks` and `Clock` are effects, so a test gives its own.
- **What a dependency may use, `Fs` or `Net`, stated beside `allow_unsafe`.**

Not taken: errors of the compiler as JSON, as an editor reads them by LSP.

## What needs no decision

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

1. Decision 2, and the warning of decision 8.
2. The document, the errors and the examples.

## Changed

- **Decision 10, `let mut`**: an error, by the user's word during the work, where the plan had the formatter rewrite it.
- **Decision 10, `(read()).await()`**: stays the error it was. The user asked for a stricter syntax during the work, and parentheses that say nothing are errors now.
- **Decision 3, when a `Map` takes a key**: once 512 places that lie together are full, not once a search goes too far, as keys that each find a free place
  at once still build a run that a later search goes through. Each such map asks for a key of its own, not the program for one, so nothing is shared
  between threads. A count for each 512 places does it, as looking around each new entry made an insert a third slower.
- **The copy of bytes** is written in the library, in blocks of 64 bytes, which the backend copies as a struct, and not by the backend: one text for both processors.
  8 ms for 100 MB, against 20.

## Decisions taken in the work

- **What a mutant's crash shows beside the plan's own list is mended with it.** A longer run of the edited lines found four more: a loop over a `Never`, a closure whose body is
  a `Never`, a `Never` read where a value with a reference goes, and `.move()` of a part of a `comptime` value.
- **A pattern of a `Never` still names what is there**: its type, its fields and its variants are looked up as in any pattern, and only what its parts are held to is `Never`. My own choice.
  Refused: a `Never` that takes any pattern unread, by which a wrong name in one is not told.
- **What the user asked for beside the plan, a syntax with no two readings and no needless forms**, is the two bullets in bold of *Syntax* in `DESIGN.md`, with leading zeros, `1E+3` and
  a capital name that a pattern binds. They were chosen by asking the compiler for about a hundred doubtful spellings.
- **Left as it is among them, my own choice**: hex digits of either case, uneven `_`, an escape that is not needed, `== true`, an empty `else { }` and the case of declared names. None
  reads as another thing, and `f(a: a)` is written `f(a:)` by the formatter. Waits for the user: whether `a || b && c` and `a << b + c` take parentheses, which *Syntax* refuses and which is common here.
- **A block that only the one before it leads to keeps no list of what holds where it starts**: the state is carried on into it. My own choice: with a list for each, 4,000 values alive to the end took
  133 MB, where the bits took 22, and now it is 11.
- **The memory a check takes is held by a limit on the process**, `ulimit -d`, on Linux alone: 64 MB for 4,000 formatted writes and 128 for 8,000. It took 776 and 907 MB in the two compilers, and takes 32
  and 44. Refused: an allocator that counts, which is unsafe code, and the workspace [forbids that](https://doc.rust-lang.org/rustc/lints/levels.html#forbid).
- **A program the Rust compiler builds, and a run of the interpreter, have one fixed number for a random one.** My own choice: that compiler leaves out a file that names a library, as
  Windows needs for its random numbers, and it builds the compiler in Hype alone. A run of the interpreter gives one result each time.
- **`find` reads eight bytes by a copy of a stated size**, which both backends make one load, so no address has to be aligned. 8 ms for 100 MB, against 88.
