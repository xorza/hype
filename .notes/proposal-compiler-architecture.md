# Proposal: compiler architecture and implementation plan (2026-12-21)

Covers the crates of the compiler, their base data types, who owns and who calls whom, and the
order the work lands in. Facts and sources are in
`.notes/research/2026-12-21-compiler-architecture.md`, cited below as "research". `DESIGN.md` is the
language. Where it is silent and batches 1 to 5 need an answer, the answer is under **Language**;
the rest is listed under **Open questions** and not answered here.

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
  resolution alone, which Hyperion does not need, as it has no macros and no glob imports.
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
  Hyperion as written, where a reference cannot be stored without a lifetime rule.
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
- **Every crate but `hyperion_driver` and `hyperion_corpus` is `#![no_std]` with `alloc`**, so
  rustc refuses a file, a clock, an environment variable or a thread in a stage, and a port to
  Hyperion replaces `Vec`, `String` and `Box` alone. As wasmparser and gimli build. Cost: `core`'s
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
  for the second backend, and a native test runs only where the host is aarch64 Linux.
- **Only 64-bit little-endian targets exist, so layout takes no target.** `usize` is 8 bytes. A
  32-bit target is a later proposal, which adds the parameter with its first use.
- **`hype` has four commands, each with one meaning**: `check` reports errors, `interpret` runs
  the program in the interpreter, `build` writes the executable, `run` builds and executes it and
  is an error where the host cannot run the target. Each takes a package folder, the current one
  by default. As `cargo run` and `cargo miri run` are two commands. Refused: `run --interpret`, a
  flag that changes what a command does; a `run` that interprets where it cannot execute, which
  behaves differently per machine.
- **Errors print in one order**: by file in the order loaded, then by position, whichever stage
  found them, so a run's output does not depend on the order the stages ran in.
- **No `unsafe` Rust.** `unsafe_code = "forbid"` joins the workspace lints: the interpreter's
  memory is a `Vec<u8>`, and nothing else needs it.

## Language

What `DESIGN.md` leaves open and batches 1 to 5 need, decided here. Each folds into `DESIGN.md`
when its batch lands.

- **Every `.hype` file under `src/` is a module and is checked**, used or not, as `DESIGN.md`
  makes the file the declaration. A module and an item of its parent module with one name are
  an error, as `DESIGN.md` gives every name one place of declaration.
- **A package is a folder with a `package.hype` and a `src/`.** `interpret`, `build` and `run`
  need a `fn main` in `src/main.hype`; `check` does not. The manifest is lines of
  `key = value` whose values are Hyperion literals, read by the compiler's own lexer and
  expression parser, so there is no second grammar, as Zig's `build.zig.zon`. It holds one key so
  far, `unsafe = true`, `DESIGN.md`'s; an unknown key is an error, an empty file is a package
  with every default, and its errors print with every other, as it is a file of the program. Refused: a `--unsafe` flag until the manifest is designed; a TOML subset or
  JSON, each a second parser; `hype.pkg`, an extension editors do not know. Cost: a file name and
  a syntax fixed before the rest of the manifest is designed.
- **A number literal has no default type.** It takes the type the place it is written in states:
  an annotation, a parameter, a field, the return type, or the operand, branch or element beside
  it. Elsewhere it carries a suffix, `5_i32`, `1.5_f32`, `64_usize`, and a literal with neither
  is an error. So the checker settles a literal inside its own statement, never from a later
  one, and the type table has no untyped number. Refused: Go's untyped constants and Zig's
  `comptime_int`, a literal that takes a type per use; Rust's inference with `i32` as the
  fallback; a suffix on every literal, which repeats a type written beside it. Cost: `DESIGN.md`'s
  `let x = 5`, `comptime N = 64` and `for i in 0..10` need a suffix or an annotation.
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
  `\"`, `\'`, `\0`, `\xNN` and `\u{…}`, beside `DESIGN.md`'s `{{` and `}}`; a character is `'a'`
  with the same escapes
  ([Rust reference: literals](https://doc.rust-lang.org/reference/tokens.html#character-and-string-literals)).
  A missing quote is then an error on its own line and the rest of the file still parses, as Go,
  Zig and C end a string at the line end. Refused: a string across lines, as Rust, where one
  missing quote takes the rest of the file; a second, multi-line form now, before anything needs
  it. Cost: text of several lines is written with `\n` until such a form is designed.
- **A comment runs from `//` to the end of its line, and there is no other form**, as in Zig
  ([Zig: comments](https://ziglang.org/documentation/master/#Comments)): one way to write one,
  and a line is read without the lines around it. Refused: `/* */`, nested as Rust's or plain as
  C's, where a missing `*/` hides the rest of the file. `///` is an ordinary comment until
  documentation is designed.
- **A line end closes the statement only after a token that can end one**: a name, a literal,
  `)`, `]`, `}`, `?`, `break`, `continue` or `return`. So a line that ends in an operator, `,`,
  `=`, `=>`, `->`, `:` or an open bracket continues, which is Go's rule read from the other side
  ([Go specification: semicolons](https://go.dev/ref/spec#Semicolons)). A line that starts with
  `.`, `)` or `]` continues the one before it: the first is `DESIGN.md`'s rule, the other two
  let a call close on its own line with no trailing comma. This widens `DESIGN.md`'s sentence,
  which names a binary operator, a comma and an open bracket. Refused: that list to the letter,
  where `let x =` cannot break before its value; Go's rule alone, where the last argument needs
  a comma. An `else` starts no line: it follows its `}`.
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
  would read as a call; a label is what tells the two apart, as Hyperion has no named arguments.
  Declarations keep their braces. This replaces `DESIGN.md`'s `Name { field: value }`. Refused:
  that form with parentheses required in a condition, as Rust and Go; a look past the `{`, which
  Rust refused; `Point.{ x: 0 }`, punctuation for this alone that leaves a tuple and a struct
  two unrelated literals.

## Crates

| Crate | Holds | Uses |
|---|---|---|
| `hyperion_collections` | Typed ids and tables, bit sets, the hasher, the ordered map, interners | — |
| `hyperion_source` | Source files, spans, line and column, and the report that points into them | collections |
| `hyperion_syntax` | Lexer, `Tokens`, parser, `Ast`, the tree dump | collections, source |
| `hyperion_sema` | `Program`: packages and their manifests, definitions, types, `Hir`, `Mir`, layout, the interpreter, comptime | syntax and below |
| `hyperion_borrowck` | Moves, must-close values, regions, over `Mir` | sema |
| `hyperion_link` | Code and data with relocations → the bytes of an executable; one file a format | collections |
| `hyperion_codegen` | `Mir` → machine code, one folder an architecture | sema, link |
| `hyperion_driver` | `hype`: the command line, files, packages, the order of stages, printing | all |
| `hyperion_corpus` | Test support, a dev-dependency: a folder of cases with expected output beside each | — |

```text
hyperion_collections → hyperion_source → hyperion_syntax → hyperion_sema → {hyperion_borrowck, hyperion_codegen} → hyperion_driver
hyperion_collections → hyperion_link → hyperion_codegen
```

- **A crate boundary sits where data crosses it in one direction.** `Ast` goes up from syntax;
  `Mir` goes up from sema to the borrow checker and the backend, which return errors and bytes and
  are never called back.
- **`hyperion_sema` is one crate, because its parts call each other.** Checking a type can
  evaluate a comptime value, which lowers and interprets a function, which checks its types. As
  rust-analyzer's `hir-ty`, which holds inference, MIR lowering, the MIR interpreter and layout
  (research: Pipeline). Its modules keep a stated order, and that cycle is the one exception.
  Refused: a crate per pass with the calls turned around through a table of function pointers,
  as rustc's queries, or through a trait: dynamic dispatch as the architecture, to split what is
  one recursion.
- **The borrow checker is its own crate.** It reads `Mir` and returns errors; nothing later reads
  its result, as regions do not reach code generation.
- **`hyperion_link` knows no `Mir` and no type.** It takes bytes, symbols and relocations and
  writes a file format, so it is tested on its own against exact bytes, and a format is one file
  behind one function.
- **A position in text and the report about it are one crate**, `hyperion_source`: every crate
  that names a span also builds a report. Refused: `hyperion_diagnostics` beside it, a split no
  user of either would see.
- **Later crates, each with its own proposal**: `hyperion_fmt` (the formatter, over `Ast` and the
  comments between tokens, as `zig fmt`), `hyperion_package` (versions, dependencies, fetching).
  Until then the manifest's one key is read in `hyperion_sema`, beside the check that uses it.

`AGENTS.md`'s "one crate a compiler stage" becomes "a crate where data crosses in one direction"
when the first of these lands.

## Base data types

Declarations without bodies; a comment names the file. A variant list ending in `…` is completed
in the batch that brings the feature, one variant a form of `DESIGN.md`. An id alias is `Id` of
its row: `DefId = Id<Def>`, `ModuleId`, `PackageId`, `ExprId`, `BindingId`, `LocalId`, `BlockId`.
A small type that a declaration names and this document does not declare, as `Scalar`,
`ExternCall`, `Callee`, `Frame`, `Import`, `Pat` or `RelocationKind`, is declared in the batch
that brings its owner.

### `hyperion_collections`

```rust
// id.rs — the index of one `T` in the table that holds it. Stored as index + 1, so
// `Option<Id<T>>` is 4 bytes. `new` asserts `index < u32::MAX`.
pub struct Id<T: ?Sized> { raw: NonZero<u32>, marker: PhantomData<fn() -> T> }
impl<T: ?Sized> Id<T> { pub const fn new(index: u32) -> Self; pub const fn index(self) -> u32; }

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
pub struct BitSet<T> { words: Vec<u64>, marker: PhantomData<fn() -> T> }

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

// slice_interner.rs — each distinct slice once, in one buffer.
pub struct SliceInterner<T> { items: Vec<T>, ends: Vec<u32>, index: IdTable }
impl<T: Hash + Eq + Copy> SliceInterner<T> { pub fn intern(&mut self, slice: &[T]) -> Id<[T]>; }

// str_interner.rs — each distinct string once, in one `String`, so a lookup returns `&str` unchecked.
pub struct StrInterner { text: String, ends: Vec<u32>, index: IdTable }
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

### `hyperion_source`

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
pub struct Span { pub start: u32, pub end: u32 }           // bytes, in one file
pub struct Location { pub file: FileId, pub span: Span }
// diagnostic.rs — what a person or tool reads about one error.
pub struct Diagnostic { pub message: String, pub location: Location, pub notes: Vec<Note> }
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

### `hyperion_syntax`

```rust
// token.rs
#[repr(u8)] pub enum TokenKind { Ident, Int, Float, Char, StrStart, StrText, StrEnd, SubstOpen, SubstClose, Newline, KwFn, KwLet, KwMut, /* … */ Eof, Invalid }
pub struct Token { pub kind: TokenKind, pub start: u32 }
pub type TokenId = Id<Token>;
// tokens.rs — struct of arrays; a token's end is found by lexing it again from `start`.
pub struct Tokens { kinds: Vec<TokenKind>, starts: Vec<u32> }
impl Tokens { pub fn lex(text: &str) -> Self; pub fn get(&self, id: TokenId) -> Token; pub fn text<'t>(&self, text: &'t str, id: TokenId) -> &'t str; }

// node.rs — a decoded row. `Ast::node` builds it from the columns; nothing stores it.
pub enum Node {
    File { items: NodeList },
    Fn { name: TokenId, generics: NodeList, params: NodeList, ret: Option<NodeId>, uses: NodeList, body: Option<NodeId> },
    Struct { name: TokenId, generics: NodeList, fields: NodeList },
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
// ast.rs — struct of arrays: kind, main token and two words per node; lists of children in
// `lists`, the fields of a node with more than two in `extra`.
pub struct Ast { tokens: Tokens, kinds: Vec<NodeKind>, main_tokens: Vec<TokenId>, data: Vec<[u32; 2]>, lists: ListPool<Node>, extra: Vec<u32>, errors: Vec<SyntaxError> }
impl Ast {
    pub fn parse(text: &str) -> Self;                 // a source file. Total: any text gives a tree and its errors
    pub fn parse_manifest(text: &str) -> Self;        // `key = value` lines, the values by the expression parser
    pub fn root(&self) -> NodeId;
    pub fn node(&self, id: NodeId) -> Node;
    pub fn span(&self, id: NodeId) -> Span;
    pub fn errors(&self) -> &[SyntaxError];
    pub fn dump(&self, text: &str, out: &mut String);
}
// error.rs
pub enum SyntaxError { Expected { expected: Expected, found: TokenKind, at: Span }, UnterminatedString { at: Span }, InvalidCharacter { at: Span }, TooDeep { at: Span }, /* … */ }
// lexer.rs, parser.rs — private: `Lexer` and `Parser`, one run each.
```

- **A node stores no span**: it has a main token, and `Ast::span` walks to its first and last
  token, as Zig does. Comments are not tokens; a formatter reads them from the text between two.
- **A string with substitutions is lexed in pieces**, `StrStart`, text, `SubstOpen`, the
  expression's own tokens, `SubstClose`, `StrEnd`, so the parser sees one token stream with true
  offsets. `DESIGN.md` forbids a string literal inside a substitution, so the lexer's mode is one
  bit.
- **The parser is hand-written recursive descent with a Pratt loop for operators**, and recovers
  at a `Newline`, a closing brace or an item keyword, so one run reports every syntax error
  (research: Syntax). A tree with `Error` nodes is still checked: an `Error` node has the type
  `TyKind::Error`, which matches every type and reports nothing.

### `hyperion_sema`

```rust
// program.rs — everything known about the packages being compiled. The one owner.
#[derive(Default)]
pub struct Program {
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
    errors: Vec<SemaError>,
}
impl Program {
    pub fn add_package(&mut self, name: &str, manifest: SourceFile) -> PackageId;                    // parses it
    pub fn add_dependency(&mut self, from: PackageId, name: &str, to: PackageId);
    pub fn add_module(&mut self, package: PackageId, path: &[&str], file: SourceFile) -> ModuleId;   // parses it
    pub fn check(&mut self);                            // every definition, every instance reached, their layouts
    // Reads:
    pub fn files(&self) -> &Table<SourceFile>;
    pub fn ast(&self, file: FileId) -> &Ast;
    pub fn errors(&self) -> &[SemaError];
    pub fn entry(&self, package: PackageId) -> Option<InstanceId>;               // its `fn main`, after a `check` with no error
    pub fn bodies(&self) -> impl Iterator<Item = (BodyKey, &Mir)>;               // each checked without error
    pub fn mir(&self, instance: InstanceId) -> Result<InstanceMir<'_>, MirError>;
    pub fn layout(&self, ty: TyId) -> Option<&Layout>;
}
pub struct InstanceMir<'p> { pub mir: &'p Mir, pub args: ArgsId }   // `args` is empty where the `Mir` is the instance's own
pub enum MirError { Pending, Failed(Reported) }         // `Pending` only before `check` returns
pub enum Lazy<T> { Pending, Running, Done(Result<T, Reported>) }
pub struct Reported(());                                // an error is already in `errors`

// package.rs
pub type Symbol = Id<str>;
pub type PathId = Id<[Symbol]>;
pub struct Package { name: Symbol, manifest_file: FileId, manifest: Result<Manifest, Reported>, modules: IndexMap<PathId, ModuleId>, dependencies: IndexMap<Symbol, PackageId> }
// manifest.rs — what `package.hype` states, read from its tree once.
pub struct Manifest { unsafe_code: UnsafeCode }
pub enum UnsafeCode { Refused, Allowed }
pub enum ManifestError { UnknownKey { at: Span }, DuplicateKey { at: Span }, ExpectedBool { at: Span } }
// module.rs — one file.
pub struct Module { package: PackageId, path: PathId, file: FileId, items: IndexMap<Symbol, DefId>, imports: IndexMap<Symbol, Import> }
// def.rs
pub struct Def { kind: DefKind, name: Symbol, module: ModuleId, parent: Option<DefId>, node: NodeId, visibility: Visibility }
pub enum DefKind { Fn, ExternFn, Struct, Enum, Variant, Trait, Impl, Comptime, Closure, /* … */ }
pub enum Visibility { Private, Public }

// ty.rs
pub type TyId = Id<TyKind>;
pub enum TyKind {
    Bool, Char, Int(IntTy), Float(FloatTy), Str, Unit, Never,
    Type,                                               // what a type is, at comptime
    Ref { mutability: Mutability, pointee: TyId },
    RawPtr { mutability: Mutability, pointee: TyId },
    Slice(TyId),
    Adt { def: DefId, args: ArgsId },                   // a struct or an enum, `Array[T, N]` and `Option[T]` among them
    Tuple(FieldsId),                                    // named fields, in order
    Fn { params: TysId, ret: TyId, effects: EffectsId },// `fn(&T) -> bool uses Out`
    FnItem { def: DefId, args: ArgsId },                // a named function or a closure, zero-sized
    Dyn(TraitRef),
    Param(u32),                                         // a generic parameter, by position
    Infer(InferVar),                                    // inside one body's inference only
    Error,                                              // already reported; matches every type
}
pub enum IntTy { Bits { signedness: Signedness, width: BitWidth }, Isize, Usize }
pub struct BitWidth(NonZero<u8>);                       // 1 to 64; `new` is the one way in
pub enum Signedness { Signed, Unsigned }
pub enum FloatTy { F32, F64 }
pub enum Mutability { Shared, Mutable }
pub enum Arg { Ty(TyId), Value(ValueId) }               // a generic argument
pub type ArgsId = Id<[Arg]>;
pub type TysId = Id<[TyId]>;
pub type EffectsId = Id<[DefId]>;                       // sorted, each once
// signature.rs — what a function's declaration states.
pub struct Signature { generics: u32, params: TysId, ret: TyId, effects: EffectsId }
// instance.rs
pub struct Instance { def: DefId, args: ArgsId }
pub type InstanceId = Id<Instance>;
pub enum BodyKey { Def(DefId), Instance(InstanceId) }   // `Instance` for a function that uses reflection

// value.rs — a comptime value a type can name: a tree of scalars, so equal values are one id.
pub type ValueId = Id<Value>;
pub enum Value { Int { ty: IntTy, bits: u64 }, Bool(bool), Char(char), Unit, Type(TyId), Aggregate { ty: TyId, fields: ValuesId }, /* … */ }

// hir.rs — one body, typed. Built by `Checker`, read by `Lowerer`, then dropped.
pub struct Hir { exprs: Table<Expr>, tys: SideTable<Expr, TyId>, nodes: SideTable<Expr, NodeId>, lists: ListPool<Expr>, bindings: Table<Binding>, pats: Table<Pat>, root: ExprId }
pub struct Binding { name: Symbol, ty: TyId, mutability: Mutability }   // a `let`, a `mut`, a parameter
pub enum Expr { Literal(ValueId), Binding(BindingId), Call { callee: Callee, args: IdList<Expr> }, Field { base: ExprId, field: u32 }, Ref { mutability: Mutability, place: ExprId }, Move(ExprId), Drop(ExprId), Block { stmts: IdList<Expr>, tail: Option<ExprId> }, If { cond: ExprId, then: ExprId, otherwise: Option<ExprId> }, /* … */ Error }

// mir.rs — one body, as a control-flow graph. A panic ends the program, so no edge unwinds.
pub struct Mir { blocks: Table<Block>, statements: Vec<Statement>, nodes: Vec<NodeId>, locals: Table<Local>, projections: SliceInterner<Projection>, param_count: u32 }
pub struct Block { statements: Range<u32>, terminator: Terminator, node: NodeId }   // `nodes[i]` is where `statements[i]` was written
pub struct Local { ty: TyId, binding: Option<Symbol> }
pub enum Statement { Assign(Place, Rvalue), StorageLive(LocalId), StorageDead(LocalId) }
pub enum Terminator {
    Goto(BlockId),
    Switch { value: Operand, cases: SwitchId, otherwise: BlockId },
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
pub enum PanicKind { Overflow, DivisionByZero, IndexOutOfBounds, /* … */ }

// layout.rs
pub struct Layout { size: u64, align: u32, fields: FieldOffsetsId, shape: Shape }

// memory.rs — the interpreter's memory, as rustc's: bytes, which of them are set, and where pointers sit.
pub struct Memory { allocations: Table<Allocation> }
pub struct Allocation { bytes: Vec<u8>, init: BitSet<u8>, pointers: Vec<(u32, Pointer)>, align: u32, mutability: Mutability }
pub struct Pointer { origin: Origin, offset: u64 }
pub enum Origin { Global(Id<Allocation>), Machine(Id<Allocation>), /* … */ }   // in `Program::globals`, or in the running `Machine`

// machine.rs — one run of the interpreter. An explicit stack, so depth is bounded and a run can pause.
pub struct Machine { memory: Memory, frames: Vec<Frame>, fuel: u64 }
pub enum Outcome { Returned(Pointer), Panicked(PanicKind), Extern(ExternCall), Needs(Need), OutOfFuel, TooDeep }
pub enum Need { Mir(InstanceId), Layout(TyId) }
impl Machine {
    pub fn new(fuel: u64) -> Self;
    pub fn call(&mut self, instance: InstanceId, args: &[Scalar]);
    pub fn run(&mut self, program: &Program) -> Outcome;
    pub fn resume(&mut self, result: Scalar);            // after `Outcome::Extern`, with what the caller did
    pub fn memory(&mut self) -> &mut Memory;             // for the caller answering an external call
}

// error.rs
pub enum SemaError { Manifest { file: FileId, error: ManifestError }, Unresolved { name: Symbol, at: Location }, Mismatch { expected: TyId, found: TyId, at: Location }, Cycle { def: DefId, at: Location }, /* … */ }
```

Files of the crate, each after the ones it uses; a pass is a private type with the `&mut Program`
it works on:

```text
manifest → package, module, def → ty, signature, instance, value → program
→ collect (Collector) → resolve (Resolver) → check/ (Checker, → hir) → mir → lower (Lowerer)
→ layout → memory → machine → comptime
check → comptime                                        the one cycle
```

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
- **The interpreter reads the program and never changes it.** `Machine::run` takes `&Program` and
  returns when it needs something from outside: `Outcome::Extern` for an external call, which the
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
  reference in a `Mir` its region and derives a signature's relations from `DESIGN.md`'s four
  rules.

### `hyperion_borrowck`

```rust
pub fn check(program: &Program) -> Vec<BorrowError>;     // every body of `Program::bodies`
pub enum BorrowError { UseAfterMove { .. }, BorrowedWhileMutable { .. }, OutlivesOwner { .. }, NotClosed { .. }, /* … */ }
```

Moves and must-close values are one forward dataflow over `Mir`, as Austral's linearity check;
regions are RFC 2094's (research: Semantics, Pipeline). Its tables are designed in its batch.

### `hyperion_link` and `hyperion_codegen`

```rust
// hyperion_link
pub struct Target { pub arch: Arch, pub os: Os }
pub enum Arch { Aarch64, X86_64 }
pub enum Os { Linux, Macos, Windows }
// object.rs — all code in one buffer and all data in another; a function or a datum is a run.
pub struct Object { code: Vec<u8>, functions: Table<Function>, data: Vec<u8>, datums: Table<Datum>, relocations: Vec<Relocation>, entry: Id<Function> }
pub struct Function { pub code: Range<u32> }
pub struct Datum { pub bytes: Range<u32>, pub align: u32, pub mutability: Mutability }
pub struct Relocation { pub offset: u32, pub kind: RelocationKind, pub target: SymbolRef, pub addend: i64 }
pub enum SymbolRef { Function(Id<Function>), Datum(Id<Datum>) }
impl Object { pub fn link(&self, target: Target) -> Result<Vec<u8>, LinkError>; }
pub enum LinkError { Unsupported(Target), TooLarge, /* … */ }

// hyperion_codegen
pub fn compile(program: &Program, entry: InstanceId, target: Target) -> Result<Object, CodegenError>;
```

`Target` is a sum of what exists; a pair no backend handles is `Unsupported`, a case of the API
and not a hole. `Mutability` here is `hyperion_link`'s own, whether the loader maps a datum
read-only. Everything inside the two crates, instruction selection, registers, the calling
convention, the startup code, is designed in the backend's batch.

### `hyperion_driver`

```rust
// command.rs — the command line, parsed once.
pub(crate) enum Command { Check { package: PathBuf }, Interpret { package: PathBuf }, Build { package: PathBuf, output: Option<PathBuf> }, Run { package: PathBuf } }
impl Command { pub(crate) fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, UsageError>; }
// session.rs — one run of `hype`: the program, and every read and write.
pub(crate) struct Session { program: Program, borrow_errors: Vec<BorrowError> }
impl Session {
    pub(crate) fn load(&mut self, package: &Path) -> Result<PackageId, LoadError>;
    pub(crate) fn check(&mut self);                                       // `Program::check`, then the borrow checker
    pub(crate) fn report(&self) -> ExitCode;                              // every error, in the one order
    pub(crate) fn entry(&self, package: PackageId) -> Result<InstanceId, NoMain>;
    pub(crate) fn interpret(&self, entry: InstanceId) -> ExitCode;        // owns the `Machine` of the run
    pub(crate) fn build(&self, entry: InstanceId, target: Target) -> Result<Vec<u8>, BuildError>;
}
// error.rs
pub(crate) enum LoadError { Io { path: PathBuf, source: io::Error }, NotUtf8 { path: PathBuf }, Source { path: PathBuf, source: SourceError } }
pub(crate) struct NoMain { pub(crate) package: PackageId }               // `interpret`, `build` and `run` need a `fn main`
pub(crate) enum BuildError { Codegen(CodegenError), Link(LinkError) }
```

## Ownership

```text
main                                                    hyperion_driver
└─ owns Session
   ├─ owns Program                                      hyperion_sema
   │  ├─ owns Table<SourceFile>                         text, read once
   │  ├─ owns SideTable<SourceFile, Ast>                one tree a file
   │  ├─ owns StrInterner, SliceInterner<Symbol>        handle Symbol, PathId
   │  ├─ owns Table<Package>, Table<Module>, Table<Def> handle PackageId, ModuleId, DefId
   │  ├─ owns Interner<TyKind>, Interner<Value>, SliceInterner<Arg>, Interner<Instance>
   │  ├─ owns SideTable<Def, Lazy<Signature>>
   │  ├─ owns IndexMap<BodyKey, Lazy<Mir>>
   │  ├─ owns IndexMap<TyId, Layout>
   │  ├─ owns Memory                                    comptime results; handle Origin::Global
   │  └─ owns Vec<SemaError>
   └─ owns Vec<BorrowError>

Checker (one body)                                      hyperion_sema, inside Program::check
├─ borrows &mut Program, for the check of the body
└─ owns Hir ─ moved to Lowerer, dropped when the Mir is built

Machine (one comptime evaluation, or one `hype interpret`)
├─ borrows &Program, for each `run`
└─ owns Memory, Vec<Frame>                              handle Origin::Machine
```

Nothing is shared. Every cross-reference is an id into a table `Program` owns, and no table
removes a row. A comptime evaluation owns its `Machine` for its duration; what its result reaches
is copied into `Program::globals`, pointers rewritten from `Origin::Machine` to `Origin::Global`,
and the `Machine` is dropped.

Threads: none at first. The shape leaves one place for them: `hyperion_codegen` per function over
the `&Program` that `check` leaves. Parsing per file is a function of text alone, `Ast::parse`,
and moves out of `Program::add_module` to run beside it when a measurement asks.

## Calls

```text
hype check <dir>                                        hyperion_driver
├─ Session::load(&mut self, &Path) -> Result<PackageId, LoadError>          [I/O: reads package.hype and every .hype under src/]
│  ├─ SourceFile::new(String, String) -> Result<SourceFile, SourceError>
│  ├─ Program::add_package(&mut self, &str, SourceFile) -> PackageId
│  │  └─ Ast::parse_manifest(&str) -> Ast               then its keys → Manifest
│  └─ Program::add_module(&mut self, PackageId, &[&str], SourceFile) -> ModuleId
│     └─ Ast::parse(&str) -> Ast
│        └─ Tokens::lex(&str) -> Tokens
├─ Session::check(&mut self)
│  ├─ Program::check(&mut self)
│  │  ├─ Collector, Resolver                            each module's items and imports
│  │  ├─ signature of a definition                      on demand, once
│  │  ├─ body(BodyKey)                                  on demand, once: fills `mirs`
│  │  │  ├─ Checker: Ast → Hir
│  │  │  │  └─ comptime::eval(&mut Program, &Hir, ExprId) -> Result<Id<Allocation>, Reported>
│  │  │  │     ├─ Lowerer: the expression → Mir
│  │  │  │     └─ loop Machine::run(&mut self, &Program) -> Outcome
│  │  │  │        └─ on Outcome::Needs: body or layout of what it names, then run again
│  │  │  └─ Lowerer: Hir → Mir
│  │  └─ instances reached from every non-generic function: body and layouts of each
│  └─ hyperion_borrowck::check(&Program) -> Vec<BorrowError>
└─ Session::report(&self) -> ExitCode                   [I/O: stderr]
   └─ Diagnostic::render(&self, &Table<SourceFile>, &mut String)

hype interpret <dir>          = check; with no error:
├─ Session::entry(&self, PackageId) -> Result<InstanceId, NoMain>
│  └─ Program::entry(&self, PackageId) -> Option<InstanceId>
└─ Session::interpret(&self, InstanceId) -> ExitCode
   └─ loop Machine::run(&mut self, &Program) -> Outcome
      └─ on Outcome::Extern: the call's I/O, Machine::memory, Machine::resume   [I/O]

hype build <dir>              = check; with no error:
├─ Session::entry(&self, PackageId) -> Result<InstanceId, NoMain>
├─ Session::build(&self, InstanceId, Target) -> Result<Vec<u8>, BuildError>
│  ├─ hyperion_codegen::compile(&Program, InstanceId, Target) -> Result<Object, CodegenError>
│  │  └─ Program::mir(&self, InstanceId), Program::layout(&self, TyId)   per instance reached from `main`
│  └─ Object::link(&self, Target) -> Result<Vec<u8>, LinkError>
└─ fs::write                                            [I/O: one write]

hype run <dir>                = build; then
└─ process::Command::status                             [I/O: runs the executable]
```

## Bounds

| What | Bound | At the bound |
|---|---|---|
| One source file | under 4 GiB, as offsets are `u32` | `SourceError::TooLarge` |
| Rows of one table | under 2³² − 1 | an assert: syntax tables are bounded by the file, the rest by the limits below |
| Nesting the parser recurses into | 256 | `SyntaxError::TooDeep` |
| Instantiation depth of generics | 128 | a `SemaError` naming the chain |
| Comptime evaluations waiting on each other | 128 | a `SemaError` naming the chain |
| Interpreter frames | 10 000 | `Outcome::TooDeep` |
| Interpreter steps of one comptime evaluation | `fuel`, 100 million | `Outcome::OutOfFuel`, reported with the limit |

Each number is a constant beside the code it limits, with this reason: large enough that written
code does not reach it, small enough that the failure is an error message and not a hang or a
stack overflow. `hype interpret` runs a program with `fuel` at `u64::MAX`: a program may run as
long as it likes.

## Tests

- **Unit tests compare values**: a token list, an error enum, a `Mir` built by hand, the exact
  bytes of an instruction or an ELF header.
- **A corpus is a folder of `.hype` files with the expected output beside each**, and one test
  per folder runs them all and lists every mismatch. `HYPE_BLESS=1` rewrites the expectations,
  to be read in the diff. As rustc's UI tests and rust-analyzer's parser tests (research: Tests).
  `hyperion_corpus` holds the walk, the comparison and the rewrite. Folders: `syntax/` in
  `hyperion_syntax` (`.ast`, or `.err` for a file that must fail), `check/` in `hyperion_sema`
  (`.err`, empty when it must pass), `run/` in `hyperion_driver` (`.out`: what the program printed
  and how it ended).
- **Each `run/` case runs on the interpreter and on every backend the host can execute**, and
  all must give the expected output: two implementations checking each other.
- **The parser is total**: a test feeds it a fixed pseudo-random sequence of mutated corpus files
  and requires a tree and no panic.

## Out of scope

Each waits for its own proposal, after what it stands on: an optimizing backend (an SSA form, a
register allocator, inlining), a second architecture and the other executable formats, debug
info, packages and fetching, the formatter, a test runner, threads, a language server.

## Open questions

None is open for batches 1 to 5. For the later ones `DESIGN.md` does not say; each is answered
in its batch's own proposal.

- **Native code (batch 6).** How a library reaches the operating system: `DESIGN.md` shows
  `extern fn write`, a C library's function, which a static Linux executable does not have. Either
  the compiler supplies system calls as an intrinsic, as Go and Zig do on Linux, or every
  executable links the system's C library.
- **Ownership (batch 7).** How a type declares its destructor. Whether a value may be moved on one
  branch and not the other. Whether a method call borrows its receiver by itself, as
  `v.push(4)` and `q.hp -= 10` suggest.
- **Enums (batch 8).** Which patterns exist beyond those `DESIGN.md` shows: `_`, a literal, an
  alternative, a guard. Until then the parser takes the shown ones alone.
- **Traits (batch 9).** How the compiler finds `Option`, `Result`, `Array`, `Copy`, `From`, `Show`,
  `Box` and the operator traits in a library that is not built in. How `Vec[T]` gets its default
  allocator argument. What `for` iterates over.
- **Effects and the library (batch 10).** How an effect is declared and what `with Fs = x`
  requires of `x`. Which implementation a closure's effect uses when the function it is passed
  to installs another. Whether comptime code may have effects. How a program panics on purpose.
  Whether a struct's layout is promised to `unsafe` code.

# Part 2: Plan

Each batch leaves the gate green and ends at a command that does something new. Batches 1 to 5
are itemized; a later batch opens with its questions above and gets its items then, in a proposal
of its own that replaces this entry, as its shapes depend on those answers. Whoever lands an item
deletes it.

## Batch 1: Foundations

Crates `hyperion_collections`, `hyperion_source`.

- [ ] `hyperion_collections`: `Id`, `Table`, `SideTable`, `IdList`, `ListPool`, `BitSet`,
  `FxHasher`, `IdTable`, `IndexMap`, `Interner`, `SliceInterner`, `StrInterner`, as declared.
  Tests: ids round-trip at 0 and at the last index; `Option<Id<T>>` is 4 bytes; the model test of
  `IndexMap` against `BTreeMap`, across a growth of the table; an interner returns one id for
  equal values and distinct ids otherwise, and iterates in insertion order.
- [ ] `hyperion_source`: `SourceFile`, `LineCol`, `Span`, `Location`, `Diagnostic`, `Note`,
  `render`. Tests: line and column at the first byte, after the last newline, inside a multi-byte
  character; a file with no newline; `\r\n`; the exact rendered text for a one-line span, a span
  across lines, a span at end of file, a note with a place and one without.
- [ ] Workspace: `unsafe_code = "forbid"`; `#![no_std]` in each stage crate, with `extern crate
  std` in its tests alone; the `gate-doctest` alias and its CI step, as
  `AGENTS.md` asks with the first library.
- [ ] `AGENTS.md`: the crate table, the rule that a stage does no I/O, the layering.

## Batch 2: Lexer

Crate `hyperion_syntax`.

- [ ] `Tokens::lex` over every token of `DESIGN.md` and of Language above: the `Newline` rule,
  strings in pieces, numbers and their suffixes, escapes, `//`. Tests: the exact token list of
  each `DESIGN.md` example; each token that ends a statement and each that does not, at a line
  end, and `.`, `)` and `]` at a line start; every number form, `5u8` and `0x1_f32` among them;
  each escape and an unknown one; a string open at its line end; a byte that starts no token.

## Batch 3: Parser and the first `hype`

Crates `hyperion_corpus`, `hyperion_sema`.

- [ ] `Ast`, `Node`, `Ast::parse` for every form of `DESIGN.md` as Language above amends it,
  with recovery; `Ast::dump`. Tests beside the corpus: the tree of each precedence pair, of
  `a < b < c` as an error, of `if x == limit { }`, of `Point(x: 0)` and `f(x)`.
- [ ] `hyperion_corpus`: walk a folder, compare each case with its expectation, collect every
  mismatch, rewrite under `HYPE_BLESS=1`.
- [ ] `syntax/` corpus: one case per form and per error; the totality test.
- [ ] `hyperion_sema`: `Program` with its files, trees, packages and modules alone:
  `add_package`, `add_module`, `files`, `ast`, `errors`; `Ast::parse_manifest`, `Manifest`,
  `ManifestError`. Tests: an empty manifest, `unsafe = true`, `unsafe = false`, an unknown key,
  a key twice, a value that is no `bool`.
- [ ] `hyperion_driver`: `Command`, `Session::load`, `Session::report`, and `hype check` printing
  syntax errors and setting the exit status. The `expect` on `main` goes.

## Batch 4: The first checker slice

Integers of every width, floats, `bool`, unit, structs and their values, functions, `extern fn`,
`unsafe` blocks and their refusal in a package that does not allow them, `let` and `mut`,
operators, `if`, `while`, `loop`, `break`, `continue`, `return`, modules, `use` and `pub`, the
unused-result error and `.drop()` on a value that needs no cleanup.

- [ ] `Package`, `Module`, `Def`, `Collector`, `Resolver`: items, `use`, dotted paths, visibility.
- [ ] `TyKind`, `Signature`, `Lazy`, `Reported`; signatures and struct fields on demand; the
  cycle error.
- [ ] `Hir`, `Expr`, `Binding`, `Checker`: a body with local inference; `SemaError` and its
  `Diagnostic`. Tests: a literal typed by each place Language names and refused with none; a
  literal out of its type's range at the widths 1, 7, 8 and 64; `i0` and `u65` unresolved, `i1`
  refused as a declared name.
- [ ] `check/` corpus: one case per error and per accepted form; `hype check` reports them, in
  the one order.

## Batch 5: `Mir` and the interpreter

- [ ] `Mir` and its parts, `Lowerer`, `Mir::dump`; `Program::check` leaves a `Mir` for every
  body. Tests: the exact `Mir` of a straight line, an `if`, a `while`, a `loop` with `break`, a
  call, a struct field assigned.
- [ ] `Layout` for numbers, `bool`, unit and structs, fields in declared order at their
  alignment. Tests: the exact size, alignment and offsets of each, an empty struct and a nested
  one among them; the storage of the widths 1, 8, 9, 16, 17, 32, 33 and 64.
- [ ] `Memory`, `Allocation`, `Pointer`, `Machine`, `Outcome`. Tests: the exact outcome of an
  overflow in each operation at both ends of the widths 1, 7, 8, 9, 63 and 64, signed and unsigned, a division by zero, a recursion past
  10 000 frames, a loop past its fuel, a read of bytes never set.
- [ ] `Session::entry`, `Session::interpret`, `hype interpret`, and the `run/` corpus on the
  interpreter. `main` takes nothing until batch 10 gives it the heap. A case
  prints through one external function the caller answers, `extern fn debug_i64(x: i64)`, until a
  library can print; the cost is that function, deleted in batch 10.

## Batch 6: The first native executable

`Mir` → aarch64 machine code, `Object`, the ELF writer, `hype build` and `hype run`, and an arm64
Linux lane in CI, which is where a `run/` case runs natively. The startup code, the panic code
and `debug_i64` are written through the backend's own assembler. Every `run/` case passes on the
backend and the interpreter alike. This is the riskiest part of the project and comes as early as a program
exists to compile, as Ghuloum grows a compiler (research: Backends).

## Batch 7: References and ownership

`&` and `&mut`, moves and `.move()`, copy types, `.drop()`, destructors, slices and `Str`, the
lifetime rules of signatures, `hyperion_borrowck`.

## Batch 8: Enums and errors

Enums, `match` and its exhaustiveness, named tuples, `Option` and `Result`, `?`, `fail`, `else`,
`catch`, `if let`, `defer`.

## Batch 9: Generics and traits

Generic functions and types with type and value arguments, `Array[T, N]`, instances, traits and
impls, method lookup, associated types, operator overloading, `dyn`, closures and their types,
`for`.

## Batch 10: Effects and the library

`uses` and its check, `with`, allocators and `Heap`, raw pointers, `Fmt` and `Show`, a first
standard library as a package from a local folder, printing through it.

## Batch 11: Comptime

`comptime` bindings, values in types, `comptime if` and `for`, reflection, derived types, `@derive`,
markers.
