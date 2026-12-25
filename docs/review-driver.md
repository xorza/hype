# Shape: the driver, `manifest`, `collections`, `target`

Paths are relative to the repository. `driver/` stands for `compiler/hype/driver/src/`, `manifest/` for `compiler/hype/manifest/src/`, `collections/` for `compiler/hype/collections/src/`. Signatures are Hype.

## 1. Root causes

**1. What `git` inherits is closed off one variable at a time.** `git` runs with the whole environment and configuration of whoever starts `hype`. Three variables of a calling `git` are shadowed, and a password prompt is stopped on the terminal alone. Every other variable, a password window and a person's hooks still get through. `std` cannot take a variable away from a child, so the code could only shadow.


**2. A stored answer is keyed by a name, and the name can mean something else.** The cache's own file `list` shares its names with the folders of a repository. A history answer is asked by a tag's name, which can move, and filed under the hash of what the tag held before. A test's numbers follow from its printed name, which has the package in front of it in a workspace alone.


**3. One question has several implementations, which differ at the edges.** The members of a workspace are found by two pieces of code and read by three. The edges of a chosen build are walked by `Choice` and again by the driver. The depth of a module, a wrong `workspace.hype`, "is this package pinned" and "whose rules count" each have two answers.


**4. An error is told as another one, is told late, or ends more than it concerns.** A decoding error hides a hash that differs. A cache that cannot be opened ends an editor's whole check. A child that did not start erases a failure that was already found. A device given as the output is replaced by a file.


**5. The search for a smaller failure assumes that each try ends.** A try is given zeros without end, and has no limit of its own. One try that loops takes the 10 seconds of the whole run. The search also runs numbers again that it has seen pass.


**6. The interners' table has the layout that `core.map.Map` refused.** It keeps no bits of a hash, fills to 7/8, and hashes every row again when it grows. A probe compares whole rows, and a new value is hashed twice.


**7. The pure parts are tested only from the outside, or by a number that is wrong.** The parser of `git ls-tree`, the hash table and four rules of the choice have no test of their own. The count of tries leaves out every step that succeeds.


## 2. Target

### Data structures

#### Environment of a child: `library/std/src/process.hype`

```hype
@derive(Copy)
export struct Variable { export name: &Str, export value: Option[&Str] }
```
- Says what a child has under one name. `None`: it has none, whatever this program has.
- A name stands once in `Command.vars`, so it cannot be both set and taken away. `system.start_child` refuses a second one, as today.

#### `git`: `driver/git.hype`

```hype
/// The variables by which one `git` tells another which repository it works on.
comptime OF_A_REPOSITORY: &[&Str]

/// The `.hype` files of a commit, and which commit that is.
pub struct CommitFiles { pub commit: CommitId, pub files: Vec[ContentFile] }

impl Git {
    pub fn files(self: &Self, scratch: &Str, repository: &Str, at: At)
        -> Result[CommitFiles, ReleaseError] uses Processes
    pub fn holds(self: &Self, scratch: &Str, repository: &Str, commit: CommitId, other: CommitId)
        -> Result[bool, ReleaseError] uses Processes
}

fn listed(heap: Heap, output: &[u8]) -> Result[Vec[Listed], ReleaseError]
fn said(heap: Heap, bytes: &[u8]) -> String
/// Whether a server refused to give a commit by its id: its words name the id.
fn is_refused(error: &Str, commits: &[At]) -> bool
```
- `OF_A_REPOSITORY`: `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_COMMON_DIR`, `GIT_CONFIG`, `GIT_DIR`, `GIT_GRAFT_FILE`, `GIT_IMPLICIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_NAMESPACE`, `GIT_NO_REPLACE_OBJECTS`, `GIT_OBJECT_DIRECTORY`, `GIT_PREFIX`, `GIT_QUARANTINE_PATH`, `GIT_REPLACE_REF_BASE`, `GIT_SHALLOW_FILE`, `GIT_WORK_TREE`. Each is given with `None`.
- The list is held to `git rev-parse --local-env-vars` by a test. `GIT_CONFIG_PARAMETERS` and `GIT_CONFIG_COUNT` are in that output and stay on purpose.
- `Git.holds` takes ids alone, so nothing can ask a history by a name that moves.

`ReleaseError` (`driver/release_error.hype`) gains `TooManyFiles`. `Git.output_of` gives it where a listing passes its bound. `TooLarge` is given by `listed` alone.

#### Cache: `driver/cache.hype`

```hype
comptime REPOSITORIES: &Str = "repositories"   // was PACKAGES = "packages"
comptime LIST: &Str = ".list"

impl Cache {
    pub fn commit(self: &Self, origin: &Origin) -> Option[CommitId] uses Fs
    pub fn keep_commit(self: &Self, scratch: &Str, origin: &Origin, commit: CommitId)
        -> Result[(), LoadError] uses Fs
    pub fn history(self: &Self, commit: CommitId, other: CommitId) -> Option[bool] uses Fs
    pub fn keep_history(self: &Self, scratch: &Str, commit: CommitId, other: CommitId, holds: bool)
        -> Result[(), LoadError] uses Fs
}
```
- `repositories/<hash>/`: the files of one content, and `.list`. No file that is kept has a part that starts with a `.` (`driver/git.hype:287`), so `.list` meets none.
- `commits/<digest of repository, tag and hash>`: the commit that a tag named when that content was fetched. Written with the content. An `At.Commit` has its id already and no entry.
- `histories/<commit>-<other>`: a fact about two commits, true for ever, so it is never asked again and never wrong.

```hype
// manifest/content_list.hype
/// The list whose bytes are `bytes`: `None` where that is not the one whose hash is `stated`.
export fn read(heap: Heap, bytes: Vec[u8], stated: ContentHash) -> Option[ContentList]
```
- The hash is of bytes and is compared before they are decoded. `Kept.read` does the same with a source file.

#### Files of a package: `driver/package_files.hype`

```hype
/// The module at `path`, `inner` from `src` on: `None` where it is no source file.
pub fn module_of(heap: Heap, path: String, inner: &Str) -> Result[Option[ModuleFile], LoadError]
```
- The only place that counts the folders of a module against `FOLDER_DEPTH_MAX` for a result. The walk of a folder keeps its own test to end early. It cannot disagree, as it counts the same folders.

#### What the root states: `manifest/root_rules.hype` (new)

```hype
/// What only the root of a build may state: a workspace, or a package that no workspace lists.
@derive(Eq)
export struct RootRules {
    export allow_unsafe: Option[PackageList],
    export allow_effects: Option[EffectLists],
    export pins: Vec[Dependency],
}

impl RootRules {
    /// Reads the values of its three keys, where the file has them.
    pub fn read(reader: &mut Reader, allow_unsafe: Option[NodeId], allow_effects: Option[NodeId],
        pins: Option[NodeId]) -> RootRules
}

impl Workspace { export fn rules(self: &Self) -> &RootRules }
impl Manifest  { export fn rules(self: &Self) -> Option[&RootRules] }
```
- `Workspace` holds a `RootRules`, `Manifest` an `Option[RootRules]`, `None` for a member. Asking a member for its pins is then a case the caller has to answer, and no empty list.
- `Manifest.pins`, `.allow_unsafe`, `.allow_effects` and the three of `Workspace` go.

```hype
// compiler/hype/sema/src/program/package.hype
/// The rules a build of `package` goes by: its workspace's, or its own.
pub fn rules_of(program: &Program, package: PackageId) -> Result[&RootRules, Reported]
```
- Replaces `effect_lists` and `unsafe_list`. `PackageGraph.rules()` is the one of the driver, which has no `Program` yet.

#### Reading a manifest: `manifest/entries.hype`, `manifest/standing.hype` (new), `manifest/release.hype`

```hype
/// A field of a named tuple: `name: value`.
@derive(Copy)
pub struct NamedField { pub name: &Str, pub name_at: Span, pub value: NodeId, pub field: NodeId }

impl Reader {
    /// Gives each field of the named tuple `value` to `read`, which says whether to go on. What is no
    /// named tuple, or no named field, is reported as not of `form`, and ends it.
    pub fn each_field(self: &mut Self, value: NodeId, form: Form,
        read: &mut fn(&mut Reader, NamedField) -> bool)
}

/// The address of a repository, by a transport nobody between can change what is read by.
@derive(Eq, Hash)
export struct Repository { text: String }
impl Repository {
    export fn new(heap: Heap, text: &Str) -> Option[Repository]
    export fn as_str(self: &Self) -> &Str
}
```
- `each_field` gives one field at a time. `Dependency.read_all` refuses `core` before a second field of one name, and each reader stops at its first wrong field.
- `Repository.new` is the one check: `is_repository` moves into it. `Origin.repository` and `Wanted.repository` are of this type, so `git` gets no address that was not checked.
- `standing.hype` holds `Standing` alone.

#### The choice: `manifest/choice.hype`, `manifest/choice/roots.hype` (new), `manifest/choice/settled.hype` (new)

```hype
/// The packages that take the place of any other of their names, before anything is asked for.
export struct Roots { heap: Heap, fixed: Map[String, Fixed] }

enum Fixed {
    /// It lies in a folder, which the caller knows by `node`.
    Folder(node: usize, folder: String, version: Option[Version], naming: Naming),
    /// A pin to a release, which the file `by` states.
    Release(release: Release, by: String),
}

impl Roots {
    export fn new(heap: Heap) -> Roots
    export fn add_folder(self: &mut Self, manifest: &Manifest, folder: &Str, node: usize,
        naming: Naming) -> Result[(), Conflict]
    export fn add_pin(self: &mut Self, release: &Release, by: &Str) -> Result[(), Conflict]
    /// Whether a pin puts another package in the place of the one at `node`, which declares `name`.
    export fn is_replaced(self: &Self, name: &Str, node: usize) -> bool
}

/// What a build has under a name.
@derive(Copy, Eq)
export enum Taken { Folder(node: usize), Release(nth: usize) }

/// Where a choice reads what it asks for.
export trait Repositories {
    type Error
    fn read(self: &mut Self, origin: &Origin, by: &Str) -> Result[Fetched, Self.Error]
    fn holds(self: &mut Self, origin: &Origin, other: &Origin, by: &Str) -> Result[bool, Self.Error]
}

impl Choice {
    export fn new(heap: Heap, roots: Roots) -> Result[Choice, Conflict]
    export fn ask(self: &mut Self, release: &Release, by: &Str) -> Result[(), Conflict]
    export fn settle[R: Repositories](self: Self, from: &mut R) -> Result[Settled, Unchosen[R.Error]]
}

/// The releases that were read, in the order they were, and what each name stands for.
export struct Settled {
    export releases: Vec[SettledRelease],
    export names: Map[String, Taken],
}
export struct SettledRelease {
    export origin: Origin,
    /// Of each dependency, in the order its manifest names them. Empty where that has errors, which the
    /// check reports.
    export needs: Vec[Taken],
}
```
- `Roots` is complete before `Choice` exists. That replaces the assertion "all of these come before the first `ask`".
- `settle` consumes the choice, so "chosen", "fetched" and "named" hold in the type `Settled`. `Choice.chosen`, `.fetched`, `.name`, `.is_pinned` go, and with them `Candidates.chosen` and the panic behind it.
- `Release(nth)` is an index into `Settled.releases`, whose order is that of the calls of `read`.
- A pin to a release is `Fixed.Release`: no `Option` that means "a folder".

#### The graph: `driver/package_graph.hype`

```hype
/// The manifest of a package, as far as it came.
enum ManifestFile {
    /// It was not read. Told at the package's turn to be loaded.
    Unread(cause: LoadError),
    /// It has errors: `report` is how they print.
    Wrong(source: SourceFile, report: String),
    Read(source: SourceFile, manifest: Manifest),
    /// The program has its text.
    Given(name: Option[PackageName]),
}

/// What a package in a folder asks for, before the choice.
enum Asked {
    Folder(node: usize),
    /// What the choice has of this name: a release, or a folder's package that a pin replaces.
    Name(name: String),
}

pub struct PackageNode {
    pub folder: Folder,
    file: ManifestFile,
    pub origin: Option[Origin],
    pub workspace: Option[usize],
    pub chooser: Chooser,
    /// The node of each dependency, in the order the manifest names them. `take` alone writes it.
    pub needs: Vec[usize],
}

pub struct WorkspaceNode {
    pub folder: Folder,
    pub source: SourceFile,
    /// How its errors print, where it has any.
    pub stated: Result[Workspace, String],
}

impl PackageGraph {
    /// The packages that a command over `folder` takes: the members of the workspace there, or the one
    /// package. Reads their manifests, and nothing they depend on.
    pub fn asked(heap: Heap, folder: &Str, reader: Reader) -> Result[PackageGraph, LoadError] uses Fs
    /// Finds what the packages asked for depend on, and chooses the releases.
    pub fn resolve(self: &mut Self) -> Result[(), LoadError] uses Clock, Env, Fs, Out, Processes
    /// Those asked for that have a program.
    pub fn programs(self: &Self) -> Result[Vec[usize], LoadError] uses Fs
    /// The one of them that `run` and `--output` mean.
    pub fn program(self: &Self) -> Result[usize, LoadError] uses Fs
    /// The name of the executable of a program, which no other member's has.
    pub fn executable_name(self: &Self, node: usize) -> Result[&Str, LoadError] uses Fs
    fn rules(self: &Self) -> Option[&RootRules]
}
```
- `Taken` of the driver, `UNKNOWN`, `Need`, `take_source` and the second `Releases` go. The lists of `Asked` live in `resolve` and end there. While `Roots` is at hand, an edge to a package for which `is_replaced` holds becomes `Name`, so `take` asks `Settled.names` and nothing else.
- One panic is left of ten: loading a package that is `Given`.
- `Wrong.report` and the error of `stated` are the `Report` of `compiler/hype/source/src/report.hype` once front-9 has it, and hold no text of their own then. `LoadError.Manifest` takes it as it is.
- `asked.hype` goes. `destination.hype` keeps the path of an executable, `place` and `of_tests`.

#### Loading a program: `driver/package_loader.hype`, `driver/loaded_file.hype` (new)

```hype
// driver/loaded_file.hype
/// A module that is read, and that the program does not have yet.
pub struct LoadedFile {
    /// Its package in `PackageLoader.packages`.
    pub package: usize,
    /// Its path in the package: `["world", "map"]`.
    pub path: Vec[String],
    pub file: SourceFile,
}

// driver/package_loader.hype
/// A package that is read.
struct LoadedPackage {
    /// `None`: the `core` that the compiler holds, which no graph has.
    node: Option[usize],
    manifest: SourceFile,
}

struct PackageLoader {
    heap: Heap,
    program: &mut Program,
    graph: PackageGraph,
    /// Depth first, in the order the manifests name them: the order the program gets them in.
    packages: Vec[LoadedPackage],
    /// Those of one package together, the packages in the order of `packages`.
    files: Vec[LoadedFile],
    /// Whether each node is in `packages`, and where.
    places: Vec[Option[usize]],
}

impl PackageLoader {
    /// Reads a package that is not read, and what it depends on.
    fn read_with_dependencies(self: &mut Self, node: usize) -> Result[(), LoadError] uses Fs
    fn read_package(self: &mut Self, node: usize) -> Result[(), LoadError] uses Fs
    /// Reads the `core` of the workspace, or takes the one the compiler holds.
    fn read_core(self: &mut Self) -> Result[(), LoadError] uses Env, Fs
    /// Gives the program all that is read, and the edges between them. Gives the id of each package.
    fn declare(self: &mut Self) -> Vec[PackageId]
}
```
- Reading touches no `Program`, and declaring reads no file and cannot fail. So whatever is done with all files at once stands between the two: front-23 puts the field `ast: Option[Ast]` into `LoadedFile` and its parse on threads there.
- The walk goes by `PackageNode.needs`. The names of the dependencies come from the manifest that the program has read, in `declare`, in the same order.
- `FileId`, `PackageId`, `ModuleId` and `Symbol` get the numbers they have today, as `declare` calls the program in today's order: a package's manifest, with its workspace's file before the first member, then its modules, then the next package.

#### An executable that is not written: `driver/executable.hype`

```hype
pub enum BuildError {
    /* Codegen, Link and Output, as front-10 has them */
    /// The path given is that of a device or a pipe, which no executable takes the place of.
    NoFile(path: String),
}
```

#### Tests and their failures

```hype
// driver/package_tests.hype (new)
pub struct PackageTests {
    /// The name that is printed before a test's, where several packages are run.
    pub package: Option[String],
    pub tests: Vec[PackageTest],
    pub executable: String,
    pub folder: String,
}
impl PackageTests {
    /// The name of a test as it is printed and as `--only` finds it: `app/main: runs`.
    pub fn shown(self: &Self, heap: Heap, test: &PackageTest) -> String
}

// driver/outcome.hype (new): Outcome, Tail, readable, moved from test_report.hype

// driver/test_process.hype
/// What is told once of a run that takes long.
pub struct Late { pub at: Instant, pub tell: &mut fn() }

/// Runs a test to its end, which nothing cuts short.
pub fn run_to_end(heap: Heap, place: TestPlace, args: &[&Str], late: Option[Late])
    -> Result[Outcome, IoError] uses Processes
/// Runs a test while it is wanted: `wanted` gives the moment to ask again, or `None` to have it killed,
/// and then there is no outcome.
pub fn run_while(heap: Heap, place: TestPlace, args: &[&Str], input: &[u8],
    wanted: &mut fn() -> Option[Instant]) -> Result[Option[Outcome], IoError] uses Processes

// driver/case_search.hype
/// Why a search ends before it is done.
@derive(Copy)
pub enum Stop { TimeUp, NotRun(cause: IoError) }

@derive(Copy)
pub enum Tried { Fails(nth: usize), Passes, Stopped(why: Stop) }

pub struct CaseSearch {
    heap: Heap,
    least: Numbers,
    width: usize,
    /// Hashes of the numbers that were seen to pass.
    passed: Set[u64],
    try_all: &mut fn(&[Numbers]) -> Tried,
}
impl CaseSearch {
    pub fn run(heap: Heap, first: &mut Numbers, width: usize, try_all: &mut fn(&[Numbers]) -> Tried)
        -> Result[(), Stop]
}

// driver/test_report.hype
@derive(Copy)
pub enum FailedCase {
    /// `is_cut`: a try ran far longer than the case, and was killed and taken to pass.
    Found(nth: u64, count: u64, end: CaseEnd, is_cut: bool),
    Unsteady,
    /// The system started none of the runs that would tell which it is.
    NotFound(cause: IoError),
}
@derive(Copy)
pub enum CaseEnd { Least, Stopped(why: Stop), NotRepeated }

// driver/failed_case.hype
impl CaseTest {
    pub fn find(self: Self, heap: Heap, first: Outcome, left: &mut Duration) -> TestEnd
        uses Clock, Processes, Threads
}
```
- `find` gives no error: a failure that was found is always printed, with what is not known of it.
- `SearchEnd`, `Stopped`, `Overdue`, `stopped_end` and the out-parameter `stopped` go. `Stop` says why, once.
- A test's identity is `PackageTest.name`, `main: runs`, with no package. The executable holds it, its seed follows from it, and `OlderBuild` compares it. `PackageTests.shown` is for a reader and for `--only`.

```hype
// library/std/src/random/cases.hype
enum Source {
    /// The numbers of a seed, without end: what a test asks for itself.
    Endless(random: SeededRandom),
    /// `BY_CHANCE` numbers of a seed and then zeros: what values are made of.
    Drawn(random: SeededRandom),
    /// Numbers handed over and then zeros.
    Handed(words: Vec[u64]),
}
impl Numbers { fn next(self: &Self) -> u64 }
```
- `Numbers.next` owns the count, the zeros and their bound. `Cases.own` and `OfValues.bits` call it and hold no rule.
- A source that ends in zeros gives `MADE_OF_MAX` numbers at most and then panics. `Endless` has no zeros and no bound.

#### Interners: `collections/interner.hype`

```hype
@derive(Copy)
struct Slot {
    /// The high half of the row's hash.
    hash: u32,
    /// Zero where the slot is empty.
    index_plus_one: u32,
}
struct IdTable { slots: Vec[Slot], len: usize }

impl IdTable {
    fn find(self: &Self, hash: u64, is_match: &fn(usize) -> bool) -> Option[usize]
    fn insert(self: &mut Self, heap: Heap, hash: u64, index: usize)
    fn copied(self: &Self, heap: Heap) -> IdTable
}

export fn find(self: &Self, value: …) -> Option[Id]      // in each of the three interners
impl Index[Id[T]] for Interner[T]                        // Output = T
impl Index[Id[[T]]] for SliceInterner[T]                 // Output = [T]
impl Index[Id[Str]] for StrInterner                      // Output = Str
```
- At most three slots in four are taken, as in `core.map` (`library/core/src/map.hype:289`).
- Growth places a slot by the bits it keeps. No row is read, and no closure is handed over.
- `is_match` runs only where the 32 bits agree.

#### A table at its own size: `collections/table.hype`

```hype
impl[T: Copy] Table[T] {
    /// A copy of it under the same ids, with room for its rows and no more, four at the least.
    export fn fitted(self: &Self, heap: Heap) -> Table[T]
}
```
- `Vec.from_slice` is the copy. Four is the least room of a `Vec` that is not empty (`library/core/src/vec.hype:20`). An empty table asks for nothing.

#### Hash: `collections/sha256.hype`

```hype
export fn digest(message: &[u8]) -> Array[u8, DIGEST_LEN]
```
- No heap and no out-parameter: the last one or two blocks are a buffer of 128 bytes on the stack.

### Ownership

```
main (one command)
├─ PackageGraph ─ owns nodes: Vec[PackageNode], workspaces: Vec[WorkspaceNode], roots: Vec[usize]
│  ├─ owns kept: Map[ContentHash, Kept]          filled by `resolve`
│  ├─ owns symbols: StrInterner                  of the manifests alone
│  └─ handle: node → node, node → workspace, by index
├─ Session ─ owns Program (sema)
└─ PackageLoader ─ owns PackageGraph, borrows &mut Program
   ├─ owns packages: Vec[LoadedPackage]          each manifest ──moved──> Program, by `declare`
   ├─ owns files: Vec[LoadedFile]                each file ──moved──> Program, by `declare`
   └─ handle: node → package by index, LoadedFile → package by index

PackageGraph.resolve (ends with the call)
├─ owns Roots ──moved──> Choice ──moved──> Settled
├─ owns asked: Vec[Vec[Asked]]                   a list a package in a folder
└─ owns Asker: Repositories ─ borrows &mut PackageGraph
   ├─ owns Releases ─ owns Option[Cache], Option[Git], kept ──moved──> PackageGraph.kept
   └─ owns nodes: Vec[usize]                     node of each release, in the order of `Settled.releases`

test_run.run
├─ borrows &[PackageTests]                       owned by main.test
├─ shared by the workers: Mutex[TestReport], Mutex[Vec[…]] failures, Mutex[Option[LoadError]], Atomic next
│  ══ thread boundary: Threads.run(workers) ══
└─ CaseTest (a value) ─ CaseSearch ─ owns least: Numbers, passed: Set[u64]
   └─ borrows try_all ─ shared by the tries of one step: Mutex first, Mutex failed, Atomic wanted, is_late, is_cut
      ══ thread boundary: Threads.run(width) ══

StrInterner, SliceInterner, Interner ─ own their rows and one IdTable; an Id is a handle to a row
```

Shared ownership today, and what becomes of it:
- `test_run.run`: `Mutex[TestReport]`, `Mutex[Vec]`, `Mutex[Option[LoadError]]`, `Atomic next`. Kept: scoped threads borrow them, and the owner takes them back by `into_value`.
- `failed_case.try_all`: `Mutex first`, `Mutex failed`, `Atomic wanted`, `Atomic is_late`. Kept, for the same reason. `Atomic is_cut` joins them.
- `std.random.cases.Numbers.asked`, an `Atomic`: kept. A test may ask from several threads.
- Test fixtures `streams.Printed`, `TwiceClock`, `Scripted`, `Handed`, `SetClock`: kept, as an effect is given by `&Self`.
- `manifest`, `collections` and `target` have none.

### Calls

```
check, test, bench, fmt
├─ PackageGraph.asked(folder) -> PackageGraph       [I/O: workspace.hype, each member's package.hype] [fails: LoadError]
├─ PackageGraph.resolve                             [fails: LoadError]
│  ├─ member_core                                   [I/O: nothing new where a member was read]
│  ├─ follow_folders -> Vec[Vec[Asked]]             [I/O: each package.hype]
│  ├─ choose, where a release or a pin is
│  │  ├─ Roots.add_folder, .add_pin                 [fails: Conflict]
│  │  ├─ Choice.new(roots), .ask                    [fails: Conflict]
│  │  └─ Choice.settle(&mut Asker) -> Settled       [fails: Unchosen[LoadError]]
│  │     ├─ Asker.read  ─ Releases.repository       [I/O: .list; processes, network] [fails: LoadError]
│  │     └─ Asker.holds ─ Releases.holds            below
│  └─ take(asked, settled)                          writes `needs`, once
└─ Session.load(graph) -> Vec[PackageId]            [I/O: every source] [fails: LoadError]
   ├─ read_with_dependencies, for each root         [I/O] [fails: LoadError, `Cycle` among them]
   │  └─ read_package ─ package_files.modules | Kept.modules ─ module_of
   ├─ read_core ─ core_folder                       [I/O: the cache, for an editor; core_folder fails: never]
   ├─ (front-23: the trees, on threads)
   ├─ declare                                       Program.add_workspace, .add_package, .add_module, .add_dependency
   └─ share                                         Program.add_shared

build, run
├─ PackageGraph.asked ─ programs | program ─ executable_name      [I/O: src/main.hype is there] [fails: LoadError]
└─ for each program: a graph of its own ─ resolve ─ Session.load ─ check
   └─ executable.write
      ├─ is it no file?                             [I/O: one question] [fails: BuildError.NoFile]
      ├─ compile, link                              [alloc: hot, area backend]
      └─ whole_file.write × 2                       [I/O] [fails: BuildError.Output]

Releases.holds(origin, other, by) -> bool           [fails: LoadError]
├─ commit_of(origin), commit_of(other) -> CommitId
│  ├─ At.Commit                                     itself
│  ├─ Cache.commit                                  [I/O]
│  └─ fetch(stated: origin.hash)                    [processes, network] [fails: ReleaseError.OtherContent]
├─ Cache.history(commit, other)                     [I/O]
└─ Git.holds(commit, other) ─ Cache.keep_history    [processes, network]

CaseTest.find(first, left) -> TestEnd
├─ of_seed × log2(count) + 1 ─ run_to_end           [I/O: a process each] [fails: into FailedCase.NotFound]
└─ CaseSearch.run -> Result[(), Stop]
   └─ first_of ─ leaves out what `passed` holds
      └─ try_all ─ Threads.run(width) ─ run_while   [I/O: a process a try, each with its own end]
```

### Modules

```
driver
main ─> package_graph, session, destination, executable, add_run, update_run, format_run, test_run, bench_run, lsp_run
session ─> package_loader ─> loaded_file, package_graph
package_graph ─> releases ─> cache, git
package_graph ─> folder, kept, package_files, manifest.choice
kept ─> package_files
test_run ─> failed_case ─> case_search
test_run, failed_case, bench_run ─> test_process ─> outcome
test_run, bench_run ─> package_tests
test_report ─> outcome, case_search (Stop, SMALLER_S)

manifest
package ─> standing, root_rules, dependency, package_option, entries
workspace ─> root_rules, dependency, entries
standing ─> workspace
root_rules ─> dependency, package_list, effect_lists, entries
dependency ─> standing, release, entries
```
`dependency ─> standing ─> workspace ─> dependency` is left as a cycle of `use`, which the language allows. `package` is out of it: today it is in it through `Standing`. No cycle in `driver`, `collections` or `target`.

New files: `driver/loaded_file.hype`, `driver/outcome.hype`, `driver/package_tests.hype`, `driver/command/tests.hype`, `manifest/root_rules.hype`, `manifest/standing.hype`, `manifest/choice/roots.hype`, `manifest/choice/settled.hype`. Gone: `driver/asked.hype`, `collections/all_below.hype`.

### Decisions

- **`git` loses the variables of a repository, and keeps those of a person.** The names are `git`'s own list for "another repository" ([`local_repo_env`](https://github.com/git/git/blob/master/environment.c), printed by `git rev-parse --local-env-vars`), with `GIT_NAMESPACE` and `GIT_QUARANTINE_PATH`, which it leaves out. `GIT_CONFIG_PARAMETERS` and `GIT_CONFIG_COUNT` stay: a person's `-c`, credentials and `insteadOf` come by them. Refused: to take away every `GIT_*` but a short list, as [pre-commit](https://github.com/pre-commit/pre-commit/blob/main/pre_commit/git.py) and [Cargo's local commands](https://github.com/rust-lang/cargo/blob/master/src/sources/git/cli.rs) do, which `std` has no list of names for and which loses what a person set up; the four that Cargo's fetch removes, by which a hook with a quarantine still fails.
- **`GIT_ASKPASS` is set and empty.** `git` asks it first and takes an empty one for nobody ([`git_prompt`](https://github.com/git/git/blob/master/prompt.c)), so neither `core.askPass` nor `SSH_ASKPASS` opens a window. Credential helpers still answer. Refused: to leave it, as Go, which sets `GIT_TERMINAL_PROMPT` and `GCM_INTERACTIVE` alone ([`modload`](https://github.com/golang/go/blob/master/src/cmd/go/internal/modload/init.go)): DESIGN.md says nobody is asked. Cost: a script behind `GIT_ASKPASS` that answers by itself is not run, and that machine needs a credential helper.
- **No hook runs in the cache's repositories**: `-c core.hooksPath=/dev/null`, the form `git`'s [manual](https://git-scm.com/docs/git-config) names. `git` for Windows translates the path, as Cargo relies on.
- **All of a repository is fetched only where the server refused the id.** Both refusals name it, "not our ref <id>" and "unadvertised object <id>", and no error of a network does. The id is in no language. Refused: to fall back whatever went wrong, as [Go](https://github.com/golang/go/blob/master/src/cmd/go/internal/modfetch/codehost/git.go) does because the texts vary: that pays a dead connection twice, and here nothing but the id is read. `ls-remote` as a test costs the same wait.
- **A history is asked by two commit ids and kept by them.** Go keeps the commit beside a version too, as `Origin.Hash` in the cache's `.info`. Refused: a key of names and content hashes, by which a moved tag leaves a wrong answer for ever. A tag with no id kept is fetched and compared, so the first run after this change asks the network once for each.
- **The files are kept under their hash and moved in whole**, which stays as it is: [Zig](https://codeberg.org/ziglang/zig/src/branch/master/lib/compiler/Maker/Fetch.zig) unpacks in `tmp/`, renames to `p/<hash>` and then compares. Refused: a separate file for the hash of an archive, as Go's `.ziphash`, since the list's own hash is the folder's name.
- **The folder is renamed to `repositories`**, so a cache of the old form is not read as changed. Cost: its old folder stays until a person deletes it. Own reasoning.
- **A test is known by its module and its text**, in one package's executable. Refused: the name that is printed, by which `hype test` in a member's folder and in its workspace run other cases, against DESIGN.md. Cost: the numbers of tests in workspaces change once.
- **One bound for what a try is given, and one for how long it runs.** The bound of 65,536 numbers makes the end the same on every machine. The clock is for a loop that asks for nothing. Hypothesis has both too: a [buffer that overruns](https://github.com/HypothesisWorks/hypothesis/blob/master/hypothesis/src/hypothesis/internal/conjecture/engine.py) and 300 s for the search.
- **What passed is remembered by a hash of 64 bits.** Two numbers of one hash would leave a smaller case untried, never print a wrong one. Refused: the numbers themselves, as Hypothesis' cache has them, up to 64 KiB a try. The set is bounded by the time of the search, a process an entry.
- **The words between `hype` and an executable of tests stay written on both sides, held by a test.** `std` is a package with versions of its own, so a compiler may meet another `std` than it was built with. A shared declaration would hold only the one it was built with. A test that builds and runs an executable holds both ends of this repository. Refused: exporting `HandedNumbers`, `Turn` and the rest from `std`, against `library/AGENTS.md`. Own reasoning.
- **The choice gives edges, not questions.** Refused: accessors that hold only after `settle`, which made a second walk over the same edges in the driver, and the pin that is passed over.
- **All files are read before the program gets the first.** Refused: to read and declare a package at a time, as today, which leaves no place where all files are at hand and none is parsed. The texts are held by the program for its whole life anyway, so it costs no memory. Own reasoning.
- **A program is checked alone, by a graph of its own**, though the command has one. What two programs of a workspace share is read again. Refused: one resolved graph for all, by which an error in one member would stop the others before they are built.
- **The interners' table follows `core.map`**, slots of 32 bits of hash and three in four taken. Refused: `Map` itself, which keeps the key a second time; a keyed hash against chosen collisions, as the source text is the user's own.
- **The compiler keeps a SHA-256 of its own, 154 lines with its tests.** So it has no library but `core` and `std`. Refused: `hype.crypto`, 16,431 lines more in each step of the bootstrap, and a package that `bootstrap-c` refuses today. Cost: two implementations, each held to the published examples. Own reasoning.
- **A variable is taken from a child by `Variable.value: Option[&Str]`, `None` for none.** One list says all of a child's variables, and a name cannot be both set and taken. As Node, where [`undefined`](https://nodejs.org/api/child_process.html) leaves one out. Refused: a second list, `Command.without`, by which a name can stand in both; Rust has a call, [`env_remove`](https://doc.rust-lang.org/std/process/struct.Command.html#method.env_remove). Cost: each use writes `Some(…)`.
- **A pin counts for a member of the workspace too, whatever it is to.** A program that uses `json` is built with the release that `json` is pinned to, as with a folder today, and as [Cargo's `patch`](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html) and Go's `replace` count for the whole build. Refused: an error in `workspace.hype`, by which an older release is tried only with the member taken out of the list. Cost: a check at the root still finds the member and the release, which stays the error of two packages of one name.
- **`--output` of a path that is there and no file is an error before anything is compiled**, a device, a pipe and a folder alike. Today the device is replaced by a file. Refused: nothing written to the null device, as [Go](https://github.com/golang/go/blob/master/src/cmd/go/internal/work/build.go) has it, a case by name for each system, where `hype check` asks the same; the bytes written into it, of which a reader sees half. Cost: who wants a build with no file names a real path.
- **A try of a failing test ends after ten times what the case itself took, 1 s at least**, and counts as passed; a line says that one was cut. The search has a limit by the clock already, 10 s for all, which one loop takes whole today, so the failure is told as large as it was found. Refused: a limit that a person gives, as [proptest](https://docs.rs/proptest/latest/proptest/test_runner/struct.Config.html)'s `timeout`, met only after the time is lost; a bound on the numbers alone, by which a loop that asks for none takes it all. Cost: on a loaded machine a slow try may be cut, which the line tells. My own reasoning.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

End-to-end tests of `hype` live in `tests/harness/tests/hype/` and run by `cargo gate-self` in `tests/harness`. `releases.rs`, `run_and_test.rs`, `formatter.rs`, `lsp.rs` and `messages.rs` are files of that folder. A test is named by what it holds, and extends the one that is named here where there is one. An item says which expectation there changes with it.

The order is that of `Needs`. driver-25 and driver-26 stand where they belong, before what waits for them.

#### driver-1. Nothing of a person or of another `git` is run or asked
Files: `driver/git.hype`, `driver/release_error.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `driver/git.hype:375`: a password window opens. `GIT_TERMINAL_PROMPT=0` stops the terminal alone, and `git` then starts `GIT_ASKPASS`, `core.askPass` or `SSH_ASKPASS`. Target: `GIT_ASKPASS` with an empty value beside the other two.
      Test: a repository behind a loopback server that answers 401, `SSH_ASKPASS` and `core.askPass` each a script that writes a file: status 1, "is not fetched", no file.
- [ ] `driver/git.hype:34`: `core.hooksPath` of a person's configuration runs hooks in the cache's repositories, six times for one fetch. Target: `OPTIONS` gets `"-c", "core.hooksPath=/dev/null"`.
      Test: a global `core.hooksPath` with a `reference-transaction` that ends with 1: the fetch works.
- [ ] `driver/git.hype:242-257`: each failure of a fetch by commit is followed by a fetch of all there is, also with no server there. The second error is told. Target: go on only where `is_refused(given.error, commits)`, else the first error.
      Test: `is_refused` by a table: both refusals with the id, one with another id, "Could not resolve host", "" . And an address that nothing answers at: a `git` in `PATH` that counts is called once with `fetch`.
- [ ] `driver/git.hype:401`: a listing over 64 MiB is told as "more than 64 MiB of `.hype` files", though what is too much is the names. Target: `ReleaseError.TooManyFiles`, "has more files than `git` can list in 64 MiB".
      Test: a `test` in `driver/release_error.hype` with the text of both. `each_text_of_an_error_is_shown_by_a_test` (`messages.rs:81`) then finds both, so the row of `TooLarge` in `UNSHOWN` (`messages.rs:25`) goes. `front-8` adds `NameNotText` and `GitListing` at the same place, so the two batches follow each other.
- [ ] `driver/git.hype:262,429`: `listed` and `said` have no test. Target: free functions over bytes.
      Test: `listed`: a name that is not UTF-8 gives `FileName`, and `NameNotText` once front-8 has it; the modes `120000` and `160000` are passed over; `a.hype` beside `A.hype` gives `FileName`; `.x/a.hype` is passed over; sizes that add up to 0x3ff_ffff are taken and to 0x400_0000 are `TooLarge`, as `:297` has it today. `said`: `"a\x1b[2J\nb"` is `"a[2J\nb"`, until front-8 shows such a character by its number. End to end: 501 files, two of them with one content, all arrive.

#### driver-2. A child without a variable, and `git` without those of another repository
Files: `library/std/src/process.hype`, `library/std/src/platform/{text_list,windows_command,system}.hype`, `library/AGENTS.md`, `tests/packages/children/src/main.hype`, `driver/git.hype`
Needs: driver-1      Waits for the owner: nothing
- [ ] `library/std/src/process.hype:36`: a child can be given a variable and cannot be kept from one. Target: `Variable.value: Option[&Str]`. `text_list.each_kept` leaves the name out as today, and `TextList.vars` and `WideText.push_vars` write only those with a value. The room of `windows_command.hype:63` and `text_list.hype:54` counts them alone.
      Test: `tests/packages/children`: `HYPE_B` set in this program and `None` for the child prints `HYPE_B: none`; `Some("")` prints `HYPE_B: `; a name that stands with `None` and with `Some` is `InvalidArgument`. On Windows `path` with `None` takes `Path` away. `windows_command.hype:244` gets a row with `None` between two that are written. Both compilers build the package, so both take the new `std`.
- [ ] `driver/git.hype:380-381`: `GIT_WORK_TREE` fails `init --bare`, `GIT_QUARANTINE_PATH` fails `init`, `GIT_NAMESPACE` hides every tag, and `GIT_COMMON_DIR` has `init` write `core.bare = true` into the caller's repository. Target: every name of `OF_A_REPOSITORY` with `None`. `GIT_OBJECT_DIRECTORY` is no longer set.
      Test: the loop at `releases.rs:512` over the whole list, `elsewhere` a real repository: status 0, and its `config` has the same bytes after. And each name that `git rev-parse --local-env-vars` prints is in the list, or is `GIT_CONFIG_PARAMETERS` or `GIT_CONFIG_COUNT`. And `GIT_CONFIG_COUNT=1` with an `insteadOf` still counts.

#### driver-3. The cache holds what it was given
Files: `driver/cache.hype`, `driver/kept.hype`, `driver/package_files.hype`, `manifest/content_list.hype`, `compiler/hype/driver/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `driver/cache.hype:31`: a repository with a folder `list` cannot be kept: its files make the folder, and the list cannot be written there. Target: `LIST = ".list"`, and `REPOSITORIES = "repositories"` in the place of `PACKAGES`. `compiler/hype/driver/AGENTS.md:9` names the folder.
      Test: a repository whose only package lies in `list/`: status 7, and a second run fetches nothing. `releases.rs:226,272,278,411,486,964` and `lsp.rs:396` name `packages` or `list` and change with it.
- [ ] `driver/kept.hype:29-39`, `driver/cache.hype:51-56`: a changed file that is no longer UTF-8 is told as a wrong encoding, with no word on how to mend it. Target: read bytes, hold them to the list, then decode. The list itself by `ContentList.read(bytes, …)`.
      Test: `a_kept_file_that_was_changed_is_an_error` writes a byte `0xff` at the end of each of its four files too: the same text as for `\n`.

#### driver-4. A history is of commits
Files: `driver/releases.hype`, `driver/cache.hype`, `driver/git.hype`
Needs: driver-1, driver-3      Waits for the owner: nothing
- [ ] `driver/releases.hype:147`, `driver/cache.hype:181`: the history is asked by the tag's name and the answer filed under the stated hash. A tag that moved gives a wrong answer that stays for ever, "neither has the other in its history". Target: `Git.files` gives the commit, by one `rev-parse` for a tag. `Releases.fetch` keeps it. `Releases.holds` asks `commit_of` twice and then by ids.
      Test, on `a_tag_that_is_moved_has_another_history`: `v1.0.0` with the value 2 above the commit asked for: 2. The tag moved to a side branch, a branch left on the old commit, the manifest as it was: with the cache 2 again; with an empty cache status 1 and "holds something else than is stated". With `commits/` deleted and the tag not moved: 2, and one more "fetching". The test's last part, the new hash stated: `NoLatest`, as today.

#### driver-5. A pin replaces a member too
Files: `driver/package_graph.hype`, `manifest/choice.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `driver/package_graph.hype:572`: where the pin is to a release, `folders` has the member itself, so `pinned_name` says that nothing replaces it. Target, in place until driver-15: `Choice.pin(name) -> Option[Pin]` with `enum Pin { Folder, Release(node: usize) }`. Replaced is: `Release` always, `Folder` where `folders[name]` is another node, and with no pin never.
      Test: a member `json` of value 5, a release of value 7, a folder beside of value 9, and a program that takes `json` by the workspace: no pin 5, pinned to the release 7, pinned to the folder 9. Today 5, 5, 9.

#### driver-6. A test has one name, wherever it is run
Files: `compiler/hype/sema/src/program/{names,entry}.hype`, `driver/main.hype`, `driver/test_run.hype`, `driver/bench_run.hype`, `compiler/c/src/sema/entry.c`, `compiler/hype/driver/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/hype/sema/src/program/names.hype:361`: a test is `main: runs` where its package is checked alone and `mona.app/main: runs` in the workspace. The name gives the seed, so its cases are others, and an older build of benches from the one is not found in the other. Target: `TestName` writes the module and the text. `PackageTests` gets `package`, from `Program.package_name`, and `shown` is what is printed and what `--only` is matched with.
      The twin: `compiler/c/src/sema/entry.c:216`, the module's path without its package.
      Test: the workspace of `a_workspace_runs_its_program_and_the_tests_of_its_members` with a `@cases(100)` that fails: one case number and one value, from the root and by `hype test app`. `build/<target>/mona.app.test "main: runs"` gives 0. `run_and_test.rs:417-433` stays, as the printed names do. A dump of MIR of a workspace's tests changes alike in both compilers, which `self_hosted.rs:627` holds over this repository; `tests/mir/tests.mir`, of one package, stays.

#### driver-7. What a try is given ends
Files: `library/std/src/random/cases.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `library/std/src/random/cases.hype:61-67`: numbers handed over for the test's own `Random` are followed by zeros without end, so `while Random.below(6) != 5` never ends. Only those of values are bounded. Target: `Numbers.next` over the three sources. The panic: "a case asks for more than 65536 numbers: zeros have to make one that ends".
      Test: `Handed([1])` gives 1, then 65,535 zeros, and panics at the next, for values and for the test's own; `Drawn` gives 4,096 numbers and zeros and panics at the same place; `Endless` gives 65,537 numbers. In `driver/case_search.hype` the fixture `Handed` gives the same zeros and needs no bound.

#### driver-8. Files for what two modules share
Files: `driver/test_report.hype`, `driver/test_run.hype`, `driver/outcome.hype`, `driver/package_tests.hype`, `driver/test_process.hype`
Needs: driver-6      Waits for the owner: nothing
- [ ] No behaviour changes. `Outcome`, `Tail` and `readable` to `outcome.hype`; `PackageTests` and `PackageTest` to `package_tests.hype`; `SLOW_S` to `test_process.hype`; `SMALLER_S` to `case_search.hype`, which the report and the run both read. `bench_run` then takes nothing from `test_run`.
      Test: those of `test_report.hype` that are of `Tail` go with it.

#### driver-9. A failure that was found is told
Files: `driver/{failed_case,case_search,test_process,test_run,test_report,bench_run}.hype`
Needs: driver-8      Waits for the owner: nothing
- [ ] `driver/failed_case.hype:49,51`: where a run of the halving does not start, the error replaces the failure that was found, and the test is told as "not run". Target: `find -> TestEnd`, `FailedCase.NotFound(cause)`, the outcome `first` and the line "which case it is was not found: ${cause}".
      Test: a fixture whose third start fails with `NotFound`: `Ran(first, NotFound(NotFound))`. End to end: a test with cases that removes its own executable and then fails is "failed", with its panic.
- [ ] `driver/failed_case.hype:76-91`: why a search stopped goes by an out-parameter, and `None` there means "time is up" by agreement. Target: `Stop` in `Tried.Stopped` and as the error of `CaseSearch.run`.
- [ ] `driver/test_process.hype:28`: `run` gives an `Option` that three callers of four panic on. Target: `run_to_end` and `run_while` over one private loop. `Overdue`, `bench_run.run_to_end` and three panics go. `CaseTest.of_seed` is the one place that writes `<seed> <first> <end>`; `Listed.run` calls it.
- [ ] `driver/case_search.hype:178-181`: the branch `end < step` cannot be reached, as `end >= len >= step`. Target: delete it. The pinned ends stay.
- [ ] Nothing holds a killed try, the width, the order after the search or an error of `find`. Target: one `@when(test)` `ScriptedChildren` in `test_process.hype`, a list of ends by argument and position, for `failed_case`, `test_run` and `bench_run`.
      Test: of three tries where the second fails, the third is killed and the first is waited for; a test with effects has one child at once, `--jobs 3` three, none given 16; two failures are printed in the order of the tests whichever ends first.

#### driver-10. A try has an end of its own
Files: `driver/{failed_case,test_report}.hype`, `compiler/hype/driver/AGENTS.md`
Needs: driver-7, driver-9      Waits for the owner: nothing
- [ ] `driver/failed_case.hype:114-125`: a try is stopped only when the 10 seconds of the whole run are over, so one that loops takes them all, from the failures after it too. Target: `find` measures the run of the case alone. A try ends after ten times that, 1 s at least, is killed and counts as passed, and `is_cut` says so: "a try that ran far longer was stopped, so a smaller one may fail too".
      Test: a script where a first number below 10 never ends and one of 10 or more fails, with a clock that steps 100 ms a question: `Found(end: Least, is_cut: true)` and the first number 10. Today `TimeUp`. With no try cut the line is absent.

#### driver-11. Rules with one implementation, in small
Files: `driver/{package_files,kept,add_run,package_graph}.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `driver/kept.hype:53`: the depth of a fetched module counts the file's own name, so a package with 32 folders is taken from a folder and refused from a repository. Target: `package_files.module_of`, for both.
      Test: a module below 32 folders is found in both, below 33 `TooDeep` in both.
- [ ] `driver/add_run.hype:134`: `hype add` of a repository whose only `package.hype` lies in a folder such as `${a}` ends the program at the assertion in `write_formatted` (`:154`). Target: `package_folder` counts only a folder that is empty or `is_inward`. With none left it is `NoPackage`.
      Test: the folders `${a}` and `a${b`: status 1, "is no package". A second package in `ok/` is then the one that is taken.
- [ ] `driver/add_run.hype:126`: errors in a repository's `workspace.hype` are not told, and "is no package" is. Target: the lines of `package_graph.hype:491-497` as a function `whole_workspace(place) -> Result[&Workspace, LoadError]`, which both call.
      Test: a repository whose `workspace.hype` is `members = 1`: its error at `1:11`.
- [ ] `driver/add_run.hype:46`: a label that is no name, or is taken, is told only after two fetches. Target: `add` holds a given label to `is_name` and to `has_label` before `Releases.new`. The later test stays for a label that is inferred.
      Test: `--as 1x` and `--as` with a taken name, with no `git` in `PATH`: `NoName` and `Taken`, no "fetching".

#### driver-12. What is written, and what an editor loses
Files: `driver/{executable,whole_file,package_loader}.hype`
Needs: front-9 for the third item      Waits for the owner: nothing
- [ ] `driver/executable.hype:59-64`: the executable is moved over a device or a pipe. Target: `BuildError.NoFile(path: String)`, printed "${path}: error: is no file", given before `compile` where `Fs.info(output)` says `FileKind.Other`, through a link too. A folder keeps its error.
      Test: a named pipe, and a link to one: status 1, "is no file", the pipe is still there. By reading on Windows, where `Fs.info` tells no device apart: that is `core-std`'s. The variant joins the enum as front-10 draws it, public and with a `render`; done before front-10, it is a variant of the private one. The same defect in `compiler/c` is c-14, in the same words; no shared case has it, so either may go first.
- [ ] `driver/whole_file.hype:41`: `hype fmt` stops with "written since it was read" where two names lead to one file, which it has just written itself. Target: `replace` gives `true` and writes nothing where the file holds `text` already.
      Test: `src/b.hype` a link to `src/a.hype`, `src/c.hype` to be formatted too: status 0, all three in the one style. A file with a third text is still left alone.
- [ ] `driver/package_loader.hype:115`: a cache that cannot be opened ends an editor's whole load, and every error of the program is lost. Target: `core_folder(heap, reader) -> String`, which falls back to `CORE_PACKAGE`.
      Test: `hype lsp` with `HYPE_CACHE` naming a file: a wrong type in `src/main.hype` is still told. Needs front-9, by which no location is given for a file whose name is no path from the root (`compiler/hype/lsp/src/question.hype:334`).

#### driver-13. `Standing` in a file of its own
Files: `manifest/{package,standing,dependency,workspace}.hype`, `driver/package_graph.hype`, `driver/destination.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] No behaviour changes. `Standing` (`manifest/package.hype:62`) to `standing.hype`, so `dependency` no longer names `package`.
- [ ] `manifest/workspace.hype:40`: `Member.at` is written and never read. Target: delete it.

#### driver-14. The manifest's types say what they hold
Files: `manifest/{root_rules,package,workspace,entries,dependency,package_option,effect_lists,release}.hype`, `driver/{package_graph,command,listing,releases,git}.hype`, `compiler/hype/sema/src/program/{package,effect_packages,unsafe_packages}.hype`
Needs: driver-13      Waits for the owner: nothing
- [ ] `manifest/package.hype:37-40`, `manifest/workspace.hype:29-32`: the same three keys are stored and read twice, a member's empty pins look like stated ones, and three callers choose between the two files. Target: `RootRules`, `rules_of` in `sema`, `PackageGraph.rules` in the driver.
      Test: `manifest/tests.hype`: a member's `rules()` is `None`, a lone package's with no key is `Some` with nothing in it. The errors of `tests/manifest` stay, as they are sorted by place (`driver/load_error.hype:152`).
- [ ] `manifest/dependency.hype:67-83`, `package_option.hype:30-46`, `effect_lists.hype:34-50`: one walk of a named tuple, written three times. Target: `Reader.each_field`.
      Test: the shared cases stay, with `core` written twice among the dependencies: the error is `CoreDependency` at the first.
- [ ] `manifest/release.hype:246`: the check for a host that `ssh` would take for an option sees only the start of the address. Target: `Repository.new`, which tests the host after the last `@` of the authority and after a `[`.
      Test, rows of `manifest/tests.hype:99`: `ssh://x@-oProxyCommand=y/json`, `ssh://[-oX]/json` and `ssh://git@/json` are refused; `ssh://git@example.org/json`, `ssh://[::1]/json` and `https://example.org/-a` are taken.

#### driver-15. The choice is settled once
Files: `manifest/choice.hype`, `manifest/choice/{roots,settled,tests}.hype`, `driver/package_graph.hype`, `driver/releases.hype`
Needs: driver-5, driver-14      Waits for the owner: nothing
- [ ] First the tests that are missing, over today's code: a release that its own workspace states is found by the workspace's folder; a manifest with errors has no needs and stops nothing; 1,024 packages are taken and the 1,025th is `TooMany`; a package in a folder with a version, asked for at a commit, is taken with no `OldFolder`; `Standing.Member(None)` reports nothing of `workspace`.
- [ ] `manifest/choice.hype:386-413`, `driver/package_graph.hype:716-805`: four accessors hold only after `settle`, and the driver walks each release's dependencies a second time, with four panics. The two walks differ, which is the cause of driver-5. Target: `Roots`, `Choice.settle(self: Self, …) -> Settled`. `follow` writes each release's needs as it goes, by node, and `settle` turns them into `Taken`.
      Test: `choice/tests.hype` compares whole values of `Settled`: a neighbour by path, a name that a pin takes, a name that a folder takes, and a neighbour whose manifest has errors, which is `Release(nth)`.
- [ ] `driver/package_graph.hype:461-472`: two `Releases`, each with a cache of its own, as two closures each need one. Target: one `Asker` with `read` and `holds`.
      Test: a build that asks for a history opens the cache once: counted by the fixture for `Fs`.

#### driver-16. A manifest is read, wrong or not there
Files: `driver/{package_graph,package_loader,listing,destination}.hype`
Needs: driver-15      Waits for the owner: nothing
- [ ] `driver/package_graph.hype:60-73,99`: `source`, `manifest` and `needs` together say in which state a node is, `UNKNOWN` is a node that is none, and ten `panic(` stand where the types say too little. Target: `ManifestFile`, `Asked`, and `needs` written by `take` alone, also where nothing is chosen. `require` tells `Wrong.report` and parses nothing again. `WorkspaceNode.stated` keeps its report too.
      Test: a manifest with an error is parsed once: `hype check` of it tells each error once and in one order, for the root, for a member and for a release.

#### driver-17. The member that is `core` is found in one pass
Files: `driver/package_graph.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `driver/package_graph.hype:141-187`: for each root all members of its workspace are read, so N members cost N² reads, 0.6 s of a check at 400. Target: go over the distinct workspaces of the roots. The name comes from a node that has been read, and from the file otherwise.
      Test: a counting `Fs`: `resolve` over the 8 members of a workspace with no `core` opens a `package.hype` 8 times, 72 today. Which member is `core` stays: the case with `hype.core` listed last.

#### driver-18. A command has one list of its packages
Files: `driver/{asked,package_graph,destination,main,format_run,editor,session,package_loader}.hype`
Needs: driver-16, driver-17      Waits for the owner: nothing
- [ ] `driver/asked.hype:21-112`, `driver/package_graph.hype:486-514`, `driver/destination.hype:56-88`: the members of a workspace are found twice, "is it a member of this one" is decided twice, and their files are read three times, once more for each program built. Target: `PackageGraph.asked`, `.programs`, `.program`, `.executable_name`. `Session.load` takes the graph. `build` and `run` make one for the command and one for each program. The folder of a test is `node.folder.at`, and `.` where that is empty.
      What stays: a program is checked alone, and a manifest that is not read is told when its package's turn comes.
      Test: `a_workspace_runs_its_program_and_the_tests_of_its_members` as it is, from the root, from `..` and by a path with a link in it; `StrayMember` for a member with a workspace of its own, by `check` and by `build`, with one text; two members with one `executable`, `SameExecutable`, also where the second has a manifest with errors, which is passed over.

#### driver-25. Files are read first and declared after
Files: `driver/{package_loader,loaded_file}.hype`
Needs: driver-18      Waits for the owner: nothing
- [ ] `driver/package_loader.hype:216-268,95-134`: a file is given to the program, which parses it, as soon as it is read, so files are parsed one after another. front-23 parses them on threads and needs them side by side. Target: `LoadedFile`, `LoadedPackage`, `read_package`, `read_core`, `declare`. `load_package`, `load_core` and `dependency` go. No behaviour changes.
      Test, first over today's code: a workspace of `app`, which needs `b` and `a`, where `b` needs `a`: the names of `program.files()` are the workspace, then `app`, `b`, `a`, each with its manifest before its modules, then `core`. `a` needing `b` too is `Cycle` with the folders in today's order. A module of `b` that is not UTF-8 is the error told where there is a cycle behind it. `check --dump` of the compiler's own packages is the same before and after.

#### driver-26. A table is copied at its own size
Files: `collections/table.hype`, `library/core/src/vec.hype` (a test)
Needs: nothing      Waits for the owner: nothing
- [ ] `collections/table.hype:12`: a table that grew by doubling cannot be kept without the room it does not use. backend-14 keeps 3,628 functions of the compiler so, with 253 MiB that hold nothing. Target: `Table.fitted`.
      Test: five rows pushed, where a table has room for 8: `fitted` has the same rows under the same ids, and a row pushed to the copy is not in the first; an empty table gives an empty one. A `Heap` is one type that no test can put a counter into, so the room is held where it is made: in `vec.hype`, `Vec.from_slice` of 5 values has `room` 5, of one 4, of none 0.

#### driver-19. The interners' table keeps the hash
Files: `collections/interner.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] First the tests, over today's code: `IdTable` with 20 values whose hash is `0xffff_ffff_ffff_ffff`, so each starts at the last slot and goes round: every id before and after each growth, and one that is absent. `Interner`, `SliceInterner` and `StrInterner` with 1,000 values: ids in the order they came, and the same again. `copied` gives the same ids, and the two then grow apart. `Table` and `SideTable`: ids in order.
- [ ] `collections/interner.hype:21-91`: interning is 7.4 % of a check. A probe reads each row it passes, the table fills to 7/8, growth hashes every row again and a new value is hashed twice. Target: `Slot`, three in four, `insert` with no closure.
      Test: a hash that counts its calls: one for each `intern`, new or not, over 1,000 values. The table has 8 slots with 6 values, 16 with 7 to 12, 32 with 13 to 24.
- [ ] `collections/interner.hype:169`: `copied` interns every slice again. Target: three buffers copied. sema-tables-17 adds `Interner.intern_new` to the file afterwards, and what else a copied body costs is `Mir.instance_of` of sema-tables-24.
      Test: as above, with the count of hashes 0.

#### driver-20. An interner is read one way
Files: `collections/interner.hype`, and the callers in `compiler/hype`
Needs: driver-19      Waits for the owner: nothing
- [ ] `collections/interner.hype:107,182,199,204`: `get` is a search in one interner and a read in another, and a read is `[id]`, `get(id)` or `text(id)`. Target: `find(value)` and `[id]` in all three. `Interner.get`, `SliceInterner.get`, `StrInterner.text` go, 86 calls of `symbols.text(` among them. A change of names alone, by itself, right after the merge of what else touches `sema`.

#### driver-21. A digest is a value
Files: `collections/sha256.hype`, `manifest/content_hash.hype`, `driver/cache.hype`, `compiler/hype/link/src/{identity,macho}.hype`, `compiler/hype/AGENTS.md`
Needs: driver-4      Waits for the owner: nothing
- [ ] `collections/sha256.hype:33`: 32 bytes of a known size are appended to a list on a heap, and each caller makes one. Target: `digest(message) -> Array[u8, DIGEST_LEN]`. `ContentHash.of_bytes`, `ContentList.holds` lose their `heap`. The reason for a second SHA-256 goes to `compiler/hype/AGENTS.md`.
      Test: the published examples as today, and messages of 55, 56, 63, 64, 119 and 120 bytes, where the last block splits, against `library/crypto`'s values. The identity in an executable stays: the comparison of bytes in CI.

#### driver-22. The search runs nothing twice
Files: `driver/case_search.hype`, `compiler/hype/driver/AGENTS.md`
Needs: driver-9      Waits for the owner: nothing
- [ ] `driver/case_search.hype:213-225`: with `low` still 0 each step tries 0 and the same low bits again, and each round tries what the round before did: 11 to 31 % of all tries, each a process. Target: the first words only in the first step of `descend`; `first_of` leaves out what `passed` holds.
      Test: over the five rules of the file no numbers are tried twice; the ends stay the pinned ones.
- [ ] `driver/case_search.hype:336`: a step that succeeds counts 0 tries at a width of 1, so the pinned counts and "36 to 364" in the document are too low. The true counts today are 48 to 401. Target: `first + 1`. Pin the counts after the item above, and write their range in the document.
      Test: the pinned texts, blessed once.

#### driver-23. Both ends of the protocol of a test meet
Files: `driver/test_process.hype`, its tests
Needs: driver-9      Waits for the owner: nothing
- [ ] `driver/case_search.hype:40`, `driver/failed_case.hype:113,165`, `driver/bench_report.hype:18,32` against `library/std/src/random/cases.hype:80,161` and `std.bench`: the words, their order and their layout are written on both sides, and nothing in Hype joins them. Target: a test of the driver builds a package with `Session` and `executable.write`, and runs it by `run_to_end` and `run_while`.
      Test: `Numbers([1], [])` and `Numbers([], [])` of `input` make the lists `[0]` and `[]`; `of_seed(7, 3, 4)` prints the values that `Numbers.of_case(7, 3)` makes; `Turn.of_text` reads what a bench wrote. Today `run_and_test.rs:249-261` holds a part of it from the harness, and stays.

#### driver-24. What nothing uses
Files: `collections/*`, `manifest/*`, `driver/*`, `compiler/hype/{ide,lsp}/package.hype`, `compiler/hype/sema/src/{check,program}/*`, `compiler/hype/target/src/platform.hype`
Needs: driver-1 to driver-23, driver-25, driver-26: it is the last of this area      Waits for the owner: nothing
- [ ] `collections/all_below.hype`: a range is an iterator, so `(0..count).all(…)` says it. Eleven calls in `sema`: `check/fit.hype:610,635,668,699`, `check/fallible.hype:229`, `program/types.hype:158`, `program/solve.hype:834,913,932,948,974`.
- [ ] Items brought in and not used: `driver/child.hype:3` `StopError`; `driver/editor.hype:8,14`; `driver/failed_case.hype:13`; `driver/lsp_run.hype:9` `Next`; `driver/session.hype:4,8`; `driver/test_process.hype:7,10` `ChildRead`; `manifest/choice.hype:13`; `manifest/content_hash.hype:1` `DIGEST_LEN`; `manifest/package_option.hype:9` `Node`; `manifest/portable_name.hype:6` `panic`, `:8`; `manifest/tests.hype:16`.
- [ ] The dependency `collections` of `compiler/hype/ide/package.hype:5` and `compiler/hype/lsp/package.hype:5`. Comments that say what is not so: `collections/sparse_maps.hype:12`, `manifest/entries.hype:51`, `manifest/content_hash.hype:13`, the last two with paths of Rust.
- [ ] `manifest/hex.hype:32-42`: a digit by `${half:x}`. `manifest/content_hash.hype:39`: the digits written, and not the whole form cut. `manifest/version.hype:31`: `u32.parse` after the tests of digits and of a leading zero, which stay. `collections/table.hype:99,116`: one `impl`. Tests: those of the files, with `4294967295` taken and `4294967296` refused as a part of a version.
- [ ] `collections/sparse_map.hype:41` `is_empty`, which its own tests alone call: `len() == 0` there. `@when(test)` on the helpers at `sparse_map.hype:113,118` and `sparse_maps.hype:118,122,131,138`.
- [ ] The tests of `driver/command.hype`, which are 280 of its 725 lines, to `driver/command/tests.hype`. A move alone.
- [ ] `compiler/hype/target/src/platform.hype:101`: rows for the two pairs that are no target, `x86_64-macos` and `aarch64-windows`: `from_name` is `None`.

