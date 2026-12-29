# Review of the C compiler

The scope is `compiler/c`, some 55,000 lines, 42,000 of them in `src/sema`, at commit `a823689e`. A path is below `compiler/c/src/sema` unless it starts with another
folder of `src`. "Hype" is the compiler in `compiler/hype`. What [`simplify.md`](../proposals/simplify.md) decides is not repeated, and its [order](../proposals/simplify.md#order) says when each batch here is taken.

Each bug says how it is known:

- **run**: a program gave the outcome told here, by the default build on Linux on x86-64, beside Hype built from the same sources.
- **read**: followed in the code from an input to the outcome, and not run.
- **open**: something outside of the code decides it. The item says what would settle it.

# 1. Proposal

The parser, the layouts, the calling conventions and the Arm64 emitter are sound: nothing was found in them that makes a wrong program. The checker is where the C
compiler fails at its task, to be a second opinion on Hype.

**It accepts twelve programs that Hype refuses with reason**: one keeps a dangling reference, one ends a value twice, two get past privacy. **It compiles right programs
wrongly**: a value is never ended, the size of a struct is 0, and a struct over 4 GiB is read and copied at the wrong bytes. Five inputs crash it. And both compilers accept
one program that keeps a dangling reference.

Behind these are ten causes, each with a structure that removes it. In most of them Hype has the structure already, so the target is its shape, written in C.

What changes, in short: how far the program is read becomes one value that is asserted. Each question gets one function that answers it. An instruction of MIR says itself
what it does. Folders of `sema` get Hype's order, held by a test.

## 1.1 What is not known yet reads like an answer

A type, a layout or the facts of a closure are often asked for before they are there. Then a default stands in their place, and it looks like a real answer: a size of 0,
"copyable", "ties nothing".

| Asked | Too early | What the default does |
|---|---|---|
| `size_of<S>()` in an impl's associated type | no struct has a layout | `N` is 0 for the whole program, where 8 is right |
| is what a pattern binds copyable | its type is stated a line later | the value is copied, and ended **three times where two exist** |
| does a captured value need an end | the same | it is never ended |
| what a closure ties together | its borrows are not checked | a dangling reference is accepted |
| the variants of an enum | the type grew past its limit, so it has none | the compiler reads a `NULL` |

Five booleans hold how far the declarations are read (`supers_ready`, `regions_ready`, `holdings_ready`, `named.collecting`, `headers_ready`). They only ever turn on in
one order, and each is set as a side effect somewhere else. A `NULL` says both "none" and "not yet".

```
before                                              after
supers_ready ── set in traits.c                     check_declarations ── the only one that calls
regions_ready ─ set in sources.c                    └─ reached(checked, NAMES_READ)   asserts the step before
…three more, read at some 20 places                 compute_item ── asserts has_read(checked, NAMES_READ)
closure->ties == NULL: none, or not checked         closure->facts == NULL: not checked, and a reader asserts it
```

With one ordered `Progress`, a question that comes too early stops the compiler, in place of an answer nobody can see is wrong.

Rows two, three and five need a type that a later line states. Item 7 of `simplify.md` makes that an error, so it ends them, and holds their inputs. Nothing is built here to ask
again at a body's end.

An expression that is wrong has the same trouble: 114 places make one by hand, and nothing holds that an error was told. `wrong_expr` makes it, and asserts that.

## 1.2 A body assumes what no caller is held to

`x: Option<&T>` in a struct lets every body assume that what `T` refers to outlives the struct. No caller is asked to make it so. Where `x` is `None`, nothing does:

```
struct Linked<T> { kept: &i64, link: Option<&T>, held: T }

fn store(s: &mut Linked<&i64>) { s.kept = s.held }    // allowed, by the assumption

mut s = Linked(kept: &far, link: None, held: &near)   // nothing relates `near` to `s`
store(&mut s)                                         // `s.kept` refers to `near`, which ends first
```

**Both compilers accept it.** In C `loan_signature.c` is the only reader of `RegionInfo.outer`. The relation has to hold wherever a value of the type is, so a caller gets the
same edges, for each region of each local. Some programs that pass today are then refused.

## 1.3 One question is answered in several places, and the answers have parted

| Question | Answered by | Where they differ |
|---|---|---|
| what a written path names | `lookup_item`, `path_item`, and some 20 places by hand | `shapes.hidden<i32>` and `@other.Hidden` get past privacy |
| how a place is reached | `changeable`, `bound` in `pattern.c`, four more | a `&mut` is bound through a `*T`, and right programs are refused |
| what a `break` leaves | `loop`, `deferred` and `turn` together | an arm of a `comptime for` leaves the loop around it |
| is this a turn of a `comptime for` | `c->turn`, which an alias of `Self.fields` sets too | the branch not picked is never checked |
| which functions are reached | `prepare_reachable` and `specialize` | the first has no count, so a comptime value takes all memory |
| how a kept type is read | three state machines | the third computes values at once: the size of 0 above |

```
before                                              after
base_of ─────────┐                                  base_of, attribute_value, method_call, …
attribute_value ─┼─> path_item: tells nothing       └─> read_path ──> Path: PATH_ITEM | PATH_UNSEEN | PATH_UNDECLARED | …
method_call ─────┴─> lookup_item: checks and tells      └─> item_at_path tells of it
```

One function answers each, and gives every way to fail as a value. So a caller cannot take a private item for one it may use.

The same stands for walks over a type. Some 25 functions go through element, parameters, members and arguments by hand. `part_count` and `type_part` go through them once.

## 1.4 A number that does not fit is cut

The x86-64 emitter writes 32-bit fields by `little(out, value, 4)`, which keeps the low bits of anything. The limit of 16 MiB on a frame bounds most of them. Three are of a
type behind a pointer, and nothing bounds those:

```
struct Vast { bytes: …4 GiB…, last: u8 }
&(*vast).last      is &*vast + 0                     4,294,967,296 is right
*vast.add(1) = *vast       copies 8 bytes            of 4,294,967,304
```

The limit itself misses what a call gives C by value, and such a program ends with "out of stack". The after: `imm32` aborts on what does not fit, as `placed` does already,
and `access`, a stride and a copy take a register where the field is too small.

## 1.5 An instruction of MIR does not say what it does

An `Instruction` has a kind, and the rest stands in the expression that `at` points to. Some 20 files read `at->kind`, `at->type` or `at->value` to learn the type of the
result, the number of operands, or whether a call goes through a table. So lowering makes up expressions that no source has, 32 times, and a specialization copies one for
each instruction whose type changes.

```
before                                              after
Instruction ── at ──> Expr                          Instruction
  type, count and kind of call are read there       ├─ owns dest, type, args + arg_count, a payload by kind
                                                    └─ borrows at: the place an error names, and nothing else
```

`Operand`, `Projection` and the switch are half tagged in the same way, and "nothing runs here" is said in two. From the last come blocks that Hype's MIR does not
have.

## 1.6 The arena of the program is scratch paper too

Five passes mark the program's arena, work in it and take it back. What anybody interns in between would dangle, so whoever interns calls `arena_keep` first, which turns
the taking back off with no word. Six places that keep something do not call it. None is reached inside a mark today, which took reading 15 files to see.

It costs an answer already: `match_projection` may not ask the solver, so what a lifetime is depends on what the solver was asked before.

```
before                                              after
Program ── owns Arena: results, caches, and         Program ── owns Arena: only grows
           marks of five passes, `arena_keep`       Checked ── owns scratch: marked and taken back
```

## 1.7 Nothing says where a function belongs

All folders of `sema` need one another: 87 of its 94 files are one circle. `drive/check.h` declares 169 functions, three of them its own, and 74 files include it. So an
include shows nothing, and the rule that folders do not need each other is held for the top of `src` alone.

Hype has an order and 15 uses that go against it, each with its reason. The recursion between them is the language's: a type names a value, a function computes it, and a
function has types. C goes against that order 389 times.

```
before                                              after
types ──> drive/check.h <── resolve, check, mir     value < program < types < hir < mir < borrowck < machine < resolve < check < drive
          (the top folder is under all)             each .h declares what its .c defines
                                                    three headers go up, by name, in the harness's list
```

## 1.8 The driver loads before it knows what there is

`load` reads a manifest, its workspace and its sources in one step. Whoever needs a manifest alone reads it by a way of its own, with other arguments: there are four. So one
file is right by one way and wrong by another. That is a crash, a build that fails for a member nobody asked for, and errors that Hype tells otherwise.

```
before                                              after
open_package, core search, unique_executable,       Graph ── owns Node: a folder, its manifest read once, or why it was not
member_at ── each reads manifests                   load_packages(program, graph) ── reads sources
Program ── also the loader's state                  Program ── what sema needs
```

## 1.9 Work grows faster than the program

Measured on `check`, in seconds. "Both" have the first and the third.

| Input | C | Hype |
|---|---|---|
| `(… is true \| false)` nested in `@when`, 16, 20, 22 deep | 0.07, 0.92, 4.05 | 0.83, 10.3, over 30 |
| `Vec<Missing>.new(…)` nested 16, 18, 20 deep | 0.14, 0.55, 2.21 | 0.21 for each |
| types that grow through 16, 18, 20 names, stated last to first | a crash, 1.4, out of memory | 2.0, 7.5, 26 |
| 250, 500, 1,000 references alive over as many blocks | 0.09, 0.58, 4.07 | 0.29, 0.36, 0.86 |
| 20,000 and 40,000 references kept of a comptime value | 0.48, 1.69 | 0.27, 0.32 |
| 33,000 wrong characters in one line | over 30 | 1.9 |

Each has its own small cause, named in the plan, but for the third, which item 7 of `simplify.md` ends.
**None matters for a real program.** A check of Hype itself takes 2.0 s in the release build, and its profile is flat: the solver
with all below it is 8%, copying the names of tokens 0.2%. So no table, index or cache is proposed for speed.

## 1.10 Nothing holds what the C compiler says by itself

`messages.rs` asks that each text of an error in Hype is printed by a test, and its header says that C has the same. Of the 1,067 texts in C, 71 are in no expected file, and
some 15 of those are real. `limits.rs` asks `Peer`, the native build, for each bound. TinyCC's build, whose frames are the largest and which starts the chain of trust, is
asked for none.

## 1.11 The target

Only what crosses between parts is here. The inside of each is designed when its batch starts. All else keeps its shape.

### Program: `program/`

The data of the program and plain questions about it. No function here takes a `Checker`.

```c
// program/progress.h. Only `check_declarations` calls `reached`, which asserts the step before.
typedef enum {
    NOTHING_READ, SUPERTRAITS_READ, SOURCES_SETTLED, HOLDINGS_CHECKED, NAMES_READ, HEADERS_CHECKED
} Progress;
void reached(Checked *checked, Progress next);
static inline bool has_read(const Checked *checked, Progress step);

// program/kept_type.h: a type that is read once and put into others: of a name, a default, an impl's associated type.
typedef struct {
    Type type;
    KeptNames names;
    struct ValueRef *references;        // until its values are put in
    const struct RunningType *running;  // while it is read: a circle
    enum { KEPT_UNREAD, KEPT_READ, KEPT_SETTLED } state;
} KeptType;

// program/function.h: NULL until the borrows of the closure are checked. A reader asserts it.
typedef struct { const ClosureUse *asks; const ClosureTie *ties; } ClosureFacts;

// types/type.h: the types written in one, in one order. No callback, so a caller stays a loop.
size_t part_count(Type type);
Type type_part(Type type, size_t index);
```

`Parameter` gets a `kind`: a type, a value, a named value, an associated type or a reflected one. Today it is told by which field is set.

### Reading and checking: `resolve/`, `check/`

```c
// resolve/path.h: says what a path is, and tells nothing.
typedef enum { PATH_NOTHING, PATH_BODY, PATH_MODULE, PATH_ITEM, PATH_LANG, PATH_UNDECLARED, PATH_UNSEEN } PathKind;
typedef struct { PathKind kind; const Item *item; Module *module; const Token *at; } Path;
Path read_path(const Checker *c, const Node *n);
Path read_module_path(const Module *m, const Node *n);        // where there is no body
const Item *item_at_path(Checker *c, const Node *n, Path p);  // tells, notes the use, asks for the condition

typedef enum { IN_BODY, IN_DECLARATION, IN_HEADER } Reading;  // a header names no value and no associated type
typedef struct { Tag exposure; Reading reading; bool indirect; } HeaderKind;
// resolve/context.h: the one way to a context for a header, so who sees it cannot be left out.
Checker item_context(Checked *checked, Module *module, Generics generics, HeaderKind kind);

// check/expect.h: what a place asks of its expression, in place of `want`, `expect` and six fields of `Checker`.
typedef enum { GIVEN, PLACE, RETURNED, DISCARD } Use;
typedef struct { Type want; Use use; bool misplaced; const Called *call; bool unstated; Type boxed_fn; } Expect;
Expr *check_as(Checker *c, const Node *n, Expect expect);
Expr *wrong_expr(Checker *c, const Node *n, Expr *parts);     // asserts that an error was told

// check/place.h
typedef struct {
    enum { NO_PLACE, OWNED, GUARDED, CAPTURED, BEHIND_REFERENCE, BEHIND_POINTER, INDEXED } kind;
    const Binding *binding;                                   // of GUARDED and CAPTURED
} PlaceReach;
PlaceReach reach_of(const Checker *c, const Expr *place);

// check/loop_frame.h: what a `break`, a `return` or a `?` would leave.
typedef struct LoopFrame { enum { RUNS, UNROLLED, DEFERRED } kind; const struct LoopFrame *outer; } LoopFrame;
bool in_turn(const Checker *c);                               // of a field or a variant; an alias is no turn

// drive/instantiate.h: the one walk over what is reached, with the one count. Each limit is told here.
typedef enum { RUN_BY_COMPILER, RUN_BY_EXECUTABLE } RunBy;
typedef enum { REACHED, REACHED_BROKEN, REACHED_FULL } ReachEnd;
ReachEnd reach(Checked *checked, RunBy run_by, Function *root);
```

### MIR: `mir/mir.h`

```c
typedef struct { size_t slot; const Projection *path; } Place;
typedef struct { uint64_t value; BasicBlock *target; } SwitchCase;
typedef struct { SwitchCase *cases; size_t count; BasicBlock *other; } Switch;
typedef struct {
    enum { CALL_DIRECT, CALL_TABLE, CALL_POINTER } kind;
    Function *callee;                 // the signature, for the other two
    size_t slot;                      // CALL_TABLE
} Invocation;
struct Instruction {
    InstructionKind kind;
    const Expr *at;                   // what an error or a line table names
    Place dest;
    Type type;                        // of what is written, ended or measured
    Operand *args;
    size_t arg_count;
    Instruction *next;
    BasicBlock *target;
    union { … } data;                 // by `kind`, a named member for each
};
size_t successor_count(const Instruction *end);
BasicBlock *successor(const Instruction *end, size_t nth);
Instruction *emit(Builder *b, Instruction value);             // asserts that a block is open
```

### Base, source and driver

```c
// base/arena.h: `arena_keep` and `kept` go. Only an arena that holds nothing lasting is marked.
ArenaMark arena_mark(const Arena *scratch);
void arena_rewind(Arena *scratch, ArenaMark mark);            // always takes back

// source/diagnostic.h, out of `syntax/token.h`
typedef struct { const Source *file; Span span; const char *text; } Note;
typedef struct { …; Span span; const char *text; const Note *notes; size_t note_count; } Problem;   // `text` is never NULL
// A sentence stands whole, a `%` for each text. Asserts that there are as many. No `stdarg`.
#define TEXT(arena, form, ...) text_of(arena, form, (const char *const[]){__VA_ARGS__, NULL})

// driver/files.h: the one way to the disk, and what `--stdin` gave in its place. Was in `Program`.
typedef struct { Arena *arena; const struct Given *given; FileCounts *counts; } Files;
// driver/folder.h
typedef struct { const char *shown, *real; } Folder;          // as a reader is shown it, and its one path
// program/program.h, in `Package`
typedef enum { ROLE_BUILT, ROLE_DEPENDENCY, ROLE_PROVEN, ROLE_EMBEDDED } Role;     // ROLE_PROVEN until `std` is embedded
// driver/graph.h
struct Node { Folder folder; Workspace *workspace; Manifest manifest; const char *unread; Node *next; };
typedef struct { Files *files; Workspace *workspaces; Node *nodes; } Graph;
Node *graph_node(Graph *g, Folder folder);                    // finds it, or reads its manifest, once
// `hype.core`, and `hype.std` from item 1 of `simplify.md` on: of the workspace, else what is embedded. Decided before any source is read.
Node *graph_own(Graph *g, const Workspace *ws, const char *name);
bool load_packages(Program *program, Graph *g, const Request *requests);
// manifest/manifest.h: set by `read_manifest` alone, so a later error does not change it.
typedef enum { MANIFEST_UNPARSED, MANIFEST_WRONG, MANIFEST_READ } ManifestState;

// codegen/code.h: what both emitters have, and each rule they share, once.
typedef struct { size_t data, state, moved, libc_start; size_t *imports; } Sites;   // in one space, the code's
typedef struct { Buffer *out; const Checked *checked; Sites sites; size_t *entries, *blocks; … } Code;
```

### Ownership

```
main
├─ owns Files ── owns what was given by --stdin
├─ owns Graph
│  ├─ owns Workspace, Node ── owns Manifest
│  └─ borrows Files, for the load
└─ owns Program
   ├─ owns Arena: only grows
   ├─ owns Package ── owns Module ── owns Syntax ── owns Problem
   │  └─ borrows Manifest of a Node, which the graph keeps as long as the program
   └─ owns Checked
      ├─ owns Arena scratch: marked and taken back
      ├─ owns Progress, and the lists that wait for a step
      ├─ owns Item ── owns Record | Trait | Constant | Function
      │  ├─ Constant, Parameter, Association ── own KeptType
      │  └─ Function
      │     ├─ owns ClosureFacts, of a closure whose borrows are checked
      │     ├─ owns Mir ── owns BasicBlock ── owns Instruction ── borrows Expr `at`
      │     └─ borrows its origin, of an instance
      └─ owns the memory of the interpreter
Checker, on the stack of who reads or checks
├─ borrows Checked, Module
└─ borrows LoopFrame, on the stack of the loop
Code, on the stack of the emitter ── borrows Checked, Sites
```

No ownership is shared.

### Calls

```
bootstrap-c build
├─ graph_node, graph_own                                          [I/O: manifests]
├─ load_packages(program, graph, requests) -> bool                [I/O: sources]
├─ check_declarations(checked)
│  └─ a step ── reached(checked, step)
│     ├─ read_kept -> Type ── compute_item(item)                  asserts has_read(NAMES_READ)
│     │                       └─ reach(checked, RUN_BY_COMPILER, f) -> ReachEnd
│     └─ read_path -> Path ── item_at_path -> const Item *
├─ check_bodies(checked)
│  └─ check_as(c, n, Expect) -> Expr * ── wrong_expr, where one was told
├─ reach(checked, RUN_BY_EXECUTABLE, main) -> ReachEnd
│  └─ finalize_mir(f): its closures first                         drive/finalize.c
│     ├─ check_moves(flow)                                        mir/
│     └─ check_loans(…) ── sets facts                             borrowck/
└─ executable(program, link) -> bool                              [I/O: one write]
```

### Modules

```
base ← source ← syntax ← manifest ← sema ← codegen ← driver        as today

value       the bits of numbers and texts
program     the data above, `lang`, `builtin`, `exposure`; no Checker
types       types, layouts, the solver, regions, `same_regions`; no Checker
hir         Expr, and its dump
mir         lowering, moves, drops, `builder`, `dump`, `start`, `tables`; no Checker
borrowck    loans
machine     the interpreter, and what is kept of its memory
resolve     declarations, paths, conditions, what a type is read as
check       bodies
drive       the order of it all, `reach`, `finalize`, `entry`
```

What goes against the order, each a header that declares these functions and nothing else:

| From | Header | Functions | Why |
|---|---|---|---|
| `types`, `mir` | `resolve/on_demand.h` | `signature`, `declared_type`, `derived_fields`, `impl_type`, `associated_bounds` | a declaration is read as it is met |
| `resolve` | `check/on_demand.h` | `compute_item`, `computed`, `associated_value`, `no_member_constant` | a type names a value |
| `check` | `drive/instantiate.h` | `reach` | a function computes the value |

## Decisions

- **Hype's shape is the target where it has one**, as the two are held to the same words. A reader of one finds the other, and a place where they differ shows.
- **The order of the folders is Hype's, with exceptions by name.** [Lakos](https://www.cs.unc.edu/~stotts/COMP204/lakos/major.html) asks for levels with no circle. Here a circle is the
  language's, so the list says where.
  - Refused: function pointers in `Checked` that a higher folder fills in. No include would go up, and the one thing a reader has to know would be hidden.
- **A caller is held to what a body assumes**, which is the user's choice, as in Rust, where [RFC 2093](https://rust-lang.github.io/rfcs/2093-infer-outlives.html) infers it from the fields and each
  [caller checks it](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_trait_selection/traits/outlives_bounds/fn.implied_outlives_bounds.html).
  - Refused: a body that assumes nothing. A function over a `Linked<&i64>` would be refused where every caller is right, and Hype writes no lifetimes by which it could say so.
- **One walk finds what is reached, for a value and for the program**, as the [collector](https://rustc-dev-guide.rust-lang.org/backend/monomorph.html) of rustc is the one place that decides
  what is made.
- **A switch is a list of cases and one other target**, as rustc's [`SwitchTargets`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/mir/struct.SwitchTargets.html).
- **A message is a whole sentence with holes, by a macro over a list of texts.** It can be searched for, and a wrong number of texts is an assert, which every test of a message runs into.
  It was tried on TinyCC.
  - Refused: `stdarg`, which checks no count under TinyCC; a macro that joins its arguments, as the sentence stays in pieces.
- **Types are not interned, impls get no index and names no table.** rustc [interns and keeps facts of a type](https://rustc-dev-guide.rust-lang.org/ty.html), at a scale where it pays. Here
  the profile gives each of them a few percent, for changes at hundreds of places.
- **The two emitters keep a walk of their own.** A shared one needs a table of some 22 functions, and what differs is most of each.
- **`Record` and `Signature` are not split.** A declaration, an instance and a tuple share `Record`, and that costs some 250 places for no behavior. An instance is made by naming its fields,
  which takes the danger out of the copy.
- **A bug that item 7 of `simplify.md` ends is not mended before it.** The mend would be a list of what is asked again at a body's end, which that item deletes.
  - Cost: until then C takes one program that Hype refuses, compiles one wrongly, and fails at three.
- **The insides wait until the language stands still**, so batches 9 to 17 come after batch 8 of `simplify.md`. Items 5, 7, 10, 12, 15 and 19 there delete branches that would be moved and split first.
- **An impl's method is held to the set of bounds that the trait's brings**, in any order, each with what it brings itself. A repeated one asks nothing more of a caller, by whom
  [`DESIGN.md`](../DESIGN.md) goes. rustc takes `<A: Ord + Eq>` where the trait has `<A: Ord>`, as was tried.
- **The result of an `extern fn` in a field does not make its `T` exact**, as `DESIGN.md` lists what does, and a result is not in the list. So `@exact` is right there.
- **A `comptime if` with no last `else` is a `()`, in a turn too**, by the rule of `DESIGN.md` for an `if`. So `comptime if A { 5 } else if B { 6 }` is an error, whichever holds.

# 2. Plan

The bugs come first, as in the [roadmap](../roadmap.md), each with the piece of the target that removes its cause. Batches 1 to 8 are part of batch 2 of
[`simplify.md`](../proposals/simplify.md#order), before the language changes. From 9 on the insides are built, after its batch 8, in an order where each finds its code in place.
A test comes with each bug: a case in `tests/cases/`, which holds both compilers.

## Batch 1: the borrow checker's holes

`borrowck/`, `mir/moves.c`, `mir/primitives.c`, `types/regions.c`, `types/variance.c`, `types/associated_regions.c`

- [ ] **run** `check/comptime.c:173`, `mir/moves.c:500`: a function that a comptime value uses is checked before its closures, so `run(|| kept = &near)` hides that `near` ends. Without the
  `comptime` line C refuses it. `ClosureFacts` with asserts in `loans.c:236` and `loan_withs.c:211`; `finalize_mir` takes the closures of every body first; the loop at `drive/specialize.c:436` goes.
- [ ] **run** `types/regions.c:378`, `borrowck/loan_signature.c:58`: the hole of 1.2, in both compilers. `prepare` relates each region with an `outer` for every local. `DESIGN.md` gets the rule under "What a type holds": a `T` outlives the struct
  that holds a `&T`, wherever a value of it stands, whatever its fields are at the time. Then check
  `library/` and `compiler/hype` by both, as code that is right today may be refused.
- [ ] **run** `mir/primitives.c:281`: `core.mem.forget` while any reference is alive crashes the compiler, as its `DEAD` has no place and `access.c:258` reads one. Give it one, and assert it in `emit`.
- [ ] **run** `types/associated_regions.c:25`: the result of `I.IntoIter` is tied to every argument, so a right program is refused, by both. Only those that the goal names.
- [ ] **run** `types/variance.c:24`: `&I.Item` in a struct does not mark `I` as lent, so C refuses a store that Hype takes. A `kind` for `Parameter`, and the case of an associated type. After the second item.
- [ ] **run** `types/held_params.hype:227` of Hype: `@exact` is refused on `T` where a field is `extern fn() -> *T`. The result goes as that of a `fn`.
- [ ] **run** `borrowck/liveness.c:5`: 1,000 references alive over 1,000 blocks take 4 s, and twice as many seven times that. A row of bits for each block, by the solver that `mir/held.c` has.

## Batch 2: what `check/` lets through

`check/{pattern,fallible,closure,match,choose,statement,call,construct,format,coverage,place}.c`, `check/inference.c`

What needs a type that a later line states is left to item 7 of `simplify.md`.

- [ ] Design `PlaceReach`, `LoopFrame` and `Path`. Items 9 and 23 of `simplify.md` go into `read_path` next.
- [ ] **run** `expr.c:126`, `statement.c:295`: a private function as `shapes.hidden<i32>` and a private marker as `@other.Hidden` are taken. `read_path` and `item_at_path`, and the 20 places by hand after them.
- [ ] **run** `pattern.c:102`: a `&mut` is bound through a `*T`, and refused through `items[0]` and a `*mut T`, where it is right. `changeable` gets a fourth way, `LEND_THROUGH`, and the second walk goes.
- [ ] **run** `match.c:145`: `break` in an arm of a `comptime for` leaves the loop around the `match`. The list of items sets the `LoopFrame`.
- [ ] **run** `choose.c:16`: after `comptime FS = Self.fields` a branch that is not picked is not checked. `in_turn`. The same at `choose.c:86`, `:160`.
- [ ] **run** `comptime if A { 5 } else if B { 6 }` in a turn of a `comptime for` is a number or a `()` by what holds, in both compilers. With no last `else` it is a `()`.
- [ ] Assert in `lower.c` that no type is unknown.
- [ ] **run** `call.c:149`, `:290`: the arguments of a call on a wrong type are checked twice at each level. `owner_arguments` leaves the failure to its caller.
- [ ] **run** `coverage.c:8`: a pattern of a struct with 1,024 fields has "too many cases". The depth counts columns. Go to the next column by a loop, and drop `MAX_DEPTH`.
- [ ] **run** Texts that differ from Hype's, or an error too many: a part taken out of `*p` and of `all[0]` (`pattern.c:656`); a guard that takes what its arm binds; `break` outside of a loop after an
  alias (`statement.c:195`); `defer fetch().await()?` (`statement.c:252`); the arms of two `comptime for` with one value (`match.c:177`); a variant's fields in two `comptime if` (`construct.c:248`).

## Batch 3: declarations

`resolve/`, `drive/check.c`, `types/{associated,named_values,solve}.c`

- [ ] Design `Progress`, `KeptType` and `item_context`, and which value may be computed before `NAMES_READ`: those of `@when` are.
- [ ] **run** `types/associated.c:146`: `type Item = Array<u8, N>` with `N = size_of<S>()` makes `N` 0, and a circle through it is not told. `KeptType` for it as for a name, and `compute_item` asserts `NAMES_READ`.
- [ ] `Progress` takes the place of the five booleans, 5 writes and some 20 reads.
- [ ] **run** `conformance.c:373`: an impl of `Holds<Plain>` is taken though the trait has `T: Eqish`. The error comes only where somebody calls. Hold all bounds of the trait, by the function that `types/dynamic.c:129` has.
- [ ] **run** `traits.c:524`: a private trait in the bound of an exported one's parameter is taken. `item_context` asks who sees it.
- [ ] **run** `condition.c:342`: `@when(SIZE == Size(width: 3))` is not known to hold in another module that has a `width`. Build the key from nodes, with a label as text.
- [ ] **run** `condition.c:558`: `is true | false` reads the value once for each side, in both compilers. Read it once and hand it on.
- [ ] **run** `record.c:146`: whether a type's fields are right is found by counting them, so `@nope enum E { }` lacks an error and an empty enum gets one too many. Each member gives its own result.
- [ ] **run** Errors that differ from Hype's: an associated type beside another error (`conformance.c:601`); `unsafe` before `async` (`:499`); `Copy` with a destructor, and of a must-close type (`:33`, `:170`);
  two impls of `IntoIterator` (`:206`); a deprecated type named by an alias (`warnings.c:141`).
- [ ] **run** `<A: Ord2 + Eq2>` in an impl, where the trait has `<A: Ord2>` and `Ord2: Eq2`, is refused by Hype, whose `conformance.hype:422` compares the bounds one by one. The sets, in both compilers.
- [ ] **read** `generics.c`, `intrinsic.c`: `@intrinsic` on an `extern fn` with a body, and `@intrinsic fn panic` in a `core` with no `panic_at`. Compare the two compilers.

## Batch 4: one walk for what is reached

`check/comptime.c`, `drive/specialize.c`, `types/instance.c`. After batch 1.

- [ ] Design `reach`: what a value's walk checks before it lowers, and what the program's does not.
- [ ] **run** `comptime.c:128`: a comptime value makes 2^k instances at depth k, and takes all memory. The count of 262,144 is the program's, and `reach` alone tells of a limit.
- [ ] **run** `machine/interpret.c:675`: an `extern fn` taken as a value, reached by a comptime value and not run, is told by Hype alone. The walk looks at `FUNCTION_REF`.
- [ ] `instance.c:601`: an instance is a copy of its declaration with 14 fields cleared by hand, and some 20 not. A literal that names what it takes.
- [ ] The state of one body's check (`variables`, `inferred`, `obligations`, `turn_count`) goes from `Function` to a struct on the stack of the check.
- [ ] `check/circle.c`: how a value went wrong is spread over ten flags. One `state`, and one pointer to where it was told.
- [ ] **open** Whether both count the same near 262,144 instances: a program at the limit settles it.

## Batch 5: x86-64 past 2 GiB

`codegen/x86.c`, `codegen/image.c`, `compiler/c/tests/encoding_x86.c`

- [ ] **run** `x86.c:99`: `(*vast).last` past 4 GiB is byte 0. `access` takes the distance in `r10` where it does not fit.
- [ ] **run** `x86.c:646`: `*vast.add(1) = *vast` copies 8 bytes, in the case `run/far_fields` too, where it never runs. `constant(out, RCX, bytes)`.
- [ ] **read** `x86.c:139`: an index takes the same cut for its stride. The same register.
- [ ] `imm32` aborts on what does not fit, and takes the place of every bare `little(…, 4)` of a number.
- [ ] **run** `image.c:291`: 16 MiB given to C by value are outside of the limit, and the program ends with "out of stack". Add what the body's largest call passes.
- [ ] A case that reads and copies past 4 GiB by addresses alone, as nothing of that size can be had.

## Batch 6: lowering

`mir/{lower,arms,bounds,constants}.c`

- [ ] `emit` asserts an open block, and `stop_after_never` is the only way to stand where nothing runs. Some 25 checks of `b->block` go.
- [ ] **run** `arms.c:482`: a `match` whose last arm has a guard and is never reached ends in `assert(next)`, after a `comptime for` and for a `Never`. Find the last arm with no guard first.
- [ ] **run** `arms.c:46`: a pattern of a `Never` inside of another type leaves blocks that Hype's MIR does not have.
- [ ] **run** `constants.c`: 40,000 references kept of a comptime value take 3.5 times as long as 20,000. A bit for each word of a block.
- [ ] **read** `constants.c:98`: a constant that holds no reference walks each relocation of the program.
- [ ] **open** `drive/frame.c:334`: the frame of an `async fn` may be 8 bytes larger than Hype's, where a large parameter is read before a wait. A dump of both frames settles it.

## Batch 7: the driver

`driver/`, `manifest/`, `program.h`

- [ ] `ManifestState`, set by `read_manifest` alone. **run** `packages.c:62`: a workspace file that is wrong still refuses `unsafe` code.
- [ ] Design `Graph`: which failure of a member is told, and when.
- [ ] `Files` out of `Program`, with `given`, `files`, `last` and `proven`.
- [ ] **run** `program.c:704`: a member named `hype.core` that is wrong only against its workspace leaves no `core`, and the compiler crashes. `graph_own` decides before a source is read.
- [ ] **run** `program.c:187`: `build` fails for a member that is not there, where Hype builds the others.
- [ ] **run** `program.c:244`: a workspace whose one member is `"."` gets another error than Hype's. The condition goes.
- [ ] **run** `program.c:826`, `:326`: the order of the errors of two workspaces, and which of two unreadable modules is told.
- [ ] **run** `main.c:47`: standard output that cannot be written ends with status 1 and no word.
- [ ] **run** `command.c:350`: `bootstrap-c foo --help` is an error, and Hype shows the help.
- [ ] **run** `build --output out/` says "no such file or folder" where Hype says "not a folder".
- [ ] **read** `prepare.c:77`: a wrong name of a module does not hold back the warning of an unused grant.
- [ ] **open** `windows.c:114`: a name with half a surrogate pair is changed and not refused; options set through a junction are lost (`program.c:774`); `\` in a path shows in errors. Each needs a run on Windows.
- [ ] `Role` in place of `built`, `embedded` and `proven`. Packages are ordered once. `check_all` in `drive/` holds the order of the passes of `sema`.
- [ ] `source/source.c:67`: 33,000 errors in a line take over 30 s. Walk out from the span to what is printed.

## Batch 8: the harness holds C

`tests/harness/tests/hype/{messages,limits}.rs`, `tests/cases/`, `compiler/c/CMakeLists.txt`. After 1 to 7, and before the language changes, so the texts that this adds in C are held too.

- [ ] `messages.rs` reads the texts of the C sources by the rule it has for Hype's. What no test can print is listed with why.
- [ ] `check/format.c:316`, `check/iteration.c:27`, `resolve/declare.c:231`: three errors that the check of the language's items makes unreachable. Trace `read_defaults`, then delete them.
- [ ] `limits.rs`: `the_deepest_tree_is_checked`, `a_chain_is_as_long_as_the_tree_is_high`, `comptime_values_that_wait_on_one_another_are_as_high_as_one_tree` and
  `a_chain_of_named_types_may_be_longer_than_the_syntax_nests` become `of_both!`, so TinyCC's build and the sanitizers' answer. Time the gate before and after.
- [ ] A pair of cases, at and past, for the bounds that tell nothing: `ASSOCIATED_BOUNDS_MAX`, `PROJECTIONS_MAX`, `GOALS_MAX`, `ASKED_MAX`. The model is `err_when`.
- [ ] Cases for the driver: a folder that may not be written, a write that ends short, `--output` below a file, no memory.
- [ ] One spelling for a bound, `X_MAX`, with Hype's name where it has one.
- [ ] `encoding_test`, `float_test`, `intern_test` and `path_test` become one program, `units`. `HYPE_TEST_TOOLS` goes, as nobody turns it off.
- [ ] `compiler/c/AGENTS.md` says that a manifest with `Git(…)` or `pins` is refused, on purpose.

## Batch 9: a header for each file (moves only)

`drive/check.h`, `resolve/traits.h`, `mir/mir.h`, `types/callable.h`, some 40 new headers

- [ ] Each `.c` that others use has a header of its name, which declares what it defines. `Checker` goes to `resolve/checker.h`. Some 700 lines of declarations move.
- [ ] A test in `of_c.rs`: what `x.h` declares is defined in `x.c`.
- [ ] `static` for `by_value`, `qualified_module`, `record_type`, `arm_float_in`, `arm_float_out`. Dead: `param_offset`, `Case.patterns`, `Invocation.contract`, `Function.too_large_told`, `R_KEY`.

## Batch 10: the order of the folders (moves only)

All of `sema`. After 9. Some 320 functions, 5,300 lines, less what `simplify.md` deleted.

- [ ] `program/`: the data, then `is_lang`, `module_path`, `trait_item` and their like.
- [ ] Questions with no `Checker` go down to `types/`: unification, what a bound states, `goal_for`. Readings go up to `resolve/`: `dynamic_type`, `function_type`, `check_requirement`, `named_values`.
- [ ] `resolve/` gets from `check/` the collecting of declarations, the look-up of names, and what reads effects and reflection. `type_of_tuple` and `reflected_value` are split, as each does two things.
- [ ] `drive/finalize.c` from `mir/moves.c`; `machine/kept.c` and `mir/dump.c` from `mir/`; `mir/start.c` from `drive/entry.c`; `lower_show` and `prepare_table` to `mir/`; the solver of `same_regions.c` to `types/`.
- [ ] The three headers that go up, the order in `of_c.rs`, and the sentence of `AGENTS.md`.

## Batch 11: scratch arenas

`base/arena.*`, `borrowck/`, `mir/{moves,lower}.c`, `check/{coverage,inference}.c`, `driver/`. After 1.

- [ ] `Checked.scratch`, and each of the marks on it: `moves.c:462`, `lower.c:1195`, `inference.c:472`, `coverage.c:130`, `loans.c:385`, then `driver/program.c` and `driver/windows.c`.
- [ ] `match_projection` asks the solver. `known_solution` goes, 3% of a check.
- [ ] `arena_keep` goes. `arena_mark` asserts that the arena is no program's. `Builder.arena` is named `storage`.

## Batch 12: MIR says what it does

`mir/`, and its readers in `borrowck/`, `machine/`, `drive/`, `codegen/`. After 6 and 10. The dumps stay the same, byte for byte.

- [ ] Design the payload of each kind, by `Rvalue`, `Terminator` and `Callee` of Hype.
- [ ] The switch first: one array of cases, `successor`. Then `Projection`.
- [ ] `arg_count`, then `type`, then the kind of a call, each set by `emit` and read by all. `written_type`, `input_count`, `operand_count`, `calls_address` go.
- [ ] `at` is read by errors and line tables alone. The made-up expressions and the copies of specialization go. Then `Operand`.
- [ ] `mir/builder.c`, with `Lowering` around it for what lowering alone keeps. The helpers that five files wrote again merge.
- [ ] `lower.c` splits by Hype's names: scopes, operands, conditions, calls, values. Moves only, last.

## Batch 13: the inside of the borrow checker

`borrowck/`, `types/regions.c`. After 11 and 12.

- [ ] Design where the regions of a type lie, which ten places write out by hand, and the graph's two lives: built, then asked.
- [ ] A search has its own state, so asking changes no graph. `Loans.at` becomes an argument.
- [ ] `same_regions`: the answer is kept with the callee, and the queue that has to be read in the order it was written goes.

## Batch 14: the inside of `check/`

`check/`. After 10.

- [ ] Design `Expect` and what a call finds before it checks an argument, by `expect.hype` and `before_dot.hype`.
- [ ] `Expect` takes in the six fields of `Checker`, `invalid_hint` last.
- [ ] `method_call`, 281 lines: first what stands before the dot, then the callee, then the arguments, with one exit for a failure.
- [ ] `wrong_expr` at the 114 places. One that asserts is a bug that was found.
- [ ] A list with `comptime` in it has a cursor that sets the turn and the `LoopFrame`, and says which items are taken.
- [ ] `part_count` and `type_part`: one walk at a time, some 20 functions.

## Batch 15: the inside of `resolve/`

`resolve/`. After 10.

- [ ] Design how the shape of a language item and of an intrinsic is written as its text in Hype, with one function that matches it.
- [ ] `lang_shape.c`, `intrinsic.c` and the table of `lang.c`, 1,645 lines in two private languages, become that. What [`special-cases.md`](../proposals/special-cases.md) adds later is then text too.
- [ ] `derive` reads the parameters and bounds of a type again for each trait: copy them.
- [ ] Four fields of `Trait` serve one pass: an array of that pass.

## Batch 16: diagnostics and texts

`syntax/token.*`, `source/`, then each file with a message. Last, as it touches some 400 lines everywhere.

- [ ] `source/diagnostic.*` and `syntax/syntax_error.*` out of `syntax/token.*`. One way to add a note.
- [ ] `TEXT` in place of nested `combine`, file by file. The expected files hold the words.
- [ ] A sentence that several rules say is one function, as "expected a type", which stands at 18 places.
- [ ] `scan_number` for the form of a number, which is read twice. `child` asserts that a node has the role it is asked for.

## Batch 17: the emitters

`codegen/`. After 5 and 12. The executables stay the same, byte for byte, for each target.

- [ ] `Sites`: the format converts an address once. `code_delta`, `ImageData.delta` and the test of which pointer it is go.
- [ ] `Code`, and in it each rule that stands in both: how an argument is passed, when a check only counts, the text of a trap, what makes a callback.
- [ ] `x86_ops.c`, `reach.c` and `imports.c` as files of their own. Moves only.
