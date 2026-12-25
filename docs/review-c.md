# `compiler/c`

Area `c`. Paths without a folder are under `compiler/c/src/`. Measurements: a high-end laptop CPU.

Both compilers check the shared language alike, texts of errors included (`docs/DESIGN.md:23`). So each difference below is a
bug of one of the two. Where no rule of the document decides, the item says which side is taken and why.

## 1. Root causes

**A layout that does not exist is a number.** `layout_of` gives `SIZE_MAX` for a type that is too large, and `tuple_type`
gives `unknown` instead of the tuple. Each reader has to know this, and few do. So `size_of` hands 2^64 - 1 to a program
that is then built, a closure aborts the compiler, and a tuple that only stands behind a reference is refused.


**A binding's slot is read without asking which function it belongs to.** `binding->slot` counts in the function that
declares the name. In a closure the same name is a field of the environment. `operand` knows this, `place_binding` and
`behind_loan` do not, so `a = a.move()` in a closure destroys the value twice.

**The table of a `dyn` is looked up by trait alone.** Five places compare the `Trait *` and leave out its arguments, one
decides by a mark that no new table is needed, and the list of supertraits is not complete when the first header is read.
The results are a call of the wrong method, a right program refused, and a compiler that never ends.

**A condition is read with the names of the module, not those of the body.** `condition` takes a `Module *`, so a local
name or a parameter resolves to the item it hides. C then calls a function that the build leaves out. The word `test`
means the build even where a name is followed to its value.

**`hint` is a second, weaker inference.** It guesses the type of an expression before the expression is checked, and the
guess is then used as the wanted type. Where it guesses wrong, C refuses a right program. Hype has no such function: it
infers the operand and then asks.

**Invalid without a word.** `Function.invalid` is set at 42 places, and no stage asks whether an error was told. One place
that forgets makes `check` end with status 0 on a function that has no body.

**Walks with no bound of their own.** The supertraits, the search for an effect, the proof of `Copy` for a tuple, the
search with unfinished proofs and the instances of a program each go on as long as the program leads them.


**`intern_record` takes half of the time.** Checking the driver of `hype` takes 5.7 s, 51 to 53 % of it in this one
function and 13 % in the comparison it calls. Three causes stand on each other (`sema/instance.c:485-500`):

1. The instances of a generic type are a linked list, and a lookup walks it from the head. Each step loads a `Record` of
   some 230 bytes, whose `generics` and `instances` stand at its end, and then the array of its arguments: two or three
   cache misses for each entry that does not match. A new instance goes to the head, so `Option[usize]` and `Vec[u8]`,
   made early and asked for all the time, sink to the tail.
2. Most entries can never be found again. An unsolved variable is compared by its address, and `infer_instance`
   (`sema/generics.c:323`) makes new variables for each `Vec.new(heap)`, `None` and `Some(x)`. So each such expression
   leaves a record of its own in the list for good. `open_impl_owner` (`sema/dispatch.c:122`) adds one for each impl it
   looks at.
3. It is asked where nothing can change. `substitute` (`sema/instance.c:294`) stops early only when there is nothing to
   put in. In the body of a generic function `Option[usize]` is taken apart, built anew and interned again, for each
   operand, each projection and each `at` of each instruction of each instance (`sema/specialize.c:18-72`).

`function_instance` has the same list.

**The driver writes once, at the end.** One arena and one buffer of errors serve all members of a workspace, and the
buffer is written after the program that `interpret` runs. A failure on the way loses the errors.


**The compiler is held by tests that see too little.** The address sanitizer sees one block for the whole arena, the suites
skip a case when the compiler under test says so, and CMake drops bytes from what it compares.


## 2. Target

### Data structures

Types that are named and not declared stay as they are.

```c
// sema/type.h
typedef enum { LAID_OUT, TOO_LARGE, NO_LAYOUT } LayoutState;
typedef struct {
    LayoutState state;
    size_t size, alignment;
} Layout;
Layout layout_of(Type type);
Type tuple_type(Arena *arena, Member *members, size_t count);   // always the tuple
uint64_t hash_type(Type type);
static inline Type unknown_type(void);
static inline Type unit_type(void);
```

- `Layout` says how large a value is, or why there is no answer.
- `size` and `alignment` are read only when `state` is `LAID_OUT`: `require_layout` stands before every reader, and the
  readers after it assert the state.
- `NO_LAYOUT` is a type with a parameter in it or one already reported. It is no error of its own.
- `hash_type` mirrors `same_type` branch by branch, in the same file. Equal types have equal hashes; a debug build asserts
  it in `intern_find`. A record, a parameter, a bound and a variable hash by address, a tuple by names and types, a
  function by its number of parameters alone, a number by its name.

```c
// sema/lower.h, sema/moves.c
Operand binding_place(const Builder *b, const Binding *binding);
static bool require_layout(Function *f, Type type);              // tells once for a type and a function
Span name_span(const Function *f);                               // a closure's is that of the function around it
void unwind(Builder *b, Cleanup *mark, const Expr *end);
```

- `binding_place` is the one reader of `binding->slot`, `guard_slot` and the environment of a closure.
- `Cleanup` loses `end` and `Builder` loses `statement`: the caller of `unwind` says what ends.

```c
// sema/intern.h
typedef struct {
    uint64_t hash;
    void *value;
} InternSlot;
typedef struct {
    InternSlot *slots;
    size_t capacity, count;
} InternTable;
typedef struct {
    const void *master;
    Generics args;
} InstanceKey;
typedef bool SameKey(const void *value, const void *key);
uint64_t hash_instance(InstanceKey key);
void *intern_find(const InternTable *table, uint64_t hash, const void *key, SameKey *same);
void intern_add(Arena *arena, InternTable *table, uint64_t hash, void *value);
```

- `InternTable` finds a value by its hash: open addressing, a capacity that is a power of two, at most three quarters full.
- `same` is asked only when the whole hash is equal, so a miss reads no arguments.
- Growth doubles in the arena. The arrays left behind are together smaller than the last one.
- `intern_add` asserts that the key is not there. No order is ever taken from the table, as addresses differ from run to run.
- `Checked` gets `InternTable records, functions, tables`. `Record.instances` stays, as the list that `fill_instances`
  walks. `Function.instances` goes.

```c
// sema/dynamic.h, sema/traits.h
const Bound *object_supertrait(Type object, const Bound *wanted);   // the trait and its arguments
void settle_supertraits(Checker *c);
```

- `settle_supertraits` runs once, after the bounds of every trait are read and before any other header. It reports each
  trait that is bounded by itself, takes it out, and makes `Trait.supers` hold all supertraits of the rest.
- After it, `Trait.supers` has no circle and does not change.

```c
// sema/solve.c
typedef struct {
    Arena *arena;
    Solution *held;        // proofs that rest on an unfinished ancestor
    size_t depth;
} ProofSearch;

// sema/effect_holds.c
typedef struct {
    const Function *body;
    EffectQuery query;
    const Trait *effect;
    uint32_t number;       // the mark this query leaves on what it has read
} Search;
// Record and Trait get: uint32_t read_by;    Checked gets: uint32_t effect_queries;

// sema/specialize.c
typedef struct {
    Checked *checked;
    Function *first, **tail;
    size_t count;          // at most INSTANCE_COUNT_MAX
} Work;
```

- A held proof answers the search that made it. When the root ends, a held proof that rests on nothing open is kept, and
  the others are dropped.
- `number` is new for each query, so a type is read once for each query without a list on the stack.

```c
// sema/condition.h
typedef enum { BUILD_WORD, PLAIN_NAME } TestIs;
typedef struct {
    const BuildCondition *taken, *missed;    // NULL: nothing known
} ArmFacts;
const BuildCondition *condition(const Checker *c, const Node *n);
ArmFacts arm_facts(const Checker *c, const Node *values, const Node *patterns);

// syntax/token.h: Problem gets
bool unavailable;
```

- `condition` asks the names of the body first: `c->bindings`, `c->turn`, `c->generics`. A name found there gives no fact.
- `when.c` passes a `Checker` with a module and no body.
- `TestIs` is `BUILD_WORD` where the condition itself is written and `PLAIN_NAME` once a name was followed.

```c
// sema/hir.h
// Expr.value gets for MATCH, IS and UNPACK: bool lends_mut;
// Function gets: size_t turn_count;    Checker loses it.

// sema/check.h
Expr *hold(Checker *c, const Node *n, Expr *e, Type want, Expect expect);
static bool number_method(Builtin op, Type type);                 // in check.c, later number.c
// hint() goes.

// sema/inference.c
static bool settle_equalities(Checker *c, Function *f);           // true: a variable was bound
```

- `hold` takes an expression that is already checked and makes it fit `want`, or reports.
- `turn_count` is of the outermost function, found through `enclosing`, so a copy of the `Checker` cannot lose it.

```c
// sema/program.h: Program, Package, Module, Workspace, Import, Omitted, moved from driver/program.h.
// Module.syntax becomes Syntax *. driver/program.h keeps Request, destination and the loading.

// sema/interpret.h
typedef struct {
    void *context;
    bool (*start)(void *context, Storage *storage, Cells state);
    bool (*answer)(void *context, Storage *storage, External call, Word *result);
} Externals;
Execution interpret(const Checked *checked, const Externals *externals);

// driver/host.h
size_t path_root(const char *path);    // bytes of "/", "C:/" or "//server/share/", or 0
```

### Ownership graph

```
main
└─ owns Arena                                   freed whole by arena_clear
   ├─ owns Program                              one for each built member, rewound after it
   │  ├─ owns Workspace, Package, Module
   │  │  └─ Module borrows Syntax               from its file or its Manifest, for the Program's life
   │  └─ owns Buffer diagnostics                flushed after prepare, after each member
   └─ owns Checked
      ├─ borrows Program                        for its own life
      ├─ owns InternTable records, functions, tables
      │  └─ borrows Record, Function, VTable    allocated in the same Arena
      ├─ owns Function ─ owns Mir
      │  └─ Function borrows Function origin, enclosing
      └─ owns Machine ─ owns Storage            for constants

scratch Arena (lower, moves, coverage)          its own, borrows `exhausted` of main's
└─ owns what one pass needs                     no permanent value is interned in it
```

Shared ownership today: none. The compiler counts no references and starts no thread. One arena owns every node, and
every pointer between nodes is a borrow for the arena's life. Two values are copied where they should be borrowed:

| what | today | verdict |
|---|---|---|
| `Module.syntax` of the options, a copy of the manifest's `Syntax` (`sema/options.c:36`) | two lists of errors for one file | replaced by a pointer |
| `Checker inner = *c` in `check_closure` (`sema/closure.c:589`) | the count of turns is lost | the count moves to `Function`; the rest of the copy is right, as it is the scope of the closure |

`Arena.exhausted` is one `jmp_buf` that each scratch arena borrows. That stays.

### Call graph

```
main
├─ host_arguments(Arena *, int, char **) -> HostArguments      [I/O: opens closed streams 0, 1, 2]
└─ run(Arena *, const Command *) -> int                        driver/main.c
   ├─ packages_for(Program *, const Command *, Request **)     [I/O: reads manifests]
   └─ for each member, between arena_mark and arena_rewind
      └─ compile(Program *, const Command *, const Request *) -> int
         ├─ load_packages(Program *, const Request *)          [I/O: reads sources]
         ├─ prepare(Checked *) -> bool                         driver/prepare.c
         ├─ flush(Buffer *) -> bool                            [I/O: standard error]
         ├─ interpret(const Checked *, const Externals *) -> Execution      [I/O: the program's]
         └─ executable(const Checked *, Buffer *), write_file(…)            [I/O: writes one file]

prepare
├─ check(Checked *)                                            sema/check.c
│  ├─ read_conditions
│  ├─ define_trait, supertraits for each trait
│  ├─ settle_supertraits(Checker *)                            before any other header
│  ├─ read_bounds, collect_functions, resolve_impls
│  └─ check_body
│     ├─ infer_expression, hold
│     └─ settle_body
│        ├─ settle_equalities, until it binds nothing          at most the number of variables
│        ├─ settle_numbers, settle_expr
│        └─ check_coverage
├─ lower(Checked *, Function *)
│  └─ operand, place_binding, behind_loan -> binding_place
├─ specialize(Checked *)
│  └─ request -> function_instance -> intern_find, intern_add  [alloc: hot, one arena bump]
├─ finalize_mir(Checked *, Function *)
│  └─ require_layout for each local and each QUERY_LAYOUT
└─ an invalid function with no error told                      an internal error that names it
```

### Module layout

```
base/        arena, bytes, sha256 (takes bytes and a length)
source/      text, source
target/      target
syntax/      token, lexer, parser
manifest/    manifest
sema/        program.h, type, intern, scope, condition, traits, solve, dynamic, … , interpret
codegen/     x86, arm, image, elf, pe, macho
driver/      program (loading), main, prepare, system, host for each system

base ← source ← syntax ← manifest ← sema ← codegen ← driver
target ← sema                       Program names the target; target includes nothing
```

Three edges go up today: `sema/hir.h:2` and `sema/mir.h:2` include headers of `driver`, `sema/interpret.c:3` includes
`driver/system.h`, and `base/sha256.h:2` includes `source/text.h`. After the move there is none.

`sema/check.c` (3,035 lines) becomes nine files with the names of their twins in Hype: `expr.c`, `call.c`,
`construct.c`, `number.c`, `operator.c`, `statement.c`, `type_read.c`, `declare.c`, `check.c`. They share `check.h`. The
lowering half of `overload.c` becomes `lower_operator.c`. `check_field_visibility` goes to `record.c`, `same_signature` and
`signature_of` to `type.c`.

### Decisions

- **A layout has a state.** Refused: a limit checked at each reader, which is what failed at three of them; an error told
  inside `layout_of`, which has no place to tell it at. Own reasoning, and what `hype` does with its result type.
- **An upcast makes a new table whenever the trait differs.** `UNMARK` is only for the same trait with fewer marks.
  Refused: slot numbers that hold across supertraits, which need one layout for all orders of inheritance.
- **Circles of traits are told by the trait alone, before any walk.** Refused: a second numeric limit; `hype` has one, and
  it cuts a list in silence.
- **Every page of a frame is touched, on every system.** GCC does so under
  [`-fstack-clash-protection`](https://gcc.gnu.org/onlinedocs/gcc/Instrumentation-Options.html), so that no allocation
  jumps over a guard page. Refused: only frames
  above a size, or only in threads, as the guard is one page and a callee can stand below it.
- **Instances are found in one table for each kind.** The key is the generic item and its arguments. Refused: a hash table
  in each `Record`, thousands of small arrays; new entries at the tail of the list, which keeps the walk; dropping
  instances that hold a variable, as other types point at them. The solver's own hash (`hash_goal`) is not used, as it
  hashes names, and `same_type` compares more than that. rustc keeps
  [one map for each kind of interned type](https://rustc-dev-guide.rust-lang.org/memory.html), beside one arena.
- **An operand is inferred and then held to a type.** Refused: a better `hint`, which stays a second inference that can
  disagree with the first.
- **The arena is poisoned under the address sanitizer.** This is the [use the sanitizer's own
  guide](https://github.com/google/sanitizers/wiki/AddressSanitizerManualPoisoning) names for an arena. Refused: one
  `malloc` for each value in that lane, as `arena_rewind` would then need a list of them.
- **Two emitters stay two.** They share what knows no processor (`indirect`, `checked_width`). Refused: a table of
  functions under both, a rewrite of 2,200 tested lines that finds no defect.
- **The interpreter is handed the calls of the system.** `interpret` runs whole programs and holds the backend to the
  checker's meaning, as `compiler/c/AGENTS.md` has it, so it stays; the calls belong to the driver, which owns I/O. Refused:
  the include of `driver/system.h`, which makes `sema` rest on the layer above it.
- **No header for each part of the checker.** The parts call each other, so each header would include nearly all others.
- **Two bounds that give one method are an error at the call, whatever its arguments are**, as `hype` has it, and so are two supertraits of a `dyn`. `docs/DESIGN.md:773` has two traits that give one name as an error, and picks no method by its arguments anywhere. Refused: the argument decides, as in Rust, by which the method is known only after its arguments are. The bootstrap takes the first one without a word today.
- **A condition is followed through 16 names, in both compilers, and `docs/DESIGN.md` says so.** Refused: 128, as the bootstrap has it, a deeper recursion that no program needs. My own reasoning.
- **A write to one field of a local is no use of its other fields**, as `hype` has it and the bootstrap does not, and `docs/DESIGN.md` says so. Both are sound. Refused: the write as a use of the whole, as rustc has it, by which right programs are refused. Cost: a few lines in `sema/liveness.c`.
- **`*text` of a `&Str` is written as `*slice` of a `&[u8]` is**: `*a == *b`, `(*a).len()` and `&*a`. The bootstrap takes it and `hype` learns to, and `docs/DESIGN.md` says it beside the sentence that a `Str` is held behind a reference. Rust takes all three. Refused: an error in both, by which two types of no size of their own have two rules. `let s = *a` stays an error, as a `Str` has no size.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

c-1 to c-6 build wrong programs or are the net under the others. c-7 to c-16 are where the two compilers differ in a verdict,
a place, a form or a text. The rest is tests, platforms, structure and speed.

The expected files of a new shared case are written by the bootstrap, `HYPE_BLESS=1 cargo gate-test <name>` in
`tests/harness`, and the harness holds `hype` to the same files. So a case goes in with the repair, never before it.
A test of a command line alone stands in `compiler/c/tests/driver.cmake`, or in `tests/harness/tests/hype/main.rs` where both
compilers are asked.

Batches of other areas that touch the same thing in both compilers:

| batch | twin | what they share | which goes first |
|---|---|---|---|
| c-7 | sema-tables-5, sema-tables-6 | both need `settle_supertraits`; the second adds its limit of 4,096 traits | c-7, then sema-tables-5, then sema-tables-6 |
| c-8 | sema-tables-25 | the number of instances | c-8. No shared case has the number, so the suites are green between them |
| c-11 | sema-bodies-6 | `sema/coverage.c`, the sides of an or-pattern | either; the item on the sides is whole in sema-bodies-6 |
| c-12 | sema-tables-4 | `sema/condition.c`, what `is` tells | either; each has its own cases, and `hype` passes those of c-12 today |
| c-14 | driver-12 | an output that is no file | either; the words are "is no file", and each has its own test |
| c-15 | front-7 | `append_printed` | nothing is left of it here: front-7 does it for both |

### Wrong programs

#### c-1. The table of an upcast, and the slot of a captured name
Files: `sema/dynamic.c`, `sema/lower.c`, `sema/lower.h`, `tests/run/dyn_upcasts.hype`, `tests/run/closure_values.hype`, `tests/mir/closure_values.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `sema/dynamic.c:361`: an upcast that also gains a mark, `&dyn D` to `&(dyn Base + Send)`, gives `UNMARK`. That
      becomes a copy with the old table, and slot 0 of `D` is `own`. Target: `fit_dynamic` gives `ERASE` with the wanted type
      whenever the traits differ, and `UNMARK` for the same trait with fewer marks. A failed `check_threads` marks the
      function invalid.
      Test: in `tests/run/dyn_upcasts.hype`, `trait D: Base + Send`, `id` gives 10 and `own` 20. `up(&x).id()` is 10, for
      `&` and for `Box`. It is 20 today.
- [ ] `sema/lower.c:99`, `:266`, `:427`: `place_binding` and `behind_loan` compare a slot of the enclosing function with
      slot 1 of the closure, so `a = a.move()` in a `move` closure destroys `a` and stores it again. Target:
      `binding_place` is what `operand`, `place_binding` and `behind_loan` ask, and nothing else reads `binding->slot`.
      Test: in `tests/run/closure_values.hype`, a `Counted` that adds 1 to `ends` when it is destroyed. After the closure ran
      once and the block ended, `ends` is 1. It is 2 today. In `tests/mir/closure_values.hype` add `a = b.move()` in a closure,
      with one `drop` of the old value.

#### c-2. One state of a layout
Files: `sema/type.h`, `sema/type.c`, `sema/layout.c`, `sema/moves.c`, `sema/primitives.c`, `sema/check.c`, `sema/instance.c`, `sema/closure.c`, `sema/inference.c`, `tests/check/err_too_large.hype`, `tests/run/field_order.hype`, `tests/run/closure_values.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `sema/primitives.c:358` (`layout_value`), read by `codegen/x86.c:750` and the interpreter: `size_of` of a type past
      2^63 bytes gives 2^64 - 1 and the program is built. Target: `Layout.state`; `finalize_mir` asks `require_layout` for
      each `QUERY_LAYOUT` as for each local.
      Test: `size_of[Array[u64, 0x1000_0000_0000_0000]]()` in `tests/check/err_too_large.hype` is one error, "is too large: a
      value has less than 2^63 bytes".
- [ ] `sema/moves.c:351`: a closure with a local of 2^63 bytes aborts the compiler, as a closure has no `R_NAME`. Target:
      `name_span(f)`, which goes to the enclosing function.
      Test: `|at: &Array[u64, 0x1000_0000_0000_0000]| { let copy = *at }` in `g`: one error at the name `g`, status 1.
- [ ] `sema/type.c:320`, `sema/check.c:166`, `sema/instance.c:351`: a tuple that is too large is `unknown`. It is refused
      behind a reference, and in an instance another error stands in its place. Target: `tuple_type` always gives the tuple,
      with `TOO_LARGE` in its record, and `require_layout` tells it where a value is held. The texts at
      `sema/closure.c:205` and `sema/inference.c:665` go.
      Test: with `struct S0 { a: Array[u64, 0x0800_0000_0000_0000] }`, `fn f(at: &(a: S0, b: S0)) { }` and
      `both(None, x)` with `at: Option[&(a: T, b: T)]` are taken. `fn f(at: (a: S0, b: S0)) { }` is one error at `f`.
- [ ] `sema/layout.c:200`: a closure's spare values hold the tag of an `Option` around it. `hype` leaves them unused, so the
      same type is 8 bytes in C and 16 in `hype`. Target: `!record->closure &&` in the condition, with a
      comment that names the rule at `compiler/hype/sema/AGENTS.md:84`: a closure that waits writes over what it captured.
      Test: the size of an `Option` of a closure with one captured reference is 16, in `tests/run/closure_values.hype`.
- [ ] `tests/run/field_order.hype`: no shared case holds a table of sizes, `hype` has it in its own tests alone. Target: add
      it here. Test: `Option[&i32]` 8, `Option[bool]` 1, `Option[u64]` 16, `Option[Shared[bool]]` 2, each worked out in a
      comment.

#### c-3. A condition knows the names of the body
Files: `sema/condition.c`, `sema/condition.h`, `sema/choose.c`, `sema/when.c`, `syntax/token.h`, `tests/check/err_when.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `sema/condition.c:239` (`path_item`), called through `sema/choose.c:86` and `:119`: a name of the body resolves to the
      item it hides, against `DESIGN.md:364`. C builds a call of a function that the build leaves out. Target:
      `condition(const Checker *, const Node *)`, which gives no fact for a name found in the body.
      Test: `comptime BIG = false`, `@when(BIG) fn big() -> u8 { 7 }`, and in `main` `comptime BIG = true` before
      `comptime if BIG { big() }`: one error at `big`. The same with a parameter `comptime N: usize` that hides `N`.
- [ ] `sema/condition.c:374`: `test` is the build word even in the value of a constant that the condition names. Target:
      `TestIs`, `PLAIN_NAME` once a name was followed. The loop over tokens at `:440` goes.
      Test: `comptime test = true`, `comptime ON = test`, `@when(ON) fn f() { }`, `@when(test) fn g() { f() }`: one error at
      `f`. The same with a `test "t" { f() }`.
- [ ] `sema/when.c:46`: an error already told is found by searching its English text. Target: `Problem.unavailable`.
      Test: `tests/check/err_when.err` does not change.

#### c-4. What a closure changes through a pattern
Files: `sema/closure.c`, `sema/pattern.c`, `sema/hir.h`, `tests/check/err_closures.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `sema/closure.c:30`: `match s { .Circle(k) => { k.n += 1 } }` in a closure counts as reading `s`, so the closure is
      taken as a `&fn` and two holders change one place. Target: `check_pattern` sets `lends_mut` on `MATCH`, `IS` and
      `UNPACK` where a name of the pattern is a `&mut`, and `collect` visits their value with `CHANGE_CAPTURE`. Refused:
      asking for a `mut` binding there, which a loan through a `&mut` does not need.
      Test: three closures given as `&fn()`, by `match`, by `is` and by `let (a:, b:) = s`: three errors "the closure changes
      `s`". The program is built today and gives 4.

#### c-5. A frame touches each of its pages
Files: `codegen/x86.c`, `codegen/arm.c`, `compiler/c/AGENTS.md`, `compiler/c/tests/`
Needs: nothing      Waits for the owner: nothing

- [ ] `codegen/x86.c:629`, `codegen/arm.c:593`: only Windows gets a frame touched page by page. On Linux and macOS a frame of
      up to 16 MiB steps over the guard page of a thread, and a call made before the large value is written uses memory below
      it. The `hype` that the bootstrap builds runs so. Target: both prologues touch each 4 KiB, by the loop that Windows has
      on x86-64 and `sub sp, sp, #4096; str xzr, [sp]` on Arm64. The rule goes into `compiler/c/AGENTS.md`.
      Test: a thread calls a function that calls itself and holds an array of `ROOM` bytes, for 65,536, 98,304 and 131,072.
      Each program ends by a signal at the guard page. Today all three print "below the guard page with no fault" and end
      with 0. It is a program of CTest for x86-64 Linux, as it maps the memory below the stack itself. Arm64: by reading,
      needs an Arm64 machine; there the encoding of c-17 holds it.

#### c-6. The arena is seen by the address sanitizer
Files: `base/arena.c`, `compiler/c/cmake/checks.cmake`
Needs: nothing      Waits for the owner: nothing

- [ ] `base/arena.c:14`, `:58`: chunks of 64 KiB are handed out with no gap, so the sanitizer sees neither an overflow
      into the next value nor a read after `arena_rewind`. Target: a new chunk is poisoned, `arena_take` leaves 8 poisoned
      bytes after each value and frees the rest, `arena_rewind` poisons what it gives back. One flag, 0 or 1 in every build.
      The fuzz lanes of `harness` rest on this.
      Test: `arena_test`, a C program in CTest under the `asan` preset: a write one byte past a value of 8 and a read after a
      rewind each end the process with the sanitizer's report.

### Hangs, aborts and other verdicts

#### c-7. Supertraits are settled once
Files: `sema/traits.c`, `sema/traits.h`, `sema/dynamic.c`, `sema/dynamic.h`, `sema/solve.c`, `sema/dispatch.c`, `sema/conformance.c`, `sema/check.c`, `tests/check/err_traits.hype`, `tests/check/dyn.hype`, `tests/run/dyn_args.hype`, `tests/check/err_method_names.hype`
Needs: c-1      Waits for the owner: nothing      Twin: sema-tables-5, sema-tables-6

- [ ] `sema/traits.c:195`: `trait Up[T]: Up[Wrap[T]]` never ends, as the list grows while it is walked, and the check for
      circles runs later (`verify_traits`, `sema/conformance.c:491`). Target: `settle_supertraits` right after the loop at
      `sema/check.c:2828`. The part of `verify_traits` for circles goes; `supertraits` (`sema/traits.c:230`) still sets the bound
      of the trait on itself aside, as that is what lets the circle be told.
      Test: that trait is one error, "`Up` is bounded by itself, through its own bounds", within the timeout of the
      suite.
- [ ] `sema/dynamic.c:26`: a `dyn` written above the traits copies direct supertraits alone, so `dyn Top` has no method of
      the trait two above. Target: the same pass. `inherit` of a trait's own parameter leaves `trait_items`.
      Test: one program with the function above the traits and one with it below, in `tests/check/dyn.hype`: both are
      taken.
- [ ] `sema/dynamic.c:18`, `:44`, `:176`, `:288`, `:339`, `sema/solve.c:278`: a supertrait is found by its trait, not by its
      arguments. With `trait Both: Put[i32] + Put[u8]`, `&dyn Both` is not taken as `&dyn Put[u8]`. Target:
      `object_supertrait(object, wanted)` at all of them, and in `method_slot`.
      Test: `Put[i32].put` gives 1, `Put[u8].put` gives 2; through `&dyn Put[u8]` made from `&dyn Both` the call gives 2, in
      `tests/run/dyn_args.hype`.
- [ ] `sema/dispatch.c:226`: a method that two supertraits of a `dyn` give is the first one, in silence. `lookup_method` at
      `:63` does the same for one trait with two arguments. Target: the error that two bounds of a parameter give today, at
      both.
      Test: `dyn Both` over two traits with a `go`: one error at `go` with both traits as notes. `T: Put[i32] + Put[u8]` with
      `x.put(1_u8)`: one error at `put`.

#### c-8. Every walk has a bound
Files: `sema/solve.c`, `sema/effect_holds.c`, `sema/specialize.c`, `sema/type.h`, `sema/hir.h`, `sema/associated.c`, `tests/check/err_traits.hype`, `tests/check/traits.hype`, `tests/check/err_type_bounds.hype`
Needs: c-7      Waits for the owner: nothing      Twin: sema-tables-25

- [ ] `sema/solve.c:392`: a proof that rests on an unfinished one is forgotten on the way out, so its sibling proves it
      again, 2^k times: 3.7 s for a chain of 20 structs. Target: `ProofSearch.held` keeps them until the root ends.
      Test: a chain of 40 mutually nested structs with two fields each implements `Send`, in the default timeout.
- [ ] `sema/solve.c:55` (`builtin_trait`), `:267`: `Copy` of a tuple or an array is answered outside of the search. The cause
      is lost, and a growing chain of impls overflows the C stack, signal 11. Target: a case of `search`, with
      `prerequisite` for each part.
      Test: `f[T: Copy]` with `&(a: i32, b: Held)`: the error names `Held`. The chain
      `impl[T: Next[(a: P[W[T]], b: i32)]] Copy for P[T]`: one error, "follows more than 128 impls".
- [ ] `sema/effect_holds.c:82`: only the types above are remembered, so a chain of doubled fields is read 2^n times and 40
      do not end. Target: `Record.read_by` and `Trait.read_by` with the number of the query.
      Test: such a chain of 40 in the default timeout.
- [ ] `sema/specialize.c:264`: only the depth of an instance has a bound, so one program makes instances until the time or
      the memory ends (25 s and more). Target: `Work.count` and `INSTANCE_COUNT_MAX`, the 262,144 of `sema-tables`, with the text and the place of `hype`: "this call makes an instance of a generic function past the … a program
      may have".
      Test: `f[T]` that calls `f[A[T]]` and `f[B[T]]`, in `compiler/c/tests/programs.cmake`: that one error, status 1. No shared
      case, as each compiler works for seconds until it is told.
- [ ] `sema/traits.c:139`: in an instance the bounds of an associated type are not looked at, so a method they give is not
      found, and a right program is refused. Target: `bounds_of` asks the projection's bounds with the arguments of the
      instance, as `assoc_bounds_on` of `hype` does.
      Test: a method of `Named`, whose module `main` does not import, called on `T.Item` in a generic body: taken.

#### c-9. No function is invalid in silence, and equalities settle first
Files: `sema/check.c`, `sema/inference.c`, `sema/closure.c`, `sema/reflection.c`, `sema/hir.h`, `driver/prepare.c`, `tests/check/assoc_types.hype`, `tests/check/err_operators.hype`, `tests/check/err_references.hype`, `tests/check/err_reflection.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `sema/check.c:2357`: `&7_u8` given for a `&T.Out` that is not known yet makes the function invalid with no error.
      `check` ends with 0, `build` fails. Target: keep only the test of `UNKNOWN`; the equality is put off like the others.
      Test: `same(&v, &7_u8)` with `v = Vec.new(heap)` and a later `v.push(1_u8)`, in `tests/check/assoc_types.hype`:
      taken.
- [ ] `driver/prepare.c:4`: nothing asks whether an invalid function was told. Target: an invalid function where the count of
      errors is 0 is an internal error that names it, status 1. The flags stay as they are. Before it lands, the shared
      corpus runs with it once, to show that no function is invalid on purpose.
      Test: every `.hir` and `.mir` case passes with the guard.
- [ ] `sema/inference.c:630`: a free variable is reported before the equalities that would bind it are asked. Target:
      `settle_equalities` in rounds, each keeping the list, until a round binds nothing; then the report.
      Test: `is_held(conv_of(&v))` with `Out = Option[u8]`: taken.
- [ ] `sema/inference.c:497`: `-(1 + 1) == S.count()` with a `u8` is taken, as the sign was looked at before the type was
      known. Target: a case for `UNARY` in `settle_expr`.
      Test: one error at the `-`, "this operator does not take `u8`", in a function and in a closure.
- [ ] `compiler/hype/sema/src/check/place.hype`, `docs/DESIGN.md`: a written `*text` of a `&Str` is refused by `hype` and taken here. Target: `hype` takes it wherever it takes `*slice`.
      Test, shared, in `tests/run/strings.hype`: `*a == *b` of two equal texts in two places is `true`, `(*a).len()` is 2 of `"ab"`, `&*a` prints `ab`. Refused in both: `let s = *a`, in the words for a slice.
- [ ] `sema/closure.c:589`, `sema/reflection.c:289`: the turns of a `comptime for` in a closure are forgotten with it, so a
      body can take more than 10,000. Target: `turn_count` on the outermost `Function`.
      Test: two closures with 6,000 turns each in one body: one error.

#### c-10. An operand is inferred, not guessed
Files: `sema/check.c`, `sema/overload.c`, `sema/iteration.c`, `sema/generics.c`, `sema/match.c`, `tests/run/operand_forms.hype` (new)
Needs: c-9      Waits for the owner: nothing

- [ ] `sema/check.c:1890`, `sema/overload.c:273`: the right operand is held to the type of the left when `hint` does not
      know it, so `s * Vec2.zero()` is refused where `s * v` is taken. Target: infer the right side, ask `mixed_operator`
      of its real type, then `hold`. `binary_trait` takes the checked operand.
      Test: with `Mul[Vec2] for f32`: `s * v`, `s * Vec2.zero()`, `s * (s * v)` and `n *= Factor.of(2)` for an `i64` 3, which
      gives 6.
- [ ] `sema/check.c:2388`: the same for `-` and `!` with an `Output` of another type. Target: the same. Test: `-Angle.of(1)`
      and `!Angle.of(1)` with `Output = u8`.
- [ ] `sema/check.c:1326-1371`: 14 names of number methods (`floor`, `trunc`, `mul_add`, `wrapping_add` and others) are taken
      for the built-in ones on every receiver, so a trait's `floor` is not found. Target: `number_method(op, type)` asks
      the receiver's type first, else `receiver_method`.
      Test: `x.floor()` for a `T: Step`, `x.trunc()` for a `&dyn Step`, `v.floor()` for a struct with an impl of `Step`:
      3, 4 and 5 as each returns.
- [ ] `sema/check.c:1326`: the receiver is held to the type the place wants. Target: infer it with nothing wanted, and bind a
      literal without a type to `want`.
      Test: an own `floor() -> f32` of `Vec2` in a place of type `f32`. `1.5.trunc()` in `tests/check/numbers.hype:26`
      stays.
- [ ] `sema/check.c:1368`: a literal without a type as the receiver is refused, where `hype` lets the argument decide it.
      Target: `number_method` takes an unbound number and holds the receiver to the argument.
      Test: `5.wrapping_add(x)` with `x: u8` 251 gives 0, `2.0.mul_add(a, b)` with `f32` 3 and 1 gives 7.
- [ ] `sema/check.c:2418`: the first branch of an `if` is held to a guess of the second, which looks names up in the scope
      outside of the block. Target: delete the guess.
      Test: `if c { Set.empty() } else { let n = Set.empty(); n }` below a `let n = 5_i32`, and
      `if c { Set.empty() } else { s * v }` with `Mul[Set] for f32`: both taken.
- [ ] `sema/check.c:1701`: `hint` has 13 callers from outside: 8 in `check.c`, `:2097` among them, 3 in `iteration.c`, one
      each in `generics.c` and `match.c`. Target: after the items above, move the rest to `infer_expression` and `hold`, and
      delete it with the dead branch for `fits` at `:1812`.
      Test: `tests/check` and `tests/run` pass; `grep -rn "hint(" compiler/c/src/sema` finds `hint_type` and the hints of
      markers alone.
- [ ] No case has these forms. All tests above stand in `tests/run/operand_forms.hype`, which ends with one line for each
      value.

#### c-11. Which values a `match` covers
Files: `sema/coverage.c`, `tests/check/matches.hype`
Needs: nothing      Waits for the owner: nothing      Twin: sema-bodies-6

- [ ] `sema/coverage.c:205`: a derived `Eq`, `Show` or `Hash` of a `@non_exhaustive` enum outside of `core` is refused, as
      the body counts as `core`'s. **`core-std` may mark no further enum of `std` before this lands: C would stop building
      `std`.** Target: `Query` gets `bool growing`, false for a looped arm.
      Test: a dependency `shapes` with `@non_exhaustive @derive(Eq, Show) enum Shape`, compared and shown in `main`:
      taken.
The unreached side of `1 | 2, 3 | 4` (`sema/coverage.c:300`) is one item for both compilers, in sema-bodies-6. Its case also
stands for the missing test.

#### c-12. What an arm of `comptime match` tells
Files: `sema/condition.c`, `sema/choose.c`, `docs/DESIGN.md`, `tests/check/when.hype`, `tests/check/err_when.hype`
Needs: c-3      Waits for the owner: nothing      Twin: sema-tables-4

- [ ] `sema/condition.c:450`: one pattern of an arm that says nothing about the build makes the whole arm say nothing, so
      `.Linux, 3 => of_linux()` is refused. Target: `arm_facts`: `taken` joins what is known, `missed` is known only if every
      pattern was.
      Test: that arm, with `@when(target.os == Os.Linux) fn of_linux()`, is taken. In the arm after it `of_linux()` is still
      refused.
- [ ] `sema/condition.c:374`: names are followed 128 deep, 16 in `hype`. Target: the owner's number, in `DESIGN.md` beside
      the rule for conditions. A condition with more than 512 parts stays an error of C alone.
      Test: a chain of exactly the number is taken, one more is one error at the use.

#### c-13. The lexer
Files: `syntax/lexer.c`, `tests/syntax/err_numbers.hype`, `tests/syntax/err_docs.hype`
Needs: nothing      Waits for the owner: nothing

- [ ] `syntax/lexer.c:240`: `1_e9` is taken. Target: an underscore before a letter is right only when what follows is a
      suffix and no exponent.
      Test: `1_e9` and `1.5_E3` are errors at the underscore; `1_f64` and `1_000_u32` are taken.
- [ ] `syntax/lexer.c:554`: a `///` after `${` on the same line is not seen as standing after code, as the start of the line
      is still that of the line before. Target: `line_start(l, at)`, which looks back from the comment.
      Test: `// b ${ /// q` in a block of text is one error, "documentation stands on a line of its own".


#### c-14. The driver
Files: `driver/main.c`, `driver/unix.c`, `driver/windows.c`, `driver/program.c`, `compiler/hype/driver/src/package_files.hype`, `library/std/src/main.hype`, `compiler/c/tests/driver.cmake`, `tests/harness/tests/hype/main.rs`
Needs: nothing      Waits for the owner: nothing      Twin: driver-12

- [ ] `driver/unix.c:18`: `bootstrap-c interpret p` started with a closed standard output gives that number to the first file
      the program opens, and what it prints lands in the file. Target: `host_arguments` opens `/dev/null` for each of 0, 1
      and 2 that is closed, as the start code of `std` does.
      Test: a program that writes `first` and prints `out`, by `interpret` with standard output closed: `first` holds what
      was written to it alone.
- [ ] `driver/main.c:126`: the warnings are written after the program ran, and lost if the compiler runs out of memory.
      Target: `static bool flush(Buffer *)` after `prepare`, after `interpret` and after each member of a `build`.
      Test: `interpret` of a program with one warning that prints to standard error: the warning is the first line.
- [ ] `driver/program.c:30`, `compiler/hype/driver/src/package_files.hype:32`: `.//pkg` becomes `/pkg`. Target: both take
      every `/` after the dot.
      Test: `check .//pkg` and `check .//ws` give 0 and name `pkg/src/main.hype`, in both compilers.
- [ ] `driver/program.c:239`, `library/std/src/main.hype`: a member is a program where `src/main.hype` exists, and `std` has
      a module of that name that is none, so `build` of the whole workspace stops at `std`, in both compilers. Target: the
      module becomes `library/std/src/main_failed.hype`; the attribute `@lang` finds it as before. Where C then meets a
      program that uses what the bootstrap leaves out, it says so and names the file. The same holds for a `use` of a
      module left out: `library/crypto/src/hkdf.hype:11` names `sha256`, which has a `bench`, and C says "no module or item
      is at this path".
      Test: `build` of a workspace with `std` and one program writes that program, status 0. `use gone.Thing`, where
      `src/gone.hype` has a `bench`: status 1 and the name of that file. The words are C's alone, as `hype` leaves nothing out.
- [ ] `driver/unix.c:140`: an executable gets the mode 0755 whatever the mask. Target:
      `open(temp, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0777)` with the names that `windows.c` tries. The answer for an
      output that is no regular file is the one of `driver`.
      Test: under `umask 077` the mode is 700; an output that is a pipe is an error, and the pipe is still one.

#### c-15. Places and forms
Files: `sema/liveness.c`, `sema/lower.c`, `sema/lower.h`, `sema/arms.c`, `sema/options.c`, `tests/check/err_borrows.hype`, `tests/check/err_must_close.hype`, `tests/check/err_options.hype`, `tests/mir/straight.hype`, `tests/mir/matches.hype`
Needs: c-1, c-3      Waits for the owner: nothing

- [ ] `sema/liveness.c:31`: a write to a field counts as a use of the whole local. Target: only where a step of the field is a
      `DEREF_PATH`.
      Test: `mut p = Pair(a: &n, b: &m)`, then `n = 3`, then `p.b = &m`: taken. `mut list = [&n, &m]`, then `n = 3`, then
      `list[0] = &m`: one error at `n = 3`.
- [ ] `sema/lower.c:69`: what ends a value is the whole statement, so a condition gives two errors for one value. Target:
      `unwind(b, mark, end)` with the arm, the condition, the side of `&&` or the deferred call.
      Test: `if peek(&open(1)) { }`: one error at the call. `b && peek(&open(1))`: one at the call. `0 => id(&make())`: the
      note stands at the arm's value.
- [ ] `sema/lower.c:423`: `x = unit()` goes through a local of its own, as an assignment of type `()` is kept out of the
      short way. `hype` writes `x` by the call. Target: `into(b, rhs, dest)` for a call of type `()` too; the other values of that
      type stay out of it.
      Test: `x = unit()` in `tests/mir/straight.hype`: one call that writes `x`, and no `StorageLive` before it.
- [ ] `sema/arms.c:434`, `:443`: two forms of a `match` over two values, by reading. A value that is given away is put in
      a temporary though nothing after it runs, and `inert` stops at a `TAKE`. The two programs tried are refused by both
      compilers, so a right program has to be found first. Target: the question at `:443` looks through a `TAKE`, and no other
      user of `inert` changes, as an assignment would lose its `recheck`.
      Test: the dump of that program is equal in both.
- [ ] `sema/options.c:36`: the options hold a copy of the manifest's `Syntax`, so its errors stand in two lists, each sorted
      by itself. Target: `Module.syntax` is a pointer to the one owner.
      Test: an option `300_u8` at line 2 and a bad `executable` at line 3: line 2 first.

#### c-16. One text for one error
Files: `sema/solve.c`, `sema/dispatch.c`, `sema/condition.c`, `sema/record.c`, `sema/reflection.c`, `codegen/image.c`, `driver/main.c`, `compiler/c/tests/driver.cmake`, `compiler/c/tests/programs.cmake`, `tests/check/err_type_bounds.hype`, `tests/check/err_method_names.hype`, `tests/check/err_when.hype`, `tests/check/err_layout.hype`, `tests/check/err_hints.hype`, `tests/check/err_traits.hype`, `tests/check/err_reflection.hype`
Needs: c-7, c-8, c-12      Waits for the owner: nothing

Both compilers refuse each program here, and the errors differ. C takes the text of `hype`: it names more of the cause, or keeps
an order that the source gives.

- [ ] `sema/solve.c:269`: a type that is no `IntoIterator`, as its `Iterator` impl lacks a bound, gives no reason. Target: give
      back the selection of `Iterator` when a header matched, as `hype` does.
      Test: `impl[T: Show] Iterator for A[T]` and `fn each[I: IntoIterator](items: I) { }`: `each(A(t: Dull()))` names `Dull` and
      `Show`. By reading: a `for` over the same value gives one text in both already, so the case has to be a bound.
- [ ] `sema/dispatch.c:52`: the traits of a module are tried in the order of hash slots, so the notes of an error stand in no
      order. Target: order by the index of the module, then by place.
      Test: six traits in two modules that all give `go`: the notes stand in the order of the sources.
- [ ] `sema/solve.c:96`, `:163`: of two causes of one refusal C names another first, in two ways. Target: must-close before
      bounds, and the captures of a closure in the order written.
      Test: the cases `M` with must-close and `Show`, and a closure over a `Clock` and a pointer.
- [ ] `sema/condition.c:278`: the text of a condition keeps the blanks and line ends of its source, and each use its own
      spelling, so a condition over two lines breaks the form of an error. Target: the words joined by one space, the first
      spelling of a key kept.
      Test: `@when(limits.ROWS_MAX  >  8)` after `@when(ROWS_MAX > 8)`: both errors say `ROWS_MAX > 8`.
- [ ] `sema/record.c:327`: `@layout.c` is taken for `@layout(c)`. Target: `mark->kind == N_NAME || mark->kind == N_CALL`
      before the comparison.
      Test: one error at `@layout.c`, "the compiler has no marker".
- [ ] `sema/record.c:321`: after a wrong `@inline` or `@cold` on a struct or a field C reads the fields and tells one error more.
      Target: `start_declaration` and `member_markers` treat a hint as any other wrong marker, and `check_hints` keeps functions.
      Test: `@inline struct Fast { a: Missing }` and `struct Quick { @cold a: Missing }`: one error each.
- [ ] `sema/reflection.c:291`, `codegen/image.c:233`, `driver/main.c:14`: C says "of this body", `hype` "of one body"; C says "the
      executable is too large", `hype` "the program is too large for one executable"; and C names itself `bootstrap` where the
      program is `bootstrap-c`. Target: the words of `hype`, and `Usage: bootstrap-c <command>`.
      Test: the first in `tests/check/err_reflection.hype`; the usage in `driver.cmake`, which holds it whole. The one of the
      executable needs 2 GiB of data, so it is by reading.

### Tests, platforms and structure

#### c-17. Lanes that compare every byte
Files: `compiler/c/CMakePresets.json`, `compiler/c/CMakeLists.txt`, `compiler/c/tests/`, `.github/workflows/ci.yml`
Needs: nothing      Waits for the owner: nothing

- [ ] `compiler/c/tests/fixture.c:59`: a suite skips a case when the compiler under test says it is `hype`'s alone, and
      nobody counts. A wrong `true` in `driver/known.c` makes every suite of CTest pass; the harness has texts for
      that file, but takes the skipped cases by the same answer. Target: one committed number of skipped cases
      for each suite, compared at the end. The rule "told by the file and not by its name or a list" stays.
      Test: a run with one case more or less skipped fails and prints both numbers.
- [ ] `compiler/c/tests/shared.cmake`: CMake drops NUL and the CR of a CR LF from `OUTPUT_VARIABLE`. Target: outputs go to
      files that `fixture` compares.
      Test: a program that prints `a`, NUL, `b`, CR, LF: 5 bytes compared.
- [ ] `compiler/c/CMakePresets.json:83`: the documented gate runs some 585 tests one at a time. Target: `"jobs": ""` in the
      test preset `base`. In CI the number stays the one that `CTEST_PARALLEL_LEVEL` states, by `--parallel` on the command
      if the preset hides it. The timeout of 5 s for `syntax` and `manifest` becomes 20 s.
      Test: `ctest --preset gcc` runs one job a processor and passes three times.
- [ ] `compiler/c/CMakePresets.json:56`: a lane for data races runs a compiler with no thread, 235 s of a job of 595 s.
      Target: the `tsan` presets go, with the step of CI. harness-14 puts clang-format and clang-tidy in its place. No lane builds
      with TinyCC on Windows, which `compiler/c/AGENTS.md:74` tells how to: such a step joins the Windows job, or the sentence
      goes.
- [ ] `codegen/arm_ops.c`, `codegen/arm.c`, `codegen/x86.c`: no test holds an instruction by itself, and a run on one
      processor tests nothing of the other. Target: `encoding_test`, which encodes each form once and compares it with bytes
      written down from an assembler, for both on every host.
      Test: `sub sp, sp, #4096` is `ff 07 40 d1`, `ldp x13, x14, [x10], #16` is `4d 39 c1 a8`, and so on, one row for each form.


#### c-18. Windows, by reading
Files: `driver/windows.c`, `driver/host.h`, `driver/program.c`, `driver/unix.c`, `driver/system.c`, `compiler/c/tools/embed.c`, `compiler/c/tests/`
Needs: c-14      Waits for the owner: nothing

- [ ] `driver/program.c:14`: a dependency at `C:/lib/json` is read from `app/C:/lib/json`. Target: `path_root` in `host.h`,
      0 for a relative path; `join` asks it.
      Test: `check app` on Windows with that path gives 0. By reading, needs Windows.
- [ ] `driver/program.c:141`: the search for a workspace above `//server/share/p` goes on to `//server`, and the error of the
      network may end the build. Target: it stops at `path_root`.
      Test: `check //localhost/C$/p` gives 0. By reading, needs Windows; which error the system gives decides whether it fails
      today.
- [ ] `driver/windows.c:326`, `:438`: two loops write a file, and one asks for 0 bytes when a multiple of 4 GiB is left.
      Target: `host_write` limits the block, `write_file` calls it. `embed`, `corpus` and `fixture` print
      `<path>: <reason>` before they end with 1.
      Test: `embed` with a name it does not take prints that name.
- [ ] `driver/windows.c:438`: text for a console goes out as bytes, so `é` is two other characters. Target: `WriteConsoleW`
      where `GetConsoleMode` takes the handle.
      Test: `interpret` of `Out.print("é")` in a console of code page 437. By reading, needs Windows.

#### c-19. Layers, a move without a change
Files: `sema/program.h` (new), `sema/hir.h`, `sema/mir.h`, `sema/interpret.h`, `sema/interpret.c`, `driver/system.c`, `sema/type.c`, `sema/callable.c`, `sema/scope.c`, `sema/record.c`, `sema/overload.c`, `sema/lower_operator.c` (new), `base/sha256.h`, `driver/program.h`
Needs: c-7, c-10, c-15      Waits for the owner: nothing

- [ ] `sema/hir.h:2`, `sema/mir.h:2`, `base/sha256.h:2`: lower layers include higher ones. Target: `sema/program.h` as in
      section 2; `sha256(const unsigned char *, size_t, unsigned char[32])`.
      Test: `misc-header-include-cycle` passes, and `grep -rn '"driver/' compiler/c/src/sema` finds nothing.

- [ ] `sema/interpret.c:3`: the interpreter reaches into the driver for system calls. Target: `Externals`, which `driver/system.c`
      fills. Constants are evaluated with `NULL`, and a call of the system in one stays the error it is.
      Test: `tests/interpret` and `tests/run` pass; `grep` as above.
- [ ] `sema/type.c:2`, `sema/scope.c:222`, `sema/overload.c`: `type.c` includes `callable.h`, `scope.c` asks a `Checker`,
      `overload.c` checks and lowers. Target: as in *Module layout*.

#### c-20. `check.c` in nine files, a move without a change
Files: `sema/check.c`, `sema/check.h`, `compiler/c/CMakeLists.txt`
Needs: c-10, c-19      Waits for the owner: nothing

- [ ] `sema/check.c`: 3,035 lines. Target: the files of *Module layout*. No header for each. The six equal walks over all
      items in `check()` become `each_item(Checked *, void (*)(Checker *, Item *))`.
      Test: `check --dump mir` of `compiler/hype/driver` is the same before and after.

### Speed

#### c-21. Instances are found by hash
Files: `sema/intern.c` (new), `sema/intern.h` (new), `sema/type.c`, `sema/instance.c`, `sema/dynamic.c`, `sema/hir.h`
Needs: c-6, c-7      Waits for the owner: nothing

- [ ] `sema/instance.c:485`, `:526`: `intern_record` and `function_instance` walk a list, 51 to 53 % and 4 % of a check of
      the driver, with 13 % in the comparisons. Target: `Checked.records` and `Checked.functions`, reached from
      `master->item->module->scope->checked`. An instance of a `Record` is still put on `Record.instances`, for
      `fill_instances`. The four functions take some 70 % of the time, which is the most this can gain.
      Test: `intern_test`: 10,000 keys go in and are found, one that was never added is not; two types that `same_type` holds
      equal have one hash, for a tuple built twice, a `fn` type built twice and an array with a parameter as its length. The
      bytes of `hype` built by C are the same before and after. Measure: `bootstrap-c check compiler/hype/driver`, 5.7 s
      before; under 2.5 s is what the profile lets one expect.
- [ ] `sema/dynamic.c:216`: `find_table` walks all tables. Target: `Checked.tables`, with `(object, owner)` as the key.
      Its share is 0.9 %, so it goes with the item above or not at all.

#### c-22. A type with nothing to put in stays as it is
Files: `sema/type.h`, `sema/type.c`, `sema/instance.c`
Needs: c-21      Waits for the owner: nothing

- [ ] `sema/instance.c:298`: `Option[usize]` in a generic body is built and interned again for each operand of each instance.
      Target: `Type` gets `bool open`, set where `nested` is counted: true when a parameter stands in it. `substitute` gives
      back a type that is not open and has no variable. For a record only when its `state` is `COMPLETE`, as
      `record_instance` also fills it. Tuples and `fn` types are asked part by part as today. Do it only if c-21 leaves
      `substitute` and `intern_find` above 10 % together.
      Test: `tests/check/err_later_types.hype` and `tests/run/later_types.hype`, whose types are filled late, pass. The bytes
      of `hype` are the same.

#### c-23. Literals, copies and memory
Files: `sema/comptime.c`, `sema/storage.c`, `codegen/arm.c`, `driver/main.c`
Needs: c-14, c-17      Waits for the owner: nothing

- [ ] `sema/storage.c:375`: each constant clears 16,384 buckets and lays every relocation again, 4 % of a check. Of some 914
      named constants in `compiler/hype` 570 are a bare number. Target: `evaluate` takes the value of a body that is one
      `LITERAL` straight from it; `reset_storage` clears the buckets that were used.
      Test: `tests/check/comptime.hype` and `tests/run/constants.hype` pass; `reset_storage` is under 1 %.
- [ ] `codegen/arm.c:238`: a value of 16 bytes is copied byte by byte, 64 instructions. Target: `ldp`/`stp` for each 16
      bytes, then 8, 4, 2, 1; straight up to 64 bytes, a loop of 16 above.
      Test: copies of 1 to 80 bytes in `tests/run/copies.hype`, each with a byte after it that stays. By reading, the gain
      needs an Arm64 machine: time the first `hype` as it builds itself.
- [ ] `driver/main.c:132`: a `build` of a workspace keeps the memory of each member, 170 MiB for four where one takes 45.
      Target: `arena_mark` before a member and `arena_rewind` after its errors are written.
      Test: the peak of four equal members is under 60 MiB.

### Cleanup

#### c-24. Small repetition
Files: `sema/type.h`, `sema/scope.h`, the 19 files of `sema/` with `unknown`, `sema/comptime.c`, `sema/operands.c`, `sema/lower.c`, `sema/primitives.c`
Needs: c-20      Waits for the owner: nothing

- [ ] `sema/check.c:24`, `sema/scope.c:8`: `unknown` is declared in 19 files, `unit` in 4, `text` and `named` twice. Target:
      `unknown_type()`, `unit_type()`, and one `text` and `named` on `Syntax *` in `scope.h`.
- [ ] `sema/comptime.c:255`, `sema/operands.c:159`: three limits are written as text beside their constants, and `usize` is
      told from `u64` by its name. Target: `decimal(&text, CONSTANT_STEPS)` and the like; `bool address_sized` on `Type`, set
      in `primitive`.
      Test: `tests/check/err_comptime.err` does not change.
- [ ] `sema/lower.c:108`, `:555`, `sema/primitives.c:20`: expressions are made up in the lowering, some with no `node`.
      Target: one helper that always sets it, and an assert in `emit`. Test: `tests/mir` passes with the assert.

