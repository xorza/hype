# Proposal: compiler architecture and implementation plan (2026-12-21)

Covers the crates of the compiler, their base data types, who owns and who calls whom, and the
order the work lands in. Facts and sources are in
`.notes/research/2026-12-21-compiler-architecture.md`, cited below as "research". `DESIGN.md` is the
language; where it is silent the question is listed under **Open questions** and not answered here.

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
  operands, where moves, drops, `defer`, overflow checks and `?` are explicit. As rustc's
  AST, THIR and MIR (research: Pipeline). Refused: type checking straight into `Mir`, which
  leaves the checker building a graph while it still infers types; a second tree between `Ast`
  and `Hir` for name resolution alone, which Hyperion does not need, as it has no macros and no
  glob imports.
- **`Mir` is the one definition of what a program does.** The borrow checker, the interpreter and
  the backend all read it, so drop order, `defer` order and overflow are decided once. Refused:
  an interpreter over `Hir`, a second implementation of those rules beside the lowering.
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
- **Types and expressions share one grammar**, as in Zig (research: Syntax). `Vec[i32]`,
  `Array[u8, 64]`, `players[i]`, `[u8]` and `[1, 2, 3]` parse the same way, and the checker
  decides which is a type. Refused: a separate type grammar, where the parser must know whether
  each argument in `[...]` is a type or a value before names are resolved.
- **The lexer ends statements**, by `DESIGN.md`'s rule word for word: it emits a `Newline` token
  at a line end unless the last token is a binary operator, a comma or an open bracket, or the
  next token is a dot. As Go inserts semicolons (research: Syntax). Refused: a flag on each token
  that the parser reads where it sees fit, which spreads one rule over every statement form.
- **Generic code is checked once and instantiated by substitution**, except a function that uses
  reflection, which `DESIGN.md` checks per type: that one has an `Hir` and a `Mir` per instance.
  A consumer asks for the `Mir` of an instance and does not see the difference.
- **No `unsafe` Rust.** `unsafe_code = "forbid"` joins the workspace lints: the interpreter's
  memory is a `Vec<u8>`, and nothing else needs it.

## Crates

| Crate | Holds | Uses |
|---|---|---|
| `hyperion_collections` | Typed ids and tables, bit sets, the hasher, the ordered map, interners | — |
| `hyperion_source` | Source files, spans, line and column | collections |
| `hyperion_diagnostics` | The report a person or tool reads, and its text form | source |
| `hyperion_syntax` | Lexer, `Tokens`, parser, `Ast`, the tree dump | collections, source, diagnostics |
| `hyperion_sema` | `Program`: definitions, types, `Hir`, `Mir`, layout, the interpreter, comptime | syntax and below |
| `hyperion_borrowck` | Moves, must-close values, regions, over `Mir` | sema |
| `hyperion_link` | Code and data with relocations → the bytes of an executable; one file a format | collections |
| `hyperion_codegen` | The instances a program needs, `Mir` → machine code, one folder an architecture | sema, link |
| `hyperion_driver` | `hype`: the command line, files, packages, the order of stages, printing | all |
| `hyperion_corpus` | Test support: a folder of cases with expected output beside each | — |

```text
hyperion_collections → hyperion_source → hyperion_diagnostics → hyperion_syntax → hyperion_sema
                     ↘ hyperion_link ──────────────────────────────────────────→ hyperion_codegen
hyperion_sema → {hyperion_borrowck, hyperion_codegen} → hyperion_driver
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
- **`hyperion_source` and `hyperion_diagnostics` stay two crates**: a position in text, and a
  report about it. The backend crates use neither.
- **Later crates, each with its own proposal**: `hyperion_fmt` (the formatter, over `Ast` and the
  comments between tokens, as `zig fmt`), `hyperion_package` (manifest, versions, fetching).

`AGENTS.md`'s "one crate a compiler stage" becomes "a crate where data crosses in one direction"
when the first of these lands.

## Base data types

Declarations without bodies. A variant list ending in `…` is completed in the batch that brings
the feature, one variant a form of `DESIGN.md`.

### `hyperion_collections`

```rust
// id.rs — the index of one `T` in the table that holds it. Stored as index + 1, so
// `Option<Id<T>>` is 4 bytes. `new` asserts `index < u32::MAX`.
pub struct Id<T> { raw: NonZero<u32>, marker: PhantomData<fn() -> T> }
impl<T> Id<T> { pub const fn new(index: u32) -> Self; pub const fn index(self) -> u32; }

// table.rs — rows of `T`, in the order pushed. `Index<Id<T>>`, `IntoIterator for &Table<T>`.
pub struct Table<T> { rows: Vec<T> }
impl<T> Table<T> { pub fn push(&mut self, row: T) -> Id<T>; pub fn len(&self) -> u32; pub fn ids(&self) -> impl Iterator<Item = Id<T>>; }

// side_table.rs — one `V` for each row of a `Table<T>`: types beside expressions, an `Ast` beside a file.
pub struct SideTable<T, V> { values: Vec<V>, marker: PhantomData<fn() -> T> }

// list_pool.rs — every list of ids of one kind in one buffer; a list is a run of it.
pub struct IdList<T> { start: u32, len: u32, marker: PhantomData<fn() -> T> }
pub struct ListPool<T> { ids: Vec<Id<T>> }
impl<T> ListPool<T> { pub fn push(&mut self, ids: &[Id<T>]) -> IdList<T>; }   // `Index<IdList<T>>` gives `&[Id<T>]`

// bit_set.rs
pub struct BitSet<T> { words: Vec<u64>, marker: PhantomData<fn() -> T> }

// fx_hasher.rs — rustc's Fx hash; `core::hash::Hasher`.
pub struct FxHasher { hash: u64 }

// id_table.rs — open addressing over ids alone; the caller hashes and compares through the id.
pub(crate) struct IdTable { slots: Vec<u32>, len: u32 }

// index_map.rs — a map that iterates in insertion order. `IndexSet<K>` beside it.
pub struct IndexMap<K, V> { entries: Vec<(K, V)>, index: IdTable }

// interner.rs — each distinct value once; equal values get one id.
pub struct Interner<T> { rows: Table<T>, index: IdTable }
impl<T: Hash + Eq> Interner<T> { pub fn intern(&mut self, value: T) -> Id<T>; }

// slice_interner.rs — each distinct slice once, in one buffer. Strings are `SliceInterner<u8>`.
pub struct SliceInterner<T> { items: Vec<T>, ends: Vec<u32>, index: IdTable }
impl<T: Hash + Eq + Copy> SliceInterner<T> { pub fn intern(&mut self, slice: &[T]) -> Id<[T]>; }
```

- **One generic id, `Id<T>`, typed by the row it names**, as la-arena's `Idx<T>`. Refused: a
  macro that declares each id type, as rustc's `newtype_index!` (research: Data layout): the
  generic states it once, and a macro is for what a generic cannot do.
- **Maps iterate in insertion order**, so no output depends on a hash and nothing sorts before it
  prints. As rustc's index maps and Zig's `ArrayHashMap` (research: Data layout).
- **The hash table is the project's own**: an interner needs a table of ids that hashes through
  the buffer it indexes, which std's `HashMap` cannot do without storing every key twice.
  A model test holds `IndexMap` to `BTreeMap` over a fixed pseudo-random sequence of operations.

### `hyperion_source`

```rust
// source_file.rs — one file's text, read once. `new` refuses text of 4 GiB or more.
pub struct SourceFile { name: String, text: String, line_starts: Vec<u32> }
impl SourceFile {
    pub fn new(name: String, text: String) -> Result<Self, SourceError>;
    pub fn text(&self) -> &str;
    pub fn line_col(&self, offset: u32) -> LineCol;
}
pub type FileId = Id<SourceFile>;
pub struct Span { pub start: u32, pub end: u32 }           // bytes, in one file
pub struct Location { pub file: FileId, pub span: Span }
pub struct LineCol { pub line: u32, pub col: u32 }         // from 0; `col` counts characters
// source_map.rs
pub struct SourceMap { files: Table<SourceFile> }
// error.rs
pub enum SourceError { TooLarge { bytes: u64 } }
```

`name` is the path as the driver shows it. A stage never opens it.

### `hyperion_diagnostics`

```rust
// diagnostic.rs
pub struct Diagnostic { pub code: &'static str, pub message: String, pub primary: Label, pub secondary: Vec<Label>, pub notes: Vec<String> }
pub struct Label { pub location: Location, pub message: String }
impl Diagnostic { pub fn render(&self, sources: &SourceMap, out: &mut impl fmt::Write) -> fmt::Result; }
```

- **A stage's errors are an enum of cases**, in its `error.rs`, each carrying ids and spans, and
  a method turns one into a `Diagnostic`. Tests compare the enum; a person reads the
  `Diagnostic`. Refused: a `Diagnostic` built at the point of the error, which leaves a test
  nothing to match but text.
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
    Call { callee: NodeId, args: NodeList },
    Field { base: NodeId, name: TokenId },            // `a.b`: a field, a method, a variant or a module member
    Bracket { base: NodeId, args: NodeList },         // `a[b]`: an index or generic arguments
    // …
    Error,
}
pub type NodeId = Id<Node>;
pub type NodeList = IdList<Node>;
// ast.rs — struct of arrays: kind, main token and two words per node, lists in `extra`.
pub struct Ast { tokens: Tokens, kinds: Vec<NodeKind>, main_tokens: Vec<TokenId>, data: Vec<[u32; 2]>, lists: ListPool<Node>, extra: Vec<u32>, errors: Vec<SyntaxError> }
impl Ast {
    pub fn parse(text: &str) -> Self;                 // total: any text gives a tree and its errors
    pub fn root(&self) -> NodeId;
    pub fn node(&self, id: NodeId) -> Node;
    pub fn span(&self, id: NodeId) -> Span;
    pub fn errors(&self) -> &[SyntaxError];
    pub fn dump(&self, text: &str, out: &mut impl fmt::Write) -> fmt::Result;
}
// error.rs
pub enum SyntaxError { Expected { expected: Expected, found: TokenKind, at: Span }, UnterminatedString { at: Span }, InvalidCharacter { at: Span }, TooDeep { at: Span }, /* … */ }
```

- **A node stores no span**: it has a main token, and `Ast::span` walks to its first and last
  token, as Zig does. Comments are not tokens; a formatter reads them from the text between two.
- **A string with substitutions is lexed in pieces**, `StrStart`, text, `SubstOpen`, the
  expression's own tokens, `SubstClose`, `StrEnd`, so the parser sees one token stream with true
  offsets. `DESIGN.md` forbids a string literal inside a substitution, so the lexer's mode is one
  bit.
- **The parser is hand-written recursive descent with a Pratt loop for operators**, and recovers
  at a `Newline`, a closing brace or an item keyword, so one run reports every syntax error
  (research: Syntax).

### `hyperion_sema`

```rust
// program.rs — everything known about the packages being compiled. The one owner.
pub struct Program {
    sources: SourceMap,
    asts: SideTable<SourceFile, Ast>,
    symbols: SliceInterner<u8>,
    packages: Table<Package>,
    modules: Table<Module>,
    defs: Table<Def>,
    types: Interner<TyKind>,
    values: Interner<Value>,
    args: SliceInterner<Arg>,
    signatures: SideTable<Def, Lazy<Signature>>,       // and one such table per result: struct fields, trait items, impl headers
    instances: Interner<Instance>,
    hirs: IndexMap<BodyKey, Lazy<Hir>>,
    mirs: IndexMap<BodyKey, Lazy<Mir>>,
    layouts: IndexMap<TyId, Layout>,
    globals: Memory,                                    // comptime results that outlive their evaluation
    errors: Vec<SemaError>,
}
impl Program {
    pub fn new() -> Self;
    pub fn add_package(&mut self, name: &str) -> PackageId;
    pub fn add_dependency(&mut self, from: PackageId, name: &str, to: PackageId);
    pub fn add_module(&mut self, package: PackageId, path: &[&str], file: SourceFile) -> ModuleId;   // parses it
    pub fn check(&mut self);                            // every definition, every instance reached, their layouts
    // After `check`, reads only:
    pub fn errors(&self) -> &[SemaError];
    pub fn entry(&self, package: PackageId) -> Result<InstanceId, Reported>;
    pub fn bodies(&self) -> impl Iterator<Item = (BodyKey, &Mir)>;
    pub fn mir(&self, instance: InstanceId) -> Result<InstanceMir<'_>, Reported>;
    pub fn layout(&self, ty: TyId) -> &Layout;
}
pub struct InstanceMir<'p> { pub mir: &'p Mir, pub args: ArgsId }   // `args` is empty where the `Mir` is the instance's own
pub enum Lazy<T> { Pending, Running, Done(Result<T, Reported>) }
pub struct Reported(());                                // an error is already in `errors`

// def.rs
pub type Symbol = Id<[u8]>;
pub struct Package { name: Symbol, root: ModuleId, dependencies: IndexMap<Symbol, PackageId> }
pub struct Module { package: PackageId, file: FileId, parent: Option<ModuleId>, items: IndexMap<Symbol, DefId>, imports: IndexMap<Symbol, Import> }
pub struct Def { kind: DefKind, name: Symbol, module: ModuleId, parent: Option<DefId>, node: NodeId, visibility: Visibility }
pub enum DefKind { Fn, ExternFn, Struct, Enum, Variant, Trait, Impl, Comptime, Closure }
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
    Fn(SignatureId),                                    // `fn(&T) -> bool uses Out`
    FnItem { def: DefId, args: ArgsId },                // a named function or a closure, zero-sized
    Dyn(TraitRef),
    Param(u32),                                         // a generic parameter, by position
    Infer(InferVar),                                    // inside one body's inference only
    Error,                                              // already reported
}
pub enum Arg { Ty(TyId), Value(ValueId) }               // a generic argument
pub type ArgsId = Id<[Arg]>;
pub struct Signature { params: TysId, ret: TyId, effects: EffectsId }
pub enum Mutability { Shared, Mutable }
pub struct Instance { def: DefId, args: ArgsId }
pub type InstanceId = Id<Instance>;
pub enum BodyKey { Def(DefId), Instance(InstanceId) }   // `Instance` for a function that uses reflection

// value.rs — a comptime value a type can name: a tree of scalars, so equal values are one id.
pub type ValueId = Id<Value>;
pub enum Value { Int { ty: IntTy, bits: u128 }, Bool(bool), Char(char), Unit, Type(TyId), Aggregate { ty: TyId, fields: ValuesId }, /* … */ }

// hir.rs — one body, typed.
pub struct Hir { exprs: Table<Expr>, tys: SideTable<Expr, TyId>, nodes: SideTable<Expr, NodeId>, lists: ListPool<Expr>, locals: Table<Local>, pats: Table<Pat>, root: ExprId }
pub enum Expr { Literal(ValueId), Local(LocalId), Call { callee: Callee, args: IdList<Expr> }, Field { base: ExprId, field: u32 }, Ref { mutability: Mutability, place: ExprId }, Move(ExprId), Drop(ExprId), Block { stmts: IdList<Expr>, tail: Option<ExprId> }, If { cond: ExprId, then: ExprId, otherwise: Option<ExprId> }, /* … */ Error }

// mir.rs — one body, as a control-flow graph. A panic ends the program, so no edge unwinds.
pub struct Mir { blocks: Table<Block>, statements: Vec<Statement>, locals: Table<LocalDecl>, projections: SliceInterner<Projection>, param_count: u32 }
pub struct Block { statements: Range<u32>, terminator: Terminator }
pub enum Statement { Assign(Place, Rvalue), StorageLive(LocalId), StorageDead(LocalId) }
pub enum Terminator {
    Goto(BlockId),
    Switch { value: Operand, cases: SwitchId, otherwise: BlockId },
    Call { callee: Callee, args: OperandsId, dest: Place, next: BlockId },
    Drop { place: Place, next: BlockId },
    Return,
    Panic(PanicKind),
    Unreachable,
}
pub struct Place { local: LocalId, projection: Id<[Projection]> }
pub enum Projection { Field(u32), Deref, Index(LocalId), Variant(u32) }
pub enum Operand { Copy(Place), Move(Place), Const(ConstId) }
pub enum Rvalue { Use(Operand), Ref { mutability: Mutability, place: Place }, Binary { op: BinaryOp, lhs: Operand, rhs: Operand }, Unary { op: UnaryOp, operand: Operand }, Aggregate { ty: TyId, fields: OperandsId }, Discriminant(Place), /* … */ }
pub enum PanicKind { Overflow, DivisionByZero, IndexOutOfBounds, /* … */ }

// layout.rs
pub struct Layout { size: u64, align: u32, fields: FieldOffsetsId, shape: Shape }

// memory.rs — the interpreter's memory, as rustc's: bytes, which of them are set, and where pointers sit.
pub struct Memory { allocations: Table<Allocation> }
pub struct Allocation { bytes: Vec<u8>, init: BitSet<u8>, pointers: Vec<(u32, Pointer)>, align: u32, mutability: Mutability }
pub struct Pointer { allocation: Id<Allocation>, offset: u64 }

// machine.rs — one run of the interpreter. An explicit stack, so depth is bounded and a run can pause.
pub struct Machine { memory: Memory, frames: Vec<Frame>, fuel: u64 }
pub enum Outcome { Returned, Panicked(PanicKind), Extern(ExternCall), OutOfFuel, TooDeep }
impl Machine {
    pub fn new(fuel: u64) -> Self;
    pub fn call(&mut self, program: &mut Program, instance: InstanceId, args: &[Scalar]);
    pub fn run(&mut self, program: &mut Program) -> Outcome;
    pub fn resume(&mut self, result: Scalar);            // after `Outcome::Extern`, with what the caller did
}

// error.rs
pub enum SemaError { Unresolved { name: Symbol, at: Location }, Mismatch { expected: TyId, found: TyId, at: Location }, Cycle { def: DefId, at: Location }, /* … */ }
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
- **The interpreter pauses at an external call** and returns `Outcome::Extern`; the caller does
  the I/O and resumes it. Comptime refuses such a call; `hype interpret` and the tests answer it.
  Refused: a `Host` trait the interpreter calls, a generic over all of it or a `dyn` in its
  loop, to do what a return value does.
- **A type has at most one region**, as `DESIGN.md` gives a struct one lifetime for all its
  references and has no lifetime syntax. Types here carry none; the borrow checker gives each
  reference in a `Mir` its region and derives a signature's relations from `DESIGN.md`'s four
  rules.
- **Module order inside the crate**, each after the ones it uses: `def` → `ty`, `value` →
  `collect` → `resolve` → `signature` → `check` (→ `Hir`) → `mir` → `lower` → `layout` →
  `memory`, `machine` → `comptime`. `check` calls `comptime`: the one cycle.

### `hyperion_borrowck`

```rust
pub fn check(program: &Program, body: BodyKey, mir: &Mir, errors: &mut Vec<BorrowError>);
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
pub struct Object { code: Vec<u8>, function_ends: Vec<u32>, data: Vec<u8>, data_ends: Vec<u32>, relocations: Vec<Relocation>, entry: Id<Function> }
pub struct Relocation { pub offset: u32, pub kind: RelocationKind, pub target: SymbolRef, pub addend: i64 }
impl Object { pub fn link(&self, target: Target) -> Result<Vec<u8>, LinkError>; }
pub enum LinkError { Unsupported(Target), TooLarge, /* … */ }

// hyperion_codegen
pub fn compile(program: &Program, entry: InstanceId, target: Target) -> Result<Object, CodegenError>;
```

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
    pub(crate) fn interpret(&mut self, package: PackageId) -> ExitCode;   // owns the `Machine` of the run
    pub(crate) fn build(&self, package: PackageId, target: Target) -> Result<Vec<u8>, BuildError>;
    pub(crate) fn report(&self) -> ExitCode;
    pub(crate) fn answer(&mut self, call: ExternCall) -> Scalar;
}
// error.rs
pub(crate) enum LoadError { Io { path: PathBuf, source: io::Error }, NotUtf8 { path: PathBuf }, Source { path: PathBuf, source: SourceError }, NoMain { package: PathBuf } }
```

A small type that a declaration above names and this document does not declare, as `IntTy`,
`Scalar`, `ExternCall`, `Callee`, `Frame` or `RelocationKind`, is declared in the batch that
brings its owner.

`Target` is a sum of what exists; a pair no backend handles is `Unsupported`, a case of the API
and not a hole. Everything inside the two crates, instruction selection, registers, the calling
convention, the startup code, is designed in the backend's batch, after the target is chosen.

## Ownership

```text
main                                                    hyperion_driver
└─ owns Session
   ├─ owns Program                                      hyperion_sema
   │  ├─ owns SourceMap ─ owns Table<SourceFile>        text, read once
   │  ├─ owns SideTable<SourceFile, Ast>                one tree a file
   │  ├─ owns SliceInterner<u8>                         handle Symbol
   │  ├─ owns Table<Package>, Table<Module>, Table<Def> handle PackageId, ModuleId, DefId
   │  ├─ owns Interner<TyKind>, Interner<Value>, SliceInterner<Arg>, Interner<Instance>
   │  ├─ owns IndexMap<BodyKey, Lazy<Hir>>, IndexMap<BodyKey, Lazy<Mir>>
   │  ├─ owns IndexMap<TyId, Layout>
   │  ├─ owns Memory                                    comptime results
   │  └─ owns Vec<SemaError>
   └─ owns Vec<BorrowError>

Session::interpret                                      for `hype interpret`
└─ owns Machine ─ borrows &mut Program from Session, for the run
   └─ owns Memory, Vec<Frame>
```

Nothing is shared. Every cross-reference is an id into a table `Program` owns, and an id is never
stale, as no table removes a row. A comptime evaluation owns its `Machine` for its duration and
moves what survives into `Program::globals`.

Threads: none at first. The shape leaves two places for them, both in the driver: `Ast::parse`
per file, which takes text and returns a value, and `hyperion_codegen` per function over the
`&Program` that `check` leaves. Neither is taken before a measurement asks for it.

## Calls

```text
hype check <dir>                                        hyperion_driver
├─ Session::load(&mut self, &Path) -> Result<PackageId, LoadError>          [I/O: reads every .hype under src/]
│  ├─ SourceFile::new(String, String) -> Result<SourceFile, SourceError>
│  └─ Program::add_module(&mut self, PackageId, &[&str], SourceFile) -> ModuleId
│     └─ Ast::parse(&str) -> Ast
│        └─ Tokens::lex(&str) -> Tokens
├─ Session::check(&mut self)
│  ├─ Program::check(&mut self)
│  │  ├─ collect, resolve                                  each module's items and imports
│  │  ├─ signature(DefId) -> Result<&Signature, Reported>  on demand
│  │  ├─ hir(BodyKey) -> Result<&Hir, Reported>            on demand
│  │  │  └─ comptime::eval(BodyKey) -> Result<ValueId, Reported>
│  │  │     ├─ lower(BodyKey) -> Result<&Mir, Reported>      on demand
│  │  │     └─ Machine::run(&mut self, &mut Program) -> Outcome
│  │  └─ instances reached from every non-generic function: their `Mir`, their layouts
│  └─ hyperion_borrowck::check(&Program, BodyKey, &Mir, &mut Vec<BorrowError>)   each of Program::bodies
└─ Session::report(&self) -> ExitCode                   [I/O: stderr]
   └─ Diagnostic::render(&self, &SourceMap, &mut impl fmt::Write)

hype interpret <dir>          = check, then
├─ Program::entry(&self, PackageId) -> Result<InstanceId, Reported>
└─ loop Machine::run(&mut self, &mut Program) -> Outcome
   └─ on Outcome::Extern: Session::answer(&mut self, ExternCall) -> Scalar    [I/O]

hype build <dir>              = check, then
├─ hyperion_codegen::compile(&Program, InstanceId, Target) -> Result<Object, CodegenError>
│  └─ Program::mir(&self, InstanceId), Program::layout(&self, TyId)   per instance reached from `main`
├─ Object::link(&self, Target) -> Result<Vec<u8>, LinkError>
└─ fs::write                                            [I/O: one write]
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
stack overflow.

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

### The project's, which shape the plan

- **Whether stage crates are `#![no_std]` with `alloc`.** Every crate but the driver and
  `hyperion_corpus` would be. Gains: the compiler refuses I/O, a clock or a random seed in a
  stage, instead of a rule asking for it; and the code uses nothing a port must replace beyond
  `Vec`, `String` and `Box`. Costs: no std `HashMap`, which this design does not use; `core`'s
  float functions only, so a float intrinsic the interpreter needs, as a square root, is written
  here. Recommended: yes. The plan is written for it and loses one item without it.
- **The first native target.** `DESIGN.md` says Linux first and names no architecture. A static
  Linux executable is the simplest format: the kernel's calls are stable, so nothing is linked
  in. Options:
  - *aarch64 Linux* (recommended): runs in CI on GitHub's arm64 Linux runners; the same
    instruction backend then serves macOS on Apple silicon, where only the file format and the
    system-library calls are new. Cost: x86-64 machines wait for the second backend.
  - *x86-64 Linux*: runs on the default CI runner and most Linux machines. Cost: nothing produced
    runs on an Apple-silicon machine without an emulator, and macOS needs both a second backend
    and a second format.
  - *aarch64 macOS first*: runs on Apple-silicon machines and the macOS CI lane with no setup.
    Cost: against `DESIGN.md`'s order, and the hardest format first: every executable is linked
    to `libSystem` at load time and carries a signature (research: Platforms).
- **The command line**: `hype check`, `hype interpret`, `hype build`, `hype run` (build, then
  execute, where the host is the target), each taking a package folder, the current one by
  default. A package is a folder with `src/main.hype` until the manifest is decided.
- **64-bit little-endian targets only**, so `usize` is 8 bytes everywhere and layout has one
  rule.
- **Every `.hype` file under `src/` is a module and is checked**, used or not, as `DESIGN.md`
  makes the file the declaration.

### The language's, by the batch that first needs an answer

`DESIGN.md` does not say; none is answered here.

- **Lexer (batch 2).** Comment forms beyond `//`. Number literals: hex, binary, digit separators,
  type suffixes. Character literals and the escapes of strings.
- **Parser (batch 3).** The operator table: which operators exist (bitwise, shifts, `%`, `!`) and
  their precedence. Whether `continue` exists. Patterns: literals, `_`, guards. Whether a struct
  literal may open a condition, `if x == Point { .. } { .. }`, which Rust refuses.
- **First checker slice (batch 4).** The type of `let n = 5` with no annotation. The list of
  number types. How a program panics on purpose.
- **Native code (batch 6).** How a library reaches the operating system: `DESIGN.md` shows
  `extern fn write`, a C library's function, which a static Linux executable does not have. Either
  the compiler supplies system calls as an intrinsic, as Go and Zig do on Linux, or every
  executable links the system's C library.
- **Ownership (batch 7).** How a type declares its destructor. Whether a value may be moved on one
  branch and not the other. Whether a method call borrows its receiver by itself, as
  `v.push(4)` and `q.hp -= 10` suggest.
- **Traits (batch 9).** How the compiler finds `Option`, `Result`, `Array`, `Copy`, `From`, `Show`,
  `Box` and the operator traits in a library that is not built in. How `Vec[T]` gets its default
  allocator argument.
- **Effects (batch 10).** How an effect is declared and what `with Fs = x` requires of `x`. Which
  implementation a closure's effect uses when the function it is passed to installs another.
  Whether comptime code may have effects.

# Part 2: Plan

Each batch leaves the gate green and ends at a command that does something new. Batches 1 to 4
are itemized; a later batch opens with the questions above and gets its items then, in a proposal
of its own that replaces this entry, as its shapes depend on those answers. Whoever lands an item
deletes it.

## Batch 1: Foundations

Crates `hyperion_collections`, `hyperion_source`, `hyperion_diagnostics`, `hyperion_corpus`.

- [ ] `hyperion_collections`: `Id`, `Table`, `SideTable`, `IdList`, `ListPool`, `BitSet`,
  `FxHasher`, `IdTable`, `IndexMap`, `IndexSet`, `Interner`, `SliceInterner`, as declared. Tests:
  ids round-trip at 0 and at the last index; `Option<Id<T>>` is 4 bytes; the model test of
  `IndexMap` against `BTreeMap`; an interner returns one id for equal values and distinct ids
  otherwise.
- [ ] `hyperion_source`: `SourceFile`, `SourceMap`, `Span`, `Location`, `LineCol`. Tests: line and
  column at the first byte, after the last newline, inside a multi-byte character; a file with no
  newline; `\r\n`.
- [ ] `hyperion_diagnostics`: `Diagnostic`, `Label`, `render`. Tests: the exact text for a
  one-line span, a span across lines, a span at end of file.
- [ ] `hyperion_corpus`: walk a folder, compare each case with its expectation, collect every
  mismatch, rewrite under `HYPE_BLESS=1`.
- [ ] Workspace: `unsafe_code = "forbid"`; `#![no_std]` in the stage crates, if taken; the
  `gate-doctest` alias and its CI step, as `AGENTS.md` asks with the first library; the arm64
  Linux CI lane, if that target is taken.
- [ ] `AGENTS.md`: the crate table, the rule that a stage does no I/O, the layering.

## Batch 2: Lexer

- [ ] `Tokens::lex` over every token of `DESIGN.md`, the `Newline` rule, strings in pieces.
  Tests: the exact token list of each `DESIGN.md` example; each line-continuation case and its
  opposite; an unterminated string; a byte that starts no token.

## Batch 3: Parser and the first `hype`

- [ ] `Ast`, `Node`, `Ast::parse` for every form of `DESIGN.md`, with recovery; `Ast::dump`.
- [ ] `syntax/` corpus: one case per form and per error; the totality test.
- [ ] `hyperion_driver`: the command line as a sum type parsed once, `Session::load`, `hype check`
  printing syntax errors and setting the exit status. The `expect` on `main` goes.

## Batch 4: The first checker slice

Integers, `bool`, unit, structs, functions, `extern fn`, `unsafe` blocks, `let` and `mut`,
operators, `if`, `while`, `loop`, `return`, modules and `use`.

- [ ] `Program`, `Package`, `Module`, `Def`, collection of items, resolution of `use` and of
  dotted paths.
- [ ] `TyKind`, `Signature`, `Lazy`, `Reported`; signatures and struct fields on demand; the
  cycle error.
- [ ] `Hir`, `Expr`; checking a body with local inference; `SemaError` and its `Diagnostic`.
- [ ] `check/` corpus: one case per error and per accepted form; `hype check` reports them.

## Batch 5: `Mir` and the interpreter

`Mir`, lowering from `Hir`, `Layout`, `Memory`, `Machine`, overflow and division panics,
`hype interpret`, the `run/` corpus on the interpreter. A case prints through one external
function the test answers, `extern fn debug_i64(x: i64)`, until a library can print; the cost is
that function, deleted in batch 10.

## Batch 6: The first native executable

`Mir` → machine code for the chosen target, the startup and
panic code, `Object`, the ELF writer, `hype build` and `hype run`. Every `run/` case passes on
the backend and the interpreter alike. This is the riskiest part of the project and comes as
early as a program exists to compile, as Ghuloum grows a compiler (research: Backends).

## Batch 7: References and ownership

`&` and `&mut`, moves and `.move()`, copy types, `.drop()`, destructors, slices and `Str`, the
lifetime rules of signatures, `hyperion_borrowck`.

## Batch 8: Enums and errors

Enums, `match` and its exhaustiveness, named tuples, `Option` and `Result`, `?`, `fail`, `else`,
`catch`, `if let`, `defer`.

## Batch 9: Generics and traits

Generic functions and types, instances, traits and impls, method lookup, associated types,
operator overloading, `dyn`, closures and their types.

## Batch 10: Effects and the library

`uses` and its check, `with`, allocators and `Heap`, raw pointers, `Fmt` and `Show`, a first
standard library as a package from a local folder, printing through it.

## Batch 11: Comptime

`comptime` bindings, values in types, `comptime if` and `for`, reflection, derived types, `@derive`,
markers.
