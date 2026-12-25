# Front: text, syntax, formatter, diagnostics, editor

`compiler/hype`: `source`, `syntax`, `fmt`, `ide`, `lsp`, and the parts of `driver` that tell errors and serve the editor.
`compiler/c`: `src/source`, `src/syntax`, and the lines that write messages.

## 1. Root causes

- **A rule that two places read is written twice.** The end of `"""` is searched in one way by the lexer and trusted in another by the pieces of a block; "this comma may be left out" is known by the parser and guessed by the formatter; which document stands for a file is the first in one walk and the last in another; parentheses are refused in four readers of a type and forgotten in three. Each pair drifted, and the drift hangs the lexer, panics the formatter or tells an error of the wrong text.
- **The trial of a refactoring asks less than the refactoring promises.** It compares names that came from the text and counts errors. Names that the action makes up, the ends of values, effects held by a closure and comments are not among what it compares, so a program that does something else passes.
- **After `sema` an error is text.** `ir` and `codegen` hold the function that is wrong, and the driver throws its place away and writes `error: ` by hand. The same happens to a manifest: its errors are rendered to a text, which the editor gets as one message at line 1. Each writer of text also has to remember to escape it, and most forget.
- **The server's state is changed in the wrong mixture.** Opening, changing, saving and closing a file each call their own choice of `change`, `ask_again`, `follow` and `answer_questions`. A question waits for ever, a file keeps the wrong home, or a checked program is thrown away for nothing.
- **The server believes that it knows the disk.** It drops its own safeguards where an editor says that it watches files, though the editor does not watch the folders that the program is read from. A rename then writes over places of an older text.
- **Tests ask what the author thought of.** No test of the formatter puts a comment in a new place, and no test of a refactoring that is not offered asks for the reason. The conversations with the server miss each notice that is handled wrongly.

## 2. Target

### 2.1 Data structures

#### `source`

```hype
// source/src/location.hype (moved from span.hype)
@derive(Copy, Eq)
export struct Location { export file: FileId, export span: Span }
```
A place in one file. Moved so that `span` and `source_file` import each other no more.

```hype
// source/src/diagnostic.hype
/// What a diagnostic is about. The order of the variants is the order they print in.
@derive(Copy, Eq)
export enum Place {
    /// No file: a program too large, a target with no backend.
    Nowhere,
    /// A file itself, as its name: no line of it is shown.
    File(file: FileId),
    Span(at: Location),
}
```
- `Nowhere` renders as `error: message`. It is the one new case; `Place` stays `Copy`, `Eq` and `Ord`, enforced by the derive and the hand-written `Ord`.
- The words `error: `, `warning: ` and `note: ` are written in `diagnostic.hype` alone. `tests/harness/tests/hype/messages.rs` holds that each text is shown by a test.
- A name of a file is written through `Untrusted`, in `Diagnostic.render` and `Position.show`.

```hype
// source/src/report.hype
/// Files, and what is wrong in them, where no program holds both.
export struct Report { files: Table[SourceFile], errors: Vec[Diagnostic] }

impl Report {
    export fn new(heap: Heap) -> Report
    /// One error about the file or folder `path`, of which no text is needed.
    export fn of_path(heap: Heap, path: &Str, message: String) -> Report
    /// One error about nothing that has a path.
    export fn nowhere(heap: Heap, message: String) -> Report
    export fn file(self: &mut Self, source: SourceFile) -> FileId
    export fn add(self: &mut Self, error: Diagnostic)
    export fn files(self: &Self) -> &Table[SourceFile]
    /// In the order they print in.
    export fn errors(self: &Self) -> &[Diagnostic]
    export fn render(self: &Self, out: &mut String)
}

// source/src/source_file.hype
impl SourceFile {
    /// A file of which only the name is known. It has no text, so it is never too long.
    export fn of_name(heap: Heap, name: String) -> SourceFile
}

@when(test)
export fn file_of(heap: Heap, name: &Str, text: &Str) -> SourceFile
```
- `Report` owns the errors met before there is a `Program`: those of manifests, workspaces, the cache, `git`.
- Each place in it is of one of its files: `add` asserts it.
- Its errors are sorted by place, by `add`, which keeps equal ones in the order they came.
- `file_of` takes the name too, and replaces the copies in `sema` and `ide`.

#### `syntax`

```hype
// syntax/src/error.hype, SyntaxErrorKind
InvalidCharacter(first: char),      // was InvalidCharacter

// syntax/src/ast.hype
impl Ast {
    export fn ids(self: &Self) -> Ids[Node]
    /// The items of a file, none of a manifest.
    export fn items(self: &Self) -> &[NodeId]
    export fn item_at(self: &Self, text: &Str, at: Span) -> Option[NodeId]
    /// Whether what stands in a list is more of the list, so that no comma follows it:
    /// a `comptime if` or `comptime for` whose body is of members, fields or arms.
    export fn is_more_of_list(self: &Self, id: NodeId) -> bool
    /// The token that names what `node` declares.
    export fn declared_name(self: &Self, node: NodeId) -> Option[TokenId]
}

// syntax/src/node.hype
impl Node {
    /// Each field of two nodes of one kind, side by side. `false` where the kinds differ.
    export fn pairs(self: &Self, other: &Self, visit: &mut fn(Shown, Shown)) -> bool
}

// syntax/src/name.hype
export fn is_name(text: &Str) -> bool       // no heap
```
- `Node.pairs` goes over `Self.variants` as `Node.fields` does, so a new kind of node needs no line in the formatter.
- `Lexer`: `text_run` asserts `self.pos < self.text.len()`, `block_piece` asserts `self.pos <= within.close`. A `"""` ends on its own line in each mode.
- The errors of a lexed text stand in the order of the text: `Lexer.run` sorts them where it met a hidden character, and `claim_lexed` asserts it.

#### `fmt`

```hype
// fmt/src/formatter/list.hype
pub enum Items { /* as today */ ClosureParam }

// fmt/src/printer.hype
enum Until {
    End,
    /// The first line end inside a group, between `at` and `end`.
    Tail(at: usize, end: usize),
}

// fmt/src/same.hype
pub struct Difference { pub kind: DifferenceKind, pub at: Span }
@derive(Copy, Eq, Show)
pub enum DifferenceKind { Errors, Tree, Comments }
fn difference(heap: Heap, ast: &Ast, text: &Str, formatted: &Str) -> Option[Difference]

// fmt/src/format_tree.hype
/// `name` is only for the message of a panic.
export fn format(heap: Heap, ast: &Ast, text: &Str, name: &Str) -> String

// fmt/src/used_names.hype (the half of formatter/used_names.hype that reads a tree)
pub struct UsedNames { module: Vec[TokenId], names: Vec[TokenId] }
pub fn used_names(heap: Heap, ast: &Ast, item: NodeId) -> Option[UsedNames]
```
- `Difference.at` is in the text before. The panic says the file, the line and what differs.
- `same` compares two trees node by node. Two things may differ: runs of `use` of the file's own list, and runs of `@derive`. Both are compared as sorted lists of paths.

#### `sema`, for the editor

```hype
// sema/src/code.hype
impl Code {
    /// Whether a value may stand elsewhere than where it is written: it lends nothing that ends
    /// with its statement.
    pub fn may_leave(self: &Self, expr: ExprId) -> bool
    /// The effects that a value and the closures in it use, each with the binding that gives it.
    pub fn effects_of(self: &Self, expr: ExprId) -> Vec[(effect: DefId, binding: BindingId)]
}

// sema/src/code/apart.hype
impl Cut {
    /// Whether a `defer` of the same block stands before what is cut out.
    fn is_after_defer(self: &Self) -> bool
}

// sema/src/code/called.hype
pub struct Called { /* as today */ pub ends: Vec[NodeId] }
```
- `may_leave` is the one gate of `read_named`, `value_apart`, `put` and `argument`.
- `Called.ends` is each value that a body may end in.
- `Tested.may_end_block` goes.

#### `ide`

```hype
// ide/src/edit.hype (from rewrite.hype)
pub enum Piece {
    Text(text: String),
    Kept(file: FileId, at: Span),
    Short(file: FileId, label: Span, name: Span),
    /// A name that the action made up, where it is bound.
    Declares(name: NewName),
    /// The same, where it is read.
    Reads(name: NewName),
}
/// Which of the names of one `Rewrite` it is.
@derive(Copy, Eq)
pub struct NewName { index: usize }
pub struct Edit { pub at: Span, pub pieces: Vec[Piece] }

// ide/src/rewrite.hype
pub struct Rewrite { /* as today */ names: Vec[String] }
impl Rewrite {
    pub fn new_name(self: &mut Self, text: String) -> NewName
    /// A comment in what the edits replace that none of their pieces keeps.
    pub fn lost_comment(self: &Self) -> Option[Span]
}
/// Puts the parts of `at` that `edits` leave, and their pieces, into `out`.
pub fn splice(file: FileId, at: Span, edits: Vec[Edit], out: &mut Vec[Piece])

// ide/src/standing.hype
enum Expected {
    /// A name that was there, or is copied, and where what it stands for is declared.
    Kept(from: Place, declared: Vec[Place]),
    Declares(name: NewName),
    Reads(name: NewName),
    /// One in a text that the action wrote.
    Free,
}

// ide/src/free_name.hype (from selected.hype)
/// `wanted`, with a number where one of the parts of a file in `among` has the name.
pub fn free_name(program: &Program, wanted: &Str, among: &[(file: FileId, at: Span)]) -> String

// ide/src/fit.hype (from symbols.hype)
@derive(Copy, Eq, Ord)
pub enum Fit { Whole, Start, Word, Apart }
pub fn fit(name: &Str, asked: &Str) -> Option[Fit]

// ide/src/actions.hype
enum Work {
    Fix(fix: Fix, message: String),
    Refactor(refactoring: Refactoring, selection: Span),
}
enum Fix { BringIn(path: String), Arms(at: Span), Trait(def: DefId), Functions(at: Span, functions: Vec[DefId]),
    Fields(at: Span, fields: Vec[MissingField]), Effect(used: DefId, user: DefId), Put(at: Span, text: String) }

// ide/src/trial.hype
export enum Trial {
    Rename(rename: Rename),
    /// The error `message` of `file` is gone, and none is new.
    Written(file: String, message: String, count: usize, errors: Vec[String]),
    Refactored(standing: Standing, errors: Vec[String]),
}
```
- A `Reads(n)` has to stand for the place that `Declares(n)` has in the new text: `Standing.differs_at` checks it as it does a kept name.
- No comment is lost: `Refactoring.write` asks `lost_comment` after each action, so an action cannot forget it.
- `new_error`, `errors_of` and `place_text` move from `rename.hype` to `trial.hype`, so those two import each other no more.

#### `lsp`

```hype
// lsp/src/client.hype
/// What the editor said it takes.
@derive(Copy)
pub struct Client {
    pub encoding: Encoding,
    pub has_related: bool,
    pub has_snippets: bool,
    /// It takes a change of files with the version of each.
    pub versions_edits: bool,
    pub prepares_renames: bool,
    pub redraws_colors: bool,
    pub redraws_hints: bool,
    pub resolves_actions: bool,
    /// It takes a request to tell of changed files.
    pub registers_files: bool,
}
impl Client {
    pub fn of(params: Option[Value]) -> Client
    pub fn write_capabilities(self: &Self, json: &mut JsonWriter)
}
```
It replaces `Style` and four fields of `Server`. All is read once, at `initialize`.

```hype
// lsp/src/document.hype
pub struct Document {
    pub source: SourceFile,
    pub version: Option[i32],
    pub kind: FileKind,
    pub place: Place,
    pub home: Home,
    pub text_of: TextOf,
}
/// Whose text a document has.
@derive(Copy, Eq)
pub enum TextOf {
    /// It was opened, and not compared yet.
    Asked,
    /// The disk has the same.
    Disk,
    Editor,
}

// lsp/src/documents.hype
pub struct Documents { heap: Heap, files: Map[String, Document], last: Option[String] }
impl Documents {
    /// The document whose text the program has for the file: the one opened last.
    pub fn standing_for(self: &Self, uri: &Str) -> Option[(name: &Str, document: &Document)]
    /// `None` of a file whose name is no path from the root, as those of a `core` that lies in no folder.
    pub fn name_of(self: &Self, file: &SourceFile) -> Option[String]
    /// The name of the one that changed last.
    pub fn last(self: &Self) -> Option[&Str]
}
```
- `texts` and every reader of "the document of this file" go through `standing_for`; `at` goes.
- `text_of` is `Disk` only by a comparison with a text that was read from the disk, or by `didSave`. `didChange` sets `Editor`.

```hype
// lsp/src/question.hype
export struct Question { pub id: String, pub asked: Asked }
pub enum Asked {
    /// Answered of the program of the text.
    Here(name: String, what: HereQuestion),
    /// Takes a program of its own.
    Trial(name: String, what: TrialQuestion),
    /// Of what all workspaces declare.
    Symbols(query: String),
}
pub enum HereQuestion {
    Colors, Hints(from: Position, to: Position),
    Actions(from: Position, to: Position, only: Option[Vec[String]]),
    Hover(at: Position), Definition(at: Position), TypeDefinition(at: Position), Uses(at: Position),
    Parameters(at: Position), Renamable(at: Position), References(at: Position, has_declaration: bool),
}
pub enum TrialQuestion {
    Completion(at: Position),
    /// `tries`: how often the files had changed on the disk.
    Changes(picked: PickedChange, tries: u8),
}
pub enum PickedChange {
    Rename(at: Position, name: String),
    Action(from: Position, to: Position, title: String, version: Option[i32], reach: Reach),
}
impl HereQuestion { pub fn reach(self: &Self) -> Reach }
impl PickedChange { pub fn reach(self: &Self) -> Reach }

// lsp/src/checked.hype (from question.hype)
pub enum Reach { File, Program }
pub struct Checked { pub program: &Program, pub file: FileId, pub folder: &Str }

// lsp/src/queue.hype
/// The questions that wait, in the order they came.
pub struct Queue { waiting: Vec[Question] }
impl Queue {
    pub fn new(heap: Heap) -> Queue
    /// Gives the question back where `QUESTION_COUNT_MAX` wait.
    pub fn push(self: &mut Self, question: Question) -> Result[(), Question]
    pub fn cancel(self: &mut Self, id: &Str) -> Option[Question]
    pub fn end_of(self: &mut Self, name: &Str) -> Vec[Question]
    pub fn take(self: &mut Self) -> Vec[Question]
}
```
- `reach` has an answer for each kind that has one, so no `match` needs a panic, and no kind can wait for ever.
- The queue holds at most 256, checked in `push` alone.
- A question of a document ends with a change of it: `end_of`, called by `Server.texts_changed`.

```hype
// lsp/src/framing.hype
export enum Frame { Message(text: String), NotUtf8 }
export fn next(self: &mut Self) -> Result[Option[Frame], FrameError]

// lsp/src/message.hype: the head `{"jsonrpc":"2.0", …}` in one place
pub fn answer(heap: Heap, id: &Str) -> JsonWriter
pub fn failure(heap: Heap, id: &Str, code: i32, text: &Str, out: &mut String)
pub fn request(heap: Heap, id: usize, method: &Str) -> JsonWriter
pub fn notice(heap: Heap, method: &Str) -> JsonWriter

// lsp/src/protocol.hype
pub enum Failure { /* as today */ Cancelled }      // -32800
pub enum FileChange { Created, Changed, Deleted }

// lsp/src/workspaces.hype
enum State { Changed(before: Option[Program]), Unread, Read(program: Program, stage: Stage) }
enum Stage {
    Declared,
    /// The bodies of the file that changed last too, which is told of.
    Typed,
    /// Those of the open files.
    Open,
    All,
}

// lsp/src/server.hype
export struct Server {
    heap: Heap, stage: Stage, client: Client, ask_count: usize,
    documents: Documents, workspaces: Workspaces, told: Told, queue: Queue,
}
export enum Reason {
    Check,
    Completion(question: Question, asked: AskedText),
    /// `changed`: the files of `before` that it changes and no document stands for.
    Trial(question: Question, trial: Trial, answer: String, changed: Vec[FileId]),
}
impl Server {
    /// Gives a program that was read, or why none was.
    export fn read(self: &mut Self, folder: &Str, reason: Reason, given: Result[Program, Report], out: &mut String)
    /// Says that a file of `changed` is another on the disk than in `before`.
    export fn outdated(self: &mut Self, folder: &Str, before: Program, question: Question, out: &mut String)
    /// The one place for `didOpen`, `didChange` and `didClose`.
    fn texts_changed(self: &mut Self, name: &Str, kind: FileKind, out: &mut String)
    /// `Workspaces.follow`, then the questions that can be answered.
    fn settle(self: &mut Self, out: &mut String)
}
```
- `lsp.workspaces.Unread` goes; `Report` takes its place.

#### `ir`, `codegen`, `driver`: errors

```hype
// ir/src/error.hype
impl Unbuilt { export fn diagnostic(self: &Self, program: &Program) -> Diagnostic }
// codegen/src/error.hype
impl CodegenError { export fn diagnostic(self: &Self, program: &Program) -> Diagnostic }

// driver/src/executable.hype
pub enum BuildError {
    Codegen(cause: CodegenError),
    Link(cause: LinkError),
    Output(path: String, cause: IoError),
    /* and `NoFile(path: String)` of driver-12 */
}
impl BuildError { pub fn render(self: &Self, heap: Heap, program: &Program, out: &mut String) }
pub fn write(…) -> Result[(), BuildError]
pub enum RunError { Start(program: String, cause: IoError), Ended(ended: Ended) }
pub fn run(…) -> Result[u8, RunError]

// driver/src/load_error.hype
pub enum LoadError { /* as today */ Manifest(report: Report) }
impl LoadError { pub fn report(self: Self, heap: Heap) -> Report }

// driver/src/release_error.hype
pub enum ReleaseError {
    /* as today */
    /// A name of the repository that is no text, as it is shown.
    NameNotText(shown: String),
    /// `git` gave something else than what it was asked for.
    GitListing,
}
```
- `LinkError` and `IoError` stay values with `Show` and no prefix; the driver makes them a diagnostic.
- `LoadError` has no `Show` at the end: `report` is the only way it is told.

#### Parsing on threads

```hype
// driver/src/loaded_file.hype
/// The type of driver-25, which gets the field `ast` here.
pub struct LoadedFile { pub package: usize, pub path: Vec[String], pub file: SourceFile, pub ast: Option[Ast] }

// what `Program` offers after sema-tables-14; `Unreadable` is that of `syntax/src/ast.hype`
export fn known_tree(self: &mut Self, file: &SourceFile) -> Option[Ast]
export fn unreadable(self: &Self) -> Unreadable
export fn add_module(self: &mut Self, package: PackageId, path: &[&Str], file: SourceFile, ast: Ast) -> ModuleId
```
- `ast` is `Some` for each file when the modules are declared: the loader asserts it.
- Files and symbols get their ids in the order of the list and never in the order of the threads.

#### `compiler/c`

```c
// src/source/source.h
/* Appends a text that a person reads: a character nobody would see as \u{…}, a tab as four spaces. */
void append_printed(Buffer *out, Text text);
void render(const Source *source, Span span, const char *label, Text message, Buffer *out);

// src/syntax/token.h
typedef struct { const Source *file; Span span; Text text; } Note;
/* Problem: `text` and `note` are Text; a length of 0 is none. The other fields stay. */
```
- Each text of a file or of a program goes out through `append_printed`: a message, a note, a path.
- A `Text` has a length, so a zero byte ends no message.

### 2.2 Ownership

```
hype check, build, run                              ownership; threads only where marked
├─ owns PackageLoader                               for the load
│  ├─ borrows &mut Program                          from Session, for the load
│  └─ owns Vec[LoadedFile]                          until its modules are declared
│     ├─ owns SourceFile, Ast
│     └─ ═══ Threads.each: one &mut LoadedFile a call, joined before the return
├─ owns Session ─ owns Program
│  └─ owns Vec[SemaError], trees with Vec[SyntaxError]     handle Location → files of Program
├─ owns LoadError
│  └─ Manifest owns Report ─ owns Table[SourceFile], Vec[Diagnostic]   handle FileId → its own table
└─ owns BuildError                                  handle InstanceId, DefId → Program
```

```
hype lsp: serve                                     one thread
├─ owns Frames (bound: 256 MiB a message)
├─ owns out: String
└─ owns Server
   ├─ owns Client (Copy)
   ├─ owns Documents
   │  ├─ owns Map[name, Document] ─ owns SourceFile
   │  └─ last: a name → that map
   ├─ owns Workspaces ─ owns Vec[Workspace]
   │  └─ State.Read or Changed owns Program
   ├─ owns Told: what the editor was sent
   └─ owns Queue (bound: 256 questions)
      Work.Read owns: before: Program, texts, Reason
      │  moved to the driver, then moved back by read or outdated
      └─ Reason.Trial owns Question, Trial; handles FileId → before
   Checked, Listener   borrow a Program, Documents and Told for one answer
   ═══ inside editor.program only: the threads of the parse, joined before it returns
```

```
an action, once it is picked
├─ borrows &Program                                 for the call
├─ owns Rewrite
│  ├─ owns Vec[Edit] ─ owns Vec[Piece]              handle NewName → names of the Rewrite
│  └─ owns names: Vec[String]
└─ gives Tried ─ owns Vec[Change], Trial            handle FileId → the program it was made of
```

Shared ownership in these packages today: none. No `Shared`, no lock and no atomic number is held by `source`, `syntax`, `fmt`, `ide` or `lsp`. One lock is in reach, `Printed { Mutex }` in `driver/src/streams.hype:27`: it is for tests that read what a command prints from several threads, and stays. The parse on threads adds none, as each thread has one element of the list by `&mut`.

### 2.3 Calls

```
driver.lsp_run.serve(Heap) -> u8                                             [I/O: stdin, stdout]
├─ Frames.next(&mut self) -> Result[Option[Frame], FrameError]               [fails: FrameError]
├─ Server.receive(&mut self, &Str, &mut String) -> Next
│  ├─ notice "$/cancelRequest" → Queue.cancel(&str) -> Option[Question] → message.failure(Cancelled)
│  ├─ notice didOpen, didChange, didClose → Server.texts_changed(name, kind, out)
│  │  ├─ Queue.end_of(name) → message.failure(ContentModified) for each
│  │  ├─ Documents.ask_homes() of a manifest, Workspaces.change() of a module
│  │  └─ Server.settle(out)
│  │     ├─ Workspaces.follow(&mut Listener)
│  │     └─ Server.answer(out): each of Queue.take() that can be, the rest pushed back
│  └─ a request → Asked.of(method, params) -> Option[Asked] → Queue.push
├─ Server.work(&mut self, out) -> Option[Work]
└─ do_work(heap, server, core, Work, out)
   ├─ .Place → editor.real_path                                              [I/O: links]
   ├─ .House → editor.home, Server.housed                                    [I/O: files exist]
   │  └─ Workspaces.holds(uri, text) → the program stays, or change()
   ├─ .Read(Trial with `changed`) → editor.is_on_disk(&before, changed) -> bool    [I/O: the files that change]
   │  └─ false → Server.outdated(folder, before, question, out)
   ├─ .Read → editor.program(…) -> Result[Program, Report]                   [I/O: all files; threads: parse]
   │  └─ Server.read(folder, reason, given, out)
   └─ .Check → Server.check(pause, out)
      └─ Workspaces.check: Typed → tell the file of Documents.last, Open → tell, All → tell
```

```
driver.PackageLoader.load(&mut self) -> Result[(), LoadError]                [I/O: files]
├─ for each package: read its files into Vec[LoadedFile]                     [I/O: files] [fails: LoadError]
├─ Program.known_tree(&file) -> Option[Ast]                                  a tree of the program before
├─ Threads.each(&mut missing, |one| one.ast = Some(Ast.parse_as(…)))         [threads]
└─ for each, in order: Program.add_package, Program.add_module(…, ast) -> ModuleId
```

```
driver.main.build
├─ PackageLoader.load → Err(e) → LoadError.report(heap) -> Report → Report.render(out)
├─ Program.diagnostics() -> Vec[Diagnostic] → Diagnostic.render(files, out)
└─ executable.write(…) -> Result[(), BuildError]                             [I/O: output]
   ├─ codegen.compile → CodegenError
   ├─ Object.link → LinkError
   └─ Err(e) → BuildError.render(heap, &program, out)
      └─ CodegenError.diagnostic(&program) → Unbuilt.diagnostic(&program)
all three → streams.tell(out)                                                [I/O: stderr]
```

```
fmt.format_tree.format(heap, &Ast, &Str, name) -> String
├─ Formatter.run → Layout                                                    [alloc: one list]
├─ Printer.print(&Layout) -> String
└─ same.difference(heap, ast, text, &formatted) -> Option[Difference]
   ├─ Ast.parse(formatted)
   └─ is_same(a, b, x, y): Node.pairs                                        [alloc: only for runs of use, derive]
```

```
ide: an action
├─ actions(program, file, selection) -> Vec[Action]
│  └─ Refactoring.write(program, file, selection, &mut Rewrite) -> Option[()]
│     ├─ Code.may_leave, Code.effects_of, Cut.is_after_defer                 [sema.code]
│     ├─ free_name(program, wanted, among) -> String → Rewrite.new_name
│     └─ Rewrite.lost_comment() -> Option[Span]: Some → not offered
└─ Action.tried(program) -> Result[Tried, String]
   ├─ Rewrite.finish → splice, format_tree.format of the item
   └─ Standing.new → later Trial.refusal(&mut after) -> Option[String]
```

### 2.4 Modules

| Package | New or changed files |
|---|---|
| `source` | `location.hype` (from `span`), `report.hype` |
| `syntax` | none new |
| `fmt` | `used_names.hype` at the root (reads a tree), `formatter/used_names.hype` (writes) |
| `ide` | `edit.hype`, `free_name.hype`, `fit.hype`, `names_in.hype` |
| `lsp` | `client.hype`, `message.hype`, `queue.hype`, `checked.hype`, `document_answers.hype`, `messages.hype` for tests; `search.hype` and `picked.hype`'s writers go to `question.hype` and `offers.hype` |
| `driver` | `loaded_file.hype` |

```
between packages:   collections ◄─ source ◄─ syntax ◄─ manifest, fmt
                    source ◄─ sema ◄─ ir ◄─ codegen      (ir → source is new, for Diagnostic)
                    sema, fmt ◄─ ide ◄─ lsp ◄─ driver
inside source:      span ◄─ source_file ◄─ location ◄─ diagnostic ◄─ report
inside ide:         edit ◄─ standing ◄─ rewrite ◄─ each action ◄─ actions
                    trial ◄─ rename, actions
inside lsp:         position, json ◄─ client ◄─ error_list, offers
                    document ◄─ documents ◄─ told ◄─ workspaces ◄─ server
                    checked ◄─ workspaces, question ◄─ picked ◄─ server
                    message ◄─ told, server
```
The rings `ast` with `parser` and `tokens` with `lexer` in `syntax` stay: a tree's constructor stands on its type, and some 55 callers use it.

### 2.5 Decisions

- **One `Place`, with `Nowhere`.** Refused: `Path(String)` in it, which ends `Copy`, `Eq` and `Ord` for every error of `sema`; a file without a text has the path as its name. Refused: an `Option[Place]`, which each reader would have to open. Own reasoning.
- **`Report` holds files with errors where no program does.** The editor and the terminal then read the same thing, and the first gives each error its place. Refused: parsing the printed text back. The core of rust-analyzer gives [values and errors side by side](https://rust-analyzer.github.io/book/contributing/architecture.html) for the same reason.
- **`link` gets no diagnostics.** It has two sentences and no place, and would depend on `source` for them. Own reasoning.
- **The lexer keeps "`"""` ends on its line" in every mode**, and only the code that takes the token skips to the closing quotes. Refused: a parameter for "inside a substitution": `token_end` lexes one token again in `Mode.Code` and would find another end. Refused: the line rule of C dropped (`compiler/c/src/syntax/lexer.c:334`), which would give C the same hang.
- **The formatter compares trees, not their print.** Black does so with [`assert_equivalent`](https://black.readthedocs.io/en/stable/the_black_code_style/current_style.html#ast-before-and-after-formatting). Refused: fixing the words that `same` looks for, which are a format for debugging.
- **A line end inside the group is what lets a tail fit.** Prettier's [`fits`](https://github.com/prettier/prettier/blob/main/src/document/printer/printer.js) stops at a line that will really break, after Wadler's [pretty printer](https://homepages.inf.ed.ac.uk/wadler/papers/prettier/prettier.pdf). Refused: a rule for empty blocks in each caller.
- **A name that an action makes up is held to its own declaration.** Refused: a longer list of names to stay away from; the trial has to prove the result and not trust the search. Own reasoning.
- **An action is refused where it would lose a comment, by one check at the end.** Refused: a check in each action, which three forgot. Own reasoning.
- **A rename is held to the disk itself.** The driver compares the files to be changed with what the program has, and reads again where one differs. Refused: a table of the folders that an editor watches, which is a promise that a late event breaks. It costs the reads of the files that change and no check.
- **Edits carry the versions of the documents** where the editor takes `documentChanges`, which the [protocol](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/#workspaceEdit) prefers. A file that is not open has the version `null`: "the content on disk is the master".
- **A question that waits can be cancelled, and nothing that runs is.** Refused: a check on a second thread that a message stops, as rust-analyzer has it with an [unwinding](https://rust-analyzer.github.io/book/contributing/architecture.html) at each step. Here one body is checked between two looks at the input. Matklad on the trade: [cancellation in a language server](https://matklad.github.io/2023/05/06/zig-language-server-and-cancellation.html).
- **A document knows whether its text is the disk's.** gopls keeps the same flag, `saved`, by a [hash of the file](https://go.googlesource.com/tools/+/HEAD/gopls/internal/cache/session.go) at an open and by `didSave`. Refused: comparing at a close, where the program's text always equals the document's. Cost: opening a file brings no news of the disk where the editor tells of none; a save does.
- **The server stays on one thread.** Only the parse of files that are new uses more, and ends before the call returns. `Program` is written by one thread at a time, so nothing needs a lock.
- **Declaring stays in one order on one thread.** Refused: names interned by the threads, whose numbers would depend on which was faster, and with them the order of what prints.
- **`hype fmt` writes the names of files escaped on both streams, always.** A name with a control character moves the cursor of a terminal. `git` does so for such characters [whatever `core.quotePath` says](https://git-scm.com/docs/git-config#Documentation/git-config.txt-corequotePath). Refused: raw; escaped for a terminal alone, by which one command prints two things. No module has such a name, so no script that works meets one.
- **The errors of the backend have a place, `path:line:col:` with the line and a caret**, as each other error of a declaration has. The compiler knows the declaration, and an editor finds an error by that form. Refused: as today, `error:` alone. Cost: six cases of `tests/build/` and `tests/target/` change.
- **The formatter trims the blanks at the end of a line of documentation**, as `docs/DESIGN.md:343` has one formatted text for one program. A line break is written `\`, as [CommonMark](https://spec.commonmark.org/0.31.2/#hard-line-breaks) has it. Refused: exactly two kept, as rustfmt does, a mark with a meaning that nobody sees.
- **The language server honors `prepareSupport`, and serves no editor without the outline as a tree or the later kinds of names**, which `compiler/hype/lsp/AGENTS.md` says. The protocol lets the first be sent only where it was asked for. Refused: two forms of the outline and a second table of kinds, some 80 lines for editors that nobody named.
- **An arm of a `match` ends its temporary values as a block does**, which both compilers do and `docs/DESIGN.md:576` gains: "those of a block's last expression, and of an arm's, end before …". Rust [lists the body of an arm](https://doc.rust-lang.org/reference/destructors.html#temporary-scopes) among the scopes. Refused: the contrary, a change of both compilers with no gain.
- **A link under `src` that leads out of the package, or to a file that is a module already, is an error**, so one file has one name in the compiler and in the editor. Go passes over links when it [lists packages](https://github.com/golang/go/issues/17451). Refused: both names kept, as Rust allows, by which a question of the editor needs two paths, and a file of two packages needs a rule. A package whose own folder is behind a link is none. Cost: who shares a file by a link makes a package of it.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

A shared case is one that both compilers read. The bootstrap writes its expected file, and a change of a rule or of a text goes into both compilers in the batch that has the case.

#### front-1. No text hangs the parser or ends it
Files: `compiler/hype/syntax/src/lexer.hype`, `lexer/block.hype`, `parser/expression.hype`, `compiler/c/src/syntax/lexer.c`, `tests/syntax/`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/syntax/src/lexer.hype:337`: `triple` looks for closing quotes to the end of the file, also inside `${…}`, so `pos` passes the end of the block around it and `text_run` adds 1 to `pos` for ever. `check`, `fmt` and the language server hang. Target: a `"""` token ends on its line in every mode; only the run of the whole text in `Mode.Code` moves `pos` past the closing quotes below, as `Opened.Open(next)` does. `text_run` (`:415`) asserts `self.pos < self.text.len()`, `block_piece` (`:365`) asserts `self.pos <= within.close`. C has the rule (`compiler/c/src/syntax/lexer.c:334`, `!l->quote`) and gets a comment that says why.
      Test: rows of `tests/syntax/err_blocks.hype`: `let a = "\n  ${"""\n"\n"""\n` has errors at 2:3, 2:5 and 4:1, as C gives them today; and `"${"""` in a string of one line with a `"""` three lines below. There the two differ today, `hype` with one error at 2:16 and C with five from 2:13; both give what C gives.
- [ ] `compiler/hype/syntax/src/parser/expression.hype:897`: `picked_arm` goes on into the next `comptime match` without counting it, so a file of nested ones runs `hype` out of stack. C counts (`compiler/c/src/syntax/expression.c:592`). Target: the branch for a `comptime` runs in `parser.nested`. Not in `match_expression`, which would count an ordinary `match` once more than C does.
      Test: `tests/syntax/err_deep_match.hype`: 300 times `comptime match x { ` and their braces: `TooDeep` at the same place in both, after what each level gets today. Three levels give the errors of today.

#### front-2. The formatter takes what parses
Files: `compiler/hype/fmt/src/formatter/expression.hype`, `formatter/list.hype`, `formatter/item.hype`, `syntax/src/ast.hype`, `syntax/src/parser.hype`, `tests/fmt/`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/fmt/src/formatter/expression.hype:468`: the parameters of a closure are written by hand. A comment after the last one ends the line before the closing `|`, the result does not parse, and `fmt` panics. A long list never breaks. Target: `comma_list(f, TokenKind.Pipe, params, Brackets.Tight, Items.ClosureParam)`.
      Test: `tests/fmt/expressions.hype` gets `xs.fold(0, |a, b, // the item` / `| a + b)`, and a closure whose parameters take 104 columns on one line: each comes out on a line of its own with a comma after the last.
- [ ] `compiler/hype/fmt/src/formatter/list.hype:103`: each `comptime` in a list is taken for more of the list, so a value `comptime if` in an array, a tuple or brackets loses its comma: a panic. Target: `Ast.is_more_of_list`, read by `Parser.ends_in_comptime` (`syntax/src/parser.hype:1537`) and `comma_items`.
      Test: `[comptime if BIG { 64 } else { 16 }, 3]`, `(comptime if BIG { 1 } else { 2 }, 3)` and `Map[comptime if A { X } else { Y }, V]` stay as they are.
- [ ] `compiler/hype/fmt/src/formatter/item.hype:36`: runs of `use` are sorted in the body of an `impl` too, where `same` lets no order differ: a panic on `use b` before `use a`. Such a `use` is an error of the check. Target: `file` alone sorts and joins; a body writes each `use` as it stands.
      Test: `impl A {\n    use b\n    use a\n}` comes out unchanged.

#### front-3. No text ends the language server
Files: `compiler/hype/ide/src/hover.hype`, `compiler/hype/lsp/src/framing.hype`, `driver/src/lsp_run.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/ide/src/hover.hype:155`: the depth of a line is counted in bytes by `trim_start`, which takes every space of Unicode. A parameter on its own line after two U+3000 is cut inside a character, and the server panics. Target: one helper that counts spaces and tabs, for both places.
      Test: a row of `a hover shows what is declared`: a method at depth 4 with such a parameter line gives its declaration, the line with both characters kept.
- [ ] `compiler/hype/lsp/src/framing.hype:46`: a message that is not UTF-8 ends the server, though its length is known and the next starts behind it. Target: `next() -> Result[Option[Frame], FrameError]`; the bytes are taken first; the server answers `-32700` with the id `null` and goes on. `NotUtf8` in a header stays an error.
      Test: in `framing.hype`, a body `ff` of length 1 and then `{}` give `NotUtf8`, then `Message("{}")`, then `None`; in `lsp/src/tests.hype`, the answer has the code -32700.

#### front-4. Refactorings and renames do what the program did
Files: `compiler/hype/ide/src/put_body.hype`, `standing.hype`, `rewrite.hype`, `selected.hype`, `take_out.hype`, `take_function.hype`, `references.hype`, `compiler/hype/sema/src/code/put.hype`, `code/apart.hype`, `code/called.hype`, `code.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/ide/src/put_body.hype:75`: the name for `self` is one that is free around the call, and the body that is put there is not asked. A body with a `this` of its own then reads the wrong one: a program that gives 6 gives 10, with no error. `Standing` passes over names that the action wrote (`standing.hype:112`). Target: `free_name(program, wanted, among)` over the item of the call and the body; `Piece.Declares`, `Piece.Reads` and `Expected` as in 2.1; `value` and `taken_out` use them too. `place` and `is_hidden` (`:126-147`) ask for the name as it will be written.
      Test: `impl Own { fn sum(self: Self) -> u8 { let this = Own(n: 5)\n self.n + this.n } }` with `fn f() -> u8 { own().sum() }` gives a block with `let this_2 = own()` and `this_2.n + this.n`; `make().put(self.n)` is offered. A test of `Standing` alone: a `Reads` that stands for another place differs.
- [ ] `compiler/hype/sema/src/code/put.hype:37`: a value that lends something with a destructor is put where it is read, so the destructor runs later. A lock is then held by the loop that reads it. The three other actions ask `lends_ended`. Target: `Code.may_leave`, asked by `read_named`, `value_apart`, `put` and `argument`.
      Test: not offered in `fn g(e: &Ends) -> u8 { e.n }\nfn f() -> u8 {\n    let ‹b› = g(&ends())\n    seen(b)\n}`.
- [ ] `compiler/hype/sema/src/code/apart.hype:126`: at the end of a block nothing is thought to end sooner, but the block's `defer` runs before its variables end. Taken out, a value ends before the `defer`. Target: `let ends_with_block = is_end && !cut.is_after_defer()`, then `!ends_with_block && cut.ends_sooner()`.
      Test: not offered in `defer change(a).drop()\n‹let e = ends()\nseen(e.n).drop()›`; offered with the `defer` after the selection's place in an outer block.
- [ ] `compiler/hype/sema/src/code/put.hype:75`: by reading: a closure that uses an effect counts as free to move, so it may be put into a `with` that gives the effect another implementation. The action was not offered in the one program tried, so the test comes first; where it is not offered, this item is dropped. Target: `Code.effects_of`; `is_reached` is false where a binding between the two places gives one of those effects.
      Test: `let ‹show› = || Said.say(1)\nwith Said = Kept() { run(show.move()) }`: not offered.
- [ ] `compiler/hype/ide/src/references.hype:17`: a `comptime` in a method of an `impl` whose name is that of an item of the trait counts as that item. A rename of the trait's item renames the constant too, without a word. Target: `item_trait(program, def) -> Option[DefId]`, which passes over `DefKind.Comptime`, for `trait_item` and `with_its_kin`.
      Test: a row of `references are of every file`: `comptime Item = 3_u8` in a method of `impl Iterator for X` is no reference of `Iterator.Item`, and has two of its own.
- [ ] `compiler/hype/ide/src/refactoring_tests.hype:55`: `wrongly_offered` passes for a text with a mistake in it, as nothing is offered there. Target: it also asserts that each text has no diagnostic, and the few texts that are there for one are in a table of their own with its message.
      Test: the helper itself, over the tables that exist.

#### front-5. A rename is written over the files as they are
Files: `compiler/hype/lsp/src/server.hype`, `offers.hype`, `picked.hype`, `driver/src/lsp_run.hype`, `driver/src/editor.hype`, `tests/harness/tests/hype/lsp.rs`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/lsp/src/server.hype:539`: where an editor says that it watches files, the program is not read again before a rename. The editor does not watch folders outside of what it has open, so the edits are laid over a text that another tool changed, two lines too high in the case that was run. The trial cannot see it, as it is given the old text with the changes. Target: `Reason.Trial` has the question and `changed`; the driver asks `editor.is_on_disk(before, changed)` before it reads; where a file differs, `Server.outdated` puts the program back as `Changed` and the question back in the line, three times at most, then refuses with "the files of the program changed". The branch on `tells_files` goes.
      Test: in `lsp/src/tests.hype`, `outdated` once and then a read gives the edit at the new places; four times gives the refusal. In `tests/harness/tests/hype/lsp.rs:306`, `a_name_is_changed_in_the_files_as_they_are` runs a second time with an editor that says it watches files, and gives the same edits.
- [ ] `compiler/hype/lsp/src/server.hype:837`: a saved file is ignored where the editor is said to watch files, so a manifest written in a window without a folder is never seen. Target: `didSave` is always taken. It asks again where the editor registers no files, the document is a manifest, or no program holds the file; a module that a program holds brings nothing new.
      Test: `a.hype` alone, then `package.hype` beside it saved: `a.hype` gets errors of the check. A saved module of a program gives no `Work.Read`.
- [ ] `compiler/hype/lsp/src/offers.hype:121`: a rename gives `changes`, which has no versions, so what is typed while it is tried is overwritten at the wrong place. Target: `documentChanges` with `Document.version`, `null` for a file that is not open, where the editor says it takes them; `changes` for others.
      Test: a rename over an open file at version 3 and one that is not open gives `"version":3` and `"version":null`; without the capability `changes`, as today.

#### front-6. The state of the server after each notice
Files: `compiler/hype/lsp/src/server.hype`, `documents.hype`, `workspaces.hype`, `protocol.hype`, `compiler/hype/lsp/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/lsp/src/server.hype:838`: a search that waits is never answered when the last file closes, as `didClose` calls `follow` alone. Target: `settle(out)`, called by `housed` and `didClose`; no other place calls either half.
      Test: `didOpen`, `workspace/symbol` 7, `didClose`: 7 is answered with `[]`; the same with a change before the search.
- [ ] `compiler/hype/lsp/src/server.hype:810`: opening or closing a manifest changes its text as typing does, but the homes are asked again only for `didChange`. A file stays in a workspace that names it no more. Target: `texts_changed(name, kind, out)` for the three.
      Test: `workspace.hype` with `"b"` added and not saved homes `b/src/m.hype` in `/w`; closed, `m.hype` is housed again; opened after `m.hype`, too.
- [ ] `compiler/hype/lsp/src/documents.hype:37`: of two documents of one file, `texts` takes the one opened last and `at` the first, so errors and edits are told of a text they are not in. Target: `Documents.standing_for`, used by both.
      Test: one file open under two names, the second with a line added at the top: its errors go to the second, the first gets its syntax alone.
- [ ] `compiler/hype/lsp/src/server.hype:808`: `$/cancelRequest` is dropped, though the question still waits: a rename that was given up is answered after 6 s in the case that was run. Target: it is read before the document is looked for; the question goes, with `Failure.Cancelled`. An id that is not there says nothing. The bullet of `AGENTS.md` says "nothing that runs is cancelled".
      Test: a rename and its cancel before `work`: the answer is -32800 and `work` gives no `Read` for it; a cancel of an answered id gives no output.

#### front-7. What is printed cannot drive a terminal
Files: `compiler/hype/source/src/source_file.hype`, `diagnostic.hype`, `syntax/src/error.hype`, `lexer.hype`, `driver/src/load_error.hype`, `executable.hype`, `main.hype`, `format_run.hype`; `compiler/c/src/source/source.c`, `source.h`, `syntax/token.c`, `token.h`, `driver/program.c`, `sema/comptime.c`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/source/src/source_file.hype:33`, `diagnostic.hype:113`: the name of a file is printed as it is. Target: both write `Untrusted(text:)` of it; so do the paths in `LoadError` (`load_error.hype:61-141`), `executable.hype:39`, `:83`, and `main.hype:216`. `SourceFile.name()` stays as it is.
      Test: an error in a file `a\u{1b}]0;x\u{07}.hype` prints `a\u{001B}]0;x\u{0007}.hype:1:3: error: …`; the same for one about the file, and for `LoadError.Io`.
- [ ] `compiler/hype/driver/src/format_run.hype:122`: the list of changed files on the standard output. Target: each name is escaped, as on the error stream.
      Test: a name with ESC, as the answer has it.
- [ ] `compiler/c/src/source/source.c:155`, `:147`, `src/syntax/token.c:369-387`, `src/driver/program.c:75`, `:674`: C writes messages, notes and paths as they are, so the message of a `comptime` panic drives the terminal and a zero byte cuts it. Target: `append_printed` with the loop of `source.c:92-111`, used by `excerpt`, `render`, `report` and `prefix`; `Problem.text`, `Problem.note` and `Note.text` are `Text`; `one_line` (`src/sema/comptime.c:196`) gives a `Text`.
      Test: a shared case of a `comptime` panic with ESC, a tab and a zero byte: `…panicked: \u{001B}[31mred    after`, `…before\u{0000}after`. It is done here for both compilers, and nothing of it is left in `c`.
- [ ] `compiler/hype/syntax/src/error.hype:214`, `compiler/c/src/syntax/token.c:174`: "no token starts with this character" shows a line that looks right for a no-break space. Target: `InvalidCharacter(first: char)`, told as ``no token starts with U+00A0, which looks like a space``; for one with no cell, ``no token starts with U+200B, which is invisible``.
      Test: `tests/syntax/err_numbers.err:13` changes, and a new row has both.

#### front-8. What `git` says
Files: `compiler/hype/driver/src/git.hype`, `release_error.hype`, `test_report.hype`, `driver/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/driver/src/git.hype:429`: `said` keeps ASCII alone, so a message in another language is cut to its punctuation. Target: the decoder `readable` of `test_report.hype:149-172`, then `Untrusted` for each line; the line of `AGENTS.md` says "shown by its number". Refused: `LC_ALL=C` for the child, which takes the person's language.
      Test: the bytes `d3 90 1b 5b 41 ff 0a` give `Ӑ\u{001B}[A` and U+FFFD, on one line.
- [ ] `compiler/hype/driver/src/git.hype:278`, `:325`: "a name that is not UTF-8" is given as the name of a file, and the compiler's own words as those of `git`. Target: `ReleaseError.NameNotText(shown)` and `ReleaseError.GitListing`, made with driver-1 of `driver`, which changes the same place.
      Test: each variant's sentence, and a tree with the name `ff` gives `NameNotText("\u{FFFD}")`.

#### front-9. An error of a manifest has its place in the editor
Files: `compiler/hype/source/src/report.hype` (new), `source_file.hype`, `driver/src/load_error.hype`, `editor.hype`, `main.hype`, `lsp/src/workspaces.hype`, `server.hype`
Needs: front-7      Waits for the owner: nothing
- [ ] `compiler/hype/driver/src/load_error.hype:144`: `broken` renders the errors of a `workspace.hype` to a text. The editor tells that text at line 1, and a syntax error a second time at its place. Target: `Report`; `LoadError.Manifest(report)`; `editor.program` gives `Result[Program, Report]`; `tell_unread` (`workspaces.hype:340`) goes through its files, with `add_checked` for each error and `add_syntax` only for an open file that has none in the report. `SourceFile.of_name` replaces the `catch` of `workspaces.hype:345`.
      Test: `workspace.hype` with a syntax error at 3:17 is told once at 2:16 as the protocol counts, one with an unknown field at 3:1 once at 2:0; a folder with no manifest is told at 0:0; `hype check` prints what it printed.
- [ ] `compiler/hype/lsp/src/question.hype:334`, `workspaces.hype:365`: each file of a program is given to the editor as a path from the root. Where the cache cannot be opened, `core` lies in no folder, and its files have no such path. Target: `Documents.name_of` gives an `Option`; a location, a note or a list of errors in such a file is left out. `driver` needs it to go on without the cache.
      Test: a program whose `core` file is named `core/src/option.hype`: the definition of `Some` is `[]`, and a note in it leaves the error it belongs to as it is.

#### front-10. One model for all errors
Files: `compiler/hype/source/src/diagnostic.hype`, `ir/src/error.hype`, `ir/package.hype`, `codegen/src/error.hype`, `driver/src/executable.hype`, `load_error.hype`, `release_error.hype`, `main.hype`, `sema/src/program/error/package_error.hype`, `syntax/src/syntax_errors.hype`; `compiler/c/src/codegen/image.c`; `tests/build/`, `tests/target/`
Needs: front-9      Waits for the owner: nothing
- [ ] `compiler/hype/driver/src/executable.hype:96-154`: `Unbuilt` and `CodegenError` name functions, and the driver prints no place. Target: `diagnostic(&Program)` on each; the place is the name of the function; the second function of `TwoLibraries` and `OneFile` is a note at its place; `NoRuntime` and `Unsupported` are `Nowhere`. In C, `image.c:130-215` calls `render` with the function's file and the span of its name. `ir` gets a dependency on `source`.
      Test: `tests/target/extern_linux.out` starts with `src/main.hype:<line>:<col>: error: an external function names its library on Linux` with the line and a caret under `getpid`; `tests/build/frame_too_large.out` with the place of `main`. `tests/harness/tests/hype/self_hosted.rs:995` has the text too.
- [ ] `compiler/hype/driver/src/executable.hype:27`, `:69`: `write` and `run` give a `String`. Target: `BuildError` with the path in `Output`, `RunError`, and `BuildError.render`.
      Test: an output in a folder that is a file prints `<path>: error: …` as today.
- [ ] `compiler/hype/driver/src/load_error.hype:61`: 19 variants write `error: ` by hand, and six places of `main.hype` too. Target: `Place.Nowhere`; `LoadError.report`; one `tell_report` in the driver. The lines of `ReleaseError.Git` and `OtherContent` (`release_error.hype:25-33`) become a message and a note for each.
      Test: a table of each variant and what it prints; the texts are those of today, but for the notes. `grep 'error: ' compiler/hype/driver/src` finds tests alone.
- [ ] `compiler/hype/sema/src/program/error/package_error.hype:89`, `:122`, `:148`, `:160`, `:172`, `compiler/hype/syntax/src/syntax_errors.hype:22`: five early returns build a `Diagnostic` for the sake of its place, and `render_errors` writes one out that `SyntaxError.diagnostic` gives. Target: `place: Place` in the tuple; `error.diagnostic(heap, file).render(files, out)`.
      Test: the cases that exist.

#### front-11. One spelling: parentheses and `-> ()` in both parsers
Files: `compiler/hype/syntax/src/parser.hype`, `parser/expression.hype`, `ide/src/hover.hype`, `compiler/c/src/syntax/item.c`, `expression.c`, `tests/syntax/err_spellings.*`
Needs: front-3      Waits for the owner: nothing
- [ ] `compiler/hype/syntax/src/parser.hype:1099`, `compiler/c/src/syntax/item.c:408`: `test "x" fn() -> () { }` is accepted. Target: `refuse_unit` for the result, in both.
      Test: a row for `test` and one for `bench` in `err_spellings.hype`.
- [ ] `compiler/hype/syntax/src/parser/expression.hype:940`, `:953`, `:975`, `compiler/c/src/syntax/expression.c:629`, `:647`, `:738`: `|(x)| x`, `|x: (i32)| x` and `fn() -> (i32)` are accepted, though parentheses around the whole of a pattern or a type are an error. Target: `refuse_parens` in all three, in both. In the result of a function type they stay around a `dyn` and around another function type, as `+`, `uses` and `from` could go on behind them.
      Test: rows for the three; `fn() -> (dyn A + Send)`, `fn() -> (fn() -> u8) uses Fs` and `fn() -> (fn() -> &u8) from a` are no errors.
- [ ] `compiler/hype/syntax/src/parser/expression.hype:373`, `compiler/c/src/syntax/expression.c:178`, `:240`: `xs[a else 1..]` is read as `(a else 1)..` with no word, where `xs[a else 1..4]` is an error; `xs[if c { 1 } else { 2 }..]` passes too. Target: before an open range both report `LongFallback` for an `else` and what follows a block. `ide/src/hover.hype:164` gets parentheses.
      Test: rows for both beside `let k = x else 0..5`.

#### front-12. The order of errors, and the look ahead
Files: `compiler/hype/syntax/src/lexer.hype`, `parser.hype`, `ast.hype`, `parser/expression.hype`, `compiler/hype/syntax/AGENTS.md`, `compiler/c/src/syntax/expression.c`
Needs: front-1      Waits for the owner: nothing
- [ ] `compiler/hype/syntax/src/lexer.hype:71`: hidden characters are reported before all other errors, so `claim_lexed` (`parser.hype:598`) stops too soon and no item counts as broken. The editor then tells errors that follow from a syntax error. Target: the errors are sorted by place where a hidden character was found; `claim_lexed` asserts the order.
      Test: in `ast.hype`, a text with a wrong escape in `a` and U+202E in `b` has two broken items.
- [ ] `compiler/hype/syntax/src/parser/expression.hype:125`, `compiler/c/src/syntax/expression.c:256`: the look ahead for `let` and `mut` in a pattern goes on over line ends while a bracket is open, so a file of open brackets takes 3.5 times as long for twice the lines. Target: a line end answers "no".
      Test: a pattern over three lines inside brackets still parses; measured once: 20,000 lines `f(a` take 1.3 s today, and twice the lines may take no more than twice the time.
- [ ] `compiler/hype/syntax/src/error.hype:18`: the bound of 256 is held by one text of some 600 brackets, so a bound of 128 would pass. Target: a table in `parser.hype` of each kind that nests (brackets, blocks, types, `else if`, `comptime match`) with the count that parses and that count plus one, which is `TooDeep`. The cases of chains are of `harness`. `compiler/hype/syntax/AGENTS.md` says that a sum of 254 terms is too deep: the first is 255.
      Test: the table; its counts are the same in C, by a row for each in `tests/syntax`.

#### front-13. The formatter's lines and comments
Files: `compiler/hype/fmt/src/formatter.hype`, `printer.hype`, `formatter/expression.hype`, `formatter/item.hype`, `tests/fmt/`
Needs: front-2      Waits for the owner: nothing
- [ ] `compiler/hype/fmt/src/printer.hype:286`: a last argument that ends in an empty block is measured up to the wrong line end, so the line stays at 101 columns for good. Target: `Until.Tail(at, end)`, taken where `at < next && next < end`.
      Test: a line of 100 columns stays, the same with one letter more breaks into a line for each argument.
- [ ] `compiler/hype/fmt/src/formatter.hype:143`: `skip` leaves the end of the last token behind, so a comment after `width:` / `width, // in cells` moves to the next field. Target: `pass`; `skip` goes.
      Test: that text gives `width:, // in cells`.
- [ ] `compiler/hype/fmt/src/formatter.hype:57`: a comment at the end of a file loses the blank line before it. Target: `last_comments()`.
      Test: `fn a() { }\n\n// end\n` stays; a file of comments alone stays; the same in a manifest.
- [ ] `compiler/hype/fmt/src/formatter/expression.hype:609`: a comment before the dot of a single call puts the call in the column of the statement. Target: `first_dot` also gives the first dot with a comment before it.
      Test: `let count = names // all of them` / `.len()` has `.len()` one level in.
- [ ] `compiler/hype/fmt/src/formatter/expression.hype:626`: `Type[A].new(…)` is split before `.new`, `Type.new(…)` is not. Target: one link of brackets is stepped over.
      Test: `Compiler[A64].new(a).compile(b)` breaks only before `.compile`. The repository is formatted again in the same change (`compiler/hype/codegen/src/compile.hype:42-48`).
- [ ] `compiler/hype/fmt/src/formatter/item.hype:65`: blanks at the end of a line of documentation stay. Target: they are trimmed, always; `same` compares the lines as they are written.
      Test: `/// Doc   ` gives `/// Doc`.

#### front-14. The formatter's check of itself
Files: `compiler/hype/fmt/src/same.hype`, `format_tree.hype`, `used_names.hype` (new), `formatter/used_names.hype`, `syntax/src/node.hype`, `driver/src/format_run.hype`, `ide/src/text_edit.hype`, `tests/harness/tests/hype/formatter.rs`
Needs: front-13      Waits for the owner: nothing
- [ ] `compiler/hype/fmt/src/same.hype:71-157`: two trees are compared as printed text, and a `@derive` is found by the words of that print. A change of the print changes what the check lets pass. Target: `Node.pairs`; runs of `use` in the file and of `@derive` as sorted lists; `used_names` moves to the root of `fmt`.
      Test: the two tests of `same.hype` stay; a changed operator, a dropped `mut` and a moved `use` of a body each differ.
- [ ] `compiler/hype/fmt/src/same.hype:14`: the panic says neither the file nor the line. Target: `Difference`, and `format` takes the name.
      Test: `difference` gives `(Tree, <the span of the second item>)` for two texts that differ there.
- [ ] `tests/harness/tests/hype/formatter.rs:188`: the sweep passes over each line with a comment and puts none in a new place, so the part with the most rules is tested least. Target: a test over each `.fmt` of `tests/fmt`: ` // c` and a line end after each token in turn, a package of many files for one run of `hype fmt`.
      Test: a second run changes nothing, and what stands before the comment is the same as before, blanks and commas apart. At least 1,000 texts parse.

#### front-15. Actions that are offered and then refused, or write the wrong thing
Files: `compiler/hype/ide/src/rewrite.hype`, `actions.hype`, `form.hype`, `selected.hype`, `put_value.hype`, `put_body.hype`, `take_function.hype`, `open_number.hype`, `slot.hype`, `trial.hype`, `fixes.hype`, `sema/src/code/called.hype`
Needs: front-4      Waits for the owner: nothing
- [ ] `compiler/hype/ide/src/put_value.hype:35`, `form.hype:151`: a comment after the last token inside parentheses is lost without a word. Target: `Rewrite.lost_comment`, asked by `Refactoring.write`; `loses_comment` goes, and `has_comment` stays for `put_body`, which refuses every comment among the arguments.
      Test: `let ‹b› = (a + 1 // Why.` / `)`, `a ‹else› (b + 1 // Why.` / `)` and `‹if› !(a && b // Why.` / `) { 1 } else { 2 }` offer nothing.
- [ ] `compiler/hype/ide/src/take_function.hype:143`: a function taken out of a method under `@when` has no condition. Target: `House` keeps the `when` of the member.
      Test: from a method with `@when(target.os == Os.Linux)` comes `@when(target.os == Os.Linux)` above `taken_out`.
- [ ] `compiler/hype/ide/src/open_number.hype:27-54`: a number with no type is missed in a `match` and in a call that gives a bare `T`, so the action is offered and refused after a whole check. Target: `.Match` is open where each arm is; a call is generic where the callee's result names one of its parameters; no `_`.
      Test: `seen(‹match a { 1 => 5, _ => 6 }›)` gives `let value: u8 = …`, `seen(‹min(1, 2)›)` too.
- [ ] `compiler/hype/ide/src/put_body.hype:259`: a body of several numbers is put in place with no type. Target: `Called.ends`; each end that is an open number gets the type.
      Test: `fn g(c: bool) -> u8 { if c { 1 } else { 2 } }` in `let q = ‹g›(c)` gives `if c { 1_u8 } else { 2_u8 }`.
- [ ] `compiler/hype/ide/src/slot.hype:81`: the guard of an arm and the value of a `with` get parentheses that the language refuses. Target: both join the arm of `.If`.
      Test: `let ‹b› = a == c` read in `Some(n) if b => n` gives `Some(n) if a == c => n`.
- [ ] `compiler/hype/ide/src/trial.hype:42`: a quick fix is given though it brings a new error, as only its own message is asked for: `impl[U] Fold[U] for Few[U] { }` gets a function that declares `U` twice. Target: `Trial.Written` holds the errors before and refuses a new one of the item it writes in; errors that were hidden by the old one stay allowed, as `ide/AGENTS.md` decides.
      Test: that `impl` is refused with the new error's text; the fix for a missing `use` that uncovers another error is given.

#### front-16. What the editor shows
Files: `compiler/hype/ide/src/completion.hype`, `fit.hype` (new), `symbols.hype`, `hover.hype`, `folding.hype`, `used_lines.hype`
Needs: front-3      Waits for the owner: nothing
- [ ] `compiler/hype/ide/src/completion.hype:434`: the first 100 names of other modules are offered, not the best. In a large package the exact name of `core` is never among them. Target: `fit.hype` from `symbols.hype`; all names are ranked, 100 kept, and only those get their `use`.
      Test: 120 names that hold `o…s` and one `Os` in the package read last: `Os` is the first of the 100.
- [ ] `compiler/hype/ide/src/completion.hype:323`, `hover.hype:125`: a constant is shown with its whole value; one line of 219,527 characters was sent. Target: a value over one line or over `VALUE_LEN_MAX` (120) characters is written ` = …`, in both.
      Test: a value of 120 characters is whole, one of 121 is ` = …`.
- [ ] `compiler/hype/ide/src/hover.hype:90`: `docs_of` has no `.Impl`, so a `use` is put between the documentation of an `impl` and the `impl`, which is an error. Target: `.Impl`, and a `match` with no `_`.
      Test: a file that starts with `/// It is copied.` / `impl Copy for A { }` gets its `use` above the documentation.
- [ ] `compiler/hype/ide/src/folding.hype:79`: two folds may start on one line. Target: each open bracket keeps how many folds there were when it opened; from there on those of the same first line go.
      Test: `foo({` / `1` / `2` / `}, {` / `4` / `5` / `})` folds 0..5 and 3..5.
- [ ] `compiler/hype/ide/src/folding.hype:92`: a `use` over several lines cuts the fold of the uses. Target: a line inside brackets that a `use` opened is of the uses.
      Test: three `use` lines, the second over four lines: one fold over all six.
- [ ] `compiler/hype/ide/src/completion.hype:271`: a function is offered with a `use` for a trait whose name the module has for something else, so the file declares the name twice. Target: `function` offers nothing there.
      Test: a module with its own `Show` gets no `show` of `core.fmt.Show`.
- [ ] `compiler/hype/ide/src/completion.hype:410`: `Some`, `None`, `Ok` and `Err` are offered as types. Target: `Builtin.from_name` gives the kind; the four are variants, and left out where only a type may stand.
      Test: after `x: ` none of the four; after `= ` all, of the kind `Variant`.

#### front-17. The files of `lsp`, moved
Files: `compiler/hype/lsp/src/question.hype`, `workspaces.hype`, `picked.hype`, `offers.hype`, `position.hype`, `documents.hype`, `checked.hype` (new), `document.hype`, `told.hype`
Needs: front-6      Waits for the owner: nothing
- [ ] `compiler/hype/lsp/src/workspaces.hype:365`, `:15`, `question.hype:24`, `:319`, `picked.hype:16`: four modules import each other in two rings. Target: `Documents.name_of`; `Checked` and `Reach` in `checked.hype`; `span_of` in `position.hype`; `AskedActions`, `write_actions` and `open_action` in `offers.hype`. No change in behaviour.
      Test: the tests that exist; no import of `workspaces` in `question` and none of `question` in `workspaces`.
- [ ] `compiler/hype/lsp/src/document.hype:13`, `question.hype:191`, `server.hype:1008`: a version is kept as text and `"2"` is compared with a number. Target: `Option[i32]`, read in `version_of`; `FileChange`; `text_of` and `kept` are private to `told`.
      Test: a version of `2147483647` comes back; one of `1.5` or `"1"` is none.

#### front-18. Two kinds of question
Files: `compiler/hype/lsp/src/question.hype`, `picked.hype`, `server.hype`
Needs: front-17      Waits for the owner: nothing
- [ ] `compiler/hype/lsp/src/question.hype:43`: one enum holds the questions of the text's program and those with a program of their own. An `Option` and four panics tell them apart, and a kind that one `match` forgets waits for ever. Target: `Asked`, `HereQuestion`, `TrialQuestion` and `PickedChange` as in 2.1.
      Test: the conversations that exist.

#### front-19. `server.hype` by its parts
Files: `compiler/hype/lsp/src/server.hype`, `client.hype`, `message.hype`, `queue.hype`, `document_answers.hype` (new), `error_list.hype`, `told.hype`, `search.hype` (goes), `lsp/AGENTS.md`
Needs: front-18      Waits for the owner: nothing
- [ ] `compiler/hype/lsp/src/server.hype:674-761`, `:998-1041`: what the editor takes is in `Style`, in four fields and in nine functions. Target: `Client.of` and `Client.write_capabilities`.
      Test: a table of `initialize` messages and the `Client` of each.
- [ ] `compiler/hype/lsp/src/server.hype:390-409`, `:525-626`, `:764-797`, `:871-950`, `told.hype:100-120`: the head of a message is written in four places, and the line of questions in two lists with one bound. Target: `message.hype`, `Queue`, `document_answers.hype`.
      Test: `Queue`: 256 pushes pass and the next is given back; `cancel` in the middle keeps the order; `end_of` takes those of one name alone.
- [ ] `compiler/hype/lsp/src/server.hype:720`: `prepareProvider` is sent to an editor that did not say it takes it. Target: `prepareSupport` alone decides it, `true` where the editor does not say it, and the notes say what an editor has to take.
      Test: without `prepareSupport` the capability is `"renameProvider":true`.

#### front-20. Conversations with the server
Files: `compiler/hype/lsp/src/messages.hype` (new, for tests), `tests.hype`, `tests/harness/tests/hype/lsp.rs`
Needs: front-19      Waits for the owner: nothing
- [ ] `compiler/hype/lsp/src/tests.hype:133`: `didOpen` is written out nine times in escaped JSON. Target: `messages.hype` with `open`, `change`, `close`, `ask`, and `Talk` with `send`, `step` and `until_idle`.
      Test: the tests that exist, and new rows: two workspaces of which one closes, `placed` with no path, a question while its workspace cannot be read, a hover counted in UTF-8, a header of 4,097 bytes.
- [ ] `tests/harness/tests/hype/lsp.rs:479`: the texts that nobody wrote are asked 11 kinds of question and never for the outline, the folds, the formatted text or a symbol of the workspace, all of which work on broken texts. Target: the four in `KINDS`, each with its own parameters.
      Test: the server answers all of them over every changed case.

#### front-21. One file, one module
Files: `compiler/hype/driver/src/package_files.hype`, `package_loader.hype`, `load_error.hype`, `editor.hype`, `lsp/AGENTS.md`, `compiler/c/src/driver/program.c`
Needs: front-10      Waits for the owner: nothing
- [ ] `compiler/hype/driver/src/editor.hype:31`, `package_loader.hype:215`: a module behind a link has the link's name in the program and the real one in the editor, so the editor tells its syntax errors alone. Target: `package_files.modules` gives an error for a link whose real path is outside of the package's folder, or is another module's. In both compilers.
      Test: a link to `../shared/x.hype` and one from `src/a.hype` to `src/b.hype` are errors with the path of the link; a package whose folder is behind a link is none.

#### front-22. Less waiting in the editor
Files: `compiler/hype/lsp/src/workspaces.hype`, `documents.hype`, `document.hype`, `server.hype`, `compiler/hype/sema/src/check.hype`, `docs/research/`
Needs: front-19; sema-tables-17, whose table of bodies has the rows for the third item      Waits for the owner: nothing
- [ ] `compiler/hype/lsp/src/workspaces.hype:235`: the errors of the file that is typed in wait for the bodies of all open files: 172 ms with one file open and 481 ms with 21. The limit is 100 ms. Target: `Stage.Typed`: the file of `Documents.last` first, told alone, then the other open files together.
      Test: two open files, the second typed in: its errors come after one step of `check`, those of the first after two. Measured again with 1 and 21 files.
- [ ] `compiler/hype/lsp/src/server.hype:815`: opening or closing a file with the text of the disk throws the checked program away: 2.9 s of checking for no change. Target: `TextOf`; `housed` compares by `Workspaces.holds(uri, text)`; a close keeps the program only for `Disk`; a program without the file stays, but for the document's own home.
      Test: an open with the disk's text gives no `Work.Read` and tells the file once by its version; a close after a change and no save gives a `Read`; a close after a save gives none.
- [ ] `compiler/hype/sema/src/check.hype:330`: the check of an associated type is run again for each question and pushes its error again. Target: a `Lazy` for each associated type of an `impl`, kept as those of functions are, in the table `bodies` that sema-tables-17 makes.
      Test: `check_file` twice leaves the number of `program.errors` as it was.
- [ ] `compiler/hype/ide/src/used_lines.hype:64`: each of 100 offered names parses and formats all `use` lines: 19 ms of 125, and 33 of 152 in a file with many. Target: the parsed `use` tree is kept, and each name is put into it. Only where front-16 leaves the share above a tenth.
      Test: the tests of `used_lines.hype`; measured before and after.

#### front-23. Files are parsed on several threads
Files: `compiler/hype/driver/src/package_loader.hype`, `loaded_file.hype`, `compiler/hype/sema/src/program/trees.hype`, `compiler/hype/AGENTS.md`
Needs: driver-25, for `LoadedFile` and the loader; sema-tables-14, for `add_module` with a tree and `known_tree`      Waits for the owner: nothing
- [ ] `compiler/hype/driver/src/package_loader.hype:215`, `sema/src/program.hype:666`: each file is parsed where its module is declared, one after another. That is 6.3 % of a check of 2.0 to 2.2 s, some 130 ms, on a high-end laptop CPU. Target: `LoadedFile`, `Program.known_tree`, `Threads.each` over the files with no tree, then `add_module` in order. A loop on one thread where less than 256 KiB is left to parse, as a thread takes some 20 µs to start; the bound is measured in this batch. The bullet of `AGENTS.md` that refuses threads in the check says that it is of bodies.
      Test: `check --dump` of the compiler's own packages is the same with one thread and with 16; an error in the third file of a package is the one told. Kept where the parse takes under 40 ms afterwards.

#### front-24. One machinery for the actions
Files: `compiler/hype/ide/src/edit.hype`, `free_name.hype`, `names_in.hype` (new), `rewrite.hype`, `standing.hype`, `rename.hype`, `trial.hype`, `put_body.hype`, `take_function.hype`, `form.hype`, `stand_in.hype`, `actions.hype`, `names.hype`, `outline.hype`, `sema/src/code/tested.hype`, `sema/src/program/def.hype`, `syntax/src/ast.hype`, `docs/DESIGN.md`
Needs: front-15, front-16      Waits for the owner: nothing
- [ ] `compiler/hype/ide/src/rewrite.hype:23`, `standing.hype`, `rename.hype:299-329`, `trial.hype:11`: two rings of two modules. Target: `Edit`, `Piece` and `NewName` in `edit.hype`; `new_error`, `errors_of` and `place_text` in `trial.hype`. No change in behaviour.
      Test: the tests that exist.
- [ ] `compiler/hype/ide/src/put_body.hype:329`, `rewrite.hype:148`, `form.hype:132`, `stand_in.hype:132`, `actions.hype:65`, `take_function.hype:42`: edits are spliced in three places, `inner` is `unwrapped`, seven of eight variants repeat `message`, the item around a place is found by five loops and the nodes of a file by 15. `Form`, `Change` and `Put` each name two things. Target: `splice`, one `unwrapped`, `Work { Fix, Refactor }`, `Ast.item_at`, `Ast.items`, `Ast.ids`; the ones in `take_function` and `put_body` are `TakenForm`, `TakenChange` and `PutBody`.
      Test: the tests that exist.
- [ ] `compiler/hype/sema/src/code/tested.hype:44`: `may_end_block` refuses an `if` for a difference that is not there. Target: the sentence of the decision in `docs/DESIGN.md:576`; the field and its uses in `write_if.hype:38-39` and `write_fallback.hype:62` go.
      Test: `match a { Some(n) => g(&ends()), None => 1 }` is offered an `if`.
- [ ] `compiler/hype/ide/src/names.hype:88`, `:170`, `references.hype:91`, `rename.hype:115`, `selected.hype:167`, `take_function.hype:255`, `outline.hype:151`, `completion.hype:468`, `sema/src/program/def.hype:85`, `syntax/src/tokens.hype:95`: which token names a declaration is listed twice, the places of a name are collected three times, a name is looked for among tokens twice, a text is put on one line twice, and `tokens.hype` has an `Ids` of its own. Target: `Ast.declared_name` with the longer list; `names.places_of`; `names_in(tokens, text, at, name) -> bool`; one `in_one_line(text, out: &mut String)`; `collections.table.Ids[Token]`.
      Test: `declared_name` for each kind that declares, `Variant`, `TypeParam` and `ValueParam` among them, and `None` for an expression.

#### front-25. Cleanup
Files: many, a line or two in each
Needs: front-14, front-24      Waits for the owner: nothing
- [ ] `compiler/hype/syntax/src/lexer.hype:358`, `parser.hype:1417`, `name.hype:14`: a branch that cannot be taken, a `.Newline` that never stands there with a comment that says it does, and a heap for the lexing of one word. Target: `assert(next > open)`; the pattern and the comment without it; `is_name(text)` for its three callers.
      Test: the 13 texts of `name.hype`.
- [ ] `compiler/hype/fmt/src/formatter/item.hype:300`, `:408`: branches for `[]` and for `uses impl`, which the parser refuses. Target: the first `if` alone; `f.eat_word(TokenKind.KwDyn)`.
      Test: the cases of `tests/fmt`.
- [ ] `compiler/hype/fmt/src/formatter/derives.hype:123`, `used_names.hype:129`: the frame of a list is written twice by hand. Target: one helper in `layout.hype` for the two.
      Test: the cases of `tests/fmt`.
- [ ] `compiler/hype/source/src/span.hype`: `span` and `source_file` import each other. Target: `Location` in `location.hype`.
      Test: none; a move.
- [ ] `compiler/hype/source/src/source_file.hype:131`, `sema/src/program/tests.hype:14`, `ide/src/tests.hype:44`, `ide/src/rename_tests.hype:54`: four helpers make a file for a test. Target: `source_file.file_of(heap, name, text)` under `@when(test)`.
      Test: the tests that use it.
- [ ] `compiler/hype/sema/src/program/error/resolve_error.hype:391`: `if !(!(…))`. Target: the condition itself.
      Test: the cases of `tests/check`.
- [ ] `compiler/hype/fmt/src/formatter/derives.hype:12`, `compiler/hype/syntax/src/escape.hype:6`, `syntax/src/lexer.hype:13`, `lsp/src/offers.hype:9`, `lsp/src/workspaces.hype:18`, and in `compiler/hype/ide/src` `actions.hype:23-25`, `colors.hype:14`, `completion.hype:8`, `:17`, `:18`, `:20`, `:25`, `fixes.hype:15`, `hints.hype:12`, `:16`, `join_if.hype:9`, `names.hype:9`, `:12`, `:16`, `open_number.hype:7`, `parameters.hype:12-14`, `:18`, `put_body.hype:17`, `put_value.hype:17`, `refactoring_tests.hype:8`, `references.hype:9`, `selected.hype:13`, `slot.hype:8`, `stand_in.hype:15`, `take_function.hype:20`, `take_out.hype:10`, `:15`, `tests.hype:11`, `trial.hype:11`, `turn_if.hype:9`, `used_lines.hype:16`, `writing_tests.hype:5`: names that a `use` brings and nothing reads. Target: those names go. They are searched for once more then, as earlier batches move some of the lines.
      Test: `hype check` of the workspace.

#### front-26. A chain is as long as it likes
Files: `compiler/hype/syntax/src/{parser,error}.hype`, `compiler/hype/syntax/src/chain.hype` (new), `compiler/hype/fmt/src/`, `compiler/hype/sema/src/{check,mir}/`, `compiler/hype/ide/src/`, `compiler/c/src/syntax/{parser,token}.c`, `compiler/c/src/sema/`, `tests/syntax/`, `tests/run/`, `tests/fmt/`
Needs: front-10, sema-bodies-15, sema-bodies-17, c-19      Waits for the owner: nothing
- [ ] `compiler/hype/syntax/src/parser.hype:364`, `compiler/c/src/syntax/parser.c:138`: a node is as deep as its deepest part and one more, so a chain counts by its length, and the text of the error says so. Target: `chain.hype` has `links(tree, node, into)`, which puts the links of a chain from its first operand outward into a buffer that the caller keeps: a binary operator whose left side is one of the same precedence, a call, a field, an index or a `?` of one,
      an alternative of a pattern, an `else if`. Such a node is as deep as its deepest part that is no link, and one more. The error loses its half sentence. The number of links is bounded by the length of the file.
- [ ] Each walk that calls itself for a left side or an `else`: the formatter, the checker, the lowering, the dumps, the editor's walks, and those of the bootstrap. Target: it asks for the links and goes along them by a loop, so its stack grows with the nesting alone. What checks a chain gives each link its type in the same order as today, so no error moves.
      Test: one generated program with each chain at 20,000 links, a sum that gives 20,000, calls of a method that adds one, alternatives of a pattern, `else if`: both compilers build it with a stack of 1 MiB, and it prints the right numbers; `hype fmt` gives the same text twice. `err_too_deep` with 257 brackets stays an error, and a sum in 256 brackets is taken.
- [ ] A chain of 20,000 links takes time that grows as its length. Test: twice as many links take under three times as long in `check`.
