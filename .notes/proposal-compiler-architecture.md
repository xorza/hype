# Proposal: compiler architecture and implementation plan (2026-12-21)

Covers the crates of the compiler, their base data types, who owns and who calls whom, and the
order the work lands in. Facts and sources are in
`.notes/research/2026-12-21-compiler-architecture.md`, cited below as "research". `DESIGN.md` is the
language. Where it was silent and the plan needed an answer, the answer and its reasons are under
**Language**, and `DESIGN.md` now states each as a rule; the rest is listed under **Open
questions** and in `DESIGN.md`'s "Not decided yet", and is not answered here.

# Part 1: Decisions

## The pipeline

```text
text ─lex→ Tokens ─parse→ Ast ─collect, resolve, check→ Hir ─lower→ Mir ─┬→ interpreter (comptime, `hype interpret`)
                                                                         ├→ borrow check
                                                                         └→ machine code ─link→ executable
```

- **Four forms of a function body: `Tokens`, `Ast`, `Hir`, `Mir`.** `Ast` is what was written.
  `Hir` is a typed tree: every name resolved, every method call and overloaded operator a call to
  a known function, every `comptime for` unrolled. `Mir` is a control-flow graph of places and
  operands, where moves, drops, `defer` and `?` are explicit. As rustc's AST, THIR and MIR
  (research: Pipeline). Refused: type checking straight into `Mir`, which leaves the checker
  building a graph while it still infers types; a second tree between `Ast` and `Hir` for name
  resolution alone, which Hype does not need, as it has no macros and no glob imports.
- **`Hir` lives from the check of a body to its lowering, and is then dropped**, as rustc drops
  its THIR once MIR is built. Signatures are written in full, so no body reads another's `Hir`.
- **`Mir` is the one definition of what a program does.** The borrow checker, the interpreter and
  the backend all read it, so drop order and `defer` order are decided once. Refused: an
  interpreter over `Hir`, a second implementation of those rules beside the lowering.
- **An operation that can panic is not a branch.** Overflow, division by zero and an index out of
  bounds are part of the operation's meaning in `Mir`; the interpreter and the backend each check
  and stop. A panic ends the program and nothing runs after it, so no analysis needs the edge.
  Refused: a check and a branch to a panic block after every operation, as rustc's `Assert`
  terminator, which exists there for the cleanup an unwinding panic runs; it would split a block
  at every addition.
- **The interpreter comes before the native backend, and stays.** Comptime needs it in any case.
  Before a backend exists it runs programs on every OS; afterwards it is the reference a backend
  is tested against, and `hype interpret` checks `unsafe` code as Miri does (research: Pipeline).
- **Every form is flat tables addressed by 32-bit ids.** No tree of boxes, no `Rc`, no arena
  lifetimes: a node is a row, a child is an id, a list of children is a run in a side array. As
  Zig's AST, which this layout cut to 13 bytes a node (research: Data layout). It also ports to
  Hype as written, where a reference cannot be stored without a lifetime rule.
- **Semantic analysis is driven by demand, one definition at a time, with no query framework.**
  A table per result holds `Lazy::Pending`, `Running` or `Done`; asking for a `Running` one is a
  cycle error. Refused: a fixed pass order, which cannot exist, as a type can name a comptime
  value whose initializer calls a function whose signature names another type; a general
  memoizing query system as rustc's and salsa, built for incremental rebuilds this compiler does
  not do.
- **A stage does no I/O and holds no clock, environment or thread.** It takes text or tables and
  returns tables. The driver reads every file once, keeps it for the run, and writes the output
  once. As the sans-I/O shape (research: Tests). This is `DESIGN.md`'s own rule, "a signature
  shows everything a function can affect", held by the compiler for itself.
- **Every crate but `hype_driver` and `hype_corpus` is `#![no_std]` with `alloc`**, so
  rustc refuses a file, a clock, an environment variable or a thread in a stage, and a port to
  Hype replaces `Vec`, `String` and `Box` alone. As wasmparser and gimli build. Cost: `core`'s
  float functions only, so a float intrinsic the interpreter needs is written here; a test names
  `std` itself. Refused: std with the I/O modules banned in `clippy.toml`, a list someone keeps
  complete; a rule in `AGENTS.md` alone, which nothing holds.
- **Types and expressions share one grammar**, as in Zig (research: Syntax). `Vec[i32]`,
  `Array[u8, 64]`, `players[i]`, `[u8]` and `[1, 2, 3]` parse the same way, and the checker
  decides which is a type. Refused: a separate type grammar, where the parser must know whether
  each argument in `[...]` is a type or a value before names are resolved.
- **The lexer ends statements**: it emits one `Newline` token where a line ends a statement, by
  the rule under Language on the tokens either side of the line end, as Go inserts semicolons
  (research: Syntax). Refused: a flag on each token that the parser reads where it sees fit, which spreads
  one rule over every statement form.
- **Generic code is checked once and instantiated by substitution**, except a function that uses
  reflection, which `DESIGN.md` checks per type: that one has a `Mir` per instance. A consumer
  asks for the `Mir` of an instance and does not see the difference.
- **The first native target is aarch64 Linux, as a static executable.** Linux keeps its system
  calls stable, so nothing is linked in, and the format is the simplest of the three systems'
  (research: Platforms). It runs in CI on GitHub's arm64 Linux runners, and the same instruction
  backend then serves macOS on Apple silicon, where only the file format and the system-library
  calls are new. Refused: x86-64 Linux, after which macOS needs a second backend and a second
  format; aarch64 macOS first, against `DESIGN.md`'s order and the hardest format, as every
  executable links `libSystem` at load time and carries a signature. Cost: x86-64 machines wait
  for the second backend, and a native test runs only where the host is a target.
- **aarch64 macOS is the second target, as an executable its loader starts.** macOS runs no
  static executable and none that does not load `libSystem`, and keeps no system call the same,
  so the runtime there calls the library's `write` and `_exit`, each through eight bytes the
  loader fills, where on Linux it makes the system call (research: Platforms). The linker
  writes the Mach-O file and its signature itself, as Go's does. Refused: Apple's linker and
  `codesign` run by the driver, tools a machine may not have and no other system has, so no
  other machine could build for macOS; raw system calls in an executable that loads the
  library only to be started, which run today and are no interface Apple keeps. Cost: a
  SHA-256 and a second format in the linker, and an import, which the static format has no
  place for: an object with one is none for Linux.
- **x86-64 Linux is the third target, and Windows the fourth.** x86-64 Linux adds an
  instruction backend and nothing else: the format, the static executable and the system
  calls are there, and the library's `platform/linux.hype` picks its call numbers by
  `target().arch`. One thing is new a target, as for the first two, and the backend is shown
  not to be shaped by aarch64 before more stands on it. Windows follows on both
  architectures: a third format, and imports as macOS's are. Refused: Windows on aarch64
  first, a target few machines run, with the second instruction set tried last; WebAssembly,
  a stack machine under a backend of registers and branches, where a raw pointer and
  `syscall` mean nothing. Cost: Windows waits longest. Each is its own proposal.
- **Debug info is the line table and a frame record, in the executable itself.** Every
  function keeps a frame record on every target, which Apple's rules ask, "The frame pointer
  register (`x29`) must always address a valid frame record"
  ([Apple: writing arm64 code](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms)),
  so a stack is walked with no table. A build writes DWARF's line table and an entry a
  function, its name, its addresses and its file, into the executable on Linux and macOS
  alike, with no `dSYM` beside it: a debugger steps by line and breaks at a file's line, and
  a profiler counts by line. `hype build --strip` leaves it out. As Go, whose binaries
  "contain DWARFv4 debugging information" on both systems and whose linker omits it under
  `-w` ([Go: debugging with GDB](https://go.dev/doc/gdb), [cmd/link](https://pkg.go.dev/cmd/link)).
  Refused: variables and types as well, a second description of the program that every
  change of the backend keeps true, written before the types have landed, where wrong is
  worse than none; frame records alone, where a native build is debugged as assembly. Cost: a
  debugger prints no value yet, and a file grows. It is its own proposal.
- **Only 64-bit little-endian targets exist, so layout takes no target.** `usize` is 8 bytes. A
  32-bit target is a later proposal, which adds the parameter with its first use.
- **`hype` has four commands, each with one meaning**: `check` reports errors, `interpret` runs
  the program in the interpreter, `build` writes the executable, `run` builds and executes it and
  is an error where the host cannot run the target. Each takes a package folder, the current one
  by default. As `cargo run` and `cargo miri run` are two commands. Refused: `run --interpret`, a
  flag that changes what a command does; a `run` that interprets where it cannot execute, which
  behaves differently per machine. `test`, `fmt`, `add` and `update` come with their own
  proposals, each decided under Language.
- **Errors print in one order**: by file in the order loaded, then by position, whichever stage
  found them, so a run's output does not depend on the order the stages ran in.
- **No `unsafe` Rust.** `unsafe_code = "forbid"` joins the workspace lints: the interpreter's
  memory is a `Vec<u8>`, and nothing else needs it.

## Language

What `DESIGN.md` left open and the plan needed, decided here with what was refused. `DESIGN.md`
states each as the language's rule; this section keeps the reasons and the sources.

- **Every `.hype` file under `src/` is a module and is checked**, used or not, as `DESIGN.md`
  makes the file the declaration. A module and an item of its parent module with one name are
  an error, as `DESIGN.md` gives every name one place of declaration.
- **A package is a folder with a `package.hype` and a `src/`.** `interpret`, `build` and `run`
  need a `fn main` in `src/main.hype`; `check` does not. The manifest is lines of
  `key = value` whose values are Hype literals, read by the compiler's own lexer and
  expression parser, so there is no second grammar, as Zig's `build.zig.zon`. Its keys are
  `name`, `version`, `unsafe`, `dependencies` and `pins`, each below; an unknown key is an error, `name` alone is required
  and every other key has a default, and its errors print with every other, as it is a file of the program. Refused: a `--unsafe` flag until the manifest is designed; a TOML subset or
  JSON, each a second parser; `hype.pkg`, an extension editors do not know. Cost: a file name and
  a syntax fixed before the rest of the manifest is designed.
- **A number literal has no default type.** It takes the type the place it is written in states:
  an annotation, a parameter, a field, the return type, or the operand, branch or element beside
  it. Elsewhere it carries a suffix, `5_i32`, `1.5_f32`, `64_usize`, and a literal with neither
  is an error. So the checker settles a literal inside its own statement, never from a later
  one, and the type table has no untyped number. Refused: Go's untyped constants and Zig's
  `comptime_int`, a literal that takes a type per use; Rust's inference with `i32` as the
  fallback; a suffix on every literal, which repeats a type written beside it. Cost:
  `let x = 5`, `comptime N = 64` and `for i in 0..10` each take a suffix or an annotation.
- **An integer type has any width from 1 to 64 bits**: `i1` to `i64` and `u1` to `u64`, beside
  `isize`, `usize`, `f32` and `f64`, as Zig's `u7` and `i24`
  ([Zig: integers](https://ziglang.org/documentation/master/#Integers)). A value is stored in 1,
  2, 4 or 8 bytes, the next that holds it, extended by zero or by its sign, so every operation is
  a register operation and a range check, and no backend needs a routine. Refused: fixed widths
  of 8, 16, 32 and 64 alone, as Go; widths to 128 or to Zig's 65 535, multi-word arithmetic
  written in the interpreter and every backend. Cost: `i` or `u` before a number from 1 to 64
  names a type and nothing else, so `i1` and `u2` are not names a program can declare, as in Zig.
- **A number is written as in Rust, its suffix always after an underscore**: decimal, `0x`, `0o`,
  `0b`, `_` between digits, a float as `1.5`, `1e9` or `2.5e-3` with a digit on both sides of the
  point, so `5.drop()` is a method call
  ([Rust reference: literals](https://doc.rust-lang.org/reference/tokens.html#number-literals)).
  `5_u8`, never `5u8`: one spelling. A literal with no point and no exponent is an integer, so
  `let x: f32 = 5` is an error and `5.0` or `5_f32` is right; a float type cannot follow a
  `0x` literal, where `f` is a digit. Refused: both spellings of the suffix, as Rust; no digit
  separator.
- **A string closes on the line it opens on, with Rust's escapes**: `\n`, `\r`, `\t`, `\\`,
  `\"`, `\'`, `\0`, `\xNN`, `\u{…}` and `\$`; a character is `'a'`
  with the same escapes
  ([Rust reference: literals](https://doc.rust-lang.org/reference/tokens.html#character-and-string-literals)).
  A missing quote is then an error on its own line and the rest of the file still parses, as Go,
  Zig and C end a string at the line end. Refused: a string across lines, as Rust, where one
  missing quote takes the rest of the file. Text of several lines is the `"""` block, below.
- **A comment runs from `//` to the end of its line, and there is no other form**, as in Zig
  ([Zig: comments](https://ziglang.org/documentation/master/#Comments)): one way to write one,
  and a line is read without the lines around it. Refused: `/* */`, nested as Rust's or plain as
  C's, where a missing `*/` hides the rest of the file. `///` and `//!` are documentation, below.
- **A line end closes the statement only after a token that can end one**: a name, a literal,
  `)`, `]`, `}`, `?`, `break`, `continue` or `return`. So a line that ends in an operator, `,`,
  `=`, `=>`, `->`, `:` or an open bracket continues, which is Go's rule read from the other side
  ([Go specification: semicolons](https://go.dev/ref/spec#Semicolons)). A line that starts with
  `.`, `)` or `]` continues the one before it: the first is `DESIGN.md`'s rule, the other two
  let a call close on its own line with no trailing comma. This widened `DESIGN.md`'s first sentence,
  which named a binary operator, a comma and an open bracket. Refused: that list to the letter,
  where `let x =` cannot break before its value; Go's rule alone, where the last argument needs
  a comma. An `else` starts no line: it follows its `}`. A list between brackets may end
  with a comma, whatever it lists, as the parser's one `comma_list` reads them all.
- **The operators and their precedence are Rust's, without `as`**
  ([Rust reference: expression precedence](https://doc.rust-lang.org/reference/expressions.html#expression-precedence)):
  `+ - * / %`, `& | ^ << >>`, `!`, `== != < <= > >=`, `&& ||`, `..` and `..=`, and the compound
  assignments. A bit operator binds tighter than a comparison, so `a & b == c` is
  `(a & b) == c`, and comparisons do not chain: `a < b < c` is an error. `?` is postfix; `else`
  and `catch` after an expression bind loosest, above assignment alone, and take a whole
  expression to their right. An assignment is an expression of type `()`, as `DESIGN.md`'s
  `|p| total += p.hp` needs. Refused: Go's five levels, where `a + b << c` groups unlike C and
  Rust; Carbon's and Pony's refusal of unparenthesised mixes, a table of pairs in place of one
  order.
- **`continue` exists, without a label**, beside `break`: it goes to the next turn of the
  innermost loop, through the same drops and `defer` calls the end of the body runs. Refused:
  none, where a skipped item is an `if` around the rest of the body.
- **A struct value is its name before a named tuple**: `Point(x: 0, y: 0)`,
  `Error.Parse(cause: e)`, the marker `@Range(min: 0, max: 100)`, and the pattern
  `Shape.Circle(r)`, which follows `DESIGN.md`'s `let (min, max) = …` and `(min: lo, max: hi)`.
  `DESIGN.md` calls a tuple a struct without a name and writes it `(w: 800, h: 600)`; this is
  that literal with the name in front, as Gleam writes a record
  ([Gleam: records](https://tour.gleam.run/data-types/records/)) and Swift a
  memberwise initializer. So a `{` after an expression always opens a block, `if x == limit {`
  has one reading, and `Some(x)` is the same shape. A value has no `Point(x, y)` shorthand, which
  would read as a call; a label is what tells the two apart, as Hype has no named arguments.
  Declarations keep their braces: parentheses there, `struct Player(name: String)` beside
  `enum Shape { Circle(r: f32) }`, were offered for the symmetry with a value and refused, as
  an `enum` would keep braces around variants in parentheses. This replaced `DESIGN.md`'s first form, `Name { field: value }`. Refused:
  that form with parentheses required in a condition, as Rust and Go; a look past the `{`, which
  Rust refused; `Point.{ x: 0 }`, punctuation for this alone that leaves a tuple and a struct
  two unrelated literals.
- **The library marks what the compiler must find, and what the compiler must supply.**
  `@lang(option) enum Option[T] { … }` names an item for the compiler, from a closed list whose
  shape it checks; `@intrinsic fn size_of[T]() -> usize` declares a function with no body, which
  the compiler supplies. As Rust's `#[lang = "…"]` and its intrinsics (research: Library), and
  as `DESIGN.md` already has markers the compiler understands. An `@lang` `impl` block is how the
  library gives methods to a built-in type, as `i32` or `*T`. Any package may hold them, so a
  smaller library can stand in for `std`. Refused: a fixed path in a package named `std`, as Zig
  finds `std.builtin`, which ties the compiler to the library's files; the items defined inside
  the compiler, against `DESIGN.md`'s library that is not built in.
- **A file sees without `use` only what the language names**: the number types, `bool`, `char`, `Str`,
  `Fmt`, `Type`, `Never`, `Array`, and `Some`, `None`, `Ok` and `Err` with their types `Option` and
  `Result`, which `DESIGN.md` calls built in and which resolve to the library's `@lang` items.
  Every other name, `Vec` and `print` among them, takes a `use` line, as in Go and Zig, so a
  search finds where each comes from, as `DESIGN.md` asks. Refused: a prelude the library marks,
  as Rust's, names from nowhere; `use` for `Option` too, the same four names in every file.
  Cost: a `use` line for every library name; `DESIGN.md`'s examples leave theirs out and say so.
- **A package names its dependencies in `package.hype`**:
  `dependencies = (std: (path: "../../library/std"))`, a named tuple with a field a dependency,
  the field's name the one `use` paths start with, its value where the package is: a folder, by
  a path from the manifest's own. A fetched package will differ in that value alone. The
  standard library is listed as any other, as `DESIGN.md` asks and Gleam lists its own
  ([Writing Gleam](https://gleam.run/writing-gleam/)). Refused: a command-line flag, as
  rustc's `--extern`, which leaves a folder unable to say how it is built; a library found
  beside the compiler, as Rust's sysroot, which makes `std` special. Cost: the key's shape is
  fixed before versions are designed.
- **The library reaches Linux through one intrinsic**,
  `@intrinsic unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> isize`,
  and builds `Out`, `Fs`, `Clock` and the heap on it. The executable
  stays static and holds no outside code, as Go calls the Linux kernel directly, whose system
  calls are a stable interface (research: Platforms). An external function names one of
  a C library, so on Linux a call of one is an error at `hype build`, until dynamic linking
  and its proposal. Refused: the C library linked now, a dynamic
  executable before anything prints; a closed list of functions written in the compiler, a
  compiler change for each new one. Cost: the library holds code for each system.
- **A panic prints `path:line:col: panic: message` on standard error and exits with status
  101**, the status of a Rust program that panics
  ([std: `panic!`](https://doc.rust-lang.org/std/macro.panic.html)), the line in the shape of a
  compile error, so a tool that jumps to one jumps to the other. `hype interpret` ends the same
  way, on every system. The message of a built-in check is fixed text: `integer overflow`,
  `division by zero`, `index out of bounds`. Refused: `SIGABRT`, as Zig and C's `abort`, which a
  debugger stops at, where the shell adds its own line, the interpreter would kill itself to
  match, and Windows has no signal; status 2, as Go, which is also a usage error's.
- **A panic names its file from the package's folder, with `/` on every system**:
  `src/main.hype:3:5` for the package being built, `std/src/vec.hype:10:5` for a dependency,
  under its folder's name. The executable then holds nothing of the machine that built it, and
  the same source gives the same bytes from any folder and host; `hype interpret` prints the
  same line. As Go's `-trimpath` records a file by its module and not its place on disk
  ([`go build`](https://pkg.go.dev/cmd/go#hdr-Compile_packages_and_dependencies)), and Rust's
  `trim-paths` ([RFC 3127](https://rust-lang.github.io/rfcs/3127-trim-paths.html)). Refused:
  the path as a compile error prints it, from the folder `hype` ran in with the host's
  separators, as first built, where `hype build ../app` wrote `../app/src/main.hype` into the
  program. Cost: a panic and a compile error name one file two ways where `hype` runs from
  another folder.
- **A program panics by calling `panic("index ${i} out of range")`**, an `@intrinsic` function
  that takes a `Fmt` and returns `Never`: a built-in type with no value, taken wherever any type
  is expected, which is also the type of `return`, `break`, `continue`, `fail` and a `loop`
  with no `break`. So `assert`, `unreachable` and `todo` are library functions, and a program
  may declare `fn fatal(message: &Str) -> Never`. As Rust's `panic!` and `!`, Zig's `@panic` and
  `noreturn`, Kotlin's `Nothing`. Refused: a `panic` keyword and no such type, where a function
  that always panics cannot say so and each helper needs a keyword of its own.
- **A function cannot store one reference parameter in what another parameter reaches.**
  `fn set_input(self: &mut Parser, s: &Str) { self.input = s }` is an error in its body: the
  caller would have to keep `s` as long as the parser, and no signature can say so without
  lifetime syntax. It is written as a function that returns a new value,
  `fn with_input(s: &Str) -> Parser`, which `DESIGN.md`'s first rule covers. A generic
  container is untouched: `v.push(x)` on a `Vec[&Str]` passes a `T`, and the type carries the
  region. As Rust with every lifetime elided. Refused: one more rule, which ties a `&mut`
  parameter's references to every other reference parameter, errors at callers for references
  never stored; relations inferred from the body, which a signature then no longer shows,
  against `DESIGN.md`'s goal. Cost: no setter in place for a borrowed field.
- **A bare name of a `&mut T` lends it.** `move_units(w)` passes `w` on for as long as the
  callee's borrow lives, and `w` is usable again after it; where a `&T` is expected it is lent
  as shared; `w.move()` gives it away. One rule wherever the name stands, `let b = w` too, so
  `DESIGN.md`'s `update`, which hands one `&mut World` to two calls, is written as it reads. In
  `Mir` it is a `Ref` of `*w`. As Rust reborrows a `&mut` at a place whose type is known and
  coerces `&mut T` to `&T`
  ([reference: type coercions](https://doc.rust-lang.org/reference/type-coercions.html)); Rust
  moves it elsewhere, as into a generic parameter, which this rule does not. Refused: `&mut *w`
  written at every pass, as Swift writes `&x` at each pass of an in-out parameter
  ([Swift: functions](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/functions/#In-Out-Parameters)),
  noise on the commonest call of code that works through a `&mut`; a move alone, `DESIGN.md`'s
  first rule to the letter, under which its own example did not compile. Cost: a bare name is a
  copy of a copyable type and a loan of a `&mut`.
- **A temporary lives to the end of its statement**, and those of a block's last expression
  end before the block's `defer` calls and its locals, as Rust from its 2024 edition
  ([edition guide](https://doc.rust-lang.org/edition-guide/rust-2024/temporary-tail-expr-scope.html)).
  Nothing extends one: `let r = &make()` is an error, written `let v = make()` and
  `let r = &v`. Refused: Rust's lifetime extension
  ([reference: destructors](https://doc.rust-lang.org/reference/destructors.html#temporary-lifetime-extension)),
  a list of syntactic cases, each a behavior that cannot be taken back. The narrower rule,
  which widens without breaking a program. Cost: a line more where Rust extends, and a `Fmt`
  with a computed substitution is not bound by `let`.
- **A struct that holds a `&mut` is no view**: a method's result depends on `self`, as an
  owner's does, and a view is a struct of `&` references and plain values alone. A `&mut`
  reached through `self` lives no longer than the borrow of `self`, RFC 2094's reborrow
  constraints ([RFC 2094](https://rust-lang.github.io/rfcs/2094-nll.html)), so under
  `DESIGN.md`'s third rule as first written the body of
  `fn rest(self: &mut Cursor) -> &mut [u8]` was a borrow error against its own signature. As
  Rust gives a `&'s mut Cursor<'b>` no more than a `&'s mut [u8]`. Refused: every struct of
  references a view, where such a method moves the field out and back or is `unsafe`. Cost: an
  iterator over a `&mut [T]` yields through its associated type and builds each item by
  swapping the slice out, as Rust's `IterMut` is `unsafe` inside.
- **A pattern binds fields by name or is one of four more forms**: `_`, which matches
  anything; a number, `bool`, character or string literal, typed by what it is matched against;
  a pattern inside a pattern, `Some(Shape.Circle(r))`; and `A | B`, whose sides bind the same
  names. A pattern in `let` must match every value. Refused: guards, ranges and `name @ pattern`,
  Rust's remaining forms, where a guarded arm does not count toward covering every case; `_`
  alone, where a number is matched by an `if` chain. Cost: a condition on a matched value is an
  `if` inside the arm.
- **A generic parameter that is a value is declared `comptime N: usize`**:
  `impl[T, comptime N: usize] Array[T, N]`, `struct Matrix[T, comptime R: usize, comptime C: usize]`,
  as Zig marks a parameter known at compile time
  ([Zig: comptime](https://ziglang.org/documentation/master/#comptime)). Inside, `N` is a comptime
  value. This is `comptime`'s fourth position, beside a binding, `if` and `for`. Refused: a bare
  `N: usize`, told from a bound by whether a type or a trait follows the colon; `const N: usize`,
  Rust's, a keyword used nowhere else.
- **A type parameter's default is written `A = Heap`**, after its bound where it has one,
  `A: Alloc = Heap`, on the last type parameters of a struct or an enum alone:
  `struct Vec[T, A = Heap]`. A type written with fewer arguments takes it, as `Vec[String]` in
  a signature, a field or an annotation; in an expression an omitted argument is inferred
  inside the statement and never defaulted, so `Vec.new(&arena)` and `Vec[i32].new(alloc)`
  take their allocator from the argument, as `DESIGN.md` writes them. As Rust's
  `struct Vec<T, A: Allocator = Global>`, whose defaults stand on types alone and take no part
  in inference
  ([reference: generic parameters](https://doc.rust-lang.org/reference/items/generics.html)).
  Refused: a default taken in expressions too, where `Vec[i32].new(&arena)` is a mismatch and
  `Vec.new(&arena)` is not; no defaults, `Vec[String, Heap]` in every signature. Cost:
  `Vec[i32]` is a type on the heap where a type stands and a path with its allocator inferred
  in an expression.
- **A reference to an array is taken where one to a slice is expected**: `total(&buf)`,
  `read(&mut buf)` and `sum(&[1, 2, 3])`, a `&Array[T, N]` where the place states `&[T]` and a
  `&mut Array[T, N]` where it states `&mut [T]`: an argument, an annotated `let`, a field, a
  returned value. Nowhere else: a generic `T` stays the array, and method lookup converts
  nothing. As Rust's coercion of `[T; N]` to `[T]`
  ([reference: type coercions](https://doc.rust-lang.org/reference/type-coercions.html)) and
  Zig's of `*[N]T` to `[]T`
  ([Zig: type coercion](https://ziglang.org/documentation/master/#Type-Coercion-Slices-Arrays-and-Pointers)).
  Refused: `&buf[..]` written at each call, as Go's `a[:]`
  ([Go specification: slice expressions](https://go.dev/ref/spec#Slice_expressions)), four
  characters on the commonest use of a fixed array, and `sum(&[1, 2, 3][..])` for a literal.
  Cost: a change of shape, one word to two, that nobody writes, and that cannot be taken back.
- **A bound is one trait or several joined by `+`, and a trait bounds `Self` the same way**:
  `fn show_all[T: Eq + Show]`, `trait Ord: Eq { … }`. An impl of `Ord` for a type needs its
  impl of `Eq`, and inside `Ord` and under `T: Ord` what `Eq` declares is there, its
  associated types too. As Rust's bounds and supertraits
  ([reference: traits](https://doc.rust-lang.org/reference/items/traits.html#supertraits)),
  Swift's protocol inheritance and Haskell's superclasses. Refused: every trait alone, where a
  default method of `Ord` cannot call `==` and a trait cannot build on another's associated
  type. Cost: the solver follows a trait's own bounds, a `dyn Ord` table holds `Eq`'s methods,
  and traits that bound each other in a circle are an error.
- **A derive bounds each type parameter by its trait**: `@derive(Eq) struct Pair[T]` is
  `impl[T: Eq] Eq for Pair[T] {}`, the trait joined to a bound the parameter has, and a value
  parameter bound by nothing. An impl of `Copy`, derived or written, is refused where a field
  is not copied under its bounds. As Rust's derive, `impl<T: PartialEq> PartialEq for Foo<T>`
  ([reference: derive](https://doc.rust-lang.org/reference/attributes/derive.html)), and its
  E0204. Refused: the empty impl with no bound, `DESIGN.md`'s sentence to the letter, where
  `Pair[String]` is copied and a `U: Eq` that `Pair[File]` meets fails inside `eq`; a bound on
  each field's type, the most precise, which no source spells, which changes with a private
  field, and which reasons in a circle for a type that holds itself in a `Box`. Cost:
  `struct Ref[T] { r: &T }` derives a `Copy` that asks `T: Copy`, and the impl without it is
  written by hand.
- **A comparison borrows its operands, and every other operator takes them**: the methods
  behind `== != < <= > >=` take `&Self`, so `a == b` on two `String`s is written bare, as
  `DESIGN.md`'s `Eq` compares fields. The method of any other operator takes its operands by
  value, and an operand is an argument: a bare name that is not copied is an error, written
  `a.move() + b.move()`, or `&a + &b` where the type implements the operator for `&Matrix`. A
  value given away can hand its buffer to the result. As Rust's `Add::add(self, rhs)`, where
  comparisons "implicitly take shared borrows of their operands"
  ([reference: operator expressions](https://doc.rust-lang.org/reference/expressions/operator-expr.html#comparison-operators)).
  Refused: every operator borrowing, where a sum is always a new value and no type offers one
  that consumes; the left operand a receiver and the right an argument, two sides of `+` that
  read apart and one consumed with no mark. Cost: `a + b` on two matrices does not compile as
  written.
- **`a += b` on a type of the program is a trait of its own**, one for each compound
  assignment: `fn add_assign(self: &mut Self, other: Rhs)`, `a` borrowed in two phases as a
  receiver is and `b` an argument. It changes the value where it lies, on a field and through
  a `&mut` alike, and what is written first still runs first. Where a type has `+` and no such
  trait, `a += b` is an error. As Rust's `AddAssign`
  ([std: `AddAssign`](https://doc.rust-lang.org/std/ops/trait.AddAssign.html)); C# read
  `x += y` through `+` alone until its version 14 added compound assignment a type declares
  ([C#: operator overloading](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/operators/operator-overloading)).
  Refused: `a = a + b` made by the compiler, where `+` takes `a` by value, so `a` is taken out
  of a place behind a `&mut` and written back, a move no program can write, with `b` evaluated
  first; the trait where it exists and `a = a + b` elsewhere, as Python and Kotlin, two routes
  to one result. Cost: a type that wants both writes both, and nothing holds them to agree.
- **A type gives `a[i]` by two traits, and the use of the place picks one**:
  `trait Index[I] { type Output; fn index(self: &Self, i: I) -> &Self.Output }` and
  `trait IndexMut[I]: Index[I] { fn index_mut(self: &mut Self, i: I) -> &mut Self.Output }`.
  `a[i]` is the place `*a.index(i)` where it is read or borrowed by `&`, and
  `*a.index_mut(i)` where it is assigned, borrowed by `&mut` or the receiver of a `&mut`
  method. A type that is only read implements the first; a range for `I` gives a slice,
  `v[1..3]`; `let x = v[0]` copies, and a value that is not copied is not moved out. Arrays
  and slices stay the compiler's. As Rust's `Index` and `IndexMut`
  ([reference: index expressions](https://doc.rust-lang.org/reference/expressions/array-expr.html#array-and-slice-indexing-expressions)).
  Refused: one trait with both methods, where a view that is only read has no `a[i]`; values
  through `get` and `set`, as Swift's subscripts, where `DESIGN.md`'s `&v[0]` and
  `&mut players[i]` have nothing to borrow. Cost: two impls for a container that is changed.
- **A trait method's result depends on `self`, whatever type implements the trait**, and on
  no other reference parameter: the declaration is the one signature a `T: Named` and a
  `&dyn Named` call under, and an impl for a view is checked against it, so its body may
  return what lives longer. A result that is an associated type, as an iterator's
  `Option[Self.Item]`, carries that type's own lifetime. As Rust reads `fn name(&self) -> &str`
  in a trait
  ([reference: lifetime elision](https://doc.rust-lang.org/reference/lifetime-elision.html)).
  Refused: the view's rule where the call names a concrete view, one method under two
  signatures, where moving code to a generic changes what it borrows. Cost: through a trait a
  view keeps `self` borrowed, and offers an inherent method where the longer lifetime matters.
- **A `match` arm that nothing reaches is an error**, the arm that covers it a note, and so is
  a side of `A | B` another covers: a second `Shape.Empty`, a `_` after every variant. A `_`
  that could run for no value would also take a variant added later without a word. As Zig
  refuses a duplicate prong and an `else` where "all cases already handled", and Go a duplicate
  `case` ([Go specification: switch statements](https://go.dev/ref/spec#Switch_statements));
  Rust and Swift warn, and Hype has no warning. Refused: silence, where the compiler knows of
  code that cannot run. Cost: an arm a change above it made dead is deleted before the file
  compiles.
- **`else` after an expression takes an `Option` or a `Result`**, and on a `Result` drops the
  error as `.drop()` would: an error that is must-close refuses `else` and takes `catch`. The
  `else` is the mark that a failure was replaced, as `DESIGN.md` writes
  `load("a.toml") else default_config()`. As Rust's `unwrap_or` on both types and Zig's
  `x catch default`, which name no error. Refused: `else` for an `Option` alone and `catch`
  for every `Result`, as Zig keeps `orelse` and `catch` apart, where the default on a failure
  names an `e` nobody reads. Cost: on a `Result`, `x else d` and `x catch e { d }` are one
  thing where `e` goes unused.
- **`if let` unwraps**: `if let PATTERN = value { … } else { … }`, the value an `Option` or a
  `Result`, the pattern one for what it holds that matches every such value, as a `let`
  pattern must, and with its `else` an expression as `if` is. A `Result`'s error is dropped as
  after `else`. As Swift's optional binding
  ([Swift: optional binding](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/thebasics/#Optional-Binding)).
  One variant of another enum is tested by `match`. Refused: a name on an `Option` and no more,
  `DESIGN.md`'s one example to the letter, where the absent case needs a second construct; any
  pattern that can fail, as Rust's `if let Some(p) = …`, under which `DESIGN.md`'s
  `if let p = world.find(id)` binds the `Option` itself. Cost: no one-line test of a single
  variant.
- **`?` and `fail` are refused in a closure, as `return` is**: nothing leaves a closure before
  its last expression, and no closure's result is inferred from the errors inside it, where a
  function's is wrapped by the return type it writes. A fallible sequence is a named function,
  which fits where a closure does, or a `match` or an `else` a step. As Kotlin refuses a bare
  `return` in a lambda
  ([Kotlin: returns and jumps](https://kotlinlang.org/docs/returns.html#return-to-labels)). The
  narrower rule, which widens without breaking a program. Refused: the two ending the closure,
  as Rust's `?` and Swift's `try` do, where two exits behave unlike the third and a closure
  passed for a generic `R` has nothing that fixes its wrapping. Cost: a closure that captures
  and runs several fallible steps has no short form.
- **A function that is safe only under a condition is an `unsafe fn`**: declared only in a
  package that allows `unsafe`, called only in an `unsafe` block, and no value of a `fn(…)`
  type, which is called outside one. Its body is ordinary code and writes its own `unsafe`
  blocks: the mark speaks of callers alone. An intrinsic that needs a block is declared so in
  the library, `@intrinsic unsafe fn syscall(…)`, and the compiler holds no list of them. As
  Rust's `unsafe fn`, whose 2024 edition warns of an unsafe operation in such a body outside a
  block
  ([edition guide: `unsafe_op_in_unsafe_fn`](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-op-in-unsafe-fn.html)),
  and D's `@system`. Refused: no mark, where an unchecked read looks as any call, "all
  language guarantees hold for code without `unsafe`" rests on what each library exports, and
  `DESIGN.md`'s `raw_alloc` cannot be declared. Cost: one more word before `fn`.
- **An external function is written `unsafe extern fn`**, and a bare `extern fn` is an error
  that names the fix: a call needs an `unsafe` block exactly where the declaration says
  `unsafe`, for a function of the library, an intrinsic and an external function alike, and a
  search for the word finds every place trust is given. As Rust: "Starting with the 2024
  Edition, it is now required to include the `unsafe` keyword on an `extern` block", as "it is
  the responsibility of the author of the `extern` block to ensure that the signatures are
  correct"
  ([edition guide: unsafe `extern`](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-extern.html)).
  Refused: `extern` implying it, as Zig and Rust before 2024, two cases in the rule for which
  call needs a block; a `safe extern fn` beside it, as Rust 2024's `safe fn`, a second kind of
  trust that a function around the call already states. Cost: a word that tells nothing new,
  and every `extern fn` written so far is rewritten.
- **A raw pointer is copied, `*T` and `*mut T` alike**: it owns nothing, drops nothing and
  records no loan, as `DESIGN.md`'s example uses `p` three times. Two `*mut T` to one place
  exist, and the `unsafe` block that writes through one answers for it. As Rust, whose
  `*const T` and `*mut T` are `Copy`
  ([std: `pointer`](https://doc.rust-lang.org/std/primitive.pointer.html)), C and Zig. Refused:
  `*mut T` moved as `&mut T` is, a uniqueness no check holds past the first method that returns
  a pointer.
- **The library asks what it is built for, and holds each system's code as a module**: `std`
  declares `Target`, `Arch` and `Os` and `@intrinsic fn target() -> Target`, a value known at
  compile time, and `comptime if target().os == Os.Macos { macos.write(…) } else { … }` picks.
  `platform/linux.hype`, over `syscall`, and `platform/macos.hype`, over `unsafe extern fn`s of the
  system's library, are modules as any other, checked on every machine; the branch not taken
  alone is not. On macOS an external function that is reached is an import the loader binds, as
  the runtime's `write` and `_exit` are, and a `syscall` that is reached is
  `CodegenError::NoSyscall`, as an external function reached on Linux is `NoExtern`. `check`
  and `interpret` take `--target` as `build` does. As Zig's `builtin.os.tag`
  ([Zig: compile variables](https://ziglang.org/documentation/master/#Compile-Variables)), and
  as Go calls the kernel on Linux and `libSystem` on macOS (research: Platforms). Refused: an
  attribute on an item, as Rust's `#[cfg(target_os)]`, and a file's name, as Go's `_linux.go`
  ([Go: build constraints](https://pkg.go.dev/cmd/go#hdr-Build_constraints)): under both a
  machine checks no system's code but its own, and "a file declares a name once" or "the path
  in `use` matches the path to the file" gains an exception. Cost: `comptime` bindings and
  `comptime if` land in batch 9b, before the heap; a name the system's library lacks is found
  by the loader, as compiling reads nothing of the machine; and a variadic function, as
  `open` with a mode, takes the decision on `...` below, as Apple passes those arguments on
  the stack
  ([Apple: writing arm64 code](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms)).
- **A type parameter takes a must-close type only where it is marked `@must_close`**:
  `fn unwrap[@must_close T](self: Option[T]) -> T`. Under the mark a `T` is held to the
  must-close rule, handed on and never dropped, copied or overwritten, and checked once; a
  parameter without it refuses a must-close type where the argument is written, as
  `Vec[File]`. Every type parameter alike: a function's, a type's, as
  `enum Option[@must_close T]`, an impl's, and `Self` of a trait, as `@must_close trait Show`.
  A type offers two impl blocks, what never drops for every `T` and the rest, and a method
  named in both is an error. As Swift 6, where "generic parameters now conform to `Copyable`
  by default" and `T: ~Copyable` lifts it, on an extension too
  ([SE-0427](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0427-noncopyable-generics.md));
  Austral's parameters state a universe, `Type` for either. Refused: a must-close type as the
  argument of a type alone, where an `Option[File]` has no method and a `File` no `Show`; the
  rule checked at each instance, where a generic function is no longer checked once and the
  error names library code. Cost: every generic item of the library chooses, and a `Vec` of
  files waits for one written under the mark.
- **The character type is `char`**: one Unicode scalar value in four bytes, never a surrogate,
  copied, compared by its number with `==` and `<` and their kin, and made a `u32` only by
  `u32.from(c)`. Lowercase with `bool` and the numbers, the other scalar values the language
  names. As Rust's `char`
  ([std: `char`](https://doc.rust-lang.org/std/primitive.char.html)), whose literal and
  escapes `DESIGN.md` takes. Refused: `Char`, beside `Str`, the one scalar with a capital;
  `rune`, Go's word, where `DESIGN.md` says character throughout. Cost: C's `char` is a byte,
  and a `Str` is still indexed by bytes.
- **A binding may take a name that is already visible, and hides it from the next statement
  on**: another binding's, a parameter's, an item's or a `use`'s, in its own block or one
  inside. Its own initializer still reads the earlier one, `let n = clamp(n)`, and a hidden
  value lives to the end of its own block, its borrows with it. A pattern binds a name once,
  and two parameters of one function do not share one. As Rust's shadowing
  ([reference: scopes](https://doc.rust-lang.org/reference/names/scopes.html#shadowing)).
  Refused: the error batch 4 took, as Zig's "Identifiers are never allowed to hide other
  identifiers" (research: Semantics), where a value refined in steps takes a name a step;
  locals hiding items and no locals, a rule in two halves. Cost: two values under one name in
  one function, and under explicit `.move()` a reader finds which one moved.
- **A file or a folder under `src/` is named as a name is written, and no keyword**: one that
  is not, as `my-file.hype`, `2d.hype` or `fn.hype`, is an error that names the file, where it
  was a module that nothing could import. A name mistyped is caught where it is made. As Java
  refuses a file whose name is not its class's. Refused: the module nothing imports, dead by
  construction, beside a `use my_file` that finds no module; a file that is not read, as Rust
  reads what a `mod` names, where a file drops out of the build without a word. Cost: no file
  is parked under `src/` under a name of its own.
- **What a `pub` item declares names only `pub` types, traits and effects**: a function's
  parameters, result, bounds and `uses`, a `pub` field's type, a variant's payload, a trait
  method's signature, as an argument of a type too, `Vec[Secret]`. What another module
  receives it can write down, and a type whose insides are hidden is a `pub` struct with
  private fields. A `pub` method of a private type is reached by nobody outside and is held to
  nothing. As C#: "The return type and each of the types referenced in the formal parameter
  list of a method must be at least as accessible as the method itself"
  ([CS0050](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/compiler-messages/cs0050)).
  Refused: allowed, as Go and Zig, and as Rust warns of it
  ([rustc: `private_interfaces`](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#private-interfaces)),
  where a value is held in a `let` and in no field or signature of the caller's, and Hype has
  no warning. Cost: a function made `pub` may take a type with it.
- **A trait's method and an effect's operation may be an `unsafe fn`, and the impl's says it
  too**: a call needs an `unsafe` block through the type, a bound and a `dyn` alike, and such
  a trait is declared and implemented only in a package that allows `unsafe`. The allocator
  trait's `free` is one: a pointer it did not give, or given twice, is undefined. As Rust,
  whose `GlobalAlloc` declares `unsafe fn alloc` and `unsafe fn dealloc`
  ([std: `GlobalAlloc`](https://doc.rust-lang.org/std/alloc/trait.GlobalAlloc.html)). Refused:
  every trait method safe to call, where `heap.free(p, size)` is written in safe code and the
  guarantee has a hole where every container passes. Cost: a package with an allocator of its
  own allows `unsafe`, which writing one needs.
- **`T.from(x)` converts between any two number types and panics where the value does not
  fit**, in every build, as `x + 10` does; `T.wrapping_from(x)` keeps the low bits, and
  `T.checked_from(x)` is an `Option[T]`. A float to an integer drops its fraction toward
  zero, as `/` does, and panics on a NaN or out of range; a number to a float rounds to the
  nearest, and an `f64` too large for an `f32` is an infinity, as no operation on a float
  panics. `char.from(n)` panics on a surrogate and above `0x10FFFF`, where
  `char.checked_from(n)` is `None`. They are the numbers' own, as their operators are, for
  every pair of 130 types; the `From` trait keeps the conversions that cannot fail. As Swift,
  whose `init(_:)` is for "when you're sure that the value passed is representable in the new
  type" and a runtime error otherwise, beside `init(exactly:)` and `init(truncatingIfNeeded:)`
  ([Swift: `BinaryInteger`](https://developer.apple.com/documentation/swift/binaryinteger)).
  Refused: `from` where every value fits and `try_from` elsewhere, as Rust, whose `From` "must
  not fail" ([std: `From`](https://doc.rust-lang.org/std/convert/trait.From.html)): an `else`
  at each narrowing of a value known to fit, in a program whose `+` panics with none. Cost: a
  conversion can panic, and the call does not say which can.
- **A struct's layout is promised to `unsafe` code only under `@layout(c)`**: its fields lie
  in the order written, each at the next multiple of its alignment, and its size is rounded
  up to the largest, C's rule. Its fields are numbers, `bool`, raw pointers, arrays of them
  and structs so marked. Of any other struct, of an enum and of a tuple a program knows
  `size_of` and `align_of` and no more. The marker adds a promise and changes no field, so
  `DESIGN.md`'s "an attribute never changes a type" stands. As Rust's `#[repr(C)]`, beside a
  default whose "ordering does not have to be the same as the order in which the fields are
  specified" ([reference: type layout](https://doc.rust-lang.org/reference/type-layout.html)),
  and Zig's `extern struct`. Refused: the order written promised for every struct, C's and
  Go's way, after which the compiler never moves a field; no promise at all, where a
  structure a system fills is read at offsets written as numbers, a set for each system. Cost:
  two kinds of struct, and a marker that changes nothing until a struct's fields are moved.
- **`main` returns nothing, a `u8`, or a `Result` of either, and a program ends with a status
  only by returning one**: `fn main() -> u8` gives the status; under `Result[(), E]` or
  `Result[u8, E]`, with an `E` that is shown and is not must-close, an error prints `error: `
  and the error on standard error and ends with status 1. There is no `exit`: at the end every
  `defer` has run and every block has closed. As Rust, whose `main` returns `()`, an
  `ExitCode` or a `Result<T, E: Debug>`, "in case of a failure, `libc::EXIT_FAILURE`"
  ([std: `Termination`](https://doc.rust-lang.org/std/process/trait.Termination.html)); a `u8`
  is what Linux and macOS keep of a status. Refused: no `Result`, where each program that can
  fail writes the same lines around its `main`; an `exit` operation beside them, as Rust's
  `process::exit`, which leaves a must-close value unclosed with no panic. Cost: a status
  decided deep in a program comes up as a value or an error, and `main` prints with no `Out`,
  as a panic does.
- **A program reads its arguments through an effect of the library, `Env`**:
  `fn main() uses impl Env { let args = Env.args()? … }`, a `&[&Str]` that lives as long as the
  program, as an operation's result depends on no implementation. Reading them is reading the
  outside world: it is declared as `Fs` is, and replaced in a test by `with Env = …`, whose
  implementation gives a literal. `hype run` and `hype interpret` pass what follows `--`.
  Refused: a parameter of `main`, beside the heap, as C's `main(argc, argv)` and Zig 0.16's
  `std.process.Init`
  ([Zig 0.16: Juicy Main](https://ziglang.org/download/0.16.0/release-notes.html#Juicy-Main)),
  plain data passed down by hand; a function any code calls, as Rust's `std::env::args`, which
  is global state. Cost: a function that reads its arguments is not deterministic by the
  language's rule, for data that never changes.
- **An argument that is not UTF-8 is an error value**: `Env.args()` returns
  `Result[&[&Str], ArgsError]`, the error holding the argument's index in the slice, the
  program's name at 0. Under a `main` that returns a `Result`, `Env.args()?` ends the program
  with `error: argument 2 is not UTF-8` and status 1, and a program may handle it. A failure
  that outside data causes is an error, and a panic is a broken program: the reasoning is this
  proposal's, as no language surveyed returns a result here. Refused: a panic, as Rust's
  `args`, which "will panic during iteration if any argument to the process is not valid
  Unicode" ([std: `args`](https://doc.rust-lang.org/std/env/fn.args.html)), status 101 and a
  line of the library for a mistake of the input; bytes, `&[&[u8]]`, as Go's `os.Args` and
  Rust's `args_os`, converted at each use and of no use to an `Fs` whose paths are `&Str`; the
  runtime refusing before `main`, behaviour no source line shows. Cost: each program writes a
  `?` for a failure that is rare.
- **`Env` gives the environment's variables by name, and sets none**: `Env.var(name: &Str)`
  returns `Result[Option[&Str], VarError]`, `None` where the variable is not set, a normal
  answer, and the error where its value is not UTF-8, as an argument's. The text lives as long
  as the program, whose own environment never changes, so a lookup answers the same each time.
  As Rust's `std::env::var`, whose errors are `NotPresent` and `NotUnicode`
  ([std: `var`](https://doc.rust-lang.org/std/env/fn.var.html)); its `set_var` became `unsafe`
  as "It can be unsound to call std::env::set_var or std::env::remove_var in a multithreaded
  program"
  ([edition guide: newly unsafe functions](https://doc.rust-lang.org/edition-guide/rust-2024/newly-unsafe-functions.html)).
  Refused: an effect of their own, two effects over one start-up data, where Rust, Go and Zig
  keep one place; later, where the first program that honours `NO_COLOR` waits on the
  language. Cost: `uses impl Env` does not say which of the two a function reads, and every
  variable listed waits for its use.
- **A thread lives no longer than the call that starts it**: threads run the closures handed to
  one operation of the library's effect `Threads`, which returns when all have ended, as
  `Threads.join(|| left(&a), || right(&b))` and `Threads.each(&mut chunks, |c| step(c))`. A
  closure borrows what it captures as any closure passed to a function does, so no rule is
  added for lifetimes and no thread is left running. As Rust's `thread::scope`, whose threads
  "can borrow non-`'static` data, as the scope guarantees all threads will be joined at the end
  of the scope" ([std: `scope`](https://doc.rust-lang.org/std/thread/fn.scope.html)), and
  Swift's "a *child task* cannot live longer than the *parent task* (or scope) in which it was
  created"
  ([SE-0304](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0304-structured-concurrency.md)).
  Refused: a detached thread beside them, as Rust's `spawn` and Go's `go`, a second kind that
  owns all it captures, with a handle to join and a way for its result to come back. Cost: no
  thread outlives its starter, so one that serves for a program's life is started in `main`.
- **A thread's closure uses the effects that are made for sharing, and no other**: an effect
  is shared where each of its operations takes `self: &Self`, so an implementation is reached
  from several threads through a `&`, and must be one that may be. `Out`, `Fs`, `Net`,
  `Tasks` and `Threads` itself are declared so; an effect with an operation over `&mut Self`, as
  `DESIGN.md`'s `Clock`, stays out of threads. A closure passed to an operation of a shared
  effect may use that effect, as no operation holds it alone: threads start threads. Refused:
  a thread's closure with no effect, where a parallel program gives one result whatever the
  scheduling and needs no lock, and no server gives a thread to a connection; a mark on the
  effect beside its receivers, two ways to say one thing. Cost: two kinds of effect; an
  implementation of a shared one that keeps state, as a buffer standing in for `Out` in a
  test, keeps it behind a lock; a program with threads is no longer the same on every run.
- **What crosses into a thread is `Send`, and what two threads share is `Sync`**: two traits the
  compiler knows and derives from a type's fields. A raw pointer is neither, `&T` is `Send`
  where `T` is `Sync`, and `&mut T` where `T` is `Send`; with `&` read-only, any other type is
  both. A type over raw pointers says so itself, `unsafe impl Send for Arena {}`, in a package
  that allows `unsafe`: an arena moves to a thread and is not shared, as it allocates through
  a `&`. A thread's closure is `Send`, and an implementation of a shared effect `Sync`. As
  Rust, whose two are "automatically derived traits", "unsafe to implement", and where "raw
  pointers are neither Send nor Sync"
  ([Rustonomicon: Send and Sync](https://doc.rust-lang.org/nomicon/send-and-sync.html)).
  Refused: one trait for both, where an arena a thread, `Threads.each(&mut arenas, …)`, does
  not compile. Cost: two traits the author of an unsafe type reasons about, the form
  `unsafe impl`, and a heap that every thread allocates from at once.
- **State that threads change lies in a `Mutex[T]` of the library, entered by a closure**:
  `counts.lock(|c| c.push(x))` holds the lock for the closure and no longer, and there is no
  guard. `Mutex[T]` is `Sync` where `T` is `Send`, is written in `unsafe` code, and is the
  second and last exception to `&` being read-only, after the allocator. `lock` declares no
  effect: an effect's implementation, which declares none, locks in `fn write(self: &Self, …)`,
  and a reader finds the shared state by the `Mutex` in a type. A panic ends the program, so
  no lock is left poisoned. As Swift's `Mutex`, entered by `withLock` alone: "Calls the given
  closure after acquiring the lock and then releases ownership"
  ([Swift: `Mutex`](https://developer.apple.com/documentation/synchronization/mutex)).
  Refused: a guard, as Rust's "RAII guards returned from `lock`"
  ([std: `Mutex`](https://doc.rust-lang.org/std/sync/struct.Mutex.html)), a lock held to its
  block's end and a type that is `Sync` and not `Send`; channels and no lock, as Go's "share
  memory by communicating" ([Effective Go](https://go.dev/doc/effective_go#sharing)), where a
  counter is a thread and a protocol; `lock` under `uses impl Threads`, which no implementation of
  an effect could call. Cost: no lock spans two statements of its caller, two locks taken in
  two orders deadlock, and a function given a `Mutex` is not deterministic.
- **A function that may wait is an `async fn`, and it is awaited where it is called**:
  `let page = await fetch(url)`, inside another `async fn` alone. `await` marks an
  expression and changes nothing in it: written first, it covers every `async` call of the
  expression it starts, a closure's body aside, so in `await Net.read(s, &mut buf)?` the `?`
  takes the result; an `async` call under none is an error, and so is an `await` over none.
  As Swift's, which "merely marks that an asynchronous call is being made" and whose operand
  "may contain more than one potential suspension point" (SE-0296). Refused: no mark, as
  Kotlin's "normal sequential invocation"
  ([Kotlin](https://kotlinlang.org/docs/composing-suspending-functions.html)), which this
  proposal recommended, the signature saying `async` as it says `uses`; a postfix
  `.await()`, as Rust's `Expression . await`
  ([reference](https://doc.rust-lang.org/reference/expressions/await-expr.html)), a method
  on what is no value. A call gives no value to
  hold, so nothing is pinned or stored and its borrows are an ordinary call's; several run at
  once as threads do, through an operation that takes `async` closures and returns when all
  have ended, `await Tasks.join(async || await fetch(a), async || await fetch(b))`. It is compiled to a
  state machine with no stack of its own. As Swift, whose `async` functions are "distinct from
  synchronous functions" where "Futures are relatively heavyweight types, and forming one for
  every async operation has nontrivial costs", and where "only `async` code can call other
  `async` code"
  ([SE-0296](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md)).
  Refused: one kind of function over an evented implementation of the effects, as Go and Zig
  0.16's `Io`
  ([Zig 0.16: I/O as an Interface](https://ziglang.org/download/0.16.0/release-notes.html#IO-as-an-Interface)),
  which needs stacks switched in the runtime; a future as a value, as Rust, whose state
  machines are "self-referential types" that `Pin` keeps from moving
  ([std: `pin`](https://doc.rust-lang.org/std/pin/index.html)), in a language with no lifetime
  to write for one. Cost: two kinds of function that do not mix, each with its closures and
  its library; an operation in flight is kept in no field. The decisions below settle what
  runs one at the top, which effects wait, `async` behind `dyn` and how a task is stopped.
- **A package is the name it declares, wherever it is fetched from**: `name = "hype.std"` in
  its own manifest, an owner and a package, and a dependency's entry says where to get it,
  `(git: "https://…/std", tag: "v1.4.0")` now and `(version: "1.4.0")` of a registry later. Two
  entries that lead to one name are one package, so a build holds one `std`; one name and
  version with two contents is an error. A fork and a mirror are other addresses, and nothing
  of the model changes when a registry arrives. As Zig, whose `name` and `fingerprint`
  "represent a globally unique package identifier" and whose `url` "is just one of many
  possible mirrors"
  ([Zig: `build.zig.zon`](https://github.com/ziglang/zig/blob/0.14.1/doc/build.zig.zon.md)).
  Refused: the repository's address, as a Go module path "should describe both what the
  module does and where to find it" ([Go modules](https://go.dev/ref/mod#module-path)), where
  a repository moved is a package renamed; the registry's name with git a source apart, as
  Cargo and SwiftPM, which added a lookup "to reconcile the URL-based dependency declaration
  with the package identifier"
  ([SE-0292](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0292-package-registry-service.md)).
  Cost: until a registry gives out owners, two packages may declare one name, and a build
  that meets both fails. Each part is a lowercase letter, then lowercase letters, digits and
  `_`, 32 bytes at most: no two names differ by case alone, so none is one folder on a file
  system that does not tell the cases apart and two on another, and the rule widens later
  without breaking a package. As npm, whose "New packages must not have uppercase letters in
  the name" ([npm: `package.json`](https://docs.npmjs.com/cli/v10/configuring-npm/package-json#name)),
  and Zig, whose `name` "must be a valid bare Zig-identifier" and is "limited to 32 bytes",
  where "a conservative rule was chosen for now"
  ([Zig 0.14.0](https://ziglang.org/download/0.14.0/release-notes.html)). Refused: any name of
  the language, where `Mona.Game` and `mona.game` are two packages; Cargo's "alphanumeric
  characters or `-` or `_`"
  ([Cargo: the `name` field](https://doc.rust-lang.org/cargo/reference/manifest.html#the-name-field)),
  where `my-game` and `my_game` are two that read as one.
- **A manifest names minimums, a build takes the highest asked for, and `latest` is a
  command**: an entry is `(git: "…", tag: "v1.4.0", hash: "…")`, and of the versions a
  build's manifests ask of one package it uses the highest, never a newer one. `hype add https://example.org/mona/http`
  and `hype update` look the newest tag up once and write it down as the
  minimum, with the hash of its content. So the manifests alone say what is built, the same
  next year, and no lock file states it a second time; the hash, which is of the files and
  not of how they came, refuses a tag that was moved. A version only adds: a release that
  breaks takes a new name. As Go, whose build list "is not saved in a “lock” file" and
  "doesn't change when new versions of dependencies are released"
  ([Go modules: MVS](https://go.dev/ref/mod#minimal-version-selection)), whose `go get`
  rewrites the requirement, and whose rule is "If an old package and a new package have the
  same import path, the new package must be backwards compatible"
  ([Cox: semantic import versioning](https://research.swtch.com/vgo-import)); the hash in the
  entry is Zig's, "the source of truth". Refused: `latest` in a manifest beside a
  `package.lock`, as Cargo, two files that state the dependencies and a build that differs by
  the day it is resolved; the newest at or above each minimum, where nobody builds the
  versions a manifest claims. Cost: no entry says "always the newest", and a fix arrives when
  someone runs the update.
- **A commit is a minimum by history, and only the package being built pins**: an entry with
  `commit:` where another has `tag:` is a minimum too, and of the commits and tags asked of
  one package a build takes the one whose history holds all the others, and fails where none
  does: a package with no tag is used today, through other packages too. A pin is apart,
  `pins = (std: (path: "../std"), json: (git: "…", commit: "…"))`, a named tuple as
  `dependencies` is, a field's name a label alone: each entry replaces the package of the
  name it declares for the whole build, by an exact version, a commit or a folder, and is read in the
  manifest of the package being built alone. As Go, whose pseudo-version "compares higher
  than its base version, but lower than the next tagged version" and whose "`replace`
  directives only apply in the main module's `go.mod` file and are ignored in other modules"
  ([Go modules](https://go.dev/ref/mod#go-mod-file-replace)); Cargo's "Patch settings defined
  in dependencies will be ignored"
  ([Cargo: overriding dependencies](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html)).
  History is compared and no time, which a commit states for itself. Refused: an exact demand
  in any manifest, as Cargo's `= 1.2.3` and SwiftPM's `exact:`, where one library holds its
  users from a fix and "If two compatible versions cannot be unified because of conflicting
  version requirements, Cargo will error"
  ([Cargo: resolver](https://doc.rust-lang.org/cargo/reference/resolver.html)); no pin, where
  a fork of a dependency's dependency is not built against. Cost: a commit entry needs the
  repository's history, so it is of a git source alone.
- **A command that compiles fetches a package that is missing, through the machine's `git`**:
  `check`, `interpret`, `build` and `run` clone what the manifests name and the user's cache
  lacks, check its content against the entry's hash, and go on; the cache holds a package
  once, by that hash. One command builds a fresh checkout, as Cargo and Zig. What is built is
  still what the manifests say, as a content that differs is refused. Hype speaks no HTTPS and
  no git itself: TLS would be its first dependency or its own cryptography. Refused: the
  network for `hype fetch`, `add` and `update` alone, as this proposal recommended, where a
  build never fails for a reason outside the source; fetching written in Hype. Cost: a build
  may reach the network, `git` is installed where a package is first fetched, and
  `DESIGN.md`'s "compiling a package touches nothing on the machine" holds from the cache on.
- **A manifest's keys are `name`, `version`, `unsafe`, `dependencies` and `pins`**:
  `version = "1.4.0"` is what the package is, and a tag that names another, as `v1.5.0` on
  it, is an error where the package is fetched; a folder and an archive say what they are. An
  executable takes the package's part of `name`. As Cargo's and Zig's manifests, which
  require a `version`. Refused: the tag alone, as a Go module takes its version from "a
  semantic version tag within the repository" ([Go modules](https://go.dev/ref/mod#vcs-version)),
  stated once and unknown to a bare folder; a minimum compiler beside it, a guess until the
  language holds still, as Zig's is "currently advisory only". A licence and a description
  come with the registry that reads them. `name` is required of every manifest, as a
  package is its name and an executable takes it, and `version` only of a package fetched at
  a tag, where it is checked: a program and a package in a folder invent none. As Cargo:
  "The only field required by Cargo is" `name`, and `version` "is optional and defaults to
  `0.0.0`", though "required for publishing packages"
  ([Cargo: the manifest](https://doc.rust-lang.org/cargo/reference/manifest.html)). Refused:
  no key required until one is read, where a package learns it has no name in the build of
  another; both always, as Gleam, whose `name` and `version` each say "This key is required"
  ([Gleam: `gleam.toml`](https://gleam.run/documentation/gleam-toml-reference)). Cost: a
  release is two edits that must agree, the manifest and the tag; an empty manifest is no
  package.
- **A test is a `@test` function of `main`'s shape, and `hype test` runs them natively**: it
  lives in any module, beside what it tests, may take `heap: Heap`, use effects that have a
  `@default`, and return nothing or a `Result`. Every command checks it, as every module is
  checked, and only `hype test` compiles it: one executable of the package's tests, run in the
  order of their paths, each reported, a panic or an `Err` a failure. After a panic the driver
  starts the executable again at the next test, so one failure hides no other. As Rust, where
  a test is "a function that's annotated with the `test` attribute" run by "a test runner
  binary" ([Rust book: writing tests](https://doc.rust-lang.org/book/ch11-01-writing-tests.html)),
  and Zig: "When a Zig source file is not built using the zig test tool, the test declarations
  are omitted from the build"
  ([Zig 0.14: test declarations](https://ziglang.org/documentation/0.14.1/#Test-Declarations)).
  Refused: the interpreter as the runner, which tests no code that ships and runs many times
  slower; one process that ends at the first panic, as Go's and Zig's, where a broken helper
  hides every result after it. Cost: a fifth command, and a start of the executable a failing
  test.
- **`hype fmt` writes the one style, and takes no option that changes it**: it rewrites a
  package's files, and `hype fmt --check` changes none and fails where one would change. No
  file and no flag sets a width or an indent, so a diff shows what changed and nothing else;
  code that is not formatted still compiles. As gofmt, which "emits the source in a standard
  style of indentation and vertical alignment" so as to "never have a debate about spacing or
  brace position ever again"
  ([Effective Go](https://go.dev/doc/effective_go#formatting),
  [Go blog: gofmt](https://go.dev/blog/gofmt)). Refused: a formatter with settings, as
  rustfmt's, a debate a project and a code path a setting; none in `hype`, where styles part
  before a formatter comes to join them. The style is four spaces a level and 100 columns,
  and the formatter breaks the lines: a list that fits is on one line, one that does not has
  an item a line and a comma after the last, so the text follows from the tokens alone and
  `--check` accepts one text for a program. As rustfmt's defaults and unlike gofmt, which
  leaves the breaks to the author: "Go has no line length limit". Refused: that, where two
  layouts of one program both pass; a trailing comma that keeps a list an item a line, as
  Black's, which "will know to always explode your collection into one item per line"
  ([Black](https://black.readthedocs.io/en/stable/the_black_code_style/current_style.html)),
  a comma that means something. Cost: a width some dislike and none changes; one more
  argument can turn a call from one line to many. The
  style itself is set with the formatter.
- **A substitution is `${expr}`, in a string and in a block alike**: `"${p.name}: ${p.hp} hp"`,
  `"${price:.2}"`. Only `${` is special: a `{`, a `}` and a `$` alone are text, so
  `DESIGN.md`'s `{{` and `}}` go, and `\$` writes the dollar of a `${` that is text. As
  Kotlin: "You can use string templates in both regular and multiline strings"
  ([Kotlin: strings](https://kotlinlang.org/docs/strings.html)). Refused: `{x}` in a string
  and `{{x}}` in a block, as C#'s `$"…"` and `$$"""…"""`, which this proposal first folded,
  two spellings and each the other's escape; `{{expr}}` in both, the mark of a template
  engine, four characters on the commonest line, where the `{{0}}` of a C initializer is
  silently `0`; `{x}` in both, with every brace of a pasted text doubled. Cost: a character
  more a substitution than `{x}`; a pasted `${VAR}`, as a shell script's, is read as code;
  the lexer, the editors' grammars, the examples and the corpus are rewritten.
- **Text of several lines is a `"""` block, raw**: the opening `"""` ends its line, the
  closing one stands first on its own, and the white space before the closing one is taken
  from every line. Inside, nothing is an escape, so JSON, SQL and shader source are pasted as
  they are; `${expr}` substitutes as in a string, and a block with one is a `Fmt`. A text
  that holds `"""` is wrapped in four quotes or more. As C#'s raw string literals: "The
  opening quotes must be the last non-whitespace characters on their line", "Any whitespace to
  the left of the closing quotes is removed from all lines"
  ([C#: raw string literals](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/tokens/raw-string)).
  Refused: lines that each start with `\\`, Zig's, which this proposal recommended, where
  every line lexes alone; a block with no substitution, as Kotlin's holds no escape. Cost: a
  `${` that is text is given by a value that holds it; a block left open runs to the file's
  end, reported where it opens.
- **`///` documents what follows it and `//!` the module, and each is checked**: lines of
  exactly three slashes stand before an item, a field, a variant or a trait's method, and
  `//!` lines at a file's top; four slashes are a comment. The text is Markdown, kept in the
  tree for `hype doc` and an editor. A `///` with nothing to document, as before a statement
  or at a block's end, is an error, so no documentation drifts off its item. As Zig: "Doc
  comments are only allowed in certain places; it is a compile error to have a doc comment in
  an unexpected place", and a `//!` "at the start of a container"
  ([Zig 0.14: doc comments](https://ziglang.org/documentation/0.14.1/#Doc-Comments)); Rust
  reads `///` as "a special syntax for `doc` attributes"
  ([reference: comments](https://doc.rust-lang.org/reference/comments.html)). Refused: the
  `//` lines above an item by convention, as Go, where any comment there is documentation and
  one that lost its item is not seen. Cost: a second kind of comment, and an item commented
  out under its `///` is an error until those lines are too.
- **An external function takes more arguments where its last parameter is `...`**:
  `unsafe extern fn open(path: *u8, flags: i32, ...) -> i32`. An argument past the named ones
  is an `i32`, `u32`, `i64`, `u64`, `isize`, `usize`, `f64` or a raw pointer, written with its
  type, as C's promotions leave no narrower one, and the backend passes it by the target's
  rule for such a call: on Apple's arm64 on the stack. A function of Hype's own is never
  variadic. As Rust: "Functions within external blocks may be made variadic by specifying
  `...` as the last parameter"
  ([reference: external blocks](https://doc.rust-lang.org/reference/items/external-blocks.html)),
  and Zig, which "supports extern variadic functions". Refused: none, with `creat` for `open`,
  where `fcntl` and `ioctl` are out of reach on macOS, which the library reaches through such
  functions alone. Cost: a second rule for a call in each backend, and arguments nothing
  checks past the named ones.
- **An `async fn` is compiled to a state machine, and a task has no stack**: the locals that
  live across an `await` are a struct, held inside its caller's, so what a task holds has a
  size known where the task starts, tens of bytes for a small one, and starting one takes
  no stack from an allocator. As Rust, C# and Kotlin. Refused: a stack a task, which this
  proposal recommended, where `await` is a plain call and `async` a mark alone, as a stack
  that references point into cannot move or grow and each task reserves one whole. Cost: a
  pass over `Mir` that every later feature goes through; and a size that has no end where
  an `async fn` calls itself, Rust's "An `async` function used recursion without boxing"
  ([E0733](https://doc.rust-lang.org/error_codes/E0733.html)), or is called behind `dyn`,
  where Rust's traits "lack support for dynamic dispatch"
  ([Rust blog: `async fn` in traits](https://blog.rust-lang.org/2023/12/21/async-fn-rpit-in-traits/)):
  the next decision answers both.
- **An `async` closure is one value, its captures and the state of its run**, so a call of one
  asks no size of its caller, as who writes a closure knows what it holds: old Zig's "Its
  frame is provided explicitly by the caller"
  ([Zig 0.10.1](https://ziglang.org/documentation/0.10.1/#Async-Functions)). It runs one call
  at a time: it is called by value, through `&mut` or in a `Box`, and never through `&`. Its
  type is `async fn(A) -> R`, no value of `fn(A) -> R`; a trait's method and an effect's
  operation may be `async fn`, and the impl says `async` too, as with `unsafe`. Three rules
  follow. An `async fn` that reaches itself is an error that says to box the call,
  `let next = Box.new(heap, async || await crawl(heap, link, depth - 1))` then `await next()`,
  where `crawl` holds a pointer: `Box` of a closure is `DESIGN.md`'s, and nothing is known
  to the compiler for it. An awaited operation of an effect under `dyn` takes the room of
  the largest implementation of it the program puts in force: an implementation declares no
  effect, so it calls back into no code of its caller's and its size ends in itself. An
  `async` method is not called through `dyn Trait`, as Rust's since 1.75, whose `async-trait`
  crate exists because that release "did not include support for using traits containing
  async functions as `dyn Trait`" and gives each call a `Pin<Box<dyn Future …>>`
  ([async-trait](https://docs.rs/async-trait/latest/async_trait/)); a boxed `async` closure
  or a generic stands in. Nothing is pinned: a run that waits is awaited by who owns its
  closure or borrows it through `&mut`, so the borrow rules keep it where it is, where
  Rust's state machines, "self-referential types", need `Pin`
  ([std: `pin`](https://doc.rust-lang.org/std/pin/index.html)). Refused: an error unless a
  call is inside a `boxed` the compiler knows, which the user first chose, a size read from
  a table as the program runs and an allocation a read in a stored closure, whose effects
  are `dyn`; every `dyn` call sized by the whole program, where an implementation added
  grows states far from it and a wrapper over `dyn` of its own trait is a cycle. Cost: one
  run a closure at a time, so many at once are many closures; a pass that sizes each
  operation of an effect by its implementations; no `dyn Trait` with an `async` method,
  which may be opened later and not closed. The argument is this document's own.
- **Each effect after `uses` says `impl` or `dyn`**: `fn load(path: &Str) -> Config uses impl Fs`
  is compiled for each implementation that reaches it and calls its operations directly, as
  a generic function is for each type; `uses dyn Net` is compiled once and reaches the
  implementation through a table, as a `dyn` reference does. A function of either kind calls
  one of the other, and a bare `uses Net` is an error that names both. A `fn(…)` type's
  effect is `dyn` alone, `Box[fn() uses dyn Out]`, as its code is reached through a table; a
  trait's method that `uses impl E` is not called through `dyn Trait`, as no table holds a
  copy an implementation; an external function is passed nothing and names its effect bare.
  Every implementation is known where it is put in force, `with Clock = FakeClock(…)` and
  `main`'s `@default` types, so nothing is asked of a caller. As Rust's `impl Trait` beside
  `dyn Trait`: "we pay no runtime cost for using generics"
  ([Rust book: generics](https://doc.rust-lang.org/book/ch10-01-syntax.html)), where a table's
  "lookup incurs a runtime cost that doesn’t occur with static dispatch" and "prevents the
  compiler from choosing to inline a method’s code"
  ([Rust book: trait objects](https://doc.rust-lang.org/book/ch18-02-trait-objects.html)).
  Refused: the pair for every effect, as this proposal had and as Zig 0.16's `Io` calls
  through `io.vtable`, an indirect call an operation and no size known for an awaited one;
  a bare `uses Net` for `impl` with `dyn` marked alone, which this proposal recommended, a
  word less on most signatures; the word on the effect's declaration, where one effect is
  not direct in a loop and a table elsewhere. Cost: a word an effect in every signature; a
  copy of a function for each implementation that reaches it, as a test with a fake `Fs`
  compiles twice what it reaches; a `dyn` function's callees compiled for the pair too.
- **`main` may be an `async fn`, and the program's entry runs it**: so may a `@test` function.
  The entry hands it to the library's loop, an `@lang` function that drives the state
  machine to its end and sleeps in the system while every task waits; a smaller library
  brings its own, as any `@lang` item. A function that is not `async` starts no `async` one:
  there is no call that runs one to its end from plain code, so a program that waits
  anywhere has an `async fn main`. As Swift, whose asynchronous `main` "is wrapped in a task
  and enqueued on the main queue when the main entrypoint is run"
  ([SE-0323](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0323-async-main-semantics.md)).
  Refused: a plain `main` that calls `Tasks.run(async || …)`, which this proposal
  recommended, as Python's `asyncio.run`, Kotlin's `runBlocking` and Tokio's `block_on`, a
  loop named in the code and replaced as an effect is; both, two ways to start. Cost: two
  shapes of `main`; a loop the compiler finds and no `with` replaces; a thread's closure,
  which is plain, runs nothing that waits.
- **What waits on others is `async`, once, and files are not**: `Net`, a timer's `sleep` and a
  child process have `async` operations and no plain twin; `Fs`, `Out`, `Env` and the
  clock's `now` are plain, called from plain and `async` code alike. A tool that reads files
  has a plain `main`, and `close` takes no `await`. A long read in a server leaves the loop
  by one operation, `await Tasks.blocking(|| load(path))`, which runs a plain closure on
  another thread, as Tokio's `spawn_blocking`. Files have no event to wait on: epoll's "The
  target file fd does not support epoll … a regular file or a directory"
  ([epoll_ctl(2)](https://man7.org/linux/man-pages/man2/epoll_ctl.2.html)); libuv has "no
  platform-specific file I/O primitives" and so runs "blocking file I/O operations in a
  thread pool" ([libuv: design](https://docs.libuv.org/en/v1.x/design.html)), as Tokio does
  ([tokio: `fs`](https://docs.rs/tokio/latest/tokio/fs/index.html)). Refused: `Fs` as
  `async`, real over Linux's io_uring alone and a pool of threads nobody named on macOS,
  with every program that opens a file `async` from `main` down; two forms of what waits,
  as Rust's `std::net` beside Tokio's, a library above them written twice. Cost: a program
  with one socket has an `async fn main`, and a read written without `blocking` holds its
  task's thread until the disk answers.
- **A task is stopped by its own waits, which return an error**: `await Tasks.timeout(d, async || await fetch(url))` and `await Tasks.race(a, b)` mark a task stopped, and each operation that waits in
  it returns at once from then on, `Err(NetError.Stopped)`. The task leaves by `?` as on any
  failure, closing what it must and running its `defer`s, and the operation that stopped it
  returns when the task has ended: none is left running. An operation that waits is
  fallible, so no signature changes its shape. A must-close value is closed by code, so a
  task cannot end where it waits. As Swift, where "cancellation has no effect at all unless
  something checks for cancellation" and a child "will be implicitly cancelled before it is
  awaited" when its scope exits by an error (SE-0304). Refused: the state dropped at its
  `await`, as Rust's "cancellation is performed by dropping a future"
  ([Tokio: select](https://tokio.rs/tokio/tutorial/select)), under which no must-close value
  is held across an `await`; no stopping, with a deadline an argument and a value passed
  "explicitly to each function that needs it" ([Go: `context`](https://pkg.go.dev/context)),
  where no `timeout` bounds code that did not plan for one. Cost: a task that computes and
  does not wait is not stopped before its next wait; each effect that waits has a `Stopped`
  among its errors.
- **A task may run on any thread, so a closure handed to `Tasks` is a thread's closure**:
  the library's loop runs tasks on as many threads as it has, and a task goes on after a
  wait on whichever is free. An `async` closure given to `Tasks.join` is `Send` with all it
  holds across an `await`, and uses the shared effects alone; the task of `main` is started
  by no operation, stays on the thread the program starts on and uses any effect. As
  Tokio's, whose spawned task "may execute on the current thread, or it may be sent to a
  different thread to be executed" and is `F: Future + Send + 'static`
  ([tokio: `spawn`](https://docs.rs/tokio/latest/tokio/task/fn.spawn.html)). Refused: a
  task that stays on its loop's thread, which this proposal recommended, as Seastar "runs
  one application thread per core, and depends on explicit message passing, not shared
  memory between threads" ([Seastar](https://seastar.io/shared-nothing/)) and Tokio's
  `LocalSet` runs "tasks which are executed on the same thread": every effect in a task and
  no `Send` across a wait, and one core for the network until a loop a thread is designed.
  Cost: a task reads no `Clock` and uses no effect of the program whose operations take
  `&mut Self`, so what a server's tasks share holds a `Mutex`; a value that is not `Send`
  held across an `await` is an error, the one Rust's users know.
- **A `fn` type and a `dyn Trait` say `+ Send` and `+ Sync` at their end, and are neither
  without**: `f: &fn(&mut T) + Sync`, `Box[dyn Shape + Send]`,
  `Box[async fn(&Request) -> Response uses dyn Net + Send + Sync]`, the `+` of a bound and
  these two traits alone. A type that hides what it holds has no fields to derive from, and
  a closure that took an arena by `&` or holds an effect that is not shared is neither, so
  none is assumed. A value is given where such a type is expected only if it is so itself,
  checked where it is written. What a closure holds for a shared effect is both, and for
  any other neither, so "a thread's closure uses the shared effects alone" follows and is no
  rule of its own; `Threads` and `Tasks` declare their closures this way and the compiler
  knows neither. As Rust's `dyn Trait + Send + Sync`: "The set of traits is made up of a
  dyn compatible base trait plus any number of auto traits"
  ([reference: trait objects](https://doc.rust-lang.org/reference/types/trait-object.html)).
  Refused: a marker before the type, as Swift's "new attribute on function types named
  `@Sendable`"
  ([SE-0302](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0302-concurrent-value-and-concurrent-closures.md)),
  a second spelling of two traits; no spelling, the closure written at a `Threads` call
  alone crossing, where no function of a program runs a callback on threads and a task
  calls no stored handler; every such type both, which refuses
  `players.each(|p| names.push(arena, p.name))`. Cost: after a result type or an effect
  list the `+` reads as the last name's. It comes with threads, out of scope here: `Ty::Fn`
  and `Ty::Dyn` gain the two flags then.
- **A value that fits the return type is returned as it is, and any other is wrapped once**:
  the return type is what a returned expression is first checked against, so where a
  function returns `Option[Option[i32]]` a bare `None` is the outer one, the inner is
  written `Some(None)`, and an `Option[i32]` is wrapped; `Err(e)` in a `Result` of a
  `Result` is the outer likewise. One rule for every return type. As Swift reads `nil` for
  an `Int??`, from memory. Refused: an error where a value fits both, a case of its own
  that a generic `-> Option[T]` does not share; no wrapping, as Rust, an `Ok(…)` at every
  return, against `DESIGN.md`; every value wrapped, as the `catch` of Rust's RFC 243, "If
  no exception is thrown, then the result is `Ok(v)` where `v` is the value of the block"
  ([RFC 243](https://rust-lang.github.io/rfcs/0243-trait-based-exception-handling.html)),
  where a function that hands on another's `Result` writes `?` to unwrap it first. Cost: in
  a nested type a reader knows the rule to tell which level a bare `None` is.
- **`.move()` and `.drop()` end a place whatever its type**: after `n.move()` and `n.drop()` the
  name `n` is unavailable, a number's as a struct's, where the bytes are only copied. Each
  has one meaning, a generic body and its instance are judged alike, and `@derive(Copy)`
  added to a type changes no `.move()` of it; a bare name copies and keeps. The argument is
  this document's own. Refused: a copy that leaves the variable, as Rust's moves of a `Copy`
  type, two meanings by type and for `.drop()` a statement that does nothing, which Rust
  warns of, "does nothing for types that implement Copy"
  ([rustc lints](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#dropping-copy-types));
  an error, as clang-tidy warns of `std::move()` "with an argument of a trivially-copyable
  type"
  ([clang-tidy](https://clang.llvm.org/extra/clang-tidy/checks/performance/move-const-arg.html)),
  where a type made `Copy` breaks who moves it. Cost: `n.move()` and then `n` is an error on
  a number.
- **`.move()` of a value in no place is an error**: a call's result, a literal and an
  operator's result are given away as they are, `store(make())`, and `make().move()` says so.
  A field of a temporary is a place, and `make().name.move()` takes it. Refused: a `.move()`
  that does nothing, a second spelling of one thing in a language with no macro to write it.
- **A `&mut T` is a `&T` where one is expected, named or not**: `show(list.last_mut())` lends
  the result as shared for the call, as a name does. As Rust's coercion "`&mut T` to `&T`"
  ([reference](https://doc.rust-lang.org/reference/type-coercions.html)). Refused: the name
  alone, two rules for one conversion.
- **A type's methods are written in the module that declares it**: an `impl` block with no
  trait is for a struct or an enum of its own module, so one file shows what a type does,
  as Zig writes methods inside the struct. A number, `bool`, `char`, `Str`, an array, a
  slice, a reference and a function type take a method through a trait alone,
  `impl Double for i32`, as Rust's "A method or constant was implemented on a primitive
  type. This isn’t allowed, but using a trait … is a good solution"
  ([E0390](https://doc.rust-lang.org/error_codes/E0390.html)); their own methods are the
  library's, in blocks it marks `@lang`, which is this document's filling of the gap; a
  tuple takes none. An `impl` block holds no external function: its name is its C symbol,
  and `File.close` would name what is linked as `close`. Refused: any module of the package,
  which this proposal recommended, as Rust's "inherent implementation for a type in the
  same crate" ([E0116](https://doc.rust-lang.org/error_codes/E0116.html)) and Go's receiver
  type "declared in the same package as the method"
  ([Go spec](https://go.dev/ref/spec#Method_declarations)); any package, as Swift's
  extensions, where two add one name. Cost: a type with many methods is one long file, and
  a method that needs another module's private parts is not written beside them.
- **A method is a function of its type, and the dot is short for the call through it**:
  `Player.hp(&p)`, `Player.heal(&mut p, 5)` and `Player.retire(p.move())`, with `self` the
  first argument as its type asks. `p.hp()` converts to it and adds nothing. As Rust's "All
  function calls are sugar for a more explicit fully-qualified syntax"
  ([reference](https://doc.rust-lang.org/reference/expressions/call-expr.html)) and Zig's
  "Other than being available to call with dot syntax, struct methods are not special"
  ([Zig 0.14.1](https://ziglang.org/documentation/0.14.1/#struct)). Refused: the dot alone,
  where two traits that give one name to a type have no form to choose by.
- **An impl of a trait is written in the module of the trait, of the type, or of a type the
  trait is given**: `impl Shape for Circle` stands in the file that declares `Shape` or the
  one that declares `Circle`, and `impl Mul[Vec2] for f32`, which is `2.0 * v`, in `Vec2`'s.
  A type given to the trait counts where it is the type itself and no bare type parameter
  stands before it, in the order `Self`, then the arguments; a `&T` stands for its `T`, as
  `DESIGN.md` writes an operator for `&Matrix`. So no two packages write one
  impl, a reader opens the files the impl names and no other, and the rule is that of a
  type's own methods; an effect's impl is placed alike. As Rust's orphan rule, at a crate's
  width: "At least one of the types `T0..=Tn` must be a local type", with "No uncovered
  type parameters" before the first
  ([reference](https://doc.rust-lang.org/reference/items/implementations.html#orphan-rules)),
  so that "other people's code can't break your code and vice versa"
  ([Rust book](https://doc.rust-lang.org/book/ch10-02-traits.html)). Refused: either
  package, Rust's own width, an impl found by a search of two packages; anywhere, with a
  clash an error of the build, where Swift now warns as an owner's later conformance makes
  "this client … fail to build"
  ([SE-0364](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0364-retroactive-conformance-warning.md));
  the trait or the type alone, where `2.0 * v` has no impl outside the library. Cost: no
  module gathers a package's impls, and one that needs a third module's private parts is
  not written beside them.
- **A tuple's type is its fields' names and types, in any order**: `(h: 600, w: 800)` is a
  `(w: i32, h: i32)`, as a struct's value sets its fields in any order and a pattern binds
  them by name; a value's fields are evaluated as written. As the records of Elm and
  PureScript, from memory. Refused: the order as part of the type, `DESIGN.md`'s first rule
  and Swift's labeled tuples, the one place where an order of fields meant something.
- **The words before `fn` stand in one order, `pub async unsafe extern fn`**, and a closure's
  as `async move ||`, as Rust orders its own. One spelling of each combination.
- **A marker the compiler knows is in lower case and takes a name**, `@layout(c)`,
  `@lang(option)`, `@derive(Eq)`, where a program's marker is a struct's value with its
  fields, `@Range(min: 0, max: 100)`: the case tells the two apart.
- **A destructor is the method of an `@lang` trait**:
  `impl Destroy for Vec[T, A] { fn destroy(self: &mut Self) { … } }`, as Rust's `Drop`
  ([std: `Drop`](https://doc.rust-lang.org/std/ops/trait.Drop.html)). It runs where the value's
  block ends or at `.drop()`, and the fields are destroyed after it, in the order declared. The
  trait declares no effect, so `DESIGN.md`'s "a destructor cannot have effects" is its rule that
  a trait's methods do only what the trait declares. The method is not named `drop`, which stays
  the operation; the names are the library's. A type with a destructor is not copied, and a
  field is not moved out of one. Refused: a marked method in the type's own `impl`, a second
  kind of special method that no bound can name; a reserved name, as Swift's `deinit`, where a
  misspelling declares a method that never runs.
- **A type is must-close by the marker `@must_close`, or by holding a value that is**:
  `@must_close struct File { fd: i32 }`. Such a value is handed on by value, or taken apart by a
  pattern, `let File(fd) = self`, which is written only where every field is visible: in its
  own module. So the type's author alone writes the function that ends it, and no new operation
  is needed, as Austral consumes a linear value by destructuring it
  ([Austral specification](https://austral.github.io/spec/spec.html)). It has no
  destructor and is not copied. Refused: a `.forget()` allowed in the declaring module alone,
  as Swift's `discard self`, a third operation beside `.move()` and `.drop()`; a library
  `Handle` type that makes its holder must-close, which a transaction or a guard would hold
  as a dummy.
- **An effect is declared by `effect`, in the shape of a trait**:
  `effect Clock { fn now(self: &mut Self) -> Instant }` declares its operations,
  `impl Clock for FakeClock { … }` implements them, a function that `uses impl Clock` calls
  `Clock.now()`, and `with Clock = fake { … }` takes a value whose type implements it and keeps
  it for the block. Any package declares effects. `main` may list an effect only
  where one implementation is marked `@default`, on a type with no fields, which the program
  starts with; the library marks the ones that reach the system. An implementation declares no
  effect of its own, as a trait's methods do only what is declared, so the world is touched in
  its `unsafe` code. As Effekt's and Koka's effect declarations (research: Semantics). Refused:
  any trait after `uses`, where the name is also a bound and a `dyn` type, so an effect could
  be stored, against `DESIGN.md`; the five effects that reach the system as the only ones, where a
  database or a GPU hides under `Net`. Cost: a keyword and a built-in marker.
- **An operation's result holds no reference into its implementation, and a closure passed to
  an operation of `E` does not use `E`**, nor does a plain function passed as one. With them an
  implementation is reached by one operation at a time, though a closure and the function it
  is passed to both hold it: Effects, under Decisions for batches 6 to 16, has the reasons and
  what was refused.
- **A `fn` type with no `uses` holds a closure whatever effects it uses, in a field as in
  a parameter.** The closure holds what was in force where it is written as it holds a
  capture by `&`, so it stays inside the function that wrote it, which declares those
  effects; a `uses` in the type is for one that outlives its writer, and whoever calls it
  supplies the effect. This replaced `DESIGN.md`'s "without `uses` it must be pure" of a
  stored closure, which a parameter of the same type passed into a field went around. As
  Scala 3, whose `A => B` "stands for a function that can capture arbitrary capabilities"
  ([Scala 3: capture checking](https://docs.scala-lang.org/scala3/reference/experimental/capture-checking/basics.html)).
  Refused: a parameter that is only called or passed on, never stored, as Effekt's
  "second-class by default" functions, boxed before they are stored
  ([Effekt: captures](https://effekt-lang.org/tour/captures)), where `Rule.new(check)`
  cannot keep its argument and one spelling still has two meanings; a pure `fn(&T)` beside
  a longer form that takes effects, as Scala's `A -> B` that "cannot capture any
  capabilities", written by nearly every function that takes a closure. Cost: a function
  with no `uses` reaches an effect through a closure in a struct it is handed, and no type
  asks a closure to be pure.
- **A closure's effect is the implementation in force where the closure is written.** In
  `players.each(|p| print(p.hp))` nothing inside `each`, which declares no `Out`, redirects the
  closure, and a reader finds the implementation by looking outward from it. As Effekt's
  lexical effects (research: Semantics). An effect written in a closure's type,
  `Box[fn() uses dyn Out]`, is the caller's to supply, as `DESIGN.md` shows. Refused: the innermost
  `with` at the moment of the call, as Koka's handlers, where a function changes what a closure
  does without declaring the effect, and a running program keeps a stack of handlers, which is
  global state.
- **Comptime code has no effects.** A call from it to a function that `uses` anything is a
  compile error, and so is `syscall`. The same source gives the same program, and compiling a
  package touches nothing on the machine, as Zig's comptime does no I/O (research: Semantics).
  It has no `Heap` either, as nothing passes it one. Refused: effects that run for real, where a
  build reads the clock or the network and every dependency's build must be audited. Cost: no
  table generated from a data file until embedding one has its own built-in.

## Crates

| Crate | Holds | Uses |
|---|---|---|
| `hype_collections` | Typed ids and tables, bit sets, the hasher, the ordered map, interners | — |
| `hype_source` | Source files, spans, line and column, and the report that points into them | collections |
| `hype_syntax` | Lexer, `Tokens`, parser, `Ast`, the tree dump | collections, source |
| `hype_sema` | `Program`: packages and their manifests, definitions, types, `Hir`, `Mir`, moves, drops and borrows, layout, the interpreter, comptime | syntax and below, target |
| `hype_target` | `Target`: the architecture and the system an executable runs on | — |
| `hype_link` | Code and data with relocations → the bytes of an executable; one file a format | collections, target |
| `hype_codegen` | `Mir` → machine code, one folder an architecture | sema and below, link, target |
| `hype_driver` | `hype`: the command line, files, packages, the order of stages, printing | all |
| `hype_corpus` | Test support, a dev-dependency: a folder of cases with expected output beside each | — |

```text
hype_collections → hype_source → hype_syntax → hype_sema → hype_codegen → hype_driver
hype_collections, hype_target → hype_link → hype_codegen
hype_target → hype_sema, hype_codegen, hype_driver
```

- **A crate boundary sits where data crosses it in one direction.** `Ast` goes up from syntax;
  `Mir` goes up from sema to the backend, which returns bytes and is never called back.
- **`hype_sema` is one crate, because its parts call each other.** Checking a type can
  evaluate a comptime value, which lowers and interprets a function, which checks its types. As
  rust-analyzer's `hir-ty`, which holds inference, MIR lowering, the MIR interpreter and layout
  (research: Pipeline). Its modules keep a stated order, which a test holds, and `Program` is
  the one exception.
  Refused: a crate per pass with the calls turned around through a table of function pointers,
  as rustc's queries, or through a trait: dynamic dispatch as the architecture, to split what is
  one recursion.
- **The borrow checker is a module of `hype_sema`**, the last step before a body is `Done`,
  so comptime runs no body whose borrows are unchecked: Ownership, under Decisions for batches
  6 to 16, has the order and what was refused.
- **`hype_link` knows no `Mir` and no type.** It takes bytes, symbols and relocations and
  writes a file format, so it is tested on its own against exact bytes, and a format is one file
  behind one function.
- **The target is a crate below every stage**, `hype_target`, as rustc's `rustc_target` stands
  apart from its backends: the checker takes the target once the library holds code for each
  system, and takes no linker with it. Refused: `Target` in `hype_link`, where the driver and
  the backend asked the linker what a target is.
- **The edges between crates are stated in a test**, `hype_driver`'s
  `each_crate_takes_the_crates_stated`, as rustc's `tidy` lists what each of its crates may
  take: Cargo refuses a cycle and nothing else, so a new edge is written down before it builds.
- **A position in text and the report about it are one crate**, `hype_source`: every crate
  that names a span also builds a report. Refused: `hype_diagnostics` beside it, a split no
  user of either would see.
- **Later crates, each with its own proposal**: `hype_fmt` (the formatter, over `Ast` and the
  comments between tokens, as `zig fmt`), `hype_package` (versions, dependencies, fetching).
  Until then the manifest's two keys are read in `hype_sema`, beside the checks that use them.

## Base data types

Declarations without bodies; a comment names the file. A variant list ending in `…` is completed
in the batch that brings the feature, one variant a form of `DESIGN.md`. An id alias is `Id` of
its row: `DefId = Id<Def>`, `ModuleId`, `PackageId`, `ExprId`, `BindingId`, `LocalId`, `BlockId`.
A small type that a declaration names and this document does not declare, as `Scalar`,
`ExternCall`, `Callee`, `Frame`, `Import`, `Pat` or `RelocationKind`, is declared in the batch
that brings its owner.

### `hype_collections`

```rust
// id.rs — the index of one `T` in the table that holds it. Stored as index + 1, so
// `Option<Id<T>>` is 4 bytes. `new` asserts `index < u32::MAX`.
pub struct Id<T: ?Sized> { raw: NonZero<u32>, marker: PhantomData<fn() -> T> }
impl<T: ?Sized> Id<T> { pub const fn new(index: u32) -> Self; pub const fn index(self) -> u32; }

// index.rs — `index::to_usize(u32)` and `index::from_usize(usize)`, the one place a 32-bit index,
// count or offset meets the `usize` a slice takes.

// table.rs — rows of `T`, in the order pushed. `Index<Id<T>>`, `IntoIterator for &Table<T>`.
pub struct Table<T> { rows: Vec<T> }
impl<T> Table<T> { pub fn push(&mut self, row: T) -> Id<T>; pub fn len(&self) -> u32; pub fn ids(&self) -> impl Iterator<Item = Id<T>>; }

// side_table.rs — one `V` for each row of a `Table<T>`: types beside expressions, an `Ast` beside a file.
pub struct SideTable<T, V> { values: Vec<V>, marker: PhantomData<fn() -> T> }

// list_pool.rs — every list of ids of one kind in one buffer; a list is a run of it.
pub struct IdList<T> { start: u32, len: u32, marker: PhantomData<fn() -> T> }
pub struct ListPool<T> { ids: Vec<Id<T>> }
impl<T> ListPool<T> { pub fn push(&mut self, ids: &[Id<T>]) -> IdList<T>; }   // `Index<IdList<T>>` gives `&[Id<T>]`

// bit_set.rs — one bit for each row of a table.
pub struct BitSet<T> { words: Vec<u64>, row_count: u32, marker: PhantomData<fn() -> T> }

// fx_hasher.rs — rustc's Fx hash: `hash = (hash.rotate_left(5) ^ word).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95)`.
pub struct FxHasher { hash: u64 }                    // `core::hash::Hasher`

// id_table.rs — open addressing with linear probing over ids alone, a power of two of slots,
// doubled at 7/8 full. The caller hashes and compares through the id. Nothing is ever removed.
pub(crate) struct IdTable { slots: Vec<u32>, len: u32 }

// index_map.rs — a map that iterates in insertion order.
pub struct IndexMap<K, V> { entries: Vec<(K, V)>, index: IdTable }

// interner.rs — each distinct value once; equal values get one id. Iterates in insertion order.
pub struct Interner<T> { rows: Table<T>, index: IdTable }
impl<T: Hash + Eq> Interner<T> { pub fn intern(&mut self, value: T) -> Id<T>; }

// runs.rs — the runs one buffer is cut into, back to back: each run's end alone is stored.
pub(crate) struct Runs { ends: Vec<u32> }

// slice_interner.rs — each distinct slice once, in one buffer.
pub struct SliceInterner<T> { items: Vec<T>, runs: Runs, index: IdTable }
impl<T: Hash + Eq + Copy> SliceInterner<T> { pub fn intern(&mut self, slice: &[T]) -> Id<[T]>; }

// str_interner.rs — each distinct string once, in one `String`, so a lookup returns `&str` unchecked.
pub struct StrInterner { text: String, runs: Runs, index: IdTable }
impl StrInterner { pub fn intern(&mut self, text: &str) -> Id<str>; }
```

- **One generic id, `Id<T>`, typed by the row it names**, as la-arena's `Idx<T>`. Refused: a
  macro that declares each id type, as rustc's `newtype_index!` (research: Data layout): the
  generic states it once, and a macro is for what a generic cannot do.
- **Maps iterate in insertion order**, so no output depends on a hash and nothing sorts before it
  prints. As rustc's `FxIndexMap` and Zig's `ArrayHashMap` (research: Data layout).
- **The hash table is the project's own**: an interner needs a table of ids that hashes through
  the buffer it indexes, which std's `HashMap` cannot do without storing every key twice.
  A model test holds `IndexMap` to `BTreeMap` over a fixed pseudo-random sequence of operations.
- **No table removes a row**, so an id is never stale and the hash table needs no tombstone.
- **`Interner` is also the set**: a set of values that iterates in order and numbers its members
  is the same structure. Refused: an `IndexSet` beside it.

### `hype_source`

```rust
// source_file.rs — one file's text, read once. `new` refuses text of 4 GiB or more.
pub struct SourceFile { name: String, text: String, line_starts: Vec<u32> }
impl SourceFile {
    pub fn new(name: String, text: String) -> Result<Self, SourceError>;
    pub fn name(&self) -> &str;
    pub fn text(&self) -> &str;
    pub fn line_col(&self, offset: u32) -> LineCol;
}
pub type FileId = Id<SourceFile>;
pub struct LineCol { pub line: u32, pub col: u32 }         // from 0; `col` counts characters
// span.rs
pub struct Span { start: u32, end: u32 }                   // bytes, in one file; `new` asserts `start <= end`
impl Span { pub const fn new(start: u32, end: u32) -> Self; pub const fn start(self) -> u32; pub const fn end(self) -> u32; }
pub struct Location { pub file: FileId, pub span: Span }
// diagnostic.rs — what a person or tool reads about one error.
pub struct Diagnostic { pub message: String, pub place: Place, pub notes: Vec<Note> }
pub enum Place { File(FileId), Span(Location) }                            // a file itself, as its name, shows no line
pub struct Note { pub message: String, pub location: Option<Location> }   // a related place, or a remark with none
impl Diagnostic { pub fn render(&self, files: &Table<SourceFile>, out: &mut String); }
// error.rs
pub enum SourceError { TooLarge { bytes: u64 } }
```

- **`name` is the path as the driver shows it.** A stage never opens it.
- **An error prints as `path:line:col: error: message`**, then the source line and a line of
  carets under the span; each note prints the same way as `path:line:col: note: message`, or as
  `note: message` where it has no place. Lines and columns print from 1, a column counting
  characters. This is the form editors, terminals and agents already parse, which Zig, Go, clang
  and gcc print ([GNU coding standards](https://www.gnu.org/prep/standards/html_node/Errors.html)),
  so one format serves people and tools. Refused: rustc's annotated snippets, which need a second,
  JSON format for tools and a renderer several times the size.
- **A stage's errors are an enum of cases**, in its `error.rs`, each carrying ids and spans, and
  a method turns one into a `Diagnostic`. Tests compare the enum; a person reads the
  `Diagnostic`. Refused: a `Diagnostic` built at the point of the error, which leaves a test
  nothing to match but text.
- **`render` appends to a `String` the caller keeps**, so it cannot fail and is not generic.
  Refused: `impl fmt::Write`, which compiles the renderer once per writer and returns an error
  no writer here produces.
- **The files are a `Table<SourceFile>`**, with no type around it: it would add no rule.
- **Errors only.** `DESIGN.md` makes an unused result an error and names no warning, so
  `Diagnostic` has no severity until a warning exists.

### `hype_syntax`

```rust
// token.rs
#[repr(u8)] pub enum TokenKind { Ident, Underscore, Int, Float, Char, StrStart, StrText, SubstOpen, FmtSpec, SubstClose, StrEnd, Newline, KwFn, KwLet, KwMut, /* … */ Eof, Invalid }
pub struct Token { pub kind: TokenKind, pub start: u32 }
pub type TokenId = Id<Token>;
// tokens.rs — struct of arrays; a token's end is found by lexing it again from `start`.
pub struct Tokens { kinds: Vec<TokenKind>, starts: Vec<u32> }
impl Tokens {
    pub fn lex(text: &str, errors: &mut Vec<SyntaxError>) -> Self;   // total: the tokens, and what is wrong appended
    pub fn ids(&self) -> impl Iterator<Item = TokenId>;
    pub fn get(&self, id: TokenId) -> Token;
    pub fn span(&self, text: &str, id: TokenId) -> Span;
    pub fn text<'t>(&self, text: &'t str, id: TokenId) -> &'t str;
}
// number_type.rs — a built-in number type, as a literal's suffix and a type's name spell it.
pub enum NumberType { Int(IntType), Float(FloatType) }
pub enum IntType { Bits { signedness: Signedness, width: BitWidth }, Isize, Usize }
pub struct BitWidth(NonZero<u8>);                  // 1 to 64; `new` is the one way in
pub enum Signedness { Signed, Unsigned }
pub enum FloatType { F32, F64 }
impl NumberType { pub fn from_name(name: &str) -> Option<Self>; }

// node.rs — a decoded row. `Ast::node` builds it from the columns; nothing stores it. One
// macro declares `Node`, its private `NodeKind` and how each field is written and read back.
pub enum Node {
    File { items: NodeList },
    Fn { attributes: NodeList, visibility: Visibility, linkage: Linkage, name: TokenId, generics: NodeList, params: NodeList, ret: Option<NodeId>, uses: NodeList, body: Option<NodeId> },
    Struct { attributes: NodeList, visibility: Visibility, name: TokenId, generics: NodeList, members: NodeList },
    Binary { op: BinaryOp, lhs: NodeId, rhs: NodeId },
    Call { callee: NodeId, args: NodeList },          // `f(a)`, or `Point(x: 0)`: a call or a struct value
    Tuple { fields: NodeList },                       // `(w: 800, h: 600)`
    Labeled { name: TokenId, value: NodeId },         // `x: 0`, in a tuple or a struct value
    Field { base: NodeId, name: TokenId },            // `a.b`: a field, a method, a variant or a module member
    Bracket { base: NodeId, args: NodeList },         // `a[b]`: an index or generic arguments
    Manifest { entries: NodeList },
    Entry { key: TokenId, value: NodeId },            // a line of a manifest; `key` may be a keyword, as `unsafe`
    // …
    Error,
}
pub type NodeId = Id<Node>;
pub type NodeList = IdList<Node>;
// ast.rs — struct of arrays: a node's kind, its first and last token, and its fields as words
// in `words` from `word_starts`; lists of children in `lists`.
pub struct Ast { tokens: Tokens, kinds: Vec<NodeKind>, word_starts: Vec<u32>, words: Vec<u32>, first_tokens: Vec<TokenId>, last_tokens: Vec<TokenId>, lists: ListPool<Node>, errors: Vec<SyntaxError> }
impl Ast {
    pub fn parse(text: &str) -> Self;                 // a source file. Total: any text gives a tree and its errors
    pub fn parse_manifest(text: &str) -> Self;        // `key = value` lines, the values by the expression parser
    pub fn tokens(&self) -> &Tokens;
    pub fn root(&self) -> NodeId;
    pub fn node(&self, id: NodeId) -> Node;
    pub fn list(&self, list: NodeList) -> &[NodeId];
    pub fn token_range(&self, id: NodeId) -> (TokenId, TokenId);
    pub fn span(&self, text: &str, id: NodeId) -> Span;
    pub fn errors(&self) -> &[SyntaxError];
    pub fn dump(&self, text: &str, out: &mut String);
}
// error.rs
pub struct SyntaxError { pub kind: SyntaxErrorKind, pub at: Span }
pub enum SyntaxErrorKind { Expected { expected: Expected, found: TokenKind }, UnterminatedString, InvalidCharacter, TooDeep, /* … */ }
impl SyntaxError { pub fn diagnostic(&self, file: FileId) -> Diagnostic; }
// lexer/, parser/ — private: `Lexer` and `Parser`, one run each. escape.rs, number.rs — private:
// one escape and one number as the lexer scans them.
```

- **A node stores its first and last token, and no span**: `Ast::span` reads the two and takes
  the text to find where the last one ends. Comments are not tokens; a formatter reads them from
  the text between two.
- **A string with substitutions is lexed in pieces**, `StrStart`, text, `SubstOpen`, the
  expression's own tokens, `SubstClose`, `StrEnd`, so the parser sees one token stream with true
  offsets. `DESIGN.md` forbids a string literal inside a substitution, so the lexer's mode is one
  bit.
- **The parser is hand-written recursive descent with a Pratt loop for operators**, and recovers
  at a `Newline`, a closing brace or an item keyword, so one run reports every syntax error
  (research: Syntax). No later stage meets an `Error` node: a program with a syntax error is not
  checked past its syntax, as Decisions under Execution has it.

### `hype_sema`

```rust
// program/mod.rs — everything known about the packages being compiled. The one owner.
pub struct Program {
    target: Target,                                     // what `target()` answers
    files: Table<SourceFile>,
    asts: SideTable<SourceFile, Ast>,
    symbols: StrInterner,
    paths: SliceInterner<Symbol>,                       // a module's path, `world.map`
    packages: Table<Package>,
    modules: Table<Module>,
    defs: Table<Def>,
    types: Interner<TyKind>,
    values: Interner<Value>,
    args: SliceInterner<Arg>,                           // and one per interned list: types, tuple fields, values, effects
    signatures: SideTable<Def, Lazy<Signature>>,        // and one such table per result: struct fields, trait items, impl headers
    instances: Interner<Instance>,
    mirs: IndexMap<BodyKey, Lazy<Mir>>,
    layouts: IndexMap<TyId, Layout>,
    globals: Memory,                                    // comptime results that outlive their evaluation
    lang: LangItems,
    errors: Vec<SemaError>,
}
impl Program {
    pub fn new(target: Target) -> Self;
    pub fn add_package(&mut self, manifest: SourceFile) -> PackageId;                                // parses it
    pub fn dependencies(&self, package: PackageId) -> &[Dependency];             // what its manifest lists
    pub fn add_dependency(&mut self, from: PackageId, name: Symbol, to: PackageId);
    pub fn add_module(&mut self, package: PackageId, path: &[&str], file: SourceFile) -> ModuleId;   // parses it
    pub fn check(&mut self);                            // every definition, every instance reached, their layouts
    // Reads:
    pub fn files(&self) -> &Table<SourceFile>;
    pub fn ast(&self, file: FileId) -> &Ast;
    pub fn package(&self, package: PackageId) -> &Package;
    pub fn module(&self, module: ModuleId) -> &Module;
    pub fn diagnostics(&self) -> Vec<Diagnostic>;       // every error, the syntax's among them, in the one order they print in
    pub fn check_with_hir(&mut self, hir: &mut String); // `check`, and each body with its types as it is checked: what the `check/` corpus holds
    pub fn dump_mir(&self, out: &mut String);           // each body's blocks: what the `mir/` corpus holds
    pub fn entry(&self, package: PackageId) -> Option<InstanceId>;               // its `fn main`, after a `check` with no error
    pub fn bodies(&self) -> impl Iterator<Item = (BodyKey, &Mir)>;               // each checked without error
    pub fn mir(&self, instance: InstanceId) -> Result<InstanceMir<'_>, MirError>;
    pub fn layout(&self, ty: TyId) -> Option<&Layout>;
}
pub struct InstanceMir<'p> { pub mir: &'p Mir, pub args: ArgsId }   // `args` is empty where the `Mir` is the instance's own
pub enum MirError { Pending, Failed(Reported) }         // `Pending` only before `check` returns
pub(crate) enum Lazy<T> { Pending, Running, Done(Result<T, Reported>) }
pub struct Reported(());                                // an error is already in `errors`

// program/package.rs
pub type Symbol = Id<str>;
pub type PathId = Id<[Symbol]>;
pub struct Package { manifest: Result<Manifest, Reported>, modules: IndexMap<PathId, ModuleId>, dependencies: IndexMap<Symbol, PackageId> }
// program/lang.rs — the library's items the compiler knows, each found by its `@lang` marker.
pub enum LangItem { Copy, Option, Result, Add, /* … */ }
pub struct LangItems { defs: Vec<Option<DefId>> }       // one slot a `LangItem`
// program/manifest.rs — what `package.hype` states, read from its tree once.
pub struct Manifest { name: PackageName, unsafe_code: UnsafeCode, dependencies: Vec<Dependency> }
pub struct PackageName { text: String, package_start: usize }   // program/package_name.rs: `owner.package`, checked
pub enum UnsafeCode { Refused, Allowed }
pub struct Dependency { pub name: Symbol, pub path: String, pub at: Span }   // `path` as written; the driver resolves it
pub(crate) enum ManifestError { NoName, NameForm { at: Span }, UnknownKey { at: Span }, DuplicateKey { at: Span }, Expected { value: ManifestValue, at: Span } }
pub(crate) enum ManifestValue { Bool, Tuple, Str }
// program/module.rs — one file.
pub struct Module { package: PackageId, path: PathId, file: FileId, items: IndexMap<Symbol, DefId>, imports: IndexMap<Symbol, Import> }
// program/def.rs
pub struct Def { kind: DefKind, name: Symbol, module: ModuleId, impl_block: Option<ImplId>, node: NodeId, visibility: Visibility }
pub enum DefKind { Fn, ExternFn, Struct, Enum, Variant, Trait, Effect, Comptime, Closure, /* … */ }
// program/impl_block.rs — an `impl` block: its functions are `Def`s that name it, found under its type in `Program::methods`.
pub struct ImplBlock { module: ModuleId, node: NodeId, target: Lazy<DefId> }
pub enum Visibility { Private, Public }

// program/ty.rs
pub type TyId = Id<TyKind>;
pub enum TyKind {
    Bool, Char, Int(IntType), Float(FloatType), Str, Unit, Never,   // the number types are `hype_syntax`'s
    Type,                                               // what a type is, at comptime
    Ref { mutability: Mutability, pointee: TyId },
    RawPtr { mutability: Mutability, pointee: TyId },
    Slice(TyId),
    Adt { def: DefId, args: ArgsId },                   // a struct or an enum, `Array[T, N]` and `Option[T]` among them
    Tuple(FieldsId),                                    // named fields, in order
    Fn { params: TysId, ret: TyId, effects: EffectsId },// `fn(&T) -> bool uses dyn Out`
    FnItem { def: DefId, args: ArgsId },                // a named function or a closure, zero-sized
    Dyn(TraitRef),
    Param(u32),                                         // a generic parameter, by position
    Infer(InferVar),                                    // inside one body's inference only
    Error,                                              // already reported; matches every type
}
pub enum Mutability { Shared, Mutable }
pub enum Arg { Ty(TyId), Value(ValueId) }               // a generic argument
pub type ArgsId = Id<[Arg]>;
pub type TysId = Id<[TyId]>;
pub type EffectsId = Id<[Effect]>;                      // sorted by `def`, each once
pub struct Effect { def: DefId, passed: Passed }
pub enum Passed { Impl, Dyn, Nothing }                  // `Nothing` on an external function alone
// program/signature.rs — what a function's declaration states.
pub struct Signature { generics: u32, params: TysId, ret: TyId, effects: EffectsId, result_from: Id<[ResultSource]> }
pub enum ResultSource { Borrow(u32), Inner(u32) }       // the result lives as long as parameter n's borrow, or as what its type refers to
// program/instance.rs
pub struct Instance { def: DefId, args: ArgsId }
pub type InstanceId = Id<Instance>;
pub enum BodyKey { Def(DefId), Instance(InstanceId) }   // `Instance` for a function that uses reflection

// value/mod.rs — a comptime value a type can name: a tree of scalars, so equal values are one id.
pub type ValueId = Id<Value>;
pub enum Value { Int { ty: IntType, bits: u64 }, Float { ty: FloatType, bits: u64 }, Bool(bool), Char(char), Unit, Type(TyId), Aggregate { ty: TyId, fields: ValuesId }, /* … */ }

// hir.rs — one body, typed. Built by `Checker`, read by `Lowerer`, then dropped.
pub struct Hir { exprs: Table<Expr>, tys: SideTable<Expr, TyId>, nodes: SideTable<Expr, NodeId>, lists: ListPool<Expr>, bindings: Table<Binding>, pats: Table<Pat>, root: ExprId }
pub struct Binding { name: Symbol, ty: TyId, mutability: Mutability }   // a `let`, a `mut`, a parameter
pub enum Expr { Literal(ValueId), Binding(BindingId), Call { callee: Callee, args: IdList<Expr> }, Field { base: ExprId, field: u32 }, Ref { mutability: Mutability, place: ExprId }, Move(ExprId), Drop(ExprId), Block { stmts: IdList<Expr>, tail: Option<ExprId> }, If { cond: ExprId, then: ExprId, otherwise: Option<ExprId> }, /* … */ Error }

// mir/mod.rs — one body, as a control-flow graph. A panic ends the program, so no edge unwinds.
pub struct Mir { blocks: Table<Block>, statements: Vec<Statement>, nodes: Vec<NodeId>, locals: Table<Local>, projections: SliceInterner<Projection>, operands: SliceInterner<Operand>, cases: SliceInterner<Case>, param_count: u32 }
pub struct Block { statements: Range<u32>, terminator: Terminator, node: NodeId }   // `nodes[i]` is where `statements[i]` was written
pub struct Local { ty: TyId, name: Option<Symbol> }      // the first is the result, then the parameters
pub enum Statement { Assign(Place, Rvalue), StorageLive(LocalId), StorageDead(LocalId) }
pub enum Terminator {
    Goto(BlockId),
    Switch { value: Operand, cases: Id<[Case]>, otherwise: BlockId },
    Call { callee: Callee, args: OperandsId, dest: Place, next: BlockId },
    Drop { place: Place, next: BlockId },
    Return,
    Panic(PanicKind),                                   // a panic the program asks for
    Unreachable,
}
pub struct Place { local: LocalId, projection: Id<[Projection]> }
pub enum Projection { Field(u32), Deref, Index(LocalId), Variant(u32) }
pub enum Operand { Copy(Place), Move(Place), Const(ValueId), /* … */ }
pub enum Rvalue { Use(Operand), Ref { mutability: Mutability, place: Place }, Binary { op: BinaryOp, lhs: Operand, rhs: Operand }, Unary { op: UnaryOp, operand: Operand }, Aggregate { ty: TyId, fields: OperandsId }, Discriminant(Place), /* … */ }
pub struct Case { value: u64, target: BlockId }
pub enum PanicKind { Overflow, DivisionByZero, IndexOutOfBounds, /* … */ }

// value/layout.rs — a struct's fields lie in the order declared, each `Field` with its `offset`.
pub struct Layout { size: u64, align: u64 }              // `size` under 2^63, as `std::alloc::Layout`'s

// machine/memory.rs — the interpreter's memory, as rustc's: bytes, which of them are set, and where pointers sit.
pub struct Memory { allocations: Vec<Allocation>, live_count: u32, live_bytes: u64 }   // a local an allocation; a call's end with it, their buffers kept for the next
pub struct Allocation { bytes: Vec<u8>, is_set: Vec<bool>, pointers: Vec<(u32, Pointer)>, align: u32, mutability: Mutability }
pub struct Pointer { origin: Origin, offset: u64 }
pub enum Origin { Global(Id<Allocation>), Machine(Id<Allocation>), /* … */ }   // in `Program::globals`, or in the running `Machine`

// machine/ — one run of the interpreter. An explicit stack, so depth is bounded and a run can pause.
pub struct Machine { memory: Memory, frames: Vec<Frame>, fuel: u64, args: Vec<Value>, is_waiting: bool }
pub enum Outcome { Returned, Panicked { kind: PanicKind, at: Location }, Undefined { what: Undefined, at: Location }, Extern(ExternCall), Needs(Need), OutOfFuel, TooDeep { at: Location } }
pub enum Undefined { OutOfBounds, Dead, Unset, Misaligned, InvalidValue }   // what safe code cannot do and `unsafe` code did
pub enum Need { Mir(InstanceId), Layout(TyId) }
pub struct ExternCall { pub callee: DefId }
pub struct WrongType;                                    // a result of another type than the external function declares
impl Machine {
    pub fn new(fuel: u64, calls_max: u32) -> Self;       // a step is a statement or the end of a block; `calls_max` calls inside one another
    pub fn call(&mut self, program: &Program, entry: InstanceId) -> Outcome;                   // a function that takes nothing; runs until the run stops
    pub fn args(&self) -> &[Value];                      // of the external call the run stopped at
    pub fn resume(&mut self, program: &Program, result: Value) -> Result<Outcome, WrongType>;  // after `Outcome::Extern`, with what the caller did
    pub(crate) fn run(&mut self, program: &Program) -> Outcome;                                // after `Outcome::Needs`, once what it named is computed
    pub fn memory(&mut self) -> &mut Memory;             // for the caller answering an external call
}

// program/error.rs — read by the driver as `Program::diagnostics`, so the cases stay the crate's.
pub(crate) enum SemaError { Manifest { file: FileId, error: ManifestError }, Unresolved { name: Symbol, at: Location }, UseAfterMove { .. }, NotClosed { .. }, Mismatch { expected: TyId, found: TyId, at: Location }, Cycle { def: DefId, at: Location }, Borrow(BorrowError), /* … */ }

// borrowck/ — the regions, liveness and loans of one body's `Mir`, after its moves and drops.
pub(crate) enum BorrowError { Conflict { .. }, OutlivesOwner { .. }, MovedWhileBorrowed { .. }, /* … */ }
```

Modules of the crate, a folder each but `hir`, each after the ones it uses; a pass is a private
type with the `&mut Program` it works on:

```text
value/     Value, int, bin_op, un_op, layout, scalar, panic_kind
program/   Program, manifest, package, module, def, ty, signature, instance, field, error
hir        what `check/` builds
mir/       Mir, lower (Lowerer), move_paths, dataflow, elaborate
borrowck/
machine/   Machine, memory, undefined, comptime
resolve/   Resolver, collect (Collector)
check/     Checker, infer, operator
```

- **`Program` is the one module that names a later one**: every pass works on it, it keeps each
  body's `Mir`, and `Program::check` starts the passes. `check/` comes last because it ends a
  body by lowering it, and a comptime value by running it. `hype_sema`'s test
  `a_module_uses_only_the_modules_before_it` holds the order to every `crate::` path. Refused:
  the order as prose alone, which the code had already left: `PanicKind` stood in the
  interpreter's file, and the operators the interpreter is built on took it from there.

- **`Program::check` finds every instance, not the backend.** `DESIGN.md` checks a function that
  uses reflection when a type is substituted, so an instantiation can fail, and `hype check` must
  find that. `check` therefore walks from every non-generic function through every instantiation,
  and leaves the instances, their `Mir` and their layouts `Done`. After it the program is read
  through `&Program`, which is what lets the backend take one function per thread later.
- **`Reported` is the only error a stage hands to the next**, a token that the real error is in
  `Program::errors`, so nothing is reported twice or dropped, as rustc's `ErrorGuaranteed`
  (research: Pipeline).
- **A comptime value has two forms.** While it is computed and when it is data of the program it
  is bytes in `Memory`, a pointer an allocation and an offset, so `comptime table = build_table()`
  goes into the executable as it stands. When a type names it, `Array[u8, N]`, it is a `Value`,
  a tree of scalars, so equal values are one type. As rustc's allocations and valtrees.
- **The interpreter reads the program and never changes it.** `Machine::call` and
  `Machine::resume` take `&Program` and return when the run needs something from outside: `Outcome::Extern` for an external call, which the
  caller answers and resumes; `Outcome::Needs` for a `Mir` or a layout not yet computed, which
  comptime computes, then runs again. Comptime refuses an external call; `hype interpret` and the
  tests answer it, and never see `Needs`, as `check` left nothing pending. Refused: a `Host` trait
  the interpreter calls, a generic over all of it or a `dyn` in its loop, to do what a return
  value does; a `&mut Program` in the interpreter, which would hold a `Mir` it reads while
  asking the program for another.
- **An allocation is its own buffer**, not a run of one shared buffer: each is freed and grown
  apart from the others.
- **A binding and a local are two things.** A `Binding` is a name the source declares, in `Hir`;
  a `Local` is a slot of `Mir`, where temporaries are locals too.
- **A type has at most one region**, as `DESIGN.md` gives a struct one lifetime for all its
  references and has no lifetime syntax. Types here carry none; the borrow checker gives each
  reference in a `Mir` its region and derives a signature's relations from `DESIGN.md`'s
  rules.

### `hype_link` and `hype_codegen`

```rust
// hype_target
pub struct Target { pub arch: Arch, pub os: Os }
pub enum Arch { Aarch64, X86_64 }
pub enum Os { Linux, Macos, Windows }
impl Target { pub fn from_name(name: &str) -> Option<Self>; }   // `aarch64-linux`, as `Display` writes it

// hype_link
// object.rs — all code in one buffer and all data in another; a function or a datum is a run.
pub struct Object { code: Vec<u8>, functions: Table<Function>, data: Vec<u8>, datums: Table<Datum>, imports: Table<Import>, relocations: Vec<Relocation>, names: String }
pub struct Function { code: Range<u32>, name: Range<u32> }
pub struct Datum { bytes: Range<u32>, align: u32, kind: DatumKind }
pub enum DatumKind { ReadOnly, Writable }
pub struct Import { name: Range<u32> }                             // a function of the system's C library, by its C name
pub struct Relocation { pub offset: u32, pub kind: RelocationKind, pub target: SymbolRef, pub addend: i64 }
pub enum RelocationKind { Call26, AdrPage21, AddLo12 }
pub enum SymbolRef { Function(Id<Function>), Datum(Id<Datum>), Import(Id<Import>) }   // an import: the eight bytes the loader writes its address to
impl Object {
    pub fn add_function(&mut self, name: &str, code: &[u8]) -> Id<Function>;   // the first is where the program starts
    pub fn add_datum(&mut self, bytes: &[u8], align: u32, kind: DatumKind) -> Id<Datum>;
    pub fn add_import(&mut self, name: &str) -> Id<Import>;
    pub fn add_relocation(&mut self, relocation: Relocation);
    pub fn link(&self, target: Target) -> Result<Vec<u8>, LinkError>;   // `elf.rs` or `macho.rs`, a file a format
}
pub enum LinkError { Unsupported(Target), TooLarge }

// hype_codegen
pub fn compile(program: &Program, entry: DefId, target: Target) -> Result<Object, CodegenError>;
pub enum CodegenError { Unsupported(Target), NoExtern { callee: DefId }, NoSyscall { caller: DefId }, FrameTooLarge { def: DefId }, FunctionTooLarge { def: DefId } }
// aarch64/ — one file a type.
pub(crate) struct Reg(u8);  pub(crate) struct FpReg(u8);
pub(crate) enum Inst { /* an instruction form a variant */ }      impl Inst { pub(crate) fn encode(self) -> [u8; 4]; }
pub(crate) struct Assembler { code: Vec<u8>, labels: Vec<Option<u32>>, branches: Vec<Branch>, links: Vec<Link> }   // one function at a time
pub(crate) struct Arguments { args: Vec<Arg>, stack_size: u64, copies_size: u64 }   // where each argument of one signature travels
pub(crate) struct Frame { homes: Vec<Home>, copies: u32, result: Option<u32>, size: u32 }
pub(crate) enum Home { Direct(u32), Indirect(u32) }               // a slot, or a slot that holds the address of the caller's copy
pub(crate) struct Symbols { object: Object, functions: IndexMap<Item, Id<Function>>, queue: Vec<Item>, written: usize, lines: IndexMap<(PanicKind, FileId, u32), PanicLine>, imports: IndexMap<Import, Id<hype_link::Import>>, text: String }
pub(crate) enum Item { Start, Panic, DebugI64, Def(DefId) }
pub(crate) enum Import { Write, Exit }
// aarch64/runtime/ — the functions no source file holds, and a file a system for what they ask of it.
pub(crate) enum System { Linux, Macos }
pub(crate) struct Runtime<'a> { asm: &'a mut Assembler, symbols: &'a mut Symbols, system: System }
pub(crate) struct Emitter<'a> { /* one function: its `Mir`, its `Frame`, the assembler, the symbols */ }
pub(crate) struct Compiler { system: System, symbols: Symbols, asm: Assembler, frame: Frame, buffers: Buffers }
```

`Target` is a sum of what exists; a pair no backend handles is `Unsupported`, a case of the API
and not a hole. A function is named by its `DefId` until batch 9 makes instances.

### `hype_driver`

```rust
// command.rs — the command line, parsed once.
pub(crate) enum Command { Check { package: PathBuf }, Interpret { package: PathBuf }, Build { package: PathBuf, target: Option<Target>, output: Option<PathBuf> }, Run { package: PathBuf }, Help }
impl Command { pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError>; }
// session.rs — one run of `hype`: the program, and every read and write.
pub(crate) struct Session { program: Program }
impl Session {
    pub(crate) fn load(&mut self, package: &Path) -> Result<PackageId, LoadError>;
    pub(crate) fn check(&mut self);                                       // `Program::check`
    pub(crate) fn report(&self, out: &mut String) -> usize;               // every error as it prints, in the one order; how many
    pub(crate) fn entry(&self, package: PackageId) -> Option<InstanceId>; // `interpret`, `build` and `run` need a `fn main`
    pub(crate) fn interpret(&self, entry: InstanceId, out: &mut impl io::Write, report: &mut String) -> ExitCode;   // owns the `Machine` of the run
    pub(crate) fn build(&self, entry: InstanceId, target: Target) -> Result<Vec<u8>, BuildError>;
}
// error.rs
pub(crate) enum UsageError { NoCommand, UnknownCommand(OsString), UnexpectedArgument(OsString), UnknownOption(OsString), NoValue { option: &'static str }, RepeatedOption { option: &'static str }, UnknownTarget(OsString) }
pub(crate) enum LoadError { Io { path: PathBuf, source: io::Error }, NotUtf8 { path: PathBuf }, NameNotUtf8 { path: PathBuf }, Source { path: PathBuf, source: SourceError }, TooDeep { path: PathBuf }, Cycle { packages: Vec<PathBuf> } }
pub(crate) enum InterpretError { Panicked { kind: PanicKind, at: Location }, Undefined { what: Undefined, at: Location }, TooDeep { at: Location }, NoExtern { callee: DefId }, Output(io::Error) }
pub(crate) enum BuildError { NoTarget, Codegen(CodegenError), Link(LinkError), Output { path: PathBuf, source: io::Error } }   // `NoTarget`: none named, and the host is not one
pub(crate) enum RunError { NotStarted { path: PathBuf, source: io::Error }, Ended(ExitStatus) }
// host/ — the one place that asks what machine this is, and that does what systems do apart: a file a system.
pub(crate) fn target() -> Option<Target>;
pub(crate) fn write_executable(path: &Path, bytes: &[u8]) -> io::Result<()>;
```

## Ownership

```text
main                                                    hype_driver
└─ owns Session
   └─ owns Program                                      hype_sema
      ├─ owns Table<SourceFile>                         text, read once
      ├─ owns SideTable<SourceFile, Ast>                one tree a file
      ├─ owns StrInterner, SliceInterner<Symbol>        handle Symbol, PathId
      ├─ owns Table<Package>, Table<Module>, Table<Def> handle PackageId, ModuleId, DefId
      ├─ owns Interner<TyKind>, Interner<Value>, SliceInterner<Arg>, Interner<Instance>
      ├─ owns SideTable<Def, Lazy<Signature>>
      ├─ owns IndexMap<BodyKey, Lazy<Mir>>
      ├─ owns IndexMap<TyId, Layout>
      ├─ owns Memory                                    comptime results; handle Origin::Global
      └─ owns Vec<SemaError>

Checker (one body)                                      hype_sema, inside Program::check
├─ borrows &mut Program, for the check of the body
└─ owns Hir ─ moved to Lowerer, dropped when the Mir is built

Machine (one comptime evaluation, or one `hype interpret`)
├─ borrows &Program, for each `call`, `run` and `resume`
└─ owns Memory, Vec<Frame>                              handle Origin::Machine
```

Nothing is shared. Every cross-reference is an id into a table `Program` owns, and no table
removes a row. A comptime evaluation owns its `Machine` for its duration; what its result reaches
is copied into `Program::globals`, pointers rewritten from `Origin::Machine` to `Origin::Global`,
and the `Machine` is dropped.

Threads: none at first. The shape leaves one place for them: `hype_codegen` per function over
the `&Program` that `check` leaves. Parsing per file is a function of text alone, `Ast::parse`,
and moves out of `Program::add_module` to run beside it when a measurement asks.

## Calls

```text
hype check <dir>                                        hype_driver
├─ Session::load(&mut self, &Path) -> Result<PackageId, LoadError>          [I/O: reads package.hype and every .hype under src/]
│  ├─ SourceFile::new(String, String) -> Result<SourceFile, SourceError>
│  ├─ Program::add_package(&mut self, SourceFile) -> PackageId
│  │  └─ Ast::parse_manifest(&str) -> Ast               then its keys → Manifest
│  └─ Program::add_module(&mut self, PackageId, &[&str], SourceFile) -> ModuleId
│     └─ Ast::parse(&str) -> Ast
│        └─ Tokens::lex(&str) -> Tokens
├─ Session::check(&mut self)
│  └─ Program::check(&mut self)
│     ├─ Collector, Resolver                            each module's items and imports
│     ├─ signature of a definition                      on demand, once
│     ├─ body(BodyKey)                                  on demand, once: fills `mirs`
│     │  ├─ Checker: Ast → Hir
│     │  │  └─ comptime::eval(&mut Program, &Hir, ExprId) -> Result<Id<Allocation>, Reported>
│     │  │     ├─ Lowerer: the expression → Mir
│     │  │     └─ Machine::call(&mut self, &Program, InstanceId) -> Outcome
│     │  │        └─ on Outcome::Needs: body or layout of what it names, then Machine::run goes on
│     │  ├─ Lowerer: Hir → Mir
│     │  └─ its moves, its drops, then its borrows          an error in any, and the body is `Failed`
│     └─ instances reached from every non-generic function: body and layouts of each
└─ Session::report(&self, &mut String) -> usize         the text `main` then prints   [I/O: stderr]
   ├─ Program::diagnostics(&self) -> Vec<Diagnostic>
   └─ Diagnostic::render(&self, &Table<SourceFile>, &mut String)

hype interpret <dir>          = check; with no error:
├─ Session::entry(&self, PackageId) -> Option<InstanceId>
│  └─ Program::entry(&self, PackageId) -> Option<InstanceId>
└─ Session::interpret(&self, InstanceId, &mut impl io::Write, &mut String) -> ExitCode
   └─ Machine::call(&mut self, &Program, InstanceId) -> Outcome
      └─ on Outcome::Extern: Machine::args, the call's I/O, Machine::memory, Machine::resume   [I/O]

hype build <dir>              = check; with no error:
├─ Session::entry(&self, PackageId) -> Option<InstanceId>
├─ Session::build(&self, InstanceId, Target) -> Result<Vec<u8>, BuildError>
│  ├─ hype_codegen::compile(&Program, InstanceId, Target) -> Result<Object, CodegenError>
│  │  └─ Program::mir(&self, InstanceId), Program::layout(&self, TyId)   per instance reached from `main`
│  └─ Object::link(&self, Target) -> Result<Vec<u8>, LinkError>
└─ host::write_executable(&Path, &[u8])                 [I/O: one write]

hype run <dir>                = build; then
└─ process::Command::status                             [I/O: runs the executable]
```

## Bounds

| What | Bound | At the bound |
|---|---|---|
| One source file | under 4 GiB, as offsets are `u32` | `SourceError::TooLarge` |
| Rows of one table | under 2³² − 1 | an assert: syntax tables are bounded by the file, the rest by the limits below |
| Nesting the parser recurses into, and the height of a tree under its root | 256 | `SyntaxError::TooDeep` |
| Stack a stage that recurses over a tree takes | 512 KiB in its test, of the driver's 8 MiB | the test fails |
| Folders nested under a package's `src` | 32 | `LoadError::TooDeep` |
| Instantiation depth of generics, and of the bounds a trait's solving follows | 128 | a `SemaError` naming the chain |
| Comptime evaluations waiting on each other | 128 | a `SemaError` naming the chain |
| A struct's size | under 2⁶³ bytes | `SemaError::TooLarge` |
| Calls inside one another in one comptime evaluation | 10 000 | `Outcome::TooDeep` |
| The frame of a compiled function: its locals and what its calls pass | 2²⁴ − 32 bytes, so every offset in it is one or two `add` | `CodegenError::FrameTooLarge` |
| The code of one compiled function | 1 MiB, a conditional branch's reach | `CodegenError::FunctionTooLarge` |
| A call's distance in an executable | 128 MiB, `bl`'s reach | `LinkError::TooLarge` |
| The stack of a compiled program | the system's | the kernel ends the program by a signal |
| Bytes of the locals of the interpreter's frames, each call charged 16 beside its own | 8 MiB | `Outcome::TooDeep` |
| Interpreter steps of one comptime evaluation | `fuel`, 100 million | `Outcome::OutOfFuel`, reported with the limit |

Each number is a constant beside the code it limits, with this reason: large enough that written
code does not reach it, small enough that the failure is an error message and not a hang or a
stack overflow. `hype interpret` runs a program with `fuel` at `u64::MAX`, as a program may run as
long as it likes, and with no bound on its calls but the bytes, about what the executable's
stack holds.

## Tests

- **Unit tests compare values**: a token list, an error enum, a `Mir` built by hand, the exact
  bytes of an instruction, of an ELF header or of a Mach-O command.
- **A corpus is a folder of `.hype` files with the expected output beside each**, and one test
  per folder runs them all and lists every mismatch. `HYPE_BLESS=1` rewrites the expectations,
  to be read in the diff. As rustc's UI tests and rust-analyzer's parser tests (research: Tests).
  `hype_corpus` holds the walk, the comparison and the rewrite, and `tests/AGENTS.md` says what
  each folder holds.
- **Each `run/` case runs on the interpreter and as an executable**, and both must give the
  expected output: two implementations checking each other. Every host builds each case for
  each target and holds the build to be silent and a file of the target's format; a host that
  is a target runs it, which in CI are the arm64 Linux lane and the macOS one.
- **The parser is total**: a test feeds it a fixed pseudo-random sequence of mutated corpus files
  and requires a tree and no panic. The checker takes the same sequence over its own corpus, and
  must check every mutant that parses and run each that has nothing wrong.

## Decisions for batches 6 to 16

What the later batches stand on, beside Language above. A table private to one pass is designed
with its item.

### Native code

- **The first backend keeps every local in a stack slot.** A statement loads its operands into
  scratch registers, computes, and stores the result. There is no SSA form and no register
  allocator: those are the optimizing backend's proposal. One pass over `Mir`, as Ghuloum's
  compiler generates code (research: Backends), checked against the interpreter case by case. Cost: slow code, several times a register allocator's.
- **One calling convention, AAPCS64's for scalars**: integers and pointers in `x0` to `x7`,
  floats in `v0` to `v7`, the result in `x0` or `v0`, a two-word pointer in two registers. Any
  other aggregate travels as a pointer to a copy the caller owns and returns through a pointer
  in `x8` (research: Native code). An `extern fn` takes and returns scalars and raw pointers
  alone, where this is C's convention. Refused: AAPCS64's rules for small aggregates, before a
  struct's layout is promised to C.
- **The executable is a static `ET_EXEC`**: no interpreter and no relocation at load; three
  segments, code, read-only data and data, none both writable and executable, each at a 64 KiB
  boundary, as an aarch64 kernel runs pages of 4, 16 or 64 KiB (research: Native code); a stack
  that is not executable; section headers and a symbol table, so a disassembler reads it. Cost:
  no address randomization, which a position-independent executable brings with its own
  proposal.
- **The macOS executable holds what its loader needs and no more**: the segments, the chained
  fixups that bind its imports, the symbols, the loader and `libSystem` by name, where it
  starts, a UUID and the signature. It is position-independent, as every address in the code
  is a distance, and declares macOS 12.0, the first whose loader reads chained fixups, as its
  least system and as its SDK. Refused: the newest SDK version declared, as Go does, a number
  to raise with each system for behaviors no program here asks of the library yet; the lazy
  binding and the opcodes of older systems, a second way to bind (research: Platforms).
- **A runtime check branches to code after the function's last block**, a few instructions a
  check, which hands the panic routine the line to print, resolved to `path:line:col` at compile
  time and stored once as read-only data, and never returns. The entry point, that routine and
  the test hooks are written through the backend's own assembler.
- **A frame larger than a page touches every page as it grows**, so none steps over the guard
  below the stack. A stack overflow ends the program by the kernel's
  signal; the interpreter ends a run at the 8 MiB of its frames, and comptime at 10 000 calls.
- **`hype build` takes `--target <arch>-<os>`**, `aarch64-linux`, as Zig names a target. It is
  the host where the host is a target and required elsewhere, and `hype run` builds for the host
  alone. The executable goes to `build/<target>/<package>` in the package folder unless
  `--output` names a path.

### Ownership

- **A body's moves, then its drops, then its borrows are checked before the body is `Done`.**
  Lowering writes a drop for every local where its scope ends. One forward dataflow over move
  paths then reports a use after a move and a value left unclosed, and decides each drop: it
  runs, it does not, or it runs behind a flag the moves clear, as rustc elaborates drops
  (research: Ownership). The borrow checker reads the `Mir` as lowered, before its drops are
  decided, as rustc checks borrows before it elaborates drops (research: Ownership), and a body
  with an error in any of the three is `Failed`: comptime, the interpreter and the backend run no body
  with anything wrong, as rustc borrow-checks a body before its interpreter may load it
  (research: Ownership). Refused: a crate of its own that the driver runs after
  `Program::check`, where comptime runs a body before its borrows are checked, a dangling
  reference in safe code is the interpreter's to catch, and a second list of errors is merged
  into the one order; that crate called back through a function the driver hands in, dynamic
  dispatch as the architecture; no move on one branch alone, as Austral, which needs no flag,
  where `DESIGN.md` says ownership works as in Rust. Cost: `hype_sema` holds the regions
  and the loans too.
- **Borrows are checked as RFC 2094 does**: a region is a set of points of one `Mir`, a
  reference that is live at a point puts the point in its region, an assignment or a call
  relates regions, and an access that conflicts with a loan whose region holds the point is an
  error. A `&mut` lent to a call, a method's receiver or a `&mut` name passed on, is borrowed
  in two phases, so `v.push(v.len())` is allowed (research: Ownership). Refused: Polonius,
  more precise and more to build than "as in Rust" asks.
- **A signature's regions are `DESIGN.md`'s rules, computed once** into
  `Signature::result_from`. A struct is a view when it holds a `&` reference, no `&mut`, and
  nothing in it is destroyed, its fields' types counted with it; the result of any other
  struct's method depends on `self`, and so does that of a trait's.
- **Read from `DESIGN.md`'s examples, not asked**: a field is reached through a reference and a
  method call borrows or takes its receiver by what the method declares, as `q.hp -= 10`,
  `v.push(4)` and `defer f.close()` are written; `*r` reads and writes through a reference, as
  in Rust; a temporary and a returned value need no `.move()`; a reference result of a function
  with no reference parameter refers to the program's constant data, as
  `fn pick_name() -> &Str` returns a literal.

### Types

- **An enum is a tag and its largest payload**: the tag an unsigned integer of 8, 16 or 32
  bits, the least that numbers the variants, then every payload at one offset. Refused for now:
  a tag hidden in a value the payload cannot take, which changes no program's meaning and comes
  with the optimizing work.
- **`match` is checked by Maranget's usefulness algorithm**, which names a missing case by an
  example of it and finds an arm nothing reaches; rustc's check is drawn from it (research:
  Semantics).
- **A trait is solved by a search over the impls**: each header is unified with the type and
  its bounds are solved in turn, to the instantiation depth. No impl overlaps another, and none
  is written outside the module of its trait, of its type or of a type the trait is given,
  under Language, as Rust's coherence at a module's width, so the search finds one or none. `DESIGN.md` leaves specialization out, which is what makes this enough.
- **A closure is a struct of its captures and one function, and a `fn(…)` type is reached
  through two words**, the captures and a table, as a `dyn` reference is; `&fn`, `&mut fn`, `fn`
  by value and `Box[fn]` differ in who owns the captures. The table holds the code and what ends
  the captures, their destructor, size and alignment: a `fn` by value that is never called and a
  `Box[fn]` that is freed need them, and one layout lets a `Box[fn]` be lent as a `&fn`. As
  Rust's table of a `dyn Fn`. Refused: the code's address alone as the second word, which
  cannot destroy captures it owns; a copy of the callee for each closure, as Rust's generics
  over `Fn`, which `DESIGN.md`'s closure types do not ask for. Cost: an indirect call, the
  optimizing backend's to remove.
- **A struct is copied only from batch 10**, where `@derive(Copy)` is the empty impl of a trait
  the library declares. Before it, the types `DESIGN.md` lists copy and a struct moves.

### Effects

- **An effect is a hidden parameter: the implementation's type under `impl`, two words under
  `dyn`.** A function that `uses impl E` is an instance for each implementation that reaches
  it: the implementation's type stands in `Instance`'s `args` after the type arguments, the
  parameter is a reference to it, and one of a type with no fields, as every `@default` one,
  is no parameter. A function that `uses dyn E` receives the implementation and its
  operations as a `&mut dyn` reference. Either calls the other: an implementation is lent as
  a pair, and a pair is one more type to be an instance for. Parameters stand in the order
  of the sorted effect list, and `Mir` shows them. `with` passes its value to its block; the
  entry point passes `main` the `@default` ones. No stack of handlers and no global, as
  Effekt's capability passing (research: Semantics). Language has what `impl` and `dyn` mean
  and what was refused.
- **A closure holds what was passed for the effects its type does not write**, beside its captures,
  so it cannot outlive the implementation, as a capture by `&` cannot outlive what it borrows.
  An effect its type writes is a hidden parameter of its function.
- **What is passed for an effect is a capability: copied freely, held as long as a `&` would be, and never a loan of
  the implementation.** A closure and the function it is passed to may then use one effect, as
  `timed("load", || print("done"))` does where `timed` uses `Out` too. Two rules, under
  Language, keep the `&mut Self` of a running operation the only one in use: its result holds
  no reference into the implementation, so `Signature::result_from` of an operation never
  names `self`, and what is passed to an operation of `E` as a `fn` does not use `E`. An
  implementation declares no effect, so nothing else inside an operation reaches a pair.
  Refused: the pairs checked as the `&mut dyn` parameters they are laid out as, sound with no
  rule and an error wherever a closure and its callee use one effect, `DESIGN.md`'s own
  wrapper among them; the pairs unchecked with no rule, where
  `let x = Store.first()  f()  print(x)` reads freed memory once `f` is `|| Store.clear()`;
  operations over `&Self` with the state behind `unsafe`, where every fake needs
  `unsafe = true`. Effekt and Koka have no `&mut` and so no answer to copy: the argument is
  this document's own. Cost: an operation returns what it owns or fills a buffer of the
  caller's, never a view of its implementation's state.

### The library

- **The standard library's source is `library/std` in this repository**, an ordinary package
  the tests name by path, as Zig and Rust keep theirs beside the compiler: the items a compiler
  knows change with it. It moves out when packages are fetched.
- **`Heap` allocates through two intrinsics, `heap_alloc` and `heap_free`.** The interpreter
  answers each with an `Allocation` of its own, so a use after a free, a second free and a read
  past an end are `Outcome::Undefined`, as Miri keeps one allocation a `malloc` (research:
  Pipeline). The backend calls the library's allocator, an `@lang` function over `mmap` that
  takes its state as a parameter, and hands it the one zeroed block the runtime reserves: the
  only static a program has, which no Hype code can name. The allocator is tested in the
  interpreter as ordinary code, on a state the test owns. Refused: an allocator written through
  the assembler; an `mmap` for each allocation, a page and a system call apiece.
- **`hype interpret` runs the program as `aarch64-linux` would, and the driver answers its
  system calls** on any host, from a table of the ones the library makes, `write`, `read`,
  `openat`, `close`, `clock_gettime` and `exit`, with the host's own files and clock, as Miri
  answers a target's calls (research: Pipeline). A call outside the table ends the run with an
  error that names it.

## Out of scope

Each waits for its own proposal, after what it stands on: an optimizing backend (an SSA form, a
register allocator, inlining), a second architecture and Windows's executable format, an
external function on Linux and the dynamic linking it needs, one of a library other than the
system's on macOS, debug info, fetching packages, the formatter, `@test` and a
test runner, threads and `async`, a language server.

## Open questions

None is open. One that comes up while an item is carried out is listed in `DESIGN.md` under "Not
decided yet" and here by its batch, and is asked when its item starts.

# Part 2: Plan

Each batch leaves the gate green and ends at a command that does something new. From batch 5 on,
every feature lands in the interpreter and, from batch 6, in the backend in the same batch, with
`run/` cases that pass on both. Whoever lands an item deletes it.

The batches follow what each stands on, and three things come before their first use asks:

- **Where a local ends is written with moves, in batch 7a.** `defer`, `match`, `?`, `for` and a
  closure each add exits to a block, and each is lowered once, onto drops that are already
  there. The destructor trait alone waits for traits.
- **`@must_close` comes with patterns, and its mark with each thing that takes it**: a type
  parameter in 9a, a trait in 10b, `Option` and `Result` in 11. So the library's generic code
  is written under the rule, and none is gone over again to be marked.
- **Comptime values come with generics, in 9b**, where `comptime N: usize` first takes one and
  a body is first checked on demand; the target's `comptime if` in 13a stands on them.
  Reflection stays last: it stands on traits and on text.
- **A batch that held two things is two**, a letter each, so every commit ends at a command
  that does something new and the numbers other sections name stay.

## Batch 16: Reflection


## Changed

- **Batch 2, the lexer's tests.** The exact token list is tested for a line of each form of
  `DESIGN.md` and for every keyword and mark, not for every example: a list of several thousand
  tokens written by hand checks the writer. Every fenced example of `DESIGN.md` is lexed whole
  and must give no error and no `Invalid` token, and from batch 3 each is parsed whole too.

- **Batch 3, the tree's columns.** A node stores its first and its last token, not a main
  token that `Ast::span` walks from: the walk needs, for each of some sixty kinds, which child
  is first and which last, and has no answer for an `Error` node or one the parser recovered
  with a child missing. Eight bytes a node buy a span in constant time. A node's fields are
  words in one buffer with a start a node, not two words inline and the rest elsewhere: one
  layout for every kind, which a macro writes from the declaration of `Node`.
- **Batch 3, `Program::add_package` takes the manifest alone**, and `Package` holds no name and
  no manifest file yet: nothing reads either until a `use` path starts at a dependency's name,
  and a field no code reads fails the gate.
- **Batch 3, `Session::report` appends to a text the caller prints**, so the driver writes to
  the terminal once and a test reads what a run prints. `Command` gains `Help`.

- **Batch 4, what waits for its first reader.** `Lazy` has no `Running`, as no demand re-enters
  one yet; `Def` no `parent`, as nothing nests under a definition; `Hir` no `nodes` and no
  `pats`, as nothing reads where an expression was written once its body is checked;
  `TyKind::Adt` no `args` and `Signature` only `params` and `ret`, as nothing is generic or has
  effects. Each comes with the batch whose code reads it: a field no code reads fails the gate.
  For the same reason the crate publishes `Program`, the ids a driver holds and `Reported`
  alone, and a type goes public with the first crate that names it.
- **Batch 4, `Program::diagnostics` stands where `Program::errors` did.** A syntax error and a
  checker's error at one place need one order, which the owner of both gives; the driver only
  prints. `SemaError` and what it names stay inside the crate, and a test reads what prints.
- **Batch 4, a struct's fields are a run of one table**, `fields: Vec<Field>` with a range a
  struct and `field_indices: IndexMap<(DefId, Symbol), u32>`, not an interned list: a field holds
  where it is declared, for a note, and the walk for a struct that holds itself rewrites a
  field's type, neither of which an interned list allows.
- **Batch 4, a float literal is a `Value`**, `Float { ty, bits }`: the bits, so equal values are
  one id as an integer's are.
- **Batch 4, the `check/` corpus holds `.hir` for a package with no error**, not an empty
  `.err`: what the checker concluded of each expression is read in the diff, not only that it
  said nothing. The tests the item names for literals are cases of it, `literals`,
  `err_literals` and `err_names`, and `Value`'s unit tests hold the exact ends of the widths 1,
  7, 8 and 64.
- **Batch 4, `Fixture` and `Mutator` are `hype_corpus`'s.** A case of the checker is a
  package of several files, and the checker takes the mutations that were the parser's own
  test helper.

- **Batch 5, what waits for its first reader.** A body is named by its `DefId`, in
  `Program::mirs`, `Program::entry` and `Terminator::Call`, until batch 9 makes instances:
  `Instance`, `BodyKey`, `Lazy<Mir>`, `Program::bodies` and `Program::mir` come with it. `Mir`
  has no `StorageLive`, `StorageDead`, `Drop`, `Panic` or `Unreachable`, and a place only
  `Field`; `Allocation` no `pointers`, `align` or `mutability`, and `Pointer` an allocation and
  an offset with no `Origin`; `Outcome` no `Needs`, `Machine` no `memory`. Each comes with the
  batch whose code reads it.
- **Batch 5, a `Layout` is a size and an alignment.** A field's offset is a column of `Field`,
  where the walk over the structs writes it, and not a list the layout names; nothing reads a
  `Shape` before the backend passes a value in registers.
- **Batch 5, the `Hir` is written as it is checked**, by `Program::check_with_hir`, where
  `Program::dump_hir` read it afterwards: a body's `Hir` is dropped when its `Mir` is built.
  Only a body with nothing wrong is written, and lowered.
- **Batch 5, the exact `Mir` is a corpus**, `tests/mir/` with `.mir` beside each case, not
  values built by hand: a body of twenty statements is read in the diff.
- **Batch 5, the driver names what its run prints to**: `Session::interpret` takes the stream
  and a text for what the compiler says, so a line is printed as the program prints it. A
  package without a `fn main` is `None` of `Session::entry`, and no `NoMain`.
- **Batch 5, a read of bytes never set is tested in `Memory`**: no checked program reaches one
  before `unsafe` code can.

- **Batch 6, a check has its own code after the function**, where the plan had one panic tail a
  function: each check's place is a different line, so a shared tail would need the line passed
  in a register at every branch, an instruction more on the path that does not panic.
- **Batch 6, `Datum` holds a `DatumKind`**, `ReadOnly` or `Writable`, where the plan had a
  `Mutability`: the name `hype_sema` uses for a binding. `Object` holds the functions' names
  for the symbol table and no `entry`: the first function added is where the program starts.
- **Batch 6, the driver's errors.** `RunError` is `NotStarted` and `Ended`, where the plan had
  `ForeignTarget` and `Io`: `hype run` names no target, so a machine that is none is
  `BuildError::NoTarget`, and a program a signal ended has no status to pass on. `BuildError`
  gains `NoPackageName` and `Output`, `UsageError` the four ways an option is wrong. `host` is a
  folder with a file a system, as it also writes the executable with the mark a system wants.
- **Batch 6, `tests/run` holds what both engines run**, and the cases one alone meets moved:
  `tests/interpret` the interpreter's depth bound and its answers to an unknown `extern fn`,
  `tests/build` the programs that are no executable.
- **After batch 6, aarch64 macOS is a target**, where the plan left every format but ELF to a
  later proposal: `macho.rs` and a SHA-256 in the linker, imports in `Object`, and the runtime
  split into what it does and a file a system for what it asks. The runtime keeps the bytes
  still to write in `x19` and `x20` on both systems, as a call of the library keeps no other.
- **Batch 6, what waits for its first reader.** `Arguments` passes a struct as the address of a
  copy whatever its size: the two-word pointer in two registers comes with batch 7's `&[T]` and
  `&Str`. `Object` has no datum a program writes to until a `mut` global or a `static` exists;
  the linker lays one out and a test holds it.
- **Batch 7a, an `impl` block is a row of `Program::impls`**, where the plan had a `Def` of
  `DefKind::Impl` and a `parent` on each `Def`: a block has no name to stand under in its
  module, and its functions are found by its type and their name, in `Program::methods`. A
  function names its block in `Def::impl_block`; a variant's enum and a closure's function,
  which `parent` was to name too, are decided with them.
- **Batch 7a, a function of a type is written `main.Player.new`** in a `.hir`, a `.mir`, an
  error and an executable's symbols, the type's name where a module's would be: no module has
  an item and a module of one name, so the path names one thing. The editors' grammars tell
  the two apart by the capital, as the language's own queries tell a type from a name.
- **Batch 7a, what is moved is written in the `Hir`**, an `Expr::Move` of its place: for
  `.move()`, and for a place that is returned, dropped or taken by a method as its `self`,
  which need none. The check for a use after a move runs over the `Mir` of a body with no
  other error, and a body it refuses has no `Mir`. A move's uses are reported once, at the
  first, as rustc reports them.
- **Batch 7a, lowering notes where each place the body names is read**, `Lowered::reads`, so
  an error stands under the place and not under its statement. A part of a place is assigned
  by one statement of its own, from a local the value is made in first: what is wrong with
  writing the part is reported at the assignment. Cost: one more local and one more copy for
  `a.x = f()`, until a pass removes them. A place that is read and discarded is read into a
  local too, so `a.hp.drop()` after `a` is moved is an error.
- **Batch 7a, an assignment ends what its place holds**, by a `Drop` before the write, which
  the item on where a local ends did not name: `DESIGN.md` has ownership work as in Rust,
  where an assignment runs the destructor of its left side if that holds a value
  ([reference: destructors](https://doc.rust-lang.org/reference/destructors.html)).
  The new value is made in a local of its own first, unless it is read where it stands from
  another local. Cost: one more local and one more copy for `a = f()`, until a pass removes
  them.
- **Batch 7a, a temporary of a condition ends before the branch runs**: of an `if`'s and a
  `while`'s condition and of each operand of `&&` and `||`, as Rust ends one
  ([reference: temporary scopes](https://doc.rust-lang.org/reference/destructors.html#temporary-scopes)),
  where `DESIGN.md` names the statement's end alone. A `while`'s cannot live to its
  statement's end, and the narrower rule widens without breaking a program.
- **Batch 7a, every struct has a drop, and a parameter its own where the function returns**,
  after the locals and the last parameter first, as Rust: until the destructor trait and
  `@must_close` say which types need one, `Program::needs_drop` is true of a struct and of
  nothing else. A drop that does not run leaves no block: elaboration joins its block to the
  next, where rustc leaves a `goto` to a later pass, as every struct moved out of a temporary
  would cost one. The dataflow holds two sets, the places that may hold a value and those
  that may hold none, as rustc's two analyses: a drop is decided from both.
- **Batch 7a, the interpreter unsets a local's bytes where its storage ends**, as rustc's
  ends the local's allocation, and begins its next life: a read of the local past there is
  `Undefined::Unset`, and one through a reference made before `Undefined::Dead`. A storage
  statement costs a step of fuel, as any statement.
- **Batch 7a, a `Pointer` is an allocation, its life and an offset**, with no `Origin`: an
  allocation's slot holds one local after another, so a number no other life of the run had
  tells a reference to the local that ended from one to the local that holds the slot now, as
  Miri's allocation ids tell them. Each pointer written to an allocation stands in a list
  beside its bytes, which hold its offset, and a copy carries the ones wholly inside it, as
  rustc's interpreter keeps provenance; `Allocation` has no `align` and no `mutability` yet.
- **Batch 7a, a string literal is `Value::Str`**, its text in the interner of names, where the
  plan's values had no text. Before its first call the machine holds each literal's text in
  an allocation of its own below every call's, set and outside the 8 MiB the calls take, as an
  executable holds it as data: `Program::globals` and `Origin::Global` wait for comptime. An
  external call's `&Str` is read into the machine as the run stops, `ExternArg::Text`, which
  `Machine::text` gives, where the plan had the caller read `Machine::memory`.
- **Batch 7a, a `&Str` is `Repr::Pair`**, two scalars of a word each, its address and its
  length, as rustc's `ScalarPair`: copied as any value, and passed and returned in two
  registers. Where one integer register is left, the pair takes two slots of the stack and no
  integer after it takes a register, as AAPCS64 passes a composite of two words.
- **Batch 7a, `Str` is a type behind a reference alone**: written anywhere else, and read
  through a `&Str` as `*s`, it is `SemaError::Unsupported`, as where a place of `Str` keeps its
  length is not decided. `impl Str` is reported so too, where `impl i32` and `impl &Player`
  are `ImplBuiltin`.
- **Batch 7a, `.move()` and `.drop()` of a place behind a reference are an error whatever its
  type**, `EndBehindReference`, as both end the place and `DESIGN.md` has the place unavailable
  afterwards; a copyable place reached through no reference is ended, an `Expr::Move` at the
  place's node.
- **Batch 7a, a call's result goes to its place as the caller has it when the call returns**,
  in the interpreter, and in the backend for a scalar or a pair; a struct's address is taken
  before the call, in `x8`. The two differ only where the call changes what the place's
  references lead to, which batch 7b's borrows refuse.
- **Batch 7a, an offset past what an instruction reaches is added through `x11`**: a field
  deep in a struct reached through a reference is inside a value, whose size is bounded, but
  not inside the frame's 16 MiB.
- **Batch 7b, a borrow error is a variant of `SemaError`**, `LentConflict`, `EndedWhileLent`,
  `OutlivesOwner` and `ResultSource`, where the plan had `SemaError::Borrow(BorrowError)`, as
  `UseAfterMove` stands among the others. A move of a place that is lent is a `LentConflict`
  whose access is a move, where the plan had `MovedWhileBorrowed`: the two differ in their
  verb alone.
- **Batch 7b, borrows are checked on the `Mir` as lowered**, before elaboration decides its
  drops, where the plan had the finished `Mir`: the lowering's reads name each place an error
  points at, and a drop uses nothing while no type has a destructor, so elaboration changes
  nothing a borrow reads. As rustc checks borrows before it elaborates drops.
- **Batch 7b, a type has a region a reference and a struct's one**, the plan's "at most one
  region" read as a struct's: `&Parser` has the borrow's and the struct's, which
  `ResultSource::Borrow` and `ResultSource::Inner` tell apart, as `DESIGN.md`'s
  `fn next(self: &mut Parser) -> &Str` depends on the second. A struct's region is invariant
  where it holds a `&mut` to what has a region, and covariant otherwise; `Program::struct_regions`
  holds each struct's, found once every struct's fields are read. `Signature::result_from` is a
  run of `Program::result_sources`.
- **Batch 7b, a function's result depends on its `&` and `&mut` parameters alone**, as
  `DESIGN.md` words the rule: a struct of references taken by value is none, so
  `fn unowned(p: Parser) -> &Str { p.input }` is `ResultSource`. A method that takes a view, or
  a struct that holds a `&mut`, by value depends on what it refers to. The narrower rule widens
  without breaking a program.
- **Batch 7b, a `&mut` name passed to a call is lent in two phases**, as a method's receiver
  is, as rustc lends both; a `&mut v` written in the call is not, as in Rust, so
  `Buf.push(&mut v, v.len())` is an error where `v.push(v.len())` is not. `Expr::Ref` and
  `Rvalue::Ref` hold a `Borrow`, `Shared`, `Mutable` or `TwoPhase`, where they held a
  `Mutability`; a dump prints a two-phase as `&mut`, as rustc's does.
- **Batch 7b, a reference to a literal is a reference to a temporary**: `let five = &5` is an
  error, as `let r = &make()` is, where Rust promotes a constant expression to static data
  ([reference: constant promotion](https://doc.rust-lang.org/reference/destructors.html#constant-promotion)).
  `DESIGN.md` names no promotion, and the narrower rule widens without breaking a program.
- **Batch 7b, no program reaches `Undefined::Dead` through a reference**: the interpreter's
  test of four programs that read past a target's end is the borrow corpus's four errors, and
  `Memory`'s test keeps the interpreter's check until unsafe code reaches it again.
- **Batch 6b, the parser reads what `DESIGN.md`'s examples now hold**, ahead of the batches
  that check it, as every fenced example is parsed whole: `${expr}` and `\$`, batch 15's
  item; `uses impl E` and `uses dyn E`, batch 14's; `async fn`, `await` and an `async`
  closure, which no batch holds. The checker reports each as `SemaError::Unsupported`.
- **Batch 6b, a function's own `uses` goes on past every comma**, and the rule of `impl` or
  `dyn` after the comma is the function type's alone, as Decisions has it: so an external
  function lists its bare effects, `uses Out, Err`. An effect is a path, read as `use` reads
  one, so a `+ Send` after it is not the effect's.
- **Batch 6b, `await` takes everything to its right**, an assignment too, as a closure takes
  its body: `await total += size(url)` is one mark over the statement. `DESIGN.md` has it
  written first in the expression it covers; written after an operator it covers the rest of
  that expression, and whether that is an error is left to the proposal that checks `async`.
- **Batch 6b, the words before `fn` are read in any order and reported out of theirs**,
  `SyntaxErrorKind::WordOrder`, so `unsafe async fn` is one error that names the order and
  the function is still read.
- **Batch 6b, a `version` is checked and not kept**: the manifest holds it to a string of
  text alone, and nothing reads what it says until a package is fetched at a tag, which is
  `hype_package`'s and out of scope. A `name` is such a string too, so one with an escape or
  a substitution is no name.
- **Batch 6b, `dependencies` and `pins` are `SemaError::Unsupported` at the key, and the
  manifest is still one**: what else it states holds, and the program has the error, so it
  is not run. `pins` stays so after batch 10a, whose item reads `dependencies` alone.
- **Batch 6b, an executable is named by the manifest alone**, so `BuildError::NoPackageName`
  is gone: `.` and a root folder need no name of their own.
- **Batch 6b, a mark is a name**, `Node::Name`, as `DESIGN.md` has two traits alone follow a
  `+` there: a path after the `+` is the parser's error. An `unsafe impl` is reported whole,
  where an `impl` of a trait is reported at the trait.
- **Batch 6b, a bare `extern fn` is `SemaError::SafeExtern` at its `extern`**, and is still
  declared and checked as the external function it is, so one fix leaves no second error.

- **Batch 8, a variant's field is one projection**, `Projection::VariantField { variant, field }`,
  where the plan had `Projection::Variant(u32)` before a `Field`: a variant's field means
  something only with its variant, so a move path, a loan and a slot are reached in one step
  and no place stops at a variant. rustc's `Downcast` then `Field` is the pair refused.
- **Batch 8, a place taken apart ends by `Statement::Deinit`**, which leaves it with no value
  and runs nothing: what a pattern binds is moved out first, and a part matched by `_` or a
  literal ends where the arm begins, before its body, where Rust's would live to the end of the
  `match`. The rule is `DESIGN.md`'s; the statement tells the move dataflow the whole is gone,
  so a later use is an error named at the scrutinee.
- **Batch 8, a must-close value the body owns is moved into a pattern that takes it apart with
  no `.move()`**: `let File(fd) = self` is `DESIGN.md`'s form, and every other value that a
  pattern takes a part of that is not copied is given with `.move()`, `MoveInPattern` without.
- **Batch 8, a string or `char` literal pattern and a pattern through a reference are
  `SemaError::Unsupported`**: no `char` type exists yet and a `Str` has no value of its own,
  and `match *shape` reads the place a reference refers to.
- **Batch 8, an enum with no variants is `SemaError::Unsupported`**: a type with no value,
  which `DESIGN.md` does not name, waits for a decision on what `match` of one gives.
- **Batch 8, a missing case is named by a pattern that the arms miss**, `Shape.Rect(w: _, h: _)`;
  of a number, the least from 0 up, then from -1 down, that no arm names.
- **Batch 8, `match` is lowered one case after another**, each test a `Switch` and a case that
  fails going to the next, where rustc builds a decision tree that tests each place once. Cost:
  a discriminant is read again for each arm that tests it, until the optimizing work.
- **Batch 8, a value that is must-close and used as a statement is `NotClosed`**, not
  `UnusedResult`, whose `.drop()` would be refused. `NotClosed` stands at the `}` where a block
  falls off its end, and at the jump where one leaves it.
- **Batch 8, `Program::struct_regions` is `Program::adt_regions`**, an enum's region found from
  the fields of all its variants as a struct's from its own.
- **Batch 9a, an instance's `Mir` is its own**: `Program::check` copies a generic body and puts
  the arguments in once, so `Program::mir(InstanceId)` gives a `&Mir` of concrete types, and
  there is no `InstanceMir`, `BodyKey` or `Lazy<Mir>` until reflection asks for a body checked
  per instance. A consumer that substitutes on every read is a place to forget it.
- **Batch 9a, an `impl` block's type is its struct or enum with the block's parameters, in their
  order**: `impl[T, A] Vec[T, A]`; any other, as `impl[T] Wrapper[Vec[T]]`, is `Unsupported`.
  A method's parameters are the block's, then its own, and its instance's arguments the
  receiver's type's, then its own: nothing is solved to find them, until a trait's `impl`
  asks for it.
- **Batch 9a, `Array[T, N]` is a type of the compiler, `TyKind::Array { elem, len }`**, beside
  `TyKind::Slice`, not an `Adt` of a definition: no struct declares its fields, its layout is
  its values one after another, and `Builtin::Array` names it as `Str` is named. The library
  gives it methods by an `@lang` `impl` in 10a, as it gives `i32` its own; until then a slice
  has no `len()`. As rustc's `ty::Array` and Zig's `[N]T`.
- **Batch 9b, a comptime value checks what it runs before it runs, and the machine never asks
  for a `Mir`**: `Outcome::Needs` is not built. Before a value runs, every function its body
  reaches is checked where it is not yet and every instance it reaches made, the walk
  `check` ends with too, so the run stops only where the program does. The texts a run
  holds are put in memory as it starts, which a body checked mid-run could not add to.
- **Batch 9b, a comptime value is not computed in a struct's or an enum's fields, in an
  `impl` block's type, or in a generic function**: each is `Unsupported`. The fields are read
  and held to each other by walks over every struct before any body is checked, and a body a
  comptime value runs may name any of them; the walks run on demand with traits. One of a
  generic function is computed once an instance, with reflection.
- **Batch 9b, a comptime result that refers to memory is `Unsupported`**: a number, a `bool`,
  `()` and a string literal's `&Str` are a `Value`, and a struct, a tuple, an enum or an array
  that holds no reference is bytes, which the executable holds as read-only data. A reference
  waits for data that refers to other data, a relocation the linker writes.
- **Batch 10a, a dependency is `(path: "…")` alone, and a package is its folder**: a `git`
  source is `Unsupported` at the entry, and two folders that declare one name are two packages,
  each loaded once by where it is on disk. Telling packages apart by their names, and an error
  for one name with two contents, come with fetching, which no batch holds yet.
- **Batch 10a, `LangItem` holds `Option` and `Result` alone**: each other item joins with the
  batch that first reads it, `Copy` and `Add` with traits in 10b, as a crate gets its code with
  its first use: a slot nothing reads is code the gate holds to nothing.
- **Batch 10a, an `@lang` block is for a number, `bool` or `Array[T, N]`**, the last with its
  parameters `T` and `comptime N: usize` in this order, as a struct's block. A reference, a
  slice and `Str` wait for `@intrinsic` in 13a, which reads a slice's length, so a slice still
  has no `len()`. An array's function is called on a value alone: `Array[i32, 3].len(&a)` and
  `Self.len(a)` in a built-in type's block are `Unsupported`, where `i32.abs(n)` is not.
- **Batch 10a, `@lang(option)`'s shape is its parameters and its variants**, each variant's one
  field of its parameter; the field's name is the library's, which no program writes.
- **Batch 10b, traits land without what waits on other items**: `std.cmp.Eq` has no default
  `eq`, which `DESIGN.md` writes with reflection, in 16; a trait's
  parameter takes no default, so `ops` is `Add[Rhs]` with no `= Self` until operators need it.
  A bound on a struct's or an enum's parameter is `Unsupported`: holding every use of the type
  to it is well-formedness, which no item asks for yet. An associated type is found where its
  arguments are concrete, or the impl's own `Self.Output`; one of an impl over parameters stays
  `T.Output` in a generic body, as no bound there names the impl. Method lookup takes the type
  through every reference, so a trait implemented for `&S` alone is not found by a call on a
  value: its operator reaches it.
- **Batch 11, `Option`'s and `Result`'s parameters are marked, their methods in two blocks**,
  as planned, but a method of the unmarked block, `unwrap_or` on an `Option[File]`, is
  refused at the call, as Batch 9a decided, where the item said not found; `std` has no
  `unwrap` until `panic` in 13a, so the corpus case writes its own; `else` and `if let` on a
  `Result` whose error is must-close are tested with those forms, in the next item.
- **Batch 11, `for` counts through a range of integers and an array or a slice it is lent
  itself**, a `while` in `Hir`, and goes through `Iterator` and `IntoIterator` for every other
  type, a `loop` and a `match`: `std` cannot implement `Iterator` for `Range[T]` of 130
  integer types, which share no trait, nor for a lent slice before an iterator can hold one
  through its associated type, the cost the views decision names. As a number's operators stay
  the compiler's.
- **Batch 12, `dyn Trait` is `TyKind::Dyn(DynTy)`, the trait and its arguments after `Self`**,
  not a `TraitRef`, whose `Self` a `dyn` would have to name itself. What the check does not
  take yet is `Unsupported`: a `dyn` held by value, `+ Send` and `+ Sync`, one taken as a
  `dyn` of a trait it builds on, and one whose arguments hold a reference, whose regions it
  would hide. A trait a table cannot hold is refused where a `dyn` of it is made or called
  through, not where the type is written: a type is read while signatures are, and the
  trait's functions may not be read yet.
- **Batch 13a, a pointer's generic arguments are not written on a method call**:
  `p.cast[u8]()` is `Unsupported`, as every method's written arguments are, so `cast`'s `U`
  is inferred from where its result is taken. A pointer passed to an external function in the
  interpreter is `ExternArg::Pointer`, which no function it answers takes.
- **Batch 13a, the target lands before `...`**, whose test calls `open` on macOS, an import
  the target item makes. Its cases are `tests/target/`, a part of the `.out` a target, where a
  `run/` case has one `.out` for every target and a system's name differs; the imports of a
  macOS executable are `hype_codegen`'s test, as a build's transcript shows none.
  `NoSyscall` waits for `syscall`, in 13b's first item.
- **Batch 13a, `...` runs no `open` yet**: on Linux `open` is a `syscall`, 13b's first item,
  and the interpreter answers no function of a system's library, so the case that creates a
  file with a mode lands with 13b's `platform/` files. The exact code of the call on macOS is
  `hype_codegen`'s test, with its third argument on the stack.
- **Batch 13a, `@layout(c)` is refused a `String` field later**: the library has no `String`
  yet, so the case refuses a struct not so marked, an array of them, a reference and a type
  parameter beside the enum and the tuple.
- **Batch 13a, a destructor that declares an effect is refused as every `uses` is**, the
  "does not check this yet" of batch 14's effects: a rule of its own lands with them. A
  closure held as a `fn` by value runs no destructor of its captures where it is called, as
  batch 12 lends it: its captures end where it is written, and the table's slot for them
  waits for `Box[fn]` in 13b.

- **Batch 13b, `main` takes `heap: Heap` already**, which batch 14 had with `main`'s
  effects: the heap is no effect, and the item's `run/` cases allocate on it. `Heap` has no
  byte, so neither engine passes anything.
- **Batch 13b, the pointer's `offset_from` and `address`, and `ptr.from_address`, land with
  the heap**: the allocator's test measures where its blocks lie with `offset_from`, and
  Linux's `mmap` returns its pages as a number. `from_address` is a function of the module,
  as no method's type arguments are written yet. A pointer made of a number cannot be copied
  in the interpreter, which holds such bytes to be no pointer.
- **Batch 13b, `heap_alloc` returns `Option[*mut u8]` and `out_of_memory()` panics**, so the
  library's `Heap.alloc` decides where it has none, and the panic is the language's, with its
  place, in both engines. A heap call that asks an alignment of no power of two, or above
  4096, is given `None` by the interpreter and by the pool alike.
- **Batch 13b, the interpreter answers no system call yet**: `syscall` stops the run as
  `ExternCall::Syscall`, which the driver reports as `NoSyscall` with its number, and a
  comptime value that makes one is an error. The table of calls lands with `Out` and `Fs` in
  batch 14. On macOS the backend refuses `syscall` with `CodegenError::NoSyscall`.
- **Batch 13b, the runtime's block is one zeroed state the library declares**, whose
  `is_started` is false until the first call: zero bytes are no `Pool`, as `Option`'s `None`
  is its second variant.

- **Batch 14, the list of arguments is built at the first `Env.args()`**, not before `main`: a
  program that asks for none pays nothing, and what is no UTF-8 is an error where it is read. The
  runtime keeps the count and the two addresses for every program, in the block `start_data` gives.
- **Batch 14, `?` on an `ArgsError` in `main` is tested with batch 15's `main` result**, which
  prints the line.
- **Batch 15, `Fmt`: `Writer.write` takes a `Fmt`, not any `T: Show`**: a function given a `T` may
  keep it in what `out` reaches, so the borrow check would hold every value to the writer; a `Fmt`
  is one type, whose body shows that it keeps nothing. As Rust's
  [`write_fmt`](https://doc.rust-lang.org/std/fmt/trait.Write.html#method.write_fmt).

## Decisions

Taken while the plan was carried out; each stays when its item is deleted.

- **Batch 9a, generic arguments an expression leaves out are inferred in the statement**: each
  is a type variable, `VarKind::Any`, bound where two types must be one, with an occurs check
  so no type holds itself, and a value parameter's a value variable bound the same way. One
  still free when its statement ends is `CannotInfer`, at the expression that names the item.
  Local and unidirectional, as Rust's inference stays inside a body; the statement is
  `DESIGN.md`'s scope for a literal's type too. Refused: a default taken in an expression,
  which `DESIGN.md` refuses, and inference across statements, which a reader must follow
  further.
- **Batch 9a, instances are collected from every function with no parameters, breadth first**,
  as rustc's monomorphization collector walks from its roots
  ([rustc dev guide: Monomorphization](https://rustc-dev-guide.rust-lang.org/backend/monomorph.html)).
  An instance made 128 deep inside others is `InstanceTooDeep`, with the calls that led to it,
  as rustc's `recursion_limit`, whose default is 128
  ([reference](https://doc.rust-lang.org/reference/attributes/limits.html#the-recursion_limit-attribute));
  the 2²⁰th instance is `TooManyInstances` at the call that makes it, as the depth bounds no
  number. Breadth first, each is reached as shallow as it can be, so the chain an error shows is
  the shortest.
- **Batch 9a, a call of a generic function makes the regions of each type parameter's
  arguments one region**: the generic body sees no region in a `T`, and may keep one value of
  `T` in another, as `v.push(x)` keeps `x` in `v`. Rust's `fn push<T>(v: &mut Vec<T>, x: T)`
  does the same where `T` is `&i64`: both arguments are of one type, one lifetime. So a
  reference parameter stored through another, which batch 7 refuses in a signature with
  references, is allowed through a `T`, and the caller holds it.
- **Batch 9a, a type with arguments has its field types and its layout by its `TyId`**:
  `Program::fill` finds them once for each type a body holds, the first time, and a struct's
  `Field` keeps its declared type alone; the offsets moved from `Field` to a run a type, since
  `Pair[u8, i64]` and `Pair[i64, i64]` lay one field out at two offsets.
- **Batch 9a, a type argument is held to its parameter's mark where it is stated**: where it
  is written, where a default stands for it, and at the end of the statement that infers it,
  at the item named. A struct or an enum with arguments is must-close where one it holds by
  value is, so `Kept[File]` is and `Ref[File]` of a `&T` field is not; a `T` marked
  `@must_close` is must-close in its generic body, held as a marked struct is, whole. A method
  of an `impl` block whose `T` is unmarked, on a type whose `T` is marked, refuses a
  must-close argument at the call: the block may drop it, as Swift 6 refuses a method of an
  extension without `~Copyable` on a noncopyable argument
  ([SE-0427](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0427-noncopyable-generics.md)).
  Refused: the rule checked on each instance, which `DESIGN.md` refuses.
- **Batch 9a, an enum's tag types are interned as the check starts**: `u8`, `u16` and `u32`,
  so a generic body that reads a tag finds its type, though no layout of the enum exists.
- **Batch 9a, an error names a struct or an enum without its arguments where the arguments are
  not what is wrong**: `FieldsOwner::Def` and `NoVariant { def }`, so a variant looked up on
  `Maybe` names `Maybe`, and not a type with a variable in it.
- **Batch 9a, an index is checked by a block's end, `Terminator::Assert`, on `Rvalue::Len`**,
  and the place it reaches, `Projection::Index` or `Projection::Range`, holds a local of its
  own that nothing writes after the check, as rustc's MIR checks
  ([`TerminatorKind::Assert`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/mir/enum.TerminatorKind.html#variant.Assert)).
  So the interpreter and the backend read a place that is inside, and each finds a panic at
  the `Assert` alone. A slice's length is the second word of its reference, read where the
  place goes through it. Refused: a check inside the projection, which every reader of a
  place would repeat.
- **Batch 9a, an index is checked where it is written, and again before an assignment whose
  value ran code, where it is of a slice**: `DESIGN.md` runs what is written first first, so
  `a[i] = f()` finds `i` before `f` runs, where Rust evaluates `f()` first
  ([reference: assignment expressions](https://doc.rust-lang.org/reference/expressions/operator-expr.html#assignment-expressions)).
  `f` may change which slice the place reaches, never an array's length, which its type holds.
- **Batch 9a, the panics are "index out of bounds" and "slice bounds out of range"**, Rust's
  words for the first and Go's for the second
  ([Go runtime: boundsError](https://go.dev/src/runtime/error.go)), so the two read apart.
- **Batch 9a, an array holds no must-close value**: `[handle]` and `Array[File, 2]` are
  `MustCloseArg` with `ArgOf::Element`, as nothing moves a value out of an array, by an index
  or a pattern, to close it. Refused: must-close arrays, which no program could end.
- **Batch 9a, a value of an array is never moved out of it**: `let b = boxes[0]` is
  `MoveOutOfIndex` and `.move()` on one `EndOfIndex`, as Rust refuses a move out of an index;
  a slice is reached through a reference alone, `SliceValue`. `[]` takes its values' type from
  the place, or is `EmptyArray`, and `&[1, 2]` takes it from the `&[T]` the place states.
- **Batch 9a, a local too large to lay out is `ValueTooLarge` at its function**: a struct too
  large is reported where it is declared, and an array is a type no item declares, so the
  first function that holds one names it, once a type.

- **The lexer reports what is wrong with a token, and still emits the token**: `Tokens::lex`
  appends to the caller's error list, so the parser's errors join the same one, and `5u8` or a
  string with an unknown escape stays one literal the parser reads on from. Refused: error
  tokens the parser turns into errors, which lose the place inside the token and the reason;
  literals validated when their value is read, which a tree with a syntax error never reaches.
- **A syntax error is its kind and its place**, `SyntaxError { kind, at }`: every case has a
  place, so it is a field of the error and not of each variant, as `std::io::Error` holds its
  `ErrorKind`.
- **A substitution's format is one token, `FmtSpec`**, from the `:` outside every bracket of the
  substitution to its `}`: `${price:.2}` is `price`, `:.2`. Inside brackets a colon is the
  expression's own, as in `${f(Point(x: 1))}`. The lexer counts the brackets a substitution
  opens, which it must to tell the `}` of a block from the one that closes the substitution.
  Refused: the format as ordinary tokens, where `.2` and `>4` have no meaning as an expression.
- **A quote inside a substitution closes the string**, and the parser reports the missing `}`.
  A string or a character literal still open at its line's end is cut there with one error, and
  a `Newline` follows whatever its last token, so the next line is a statement of its own.
- **A wrong number is one token.** A number takes every letter, digit and `_` after its digits,
  so `5u8` is an `Int` with an error and not an `Int` and a name. An exponent needs a digit:
  `1e` is `1` with a suffix that lacks its underscore.
- **An underscore in a number stands between two digits, or before the suffix**: `1__0`, `5_`
  and `0x_ff` are errors. Rust takes all three
  ([reference](https://doc.rust-lang.org/reference/tokens.html#number-literals)); the narrower
  form is the one that can widen later without breaking a program.
- **A float type cannot follow a `0b` or `0o` literal, and an integer type cannot follow a
  literal with a point or an exponent**; each is an error at the literal. `5_f32` is an integer
  form with a float type, which the checker reads as a float.
- **`\xNN` is two hex digits up to `7f`, and `\u{…}` one to six hex digits of a character**, as
  Rust's ([reference](https://doc.rust-lang.org/reference/tokens.html#character-and-string-literals)),
  without the underscores Rust allows inside `\u{…}`. A lone `}` in a string's text is an error:
  it is written `}}`.
- **A name is ASCII**: a letter or `_`, then letters, digits and `_`. `_` alone is its own
  token. A character outside ASCII starts no token, a byte order mark among them. The narrower
  rule, until identifiers in other scripts are asked for and their normalization is designed.
- **`self` and `Self` are names, not keywords.** `DESIGN.md` writes `self` as a parameter with
  its type, like any other, so the checker resolves both. `move` is a keyword, also after a
  dot, where the parser takes it as the operation's name.
- **The number types are declared in `hype_syntax`**, as `NumberType`, with the one function
  that reads a type's name: a literal's suffix and a type written in a signature spell the same
  names. `hype_sema`'s `TyKind` holds these types in place of the `IntTy` first declared
  there.
- **A carriage return is blank between tokens and ends a line inside a string**, so a file with
  `\r\n` line ends lexes as one with `\n`, and the `Newline` token is the `\n`.

- **A `Span`'s fields are private behind `Span::new`, which asserts `start <= end`**, so a span
  that ends before it starts cannot be built, as text-size's
  [`TextRange::new`](https://github.com/rust-analyzer/text-size/blob/master/src/range.rs) panics
  on `end < start`. Refused: the public fields first declared, a second way in that checks nothing.
- **A diagnostic marks the part of its span on the span's first line**, with one caret for an
  empty span and for one that starts in the line's end. Refused: a line of carets for each line
  of the span, which prints a whole function for an error about its body.
- **A tab prints as four spaces in the source line and under it**, as rustc's emitter replaces it
  ([`OUTPUT_REPLACEMENTS`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_errors/src/emitter.rs)),
  so the carets stay under their text in every terminal; the column in `path:line:col` still
  counts a tab as one character. Any other control character prints as U+FFFD, so a file's bytes
  cannot drive the terminal. Every other character is taken as one cell wide, as no table of
  widths exists yet: `.notes/ISSUES.md` holds what that misplaces.
- **An offset inside a character has the line and column of the character's start.** Refused: a
  panic, as `str` slicing gives: a span is data from a stage, and a report of an error is no
  place for a second one.
- **`hype_collections::index` is the one place a `u32` index, count or offset becomes a
  `usize` and back**: `to_usize` is lossless on every host the compiler runs on, and `from_usize`
  panics past 32 bits, which the bounds above rule out. Refused: `as` at each site, which states
  no reason; `usize::try_from` at each site, an error no host produces.
- **`hype_source` joins `[workspace.dependencies]` with its first user**, as cargo's
  `unused_workspace_dependencies` fails the gate on an entry no crate takes.

- **The parser's errors are deduplicated by token**: a second error at the token of the last
  one says nothing new and is dropped, and none is reported at a token the lexer already
  called no token. Past the nesting bound the parser reports once, stops reading and builds
  what it holds, so a file nested too deep gives one error and not one a bracket.
- **Recovery skips to the next line end, to a closing bracket whose opener was not skipped, or
  to a keyword that starts only a statement or an item**, a bracketed group skipped whole. A
  comma missing at a line's end in braces is reported there and taken as written, so the next
  field, variant or arm is read; a list in parentheses or brackets ends at a line's end, so a
  missing bracket does not take the lines below.
- **An `Error` node holds no child.** What was built before the parser gave up on an item stays
  in the tree's columns under no parent; a tree with no error has every node under its root.
- **Types, patterns and the heads of `if`, `while`, `for`, `match` and `with` are expressions
  read from the range operators down**, so each stops before `=`, `else` and the `{` of the
  body. A pattern is read from `|` down, and a closure's parameter type from `^` down, as the
  `|` closes the parameters.
- **A function type's effects go on past a comma where `impl` or `dyn` follows**, and end at
  any other: `f: fn() uses dyn Out, n: i32` is two parameters, and so is
  `Pair[fn() uses dyn Out, i32]` two types. `DESIGN.md` states the rule. Refused: effects in
  brackets, as `uses [Out, Net]`, a second form of the list a function's own signature
  writes without them.
- **`let` and `mut` at a file's top level are parsed as the statements they are**, and the
  checker reports them with `DESIGN.md`'s reason, where the parser could only say that an item
  was expected. An attribute or `pub` before `use`, `let` or `mut`, an attribute before a
  `comptime` binding and `pub` before `impl` are syntax errors.
- **The parser recurses to 256 levels, clang's default bracket depth**
  ([`LangOptions.def`](https://github.com/llvm/llvm-project/blob/main/clang/include/clang/Basic/LangOptions.def)),
  **and no tree stands taller under its root**, so every stage that walks a tree may recurse. A
  chain of operators, calls or fields nests the tree by its length with no recursion in the
  parser, so a node's height is counted as it is built: `a + a + …` with 254 operators in a
  function's block is `TooDeep`. A test runs every kind of nesting and chain at the bound and
  far past it on a 512 KiB stack. Refused: growing the stack on demand, as rustc's
  `ensure_sufficient_stack`, which takes unsafe code; chains left unbounded, which every later
  walk would have to follow without recursion. Cost: a generated sum of 254 terms is split.
- **The driver runs the compiler on a thread with an 8 MiB stack**, so the depth that fits is
  the same on every system, where a main thread has 8 MiB on Linux and macOS and 1 MiB on
  Windows. As rustc, which spawns its thread "to provide control over the stack size"
  ([`rustc_interface`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_interface/src/util.rs)).
- **`DESIGN.md`'s examples are parsed in the parser's tests**, each fenced block as items and
  statements mixed or as a manifest, `{ ... }` read as an empty body, and each must give no
  error. The three lines that showed several strings side by side are now calls of `print`.
- **A corpus expectation is `.ast` for a case that parses and `.err` for one that does not**,
  the errors as `hype` prints them and then the tree recovered, so recovery is read in the
  diff too. A mismatch names the first line that differs; an expectation no case gives is one.
- **`hype check` exits with 0, 1 where the package has an error or cannot be read, and 2 for a
  command line that is no command**, which prints the usage, as clap's and Python's argparse's
  parsers exit. Errors print file by file in the order read: the manifest, then each folder's
  files by name, then its folders. A file is named by its path from the folder `hype` runs in,
  with the system's separators.
- **A link under `src` is what it leads to**, a folder or a file, and folders nest to 32, which
  ends the walk where a link leads to a folder above itself. A file or folder whose name is
  not UTF-8 is `LoadError::NameNotUtf8`; any other name is a module's, and one no `use` can
  write, as `my-file.hype`, is an error of the program about its file, which is read all the
  same.
- **A manifest with any error is no manifest**: `Package::manifest` is `Err(Reported)`, every
  wrong line is reported, and a key that was wrong the first time is not set by it. Until
  batch 10 `dependencies` is a key no manifest has.
- **A program with a syntax error is not checked past its syntax.** A tree with a part missing
  is not what was written, and an error found in it may be the recovery's alone. As Go's
  compiler, which exits before its type checker where a file did not parse (research:
  Semantics). The parser's test holds what the checker then relies on: a tree with no error
  holds no `Error` node. Refused: checking the recovered trees, as rustc and rust-analyzer do,
  which an editor needs and a compiler run from a terminal does not. Cost: a round that has a
  syntax error shows no other.
- **One mistake, one error.** What does not fit has the error type from then on, which fits
  everywhere, as rustc's `ty::Error` behind `ErrorGuaranteed` (research: Pipeline): a `use` that
  fails still declares its name, a struct with a field in doubt has no fields, and a call of
  what is not declared still checks its arguments, each by itself.
- **What the compiler does not check yet is an error at the place**, "the compiler does not
  check this yet", once where the form is declared or used. Refused: accepting a form unchecked,
  which a later batch would turn into errors in code that was called correct.
- **A name the language declares is declared by nothing else**: the number types, `bool`,
  `Never`, `Str`, `Fmt`, `Type`, `Array`, `Option`, `Result`, `Some`, `None`, `Ok` and `Err`, for
  an item, a field, a parameter, a binding and a `use`, as the plan already had it for `i1` and
  `u2`, after Zig's primitives. So a file is read without asking what `bool` is in it. Batch 10
  lets the library's `@lang` item declare its own.
- **Operators take what Rust's take, less two**: `& | ^` take integers and no `bool`, as `&&`
  and `||` are there, and a shift's operands have one type like every other operator's, where
  Rust takes any integer on the right (research: Semantics). Both are the narrower rule, which
  widens without breaking a program. The operands of an operator have one type, and a
  comparison gives `bool`.
- **A `-` written before a number is the number's**, so `-128_i8` is in range and `-(128_i8)`
  is not, and `-0_u8` is zero. Rust reads it as an operator and excepts the most negative value
  in a lint (research: Semantics); with no lints the exception has no place to live.
- **A literal's type is settled when its statement ends**, and a block's value belongs to the
  statement the block is in. Number literals are the only types inferred: each without a suffix
  or a stated type is a variable of one body's union-find, and one still free at the end of its
  statement is the error. Its value is read then, against the type's range.
- **A value where none is taken is the unused-result error**: a statement, the value of a block
  whose own value is dropped, a function that returns `()`. An `if` without `else` is `()` and
  its block gives no value; `while` is `()`; `loop` is `Never` with no `break` in it and `()`
  with one. A block has the type of its last expression, and nothing tracks that a statement
  before it never returns. A `break` in the condition of a `while` leaves the loop around it.
- **An `extern fn` is declared only where the manifest has `unsafe = true`, and called only in
  an `unsafe` block**, as Rust's external functions (research: Semantics): its signature is
  taken on trust. A manifest that is wrong refuses nothing, as what it would state is not known.
  A function that is not `extern` has a body, and one that is has none.
- **A `use` names a module, or an item of a module**, by the whole path from `src/`, and
  declares its last name. A folder with no file of its name is no module.
- **A struct cannot hold itself by value**, as Rust's E0072 (research: Semantics). The walk that
  finds it keeps its own stack, as structs nest without a bound; the field that closes the
  circle is reported and has the error type.
- **The checker recurses over the tree, and a test holds its stack**: the deepest tree the
  parser builds of each form checks on a 512 KiB thread, a sixteenth of the driver's, where the
  measured need is under 192 KiB (research: Tests).
- **Two structs of one name print with their modules** in a mismatch, `a.Point` and `b.Point`:
  the one place two types read the same.
- **What is written first runs first**: an operator's operands, a call's arguments and a struct
  value's fields in the order written, and `a += b` reads `a` before `b` runs. As Java, whose
  left operand "appears to be fully evaluated before any part of the right-hand operand", a
  compound assignment's saved first (research: Semantics). Refused: Rust's compound assignment,
  which runs the right side first for primitive types and the left first for others, and which
  its own reference calls unusual. The lowering copies a place it has read to a local of its
  own only where a later operand can assign, so `a + b` reads both where they are.
- **An operation whose value is discarded still runs**: `(a + b).drop()` panics where `a + b`
  does.
- **`/` rounds toward zero, `%` has the sign of its left side, and the smallest number's
  remainder by `-1` is zero**, as Go's (research: Semantics): the remainder fits, so nothing
  overflowed. Its quotient does not fit and is a panic, as is a division by zero. Refused:
  Rust's panic on that remainder, an overflow of a division nobody wrote.
- **A shift panics on its count alone**: one below zero or not below the type's width, which
  Rust counts as the overflow of a shift (research: Semantics). `<<` drops the bits it moves
  out: a shift moves bits, and a program that wants them checked multiplies.
- **A float follows IEEE 754 and never panics.**
- **An integer is held extended to 64 bits, and stored in the low bytes of its 1, 2, 4 or 8**:
  a read extends it again, so a narrow type's operations are one register's.
- **A struct's fields lie in the order declared**, each at its alignment, the size padded to
  the struct's and under 2⁶³, as `std::alloc::Layout::extend` and `pad_to_align` lay out a C
  struct and bound it by `isize::MAX` (research: Pipeline). A larger struct is an error at its
  name, and one that holds it has no layout and no second error.
- **The interpreter's memory is a stack of allocations, one a local**, a pointer an allocation,
  its life and an offset, and a byte a flag for whether it is set, as rustc's interpreter
  (research: Pipeline): a read past a local or of padding is caught where it happens. The flags are a
  byte each and not a `BitSet`, so a run of them is filled, tested and copied as a slice. An
  allocation that ended keeps its buffers for the next call. The locals of all frames hold
  8 MiB, a thread's stack on Linux, and `Outcome::TooDeep` is past it.
- **`hype interpret` recurses as deep as those 8 MiB hold, and comptime 10 000 calls.**
  `Machine::new` takes the bound on calls as it takes fuel, and each call is charged 16 bytes
  beside its locals, what an aarch64 frame saves at least, so a function with no locals ends
  too, near 524 000 calls. A program that recurses 20 000 deep then runs on both engines, as a
  `run/` case must. Refused: 10 000 calls for both, as first built, where `hype interpret`
  refused what `hype run` executes. Cost: the two still part at the edge, as a compiled frame
  holds copies the interpreter does not count.
- **A body is lowered only when nothing is wrong with it**: no error reported while it was
  checked, and no error type in it. So the lowering and the interpreter meet no `Error`.
- **A block's number is the order it is entered in**, and a block nothing reaches, as after a
  `return`, is left out: the lowering always has a block to write to, and the `Mir` holds what
  runs.
- **An `extern fn` takes and returns what a register passes**: numbers and `bool`, raw pointers
  when they exist, and nothing or `Never` for a result. `DESIGN.md` states it. The narrower
  rule, until a struct by value is asked for with the C layout it needs.
- **`main` takes nothing and returns nothing until batch 14**, an error at its name otherwise:
  nothing can hand it a heap or read its result yet.
- **A run that the interpreter cannot go on with ends with status 1 and an `error:` line**: its
  stack full, or an external function it has none of. A panic is the
  program's own end, `path:line:col: panic: message` and 101.
- **The driver's tests are one binary**, `tests/hype.rs`: the `run/` corpus shares the helpers
  that start `hype` and build a package on disk.

- **`%` takes integers alone.** A float's exact remainder is a loop over the exponents' distance,
  as C's `fmod`, and no instruction of aarch64: it is a function of the library, as Zig's
  `@rem` and `@mod` are builtins and no operator
  ([language reference](https://ziglang.org/documentation/master/#rem)). `DESIGN.md` states it.
  Refused: a routine in the compiler's runtime that every executable carries; Rust's `%` on
  floats, which calls `fmod` from a C library the executable does not link.
- **An integer operation runs on 64 bits and is then held to its type**: the operands are
  extended as their type says, so the sum, difference or product is exact, and the result
  overflowed unless extending its low bits gives it back. At 64 bits the flags say it, and a
  product's upper half from `smulh` or `umulh`. The interpreter states the same rule over
  `i128`.
- **A float is held as its bits in a general register** and moved to `v0` and `v1` for one
  operation: one kind of slot, load and store for every scalar. Cost: two moves an operation,
  which the optimizing backend's register allocator removes.
- **A struct argument is copied by the caller into its own frame and passed as the address**,
  AAPCS64's rule for a composite over 16 bytes taken for every size (research: Native code), and
  the callee reads and writes the copy where it lies. A struct result is built in the callee's
  frame and copied to the address in `x8` as it returns, so a call like `p = f(p)` reads `p`
  whole before it is written.
- **Only the functions `main` reaches are compiled**, from a worklist in the order first named,
  so two builds give the same bytes and an `extern fn` nothing calls is no error.
- **An executable provides no `extern fn`**: one that is called is `CodegenError::NoExtern` at
  `hype build` for Linux, as `DESIGN.md` has it until dynamic linking exists. An integer an
  external function returns is extended again: AAPCS64 leaves the bits above it unspecified
  (research: Native code).
- **A frame holds under 16 MiB and a function under 1 MiB of code**, each an error at
  `hype build` that names the function. Every offset in a frame is then one or two `add`
  instructions, and every branch in a function one instruction. Refused: offsets built in a
  register and branches through islands, code for sizes no written function has.
- **A frame over a page is grown a page at a time, each touched**, by a loop that counts the
  pages: 4 KiB, the smallest page of the three (research: Native code).
- **An argument that starts with `-` is an option**, for every command, and only `build` has
  any: `hype check -x` is a usage error and no package named `-x`. `--target` and `--output`
  each take the next argument and are given once.
- **`hype run` runs the executable it built and ends with its status**; a program a signal
  ended, as one out of stack, is `error: the program was ended: <how>` and status 1.
- **An executable is written as a new file**, the old one removed first, with every permission
  the user's mask leaves: an old file keeps its mode, and cannot be written while it runs.
  Windows has no such mark.
- **An executable runs only on a machine that is its target**, in CI the arm64 Linux lane and
  the macOS one. Every other host builds each case and checks the file's form. Refused for a
  developer's machine: an emulator or a virtual machine, software to install that the project
  does not ask for.
- **A tuple type is its fields sorted by name**, interned as one slice, `TyKind::Tuple`: two
  orders of the same names and types are one `TyId`, as `DESIGN.md` has them one type, and a
  value's fields are evaluated in the order written and stored at their sorted place. `()`
  stays `TyKind::Unit`.
- **The usefulness check is bounded**: 1024 rows once every `|` is expanded and 65536 steps of
  the algorithm, past either `PatternTooComplex` at the `match`, as the depth bounds of
  Bounds stop the walks over a tree.
- **A deferred call is a call alone, and nothing in it jumps out of its block**: anything else
  after `defer` is `DeferForm`, and a `break`, `continue` or `return` that leaves the call
  `JumpFromDefer`. As Zig, where "inside a defer expression the return statement is not
  allowed" ([Zig: `defer`](https://ziglang.org/documentation/master/#defer)), and Swift, whose
  deferred statements "can't contain any code that would transfer control out of the
  statements, such as a `break` or a `return`"
  ([Swift: Specifying Cleanup Actions](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/errorhandling/#Specifying-Cleanup-Actions)).
  The whole call runs at the exit, its arguments too, so `defer f.close()` moves `f` there and
  the block uses `f` until then, as `DESIGN.md`'s example does.
- **A type is must-close where it is marked, `MustClose::Marked`, or holds one,
  `MustClose::Holds`**, found once every struct's and enum's fields are read by a walk repeated
  until nothing changes, at most a round a definition. An enum is open while any of its
  variants' fields may be, a struct while any field is, and a marked type while it may hold a
  value at all.
- **A body is checked when first asked for**: by the check of every function, or by a comptime
  value that runs it, its state in `Program::bodies`, as rustc's type check is a query run on
  demand ([rustc-dev-guide: Queries](https://rustc-dev-guide.rust-lang.org/query.html)). A body
  asked for while it is being checked is in a circle with the comptime value that runs it, and
  that is the error.
- **A comptime binding of a body, and a `comptime if`'s condition, is a definition of its own**,
  `DefKind::Comptime`, made where the check meets it, its `Mir` the instance of it with no
  arguments, as rustc gives each anonymous constant a `DefId`
  ([rustc-dev-guide: The HIR](https://rustc-dev-guide.rust-lang.org/hir.html#identifiers-in-the-hir)).
  It sees the comptime bindings its body declared before it; a `let` there is `NotComptime`, as
  `DESIGN.md` refuses a `let` value in a type.
- **A comptime value of bytes is copied where it is named**, `Operand::Global`, as Rust's
  constants are "essentially inlined wherever they are used"
  ([Rust reference: Constant items](https://doc.rust-lang.org/reference/items/constant-items.html)).
  Refused: a `static` the program refers to, an address that `DESIGN.md`'s values do not have.
- **A comptime value runs within its fuel, 100 million steps, and 10 000 calls inside one
  another**, as Bounds states them, each an error at the binding that names the bound; a panic
  is an error there with a note where it panicked, and a call of an `extern fn` one that names
  it. The machine's interpreter runs it, the one `hype interpret` runs, as Zig's comptime and
  Rust's const evaluation run on their compiler's interpreter
  ([rustc-dev-guide: Const eval](https://rustc-dev-guide.rust-lang.org/const-eval.html)).
- **`comptime if` checks the branch it picks alone**, as `DESIGN.md` states, and a value of
  the `if` is that branch's; with no `else`, its value is `()`. `comptime if let` waits for
  patterns of comptime values.
- **Dependencies load depth first, each folder once by its canonical path, and a cycle is an
  error**: a package reached by two paths, as `../text` and `../app/../text`, is one, as Cargo
  makes one package of one `path` source; a package that depends on itself, through others or
  not, is `LoadError::Cycle`, as Cargo refuses "cyclic package dependency"
  ([Cargo: the resolver](https://doc.rust-lang.org/cargo/reference/resolver.html)) and Go "import
  cycle not allowed". The files of a dependency are read by the path joined from its manifest's,
  so an error names them as they were reached.
- **A `use` path that starts with a dependency's name, and goes on, is a path in it**, and a
  dependency named as the first part of a module of its package is an error at the manifest, as
  `DESIGN.md` gives every name one place of declaration. A dependency's items are what its
  modules declare `pub`, as within a package.
- **A dependency's files and definitions are named under its folder**, `std/src/vec.hype` in a
  panic and `std/vec.push` in a symbol and a dump, as `DESIGN.md` names a dependency's panic.
- **A lang item is one slot of a closed list, filled once**: a second is an error and is not
  declared, as rustc's "duplicate lang item" ([E0152](https://doc.rust-lang.org/error_codes/E0152.html));
  a marker on an item of another kind is one, as [E0718](https://doc.rust-lang.org/error_codes/E0718.html),
  and so is a name no item has. The compiler finds each by its slot, never by a path
  ([rustc-dev-guide: Lang items](https://rustc-dev-guide.rust-lang.org/lang-items.html)).
- **A lang item's shape is checked once its enum is read**: its parameters, its variants by
  name and in order, and what each holds, as rustc checks a lang item's generic parameters.
  Refused: trusting the library, where a wrong `Option` would be the compiler's crash.
- **An `@lang` item alone declares the language's name it stands for, and its variants'**:
  `Option`, `Some` and `None` stay reserved in every other place, as the plan reserves them.
- **A built-in type's functions are kept by their type, `Owner`**, beside a struct's: a number
  or `bool` by its type, an array for every element and length, as rustc keeps a primitive's
  inherent impls by its simplified type. They are called on a value and through the type,
  `i32.abs(n)`, as a struct's are; two blocks that give one type one name are `Redeclared`.
- **`type` is a word only before a name**, `type Output`, and a name everywhere else, as Rust
  keeps `union` a contextual keyword
  ([Reference: weak keywords](https://doc.rust-lang.org/reference/keywords.html#weak-keywords)):
  `DESIGN.md` reads a field's type as `f.type`. Refused: a keyword, which breaks that.
- **A trait's first generic parameter is `Self`**, and an item of a trait has the trait's
  parameters before its own, as rustc's generics of a trait and its items
  ([rustc-dev-guide: Generics](https://rustc-dev-guide.rust-lang.org/generics.html)); a trait's
  item has `Self: Trait` as its first bound, then the trait's own, as rustc's `predicates_of`.
- **The solver matches an impl's header one way and follows its bounds**, a bound of the body
  with what each trait it names is bounded by, to a depth of 128, rustc's recursion limit
  ([rustc-dev-guide: Trait resolution](https://rustc-dev-guide.rust-lang.org/traits/resolution.html)).
  A goal with nothing inferred is answered once. A call's bounds are held once its body's types
  are known, as rustc's fulfillment context holds obligations; one not met names the impls
  that asked for it in turn.
- **Two impls overlap where their headers unify**, a bound never telling them apart, as Rust's
  overlap check ([RFC 1023](https://rust-lang.github.io/rfcs/1023-rebalancing-coherence.html));
  an impl's parameter its header does not name is refused, as
  [E0207](https://doc.rust-lang.org/error_codes/E0207.html). The orphan rule is `DESIGN.md`'s at
  the width of a module.
- **`Copy` is the lang trait `@lang(copy)`**: the language answers for its own types, and an
  impl for a struct or an enum, refused for any other type, as
  [E0206](https://doc.rust-lang.org/error_codes/E0206.html), for a must-close type, and where a
  field is not copied under the impl's bounds. A derive is an impl of the type's parameters,
  each bounded by the trait, as `DESIGN.md` writes it.
- **A method is looked for in the type's blocks, then in the traits in scope**: declared or
  imported in the module, or for a parameter its bounds, as Rust's
  [method lookup](https://doc.rust-lang.org/reference/expressions/method-call-expr.html); two
  traits that give the name are an error, as [E0034](https://doc.rust-lang.org/error_codes/E0034.html).
- **A call of a trait's function runs the impl's that its instance's arguments name**, or the
  trait's default, found where instances are reached, as rustc's `Instance::resolve`. A
  function of an impl of a trait is named `<Square as Eq>.eq`, as rustc names it.
- **The standard library is `library/std`, copied beside the driver's cases**, which name it
  `(path: "../library/std")`, as any program does. Refused: a path from the case into the
  repository, which depends on where the target folder is.
- **A trait's `@must_close` marks its `Self`**, as `DESIGN.md` marks a parameter: an impl of an
  unmarked trait for a must-close type is refused, and a marked trait's default bodies hold a
  `Self` as must-close. An associated type an impl states is never must-close, as no mark says
  which a generic body must close. Refused: a `@must_close type Output`, a form `DESIGN.md`
  does not have.
- **Batch 10b, an operator on any type but a number's and `bool` is its trait's function**,
  the trait found by its lang item, `@lang(add)`, as rustc's operator lang items: a
  comparison lends both operands as `&`, of one type, and finds no impl through a reference,
  `&a == &b` needing an `Eq` for `&S`; `s[i]` is `*Index.index(&s, i)`, turned into
  `IndexMut.index_mut`'s where the place is changed, as Rust's
  ([reference: index expressions](https://doc.rust-lang.org/reference/expressions/array-expr.html#array-and-slice-indexing-expressions)).
  A lang trait's shape is the items the compiler calls, each function by its parameters,
  among any others; a marker such as `Copy` holds none. Refused: stripping references
  before comparing, a rule the library's impls state in Rust; a number's operators through
  impls, which `DESIGN.md` keeps the compiler's.
- **Batch 10b, the operand after `Self` takes the type the type's one impl states**: `grid[0]`
  indexes by `Index[usize]`'s `usize`, as rustc infers a trait's parameter from its only
  candidate impl. Refused: an `i32` literal, which no impl over `usize` takes.
- **Batch 10b, `grid[0] = grid[1]` is refused where `grid` has `IndexMut`**: the place is
  lent before the value runs, as `DESIGN.md`'s "what is written first runs first" orders
  them. Refused: Rust's order, the value before the place
  ([reference: assignment](https://doc.rust-lang.org/reference/expressions/operator-expr.html#assignment-expressions)),
  a second order for one operator. Cost: `let top = grid[1]` first.
- **Batch 11, the library's six names resolve after a module's own**: `Option`, `Result`,
  `Some`, `None`, `Ok` and `Err` are the language's names, which `DESIGN.md` gives every file
  and no item but the `@lang` one declares, so a module's item or `use` is looked up first and
  the lang item last; a program whose packages declare none is told so where it names one, as
  Rust's prelude is a scope below a module's own
  ([reference: preludes](https://doc.rust-lang.org/reference/names/preludes.html)). A pattern
  `None` matches the variant, as no binding is named so. Refused: a `use` the compiler writes
  into each file, a second spelling of the lookup.
- **Batch 11, a lang variant's one value is written with no name, and only so**: `Some(x)`,
  `Option.Some(x)` and the pattern `Ok(n)`, where `Some(value: x)` is an error, as `DESIGN.md`
  makes these the exception to named variant data. Refused: both forms, two spellings of one
  value.
- **Batch 11, `T.wrapping_from(x)` converts an integer to an integer alone**: a float has no low bits to
  keep, and `DESIGN.md` gives none to it, so a float on either side is an error;
  `DESIGN.md`'s Numbers section says so now. Refused: a float's whole part wrapped, Rust's
  `as` saturating instead
  ([reference](https://doc.rust-lang.org/reference/expressions/operator-expr.html#numeric-cast)),
  each a rule `DESIGN.md` does not state.
- **Batch 11, a NaN converted to an integer panics as `integer overflow`**, `PanicKind::Overflow`, as the
  plan's item said: the value is no integer the type holds. Refused: a panic kind of its own,
  a fixed text `DESIGN.md` does not list.
- **Batch 11, `T.checked_from(x)` is `let v = x; if fits(v) { Some(T.from(v)) } else { None }` in `Hir`**,
  over one `Rvalue::Convert` whose `Conversion::Fits` asks what `Conversion::Exact` would
  panic on, so the two cannot disagree. Refused: an `Rvalue` that builds the `Option`, which
  would make `Mir` know the library's enum.
- **Batch 11, the backend holds a float to an integer's range by comparing it, as a float, with bounds
  it holds exactly**: `x >= 2^w` past the top, and below the least `x <= -2^(w-1) - 1` where
  the float holds that, `x < -2^(w-1)` where it does not, then `fcvtzs` or `fcvtzu`. Refused:
  converting first and checking the integer, as `fcvtzs` saturates (the Arm A64 reference's
  `FCVTZS`, scalar, integer), and an `i64` cannot tell `2^63` from `i64::MAX` then.
- **Batch 11, `?`, `else`, `catch` and `if let` are a `match` of the library's enum in `Hir`**, built by
  the checker, as rustc lowers `?` and `for` to a `match` in its HIR
  ([`MatchSource`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_hir/hir/enum.MatchSource.html)'s
  `TryDesugar`); `fail e` is
  `return Err(e)` and a wrapped value `Some(v)` or `Ok(v)`. So no later stage, the move check,
  `Mir` and the interpreter among them, knows the forms. Refused: an `Hir` node for each, which
  every later stage would learn.
- **Batch 11, whether a returned value is wrapped is asked before it is held to the return type, by a
  check that binds no type not known yet**: a value that could be the result is not wrapped,
  and one that could be only what the result holds is. An operator's operand where the
  function returns an `Option` or a `Result` is hinted with what it holds, so
  `w.damage + p.hp` is the value wrapped. Refused: holding the value to the result first,
  whose failure has already bound a literal's type to the wrong level.
- **Batch 11, `?` calls `From.from` only where the two error types differ**, and passes the error as it
  is where they are one. Rust calls it always, through its blanket `impl<T> From<T> for T`
  ([`?` in the reference](https://doc.rust-lang.org/reference/expressions/operator-expr.html#the-try-propagation-expression)),
  which a program here cannot write beside its own `From` impls without overlap. Refused:
  that blanket impl, which coherence refuses as written.
- **Batch 11, what `?`, `else`, `catch` and `if let` take out of a place the function owns, of a type
  not copied, is given with `.move()`**, `p.move()?`, as `match` takes it, under "moves
  written". Refused: a move at `?` that `match` does not make, a second rule for one pattern.
- **Batch 11, `fail` needs a function that returns a `Result`**: an `Option` holds no error to return,
  and `return None` says that. Refused: `fail` as `return None`, which would read the value
  it is given and drop it.
- **Batch 11, `for` takes an `Iterator` as it is and an `IntoIterator` through `into_iter`**, asked in
  that order of the value's type; the value is given as any other, so an iterator in a
  binding is written `it.move()`. Rust has one route, `IntoIterator::into_iter` of every
  value, through `impl<I: Iterator> IntoIterator for I`
  ([reference: `for`](https://doc.rust-lang.org/reference/expressions/loop-expr.html#iterator-loops)).
  Refused for now: that blanket impl, which the coherence here, with no reasoning that a type
  does not implement a trait, reads as overlapping every other impl of `IntoIterator`.
- **Batch 12, a trait has a `dyn` as Rust's dyn compatibility says**: each function takes
  `self`, has no parameters of its own and names `Self` nowhere past `self`, and one that
  takes `self` by value is no obstacle and is not in the table, as Rust reads it bounded by
  `Self: Sized`
  ([reference: dyn compatibility](https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility)).
  So a function that returns `Self.Item` is refused, as `dyn Iterator` waits for a `dyn` that
  names its associated types. Refused: `where Self: Sized` to opt a function out, which
  needs `Sized`.
- **Batch 12, a slot of a table is the distance from the table to the function, four bytes
  with a sign**, which the call adds to the table's address, as Swift's metadata holds
  relative pointers
  ([Swift ABI: type metadata](https://github.com/swiftlang/swift/blob/main/docs/ABI/TypeMetadata.rst))
  and Clang's relative vtables do. Refused: absolute addresses, which a position-independent
  executable has the loader rebase, fixups in every table of a Mach-O and a relocation
  section the ELF writer does not have.
- **Batch 12, `&'a dyn Trait` holds what lives as long as `'a`**: every region of the value a
  `dyn` is made of outlives the reference, as Rust's default object lifetime reads
  `&'a dyn Trait` as `&'a (dyn Trait + 'a)`
  ([reference: default trait object lifetimes](https://doc.rust-lang.org/reference/lifetime-elision.html#default-trait-object-lifetimes)).
- **Batch 12, the interpreter's second word of a `&dyn` is the table's id**, and the
  executable's the table's address, one `Repr::Pair` for both, as a slice's second word is
  its length in each.
- **Batch 12, a closure captures by `&`, by `&mut` where its body changes what it captures or
  changes through a captured `&mut`, and by value under `move`**, as Rust infers a capture
  mode from the body
  ([reference: capture modes](https://doc.rust-lang.org/reference/types/closure.html#capture-modes)),
  of the whole binding, never a field of it. Its struct holds the captures in the order of
  their names, so a `.hir` and a `.mir` read the same whatever order the body names them in.
- **Batch 12, a closure is written only where a `&fn`, a `&mut fn` or a `fn` is taken**, its
  parameters' types from that `fn`: `let f = |x| x` has nothing to infer them from, where
  Rust infers them from the first call. Not checked yet, each `SemaError::Unsupported`: a
  closure inside a closure, an `async` one, one in a body run at compile time, a parameter
  pattern of more than a name, a must-close value captured by value, a generic or an external
  function given as a value, `&` of a `fn` held by value, and a `fn` field called as a method.
- **Batch 12, a `fn` by value is a `&mut` loan of the closure's storage**, its two words the
  captures' address and the table, as `&mut fn`'s are: the captures do not move into the
  callee, so a closure given to `let f: fn() = …` ends with its statement, as every temporary
  does. The table holds the code alone; what ends the captures, their size and alignment come
  with destructors in 13a and `Box[fn]` in 13b, the first that owns a closure apart from where
  it was written.
- **Batch 12, the regions in a `fn` type's parameters and result are the call's own**, as
  Rust's `Fn` bounds are higher-ranked
  ([reference: higher-ranked trait bounds](https://doc.rust-lang.org/reference/trait-bounds.html#higher-ranked-trait-bounds)):
  a result borrows from the `&` and `&mut` parameters as a function's does. The `fn`'s own
  region covers its captures and no call gives it out, as `&'a dyn Trait` reads
  `dyn Trait + 'a`.
- **Batch 12, a plain function given where a `fn` is taken is a closure that captures nothing
  and calls it**, its signature held to the `fn`'s exactly, as Rust's function items
  implement the `Fn` traits
  ([reference: function item types](https://doc.rust-lang.org/reference/types/function-item.html)).
- **Batch 12, `?` on a value that never is, `continue?`, is `NotFallible`**, as Rust's `!`
  implements no `Try`: it was let through, and lowered to a body with no `Mir`.
- **Batch 13a, a pointer is made where a reference is taken as one**: `&T` and `*mut T` where a
  `*T` is taken, `&mut T` where either is, `Hir`'s `Expr::Pointer`, as Rust coerces them
  ([reference: coercion types](https://doc.rust-lang.org/reference/type-coercions.html#coercion-types)).
  `DESIGN.md` has no `as` and no operator that makes one, and its example passes a `*mut u8`
  where `write` takes a `*u8`. Refused: a method `ptr()` on references, a second way to one
  result.
- **Batch 13a, a pointer has no region of its own and holds the regions of what it points
  to**, covariant in a `*T` and invariant in a `*mut T`, as Rust's are
  ([reference: variance](https://doc.rust-lang.org/reference/subtyping.html#variance)); a place
  reached through one is lent with no loan, and the supporting prefixes that bound a loan stop
  at its deref, as rustc ignores a borrow behind a raw pointer
  ([`ignore_borrow`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_borrowck/place_ext/trait.PlaceExt.html)).
  A cast pointer relates no region, as Rust's `as`.
- **Batch 13a, an intrinsic is lowered where it is called**: `Rvalue::Measure`, `Offset` and
  `Cast`, as rustc's MIR holds `NullOp::SizeOf`, `BinOp::Offset` and a pointer cast, so the
  interpreter and the backend each do it in place and neither knows a library name. Its
  declaration is held to the compiler's shape, `IntrinsicShape`, safety included, so a
  library that writes `add` safe is refused rather than trusted. `add` and `sub` are unsafe
  with Rust's condition, within the allocation or one past it, and by zero always allowed
  ([`pointer::add`](https://doc.rust-lang.org/std/primitive.pointer.html#method.add)); `cast`
  is safe, as reading through its result is what needs a block.
- **Batch 13a, the interpreter checks what Miri checks, with no addresses**: a read through a
  pointer is aligned where its offset is a multiple of the value's alignment and its
  allocation's is no less, Miri's `-Zmiri-symbolic-alignment-check`
  ([Miri README](https://github.com/rust-lang/miri#miri--z-flags-and-environment-variables)),
  so a run's answer does not hang on where a local lands; a value that fits a register is
  copied as its type, so the bytes of a pointer read as a number are `PointerRead`, bytes of a
  number read as a pointer `NoPointer`, and a `bool` other than 0 and 1, or an enum's tag of no
  variant, `Invalid`. A run gives no pointer an address, so it has no integer to give.
- **Batch 13a, the target is the program's, given to `Program::new`**, and `compile` reads it
  there, so `target()` and the code agree by construction; `check` and `interpret` take
  `--target` as `build` does, this machine where none is named. Refused: a target passed to
  the check and again to `compile`, two sources of one answer.
- **Batch 13a, `target()` is an intrinsic lowered to the library's `Target`**: the variants of
  `@lang(arch)` and `@lang(os)` are `hype_target`'s, in its order, which a test holds, so a
  variant is found by its position. `Eq` on them is the library's, written as `Ordering`'s.
- **Batch 13a, an external function on macOS is an import of the system's library, called by
  Apple's rule**: past the registers each argument takes its own size, aligned to it
  ([Apple: arm64 function calling conventions](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms#Pass-arguments-to-functions-correctly)),
  where Hype's own functions keep 8 bytes an argument. On Linux one reached is `NoExtern`.
- **Batch 13a, an argument past `...` is held to its types once the body's are known**, where
  every literal has its type: one checked where it is written would meet a variable a later
  statement settles. A literal past it with no suffix is the error of any literal no place
  types.
- **Batch 13a, past `...` each argument takes 8 bytes of the stack**, as Apple's rule
  ["assign[s] the variadic argument to the appropriate number of 8-byte stack
  slots"](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms#Update-code-that-passes-arguments-to-variadic-functions),
  after the named ones, which keep their registers. AAPCS64's own rule, which passes them as
  named ones, is not written: only macOS links a library.
- **Batch 13a, a drop is written out once the body's types are known**, where a body is kept:
  a call of `Destroy.destroy` given a `&mut` to the value, then each part that may run one in
  the order declared, an enum's by a switch on its tag and an array's in a loop, as rustc's
  drop glue ([reference: destructors](https://doc.rust-lang.org/reference/destructors.html)).
  A generic body's is written for each instance. Refused: a `Drop` the interpreter and the
  backend each walk, two engines for one order.
- **Batch 13a, which types may run a destructor is found once, as must-close types are**: a
  struct or an enum with an impl of `Destroy` for some arguments, one that holds such a value,
  and a type parameter held by value, asked of its argument. The impl for some arguments
  alone is solved for the type the drop ends.
- **Batch 13a, a drop that may run a destructor uses what it ends**, where its place may hold
  a value, as rustc's drop-liveness
  ([RFC 2094: accommodating dropck](https://rust-lang.github.io/rfcs/2094-nll.html#layer-3-accommodating-dropck)):
  a value with a destructor keeps its loans to its block's end, one moved or ended before
  does not. This replaces batch 7b's "a drop uses nothing".
- **Batch 13a, no part moves out of a value with a destructor, nor ends by itself**, nor is
  it taken apart by a pattern, as Rust's E0509; a destructor is never called by its name, as
  E0040; a type with one is not `Copy`, as E0184; and a must-close type or a builtin has none.
  Each is checked on the `Mir` as lowered, beside the moves.
- **Batch 13a, `@layout(c)` is read from a struct's declaration where it is asked**, as
  `@lang` is: a struct asks it of the structs it holds before their fields are read, and a
  table filled as fields are read would need an order between them. Every struct is laid
  out in the order written today, so the marker adds a check and moves nothing. A field C
  lays out otherwise is reported and the struct keeps its fields, so a use of it says no
  more.
- **Batch 13b, a call of the heap stays a call in `Mir`**, of the intrinsic's instance, which
  the interpreter answers with an allocation of its own and the backend sends to the library's
  `runtime_alloc` or `runtime_free` through a few instructions that give it the runtime's block
  first. Refused: the lowering choosing per engine, which would make the two `Mir`s differ;
  an `Item` for the block's address in the library's code, which no Hype code can name.
- **Batch 13b, the library's allocator is a pool of size classes**, powers of two from 16 to
  2048 bytes cut from runs of 64 KiB, each class a free list threaded through its blocks, and
  anything larger its own pages, as the small sizes of
  [mimalloc](https://www.microsoft.com/en-us/research/uploads/prod/2019/06/mimalloc-tr-v1.pdf)
  and jemalloc are kept. Its pages come from a `Pages` trait, so a test's pool takes its pages
  from the interpreter's heap. Refused: a general-purpose allocator with coalescing, whose
  worth no program measures yet.
- **Batch 13b, Linux's system calls on aarch64 take the number in `x8` and six words from
  `x0`, `svc #0`**, as [syscall(2)](https://man7.org/linux/man-pages/man2/syscall.2.html)
  states; macOS is asked through its library alone, as Go's runtime moved to `libSystem` for
  in [Go 1.11](https://go.dev/doc/go1.11#runtime): the kernel's interface is not the stable
  one there.
- **Batch 13b, an omitted generic argument is inferred from the whole body**, where Batch 9a
  stopped at its statement: `DESIGN.md` writes `mut names = Vec.new(heap)` and states the
  `String` by a later `push`. A value of a type not stated yet is moved and passed; one whose
  field, method, index or operator is read is `TypeNotKnown`, as Rust asks for an annotation
  there. What a use took for granted meanwhile, that the type is copied or is not must-close,
  is asked again at the body's end, so no answer rests on a guess. As Rust's inference, which
  is over the body and in the order written
  ([rustc dev guide: type inference](https://rustc-dev-guide.rust-lang.org/type-inference.html)).
  A number literal keeps its statement, as `DESIGN.md` states. Refused: `Vec[String].new(heap)`
  asked of each list, against `DESIGN.md`'s examples.
- **Batch 13b, `@unsized T` marks a parameter that takes a type of no size**: `Str`, `[T]`,
  `dyn`, and `fn`, the closure behind it. Rust's `?Sized`
  ([reference](https://doc.rust-lang.org/reference/dynamically-sized-types.html)) with the
  mark standing for what is allowed, as `@must_close` does, and a trait's `Self` as Rust has
  it. Refused: every parameter taking one, where `size_of[T]()` has no answer, as an argument
  did that crashed the compiler; `Box` as a type the compiler alone knows.
- **Batch 13b, the containers are written in Hype over raw pointers**, as Rust's `Vec` is
  ([Rustonomicon](https://doc.rust-lang.org/nomicon/vec/vec.html)): a list of no value holds
  a pointer to its alignment's address and asks for nothing, its room doubles from four, and
  its slice is `v.as_slice()[1..3]`, as `Index` has one kind of index for a type so that the
  index's literal has a type. `for x in v.move()` hands each value over through `Drain`, which
  ends those left. Refused: a compiler's own list, more for each compiler to write.
- **Batch 13b, an `Arena` keeps where it is behind a pointer**, since an allocator is lent
  with `&` and an arena changes as it allocates, as
  [`bumpalo`](https://docs.rs/bumpalo/latest/bumpalo/) does with a `Cell`. Its runs double,
  as Zig's
  [`ArenaAllocator`](https://github.com/ziglang/zig/blob/master/lib/std/heap/arena_allocator.zig)
  grows its nodes, over any other allocator, and its `free` does nothing.
- **Batch 13b, a number read as a pointer is one to nothing**: the interpreter lets it be made,
  moved and compared, reaching no byte, as Rust's
  [`without_provenance`](https://doc.rust-lang.org/std/ptr/fn.without_provenance.html), which
  an empty list's pointer is. To read through it is the `Undefined` it was.
- **Batch 13b, what a `*mut` points to is changed whatever holds the pointer**, a `&` among
  them, as in Rust: the pointer is copied out of it. Before, a `&self` on the way refused it,
  and no allocator could be written.
- **Batch 13b, a `Box` is reached through by the compiler**: a method, a field, an index, `*b`
  and a call go through the library's `box_get`, turned into `box_get_mut` where the value is
  changed, as `v[i]` is into `index_mut`. The two are `@lang` functions, so the pointer and its
  `unsafe` stay in the library. Refused: a trait as Rust's
  [`Deref`](https://doc.rust-lang.org/std/ops/trait.Deref.html), whose own page warns of the
  implicit calls it gives any type; and `b.get()` written each time, which `DESIGN.md`'s
  `b.on_click()` rules out.
- **Batch 13b, moving a value out of a `Box` is refused**: its destructor runs on it whole, as on
  every type with one. Rust's `*b` moves out by a
  [rule of `Box` alone](https://doc.rust-lang.org/reference/special-types-and-traits.html#boxt);
  a later `into_inner` adds it without a change to what is written now.
- **Batch 13b, every table starts with the size, the alignment and the function that ends the
  value**, as Rust's
  [vtable](https://doc.rust-lang.org/reference/type-layout.html#trait-object-layout) does, each
  there for a type with nothing to end too. Refused: rustc's null for one, a branch at every end
  for a call that is rare. The function is the instance of the library's `drop_in_place`, whose
  body is made beside the operators'.
- **Batch 13b, a `dyn` has a region of its own**, as a `fn` has: `dyn Shape + 'a` to
  [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html#default-trait-object-lifetimes).
  A `&dyn` hid what its value refers to behind the borrow, which a `Box` has none of. A generic
  function may hide its `T` in one it gives or fills, which no signature says, so a call holds
  every such region to every argument's. Refused: Rust's `T: 'static` for it, as Hype writes no
  lifetime.
- **Batch 13b, a type argument has its own regions beside a struct's one**, as in Rust, where a
  struct with one lifetime parameter still has its type parameters'. With one region for both,
  a `Vec[Box[dyn Shape]]` was lent for good by its first `iter_mut()`, and what a slice, an index
  or an array of a generic call held was held to nothing. An associated type's regions are found
  through the impl. An impl's function gives for its associated type only what `self` refers to:
  Rust refuses
  [a lifetime the impl's header does not name](https://doc.rust-lang.org/error_codes/E0207.html).
- **Batch 13b, `Box.new(heap, |x| x + n)` where a `Box[fn(i32) -> i32]` is expected** checks the
  closure against that `fn`, as a `&fn` parameter does. The closure is called any number of times,
  so it changes no capture; `Box[fn]` of one that does waits for a use, as Rust's `Box<dyn FnMut>`
  is a type of its own.
- **Batch 14, an operation is what a table can hold and nothing more**: `self` by reference, no
  body, no generics, `Self` nowhere else, no `uses`. Either kind of function calls the other, so
  what `dyn` refuses, `impl` must refuse too. Rust splits the same rules by call, as
  [dyn compatibility](https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility);
  Koka's and [Effekt's](https://effekt-lang.org/tour/effects) operations have no body either.
  Refused for now: a default body, which would call the effect's other operations while one runs.
- **Batch 14, an impl's method declares exactly its trait's effects, passed the same way.** Fewer
  would be sound, and would need a second function for the table, whose hidden parameters are the
  trait's. The cheaper to widen later.
- **Batch 14, `main` writes its effects `impl`, and `@default` marks a struct of no fields and no
  generics, one an effect.** A program starts with one implementation, known as it is compiled, so
  a `dyn` there says nothing true.
- **Batch 14, what a function cannot tell is refused**: a `&fn`, a `dyn` or a `T` the caller gave
  may be a closure that uses the effect, so it goes to no operation of an effect the function uses
  and to no implementation. Rust's borrow checker answers the same way for a reference of an
  unknown source. The rule goes by the regions a value shares with what it holds, with no mark on
  `fn` types; refused: a `fn` type that says which effects it hides, which every signature would
  carry for the few operations that take a closure.
- **Batch 14, an effect's operations are called through its name alone**: `value.now()` on an
  implementation would be a second route, one that no `uses` shows.
- **Batch 14, `Fs` names an open file by a number, and `File` is a struct over it**: `File.open`,
  `read`, `write` and `close` each use `impl Fs`, and a file is must-close wherever it came from. An
  effect that gave a `File` could be written by the library alone, whose private field makes one;
  a public field would let any code end a file without closing it.
- **Batch 14, an operation that may fail returns an `IoError`, `Out`'s too**, an enum of the cases
  Linux and macOS number alike and `Other(code)`. `print` of batch 15 decides what a failure is
  there. Refused: `Out.write` with no result, which hides a full disk. As Go's
  [`errors.Is(err, fs.ErrNotExist)`](https://pkg.go.dev/io/fs#pkg-variables) and Rust's
  [`ErrorKind`](https://doc.rust-lang.org/std/io/enum.ErrorKind.html).
- **Batch 14, `Env`'s operations take `&mut Self`**, so it is no shared effect: a thread asks its
  parent for a variable. `VarError` and `ArgsError` are types of their own, as Rust's
  [`VarError`](https://doc.rust-lang.org/std/env/enum.VarError.html) is, the second with the index.
- **Batch 14, no variable has a name that is empty or holds an `=`**: `None`, as POSIX's
  [`getenv`](https://pubs.opengroup.org/onlinepubs/9799919799/functions/getenv.html) finds none.
- **Batch 14, `hype interpret` gives a program the compiler's own environment**, as `hype run` does,
  and the package's path as its name.
- **Batch 14, `close` gives no error**, so `defer f.close()` stands alone. Rust's `File` ignores the
  error too and names [`sync_all`](https://doc.rust-lang.org/std/fs/struct.File.html) for a program
  that must know; the library adds one with its first user.
- **Batch 14, time is an `i64` of nanoseconds**, `Instant` and `Duration` alike, as Go's
  [`Duration`](https://pkg.go.dev/time#Duration): 292 years, and an overflow panics as any does.
  Refused: Rust's unsigned pair, where `a - b` the wrong way round panics.
- **Batch 14, a `usize` in the interpreter may be the address of a pointer whole**: `address()` hands
  the pointer on, a system call takes it, and to compute with it is undefined. Refused: an address
  for each allocation, as Miri's
  [exposed provenance](https://doc.rust-lang.org/std/ptr/index.html#exposed-provenance), a table
  that grows with each call and an address a program would see.
- **Batch 14, the interpreter's system is the driver's `System`**: Linux's calls by number and
  macOS's functions by name over one set of operations, which every `run/` case goes through for
  both targets on every machine. An error is told by its kind, as the host's number is another
  system's.
- **Batch 15, documentation is a list of `Doc` nodes, a line each, before the item's own tokens**: an
  error about an item points at the item. A `///` after code on its line is an error, as it would
  document the line below; so is a `//!` under anything. As Zig places them.
- **Batch 15, a block's text has no line end at its end**, as C#'s
  [raw string literals](https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/tokens/raw-string);
  Java's text blocks have one. An empty last line gives it. A line end is one `\n`, so a file
  checked out with others means the same program.
- **Batch 15, a line's white space must be the closing line's, byte for byte**, as C# asks: a tab for
  spaces is an error, not a guess.
- **Batch 15, `char.from(n)` takes any integer**, as `u8.from(n)` does, where Rust's
  [`char::from_u32`](https://doc.rust-lang.org/std/primitive.char.html#method.from_u32) takes a `u32`
  alone: every conversion here checks what it is given. Its panic has a text of its own.
- **Batch 15, a `char` has `Eq` and `Ord`, and crosses no `extern` and no `@layout(c)`**: C has no
  type whose every value is a character, as rustc's
  [`improper_ctypes`](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#improper-ctypes)
  says of it.
- **Batch 15, `Fmt`, `Piece`, `Show` and `Writer` are library items the compiler finds**, as Rust's
  [`format_args!`](https://doc.rust-lang.org/std/macro.format_args.html) lowers to `core::fmt`'s:
  the interpreter and the backend run a literal as any struct. Refused: a built-in `Fmt`, whose
  layout and formatting each engine would write again.
- **Batch 15, a scalar is copied into its `Piece` and widened**, so `${n}` makes no table and no
  call through one; a number's `Show` is the compiler's, as its operators are, and writes the same
  piece.
- **Batch 15, a `Fmt` lives as long as its statement**, as `format_args!`'s value does: its pieces
  are a temporary. Refused: extending it to a `let`, a second rule for temporaries.
- **Batch 15, a format is `[width][.digits][x]`**, the three `DESIGN.md` shows and nothing more.
  Refused until a program needs them: a fill, an alignment and a sign, of Rust's
  [format spec](https://doc.rust-lang.org/std/fmt/#formatting-parameters). A number stands at the
  right and a text at the left, as Rust aligns them.
- **Batch 15, a float is its shortest digits that read back**, as Rust's and Python's are, by whole
  numbers of any size as [Steele and White](https://dl.acm.org/doi/10.1145/93542.93559) and Dragon4
  do: exact, no table, no heap. Refused:
  [Ryū](https://dl.acm.org/doi/10.1145/3192366.3192369), faster, for ten kilobytes of tables in
  every program that prints a float.
- **Batch 15, a trait takes a type of no size only under `@unsized`**, as a type parameter does:
  `impl Show for Str` holds, and a default body of such a trait holds no `Self`. Refused: Rust's
  implicit `?Sized` for `Self`, with `where Self: Sized` on each function that needs one.
- **Batch 15, a function lent a `&T` alone answers in its own body for keeping no `T` hidden in what
  another parameter reaches**, so `value.show(out)` ties nothing to `out`. Refused: a lifetime
  written in the signature, which the language has none of.
- **Batch 15, `panic` is compiled to a call of the library's `@lang(panic_at)`**, given the place of
  the call as a text: the library shows the message, so no part of formatting is in the compiler, and
  the place is found where the call is compiled, as Rust's `panic!` passes its
  [`Location`](https://doc.rust-lang.org/std/panic/struct.Location.html) to a
  [`#[panic_handler]`](https://doc.rust-lang.org/nomicon/panic-handler.html). Refused: a hidden
  parameter for the place, as `#[track_caller]` adds one, which every `fn` value would carry.
- **Batch 15, a panic's message is written 512 bytes at a time, from the stack**: it needs no heap,
  which may be what ran out, and is in few system calls. As Zig's
  [`std.debug.print`](https://ziglang.org/documentation/master/std/#std.debug.print) buffers on the stack.
- **Batch 15, a panic met while the message of another is shown is the one reported**: what the
  first wrote and did not send is lost. Refused: a marker that a panic runs, which is global state.
- **Batch 15, `assert` takes the condition alone**, as `DESIGN.md`'s test writes it, and says
  `assertion failed`: a message would be shown from values evaluated where the condition holds too,
  and `if !held { panic("…") }` says it with none. It is in every build, as Rust's
  [`assert!`](https://doc.rust-lang.org/std/macro.assert.html).
- **Batch 15, a `main` that returns a `Result` is called by a function the compiler writes**, `start`,
  whose blocks both engines run as any function's: it reads the `Result`, gives the error to the
  library's `@lang(main_failed)` as a `&dyn Show`, drops it and returns the status. As Rust's
  [`lang_start`](https://github.com/rust-lang/rust/blob/master/library/std/src/rt.rs) calls a `main`
  through [`Termination`](https://doc.rust-lang.org/std/process/trait.Termination.html). Refused: a
  trait for what `main` returns, as `DESIGN.md` states the four forms; and each engine reading the
  `Result`, which is one thing done twice.
- **Batch 15, only a `Result` has a `start`**: a `main` of nothing or a `u8` is what the program starts
  at, and its status is 0 or what it returns, so a program without the library needs none.
- **Batch 15, the errors of `std` are shown** by a short text in lower case with no full stop, as
  Rust's [`Error`](https://doc.rust-lang.org/std/error/trait.Error.html) asks of one, since it
  follows `error: `.
- **Batch 15, `print`, `String.from` and `append` take any value that is `Show`**, a text with values
  in it (`Fmt`) among them, so a number is printed with no text around it: one function where Rust has
  a macro, as Zig's `print` takes a comptime format. Refused: a parameter of type `Fmt`, to which a
  plain `&Str` or a number would have to be converted by a rule of the language.
- **Batch 15, `print` hands on 512 bytes at a time and holds nothing after it returns**: a line is
  one write, and what was printed is out when the program panics. Rust's
  [`LineWriter`](https://doc.rust-lang.org/std/io/struct.LineWriter.html) on its standard output
  gives the same for a line. Refused: a buffer kept between calls, which is global state and would
  need a flush at every way a program ends.
- **Batch 15, `print` panics where nothing can be printed**, as Rust's
  [`println!`](https://doc.rust-lang.org/std/macro.println.html): `Out.write` is there for a program
  that answers the failure. The interpreter tells the program of a failed write as the system does.
- **Batch 15, a case whose destructor or allocator prints asks the library's `system` itself**: a
  destructor declares no effect, and the case shows the order the values end in.
- **Batch 15, a corpus runs its cases side by side**, a thread for each core, since each case now
  compiles the library with it: `hype_corpus`'s `side_by_side`, which the mutants' test shares.
- **Batch 16, the body of a function that reflects is checked for each instance**, as a definition of
  its own with no generic parameters, and its signature where it is declared: what a branch or a
  turn holds is known only with the type. As Zig checks a
  [generic function](https://ziglang.org/documentation/master/#Generic-Data-Structures). It is one
  whose body names a parameter in a reflection or a `comptime`; a `comptime` that names none leaves
  the body checked once. Its error names the instance and the calls on the way, and is told once.
- **Batch 16, the loops of a body are unrolled to at most 10 000 turns**, counted across them, as Zig
  bounds compile-time loops by
  [`@setEvalBranchQuota`](https://ziglang.org/documentation/master/#setEvalBranchQuota). `break` and
  `continue` do not leave a `comptime for`: which turns there are would hang on a value of the run.
- **Batch 16, a bound's method comes before the type's own in an instance**, so asking `T.is_copy`
  in a body does not change what `x.show()` calls there.
- **Batch 16, `x.get(f)` of a field private to another module is behind a `&`**: `DESIGN.md`'s `debug`
  shows any value, and no reflection breaks what a module holds of its fields. Refused: the field
  in full, which passes the module by, as Zig has no private field; and an error, with which nothing
  shows a type of another package.
- **Batch 16, a reflecting function whose `fn` parameter gives a `T` takes no reference for it yet**:
  what the closure gives says nothing of how long it lives, where the body sees the reference.
- **Batch 16, `Eq` holds for a text, a slice and a reference to what has it**, compared by what they
  refer to, as Rust's [`PartialEq`](https://doc.rust-lang.org/std/cmp/trait.PartialEq.html) has it: a
  field's `name` is compared as the program is compiled, and a derived `Eq` meets each.
- **Batch 16, a derived struct is a type of its own arguments, and its fields a definition's**: the
  type stays `Columns[Player]`, which an `impl[T] Columns[T]` fits, and the fields of each list of
  arguments are read once, for a struct with no parameters behind it. Refused: a new nominal type for
  each, as Zig's [`@Type`](https://ziglang.org/documentation/0.14.1/#Type) makes, which no impl of the
  generic one would fit.
- **Batch 16, what a derived struct may hold is told from its declaration**: a field's `f.type` stands
  as the parameter it is a field of, and the members of every branch count. So whether it holds itself,
  is must-close, runs a destructor or holds a `&mut` is known with every other struct's, before any
  condition is computed. It may say more than one type holds, never less.
- **Batch 16, each field's regions are those of the field it is made from**: `Soa[Two[&Str, &i32]]`
  gives out its text for as long as the text lives, whatever the number does.
- **Batch 16, how generic code builds a derived struct is left open**: `DESIGN.md`'s
  `Columns[Player].new(heap)` needs a value whose fields are written by a loop, a form of its own. It
  stands under "Not decided yet"; a value of a known type is written by its fields' names.
- **Batch 16, a default that reflects is checked for each impl that takes it, called or not**, where the
  impl has no generic parameters: a derive says its type has the trait. As Rust checks the code its
  [`derive`](https://doc.rust-lang.org/reference/attributes/derive.html) writes. Refused: Zig's way,
  where a function is checked once something calls it, which leaves a wrong derive unseen.
- **Batch 16, a derived `Show` writes `Vec2(x: 1.0, y: 2.0)`**, the form the value is written in, each
  field by its own `Show`, so a text has no quotes. An enum derives neither `Eq` nor `Show`: a value's
  fields are its variant's, and `T.variants` gives names alone.
- **Batch 16, a marker is a `comptime` value of the module it is written in**, told by its type, and
  computed whether it is read or not. As C#'s
  [attributes](https://learn.microsoft.com/en-us/dotnet/csharp/advanced-topics/reflection-and-attributes/)
  are values of a type a program declares. Two of one type on an item are an error, as `f.attr(X)` is
  one value.
- **Batch 16, a marker in lower case that the compiler does not know is an error** that says so, since
  `DESIGN.md` keeps the lower case for its own. `@test` stays not checked yet.
- **Batch 16, `T.has(X)` reads a type's markers, and gives way to a bound's `has`**, as a bound's
  functions come first everywhere.
- **Batch 16, `Eq` holds for the library's `String`, `Vec` and `Box` and for an array**, each where its
  values have it, and `Show` for a `Box`, so a derive over them holds.
