# Review of the compiler in Hype

The scope is `compiler/hype/`, all 15 packages with their tests. Line numbers are of commit `111623f1`. A path that starts
with a package, as `sema/check/fit.hype`, leaves out the `src/` between; one that starts with `compiler/`, `tests/`, `library/` or
`docs/` is from the root of the repository. A path with no package is of the one that its heading or its list of files names. H is the compiler in Hype, C the bootstrap of the same commit.

Each bug says how it is known:

- **run**: a program was given to the compilers and gave the wrong outcome that is told here.
- **read**: followed in the code from an input to the outcome, and not run.
- **open**: the cause is not proven. The item says what would settle it.

What was run was run on x86-64 alone: nothing on AArch64, Windows or macOS. A time is that of one run of an optimized compiler.

# 1. Proposal

## 1.1 Root causes

1. **"Not found" is taken for "nothing to do", and "not yet" for "none".** A lookup that gives nothing has two meanings, and the
   code goes on with the harmless one. The borrow check skips an argument for which it knows no two-phase loan, so a coerced `&mut` is held as a
   `&`, and safe code reads freed memory. A `fn` type asks which structs hold a reference before that was found: one of the two tables
   panics, and the other answers that none does. A range whose number is not known *yet* is left out as if its error had been told.
   A hidden tag that nobody reads leaves a slot that nobody wrote.
2. **A rule is a comment beside a type that can say more.** `RotateLeft` takes any of 64 widths and means two, which is a miscompile on
   both machines. A loop's counter of 8 bits is held to a limit of 64, by a rule on whole words. `verify` trusts what `has_result`, the scale of an
   address and a mark's origin say. A pattern of a variant of `Never` and a `Format` that is both hex and has a precision can be built.
3. **A graph is walked as a tree.** Associated types, bound parameters, what a closure captured and the end of a type share their parts,
   and each walk visits a part once for each way to it. The limits count what is *written*, or the depth, so none of them is met: a program of
   30 lines never ends its check, or writes megabytes.
4. **A fact is thrown away where it is known, and guessed later.** Whose body a move is in, whether the source declares a name, in which mode
   a token was lexed, how many items of a list were written, whether a loop is a turn of a `comptime for`, which bounds are in force. Each guess is
   nearly always right, which is why nothing caught it.
5. **What came of a piece of work is asked of a shared place, and not taken from the work.** An executable is known by its path, so a run
   records a test as passed that ran another program. The same question is put to the store twice, and two answers end in a panic. A folder is known by
   the path it is shown by.
6. **An invariant is held at one of several places that write.** What a byte of the interpreter is stands beside the byte and in a list. The cost of
   a copy is added by each writer, so one forgot it. Marks are forgotten by each caller, so one forgets them `n²` times. The unit rule of
   lowering is remembered by each arm.
7. **Results travel by closures, flags and out-parameters.** A walk that hands its results down cannot stop, and is written again where a caller
   needs control. A choice of releases that "does no I/O" runs it through two closures, and blames the wrong manifest. A failure and an answer
   share one list.
8. **A rule of the language is written a second time, beside its owner.** Parentheses, what a name is made of, where a closure's
   parameters end and how `from` is written stand in `ide`; which marks belong to a `dyn` in the writer of types; which files have the one
   style in the driver; how two types are told apart in one of three errors.
9. **A file took on the next job as it came.** `check.hype`, `program.hype`, `closure.hype`, `call.hype`, `locate.hype`, `package_graph.hype`,
   `pdb.hype` and `pe.hype` each hold three to five subjects. This is a cost by itself, and it hid some of the above: the state of a closure
   being checked has readers 1,200 lines apart.

The structure as a whole is sound, and this review keeps it: one owner for each table, handles in place of references, no shared
ownership, no cycle between packages, passes that are checked after each other. What follows changes parts of it.

## 1.2 Data structures

Only what is added or changed. A type with no file named goes where the comment in its block says.

### `sema`: the checker

**Two-phase borrows** (`check/fit.hype`, `check/call.hype`, `borrowck/loans.hype`). `given`, `given_to`, `offered` and `Checker.lent_as` lose their
parameter `lend` and always make `Borrow.Mutable`. What builds a call then asks:

```
/// Lends `operand`, an argument, in two phases where it is a `&mut` lent on by its bare name: an `Expr.Ref` of
/// `Borrow.Mutable` whose place has the node of the operand itself. Any other operand stays as it is.
local fn reserve(checker: &mut Checker, operand: ExprId)
```

- `&mut v` that the source writes has a place with a node of its own, so it stays `Borrow.Mutable`, as `explicit` in `err_borrows.hype` asks. A coercion is an
  `Expr.Unsize` or an `Expr.Unmark` around the loan, so it stays so too. C tells the two by the same comparison (`compiler/c/src/sema/check/call.c:52`).
- Where the compiler itself lends a place to the call that it builds, the maker writes `Borrow.TwoPhase` as today, as the loan is the operand: the receiver
  (`check/call.hype:1100`), the run of an `async` closure (`check/closure.hype:1396`), a compound assignment and an `Index` (`check/overload.hype:175, 252`) and what is lent late
  (`mir/lower/late_places.hype:242`).
- Invariant: the holder of a two-phase loan is an operand of a call. `pass_statement` (`borrowck/loans.hype`) asserts that no operand of a *statement* holds one, so a loan
  that nothing would activate stops the compiler.

**A closure's own moves** (`check/closure.hype`, then `check/captures.hype`):

```
/// A move of what the closure captures, or of a part of it, by the closure's own body.
@derive(Copy)
struct CaptureMove {
    expr: ExprId,
    /// Whether a type or an env not known yet says if it is a move at all.
    is_open: bool,
}

pub struct ClosureFrame {
    local first: usize,
    local asyncness: Asyncness,
    local env: Env,
    env_by: EnvBy,
    written: Capture,
    local captures: Vec<Captured>,
    /// The moves of its captures that its own body makes.
    moves: Vec<CaptureMove>,
}

/// `place` moved out of. The only place that makes an `Expr.Move`.
local fn push_move(checker: &mut Checker, place: ExprId, is_open: bool) -> ExprId
```

```
/// A closure whose env hangs on moves that may turn out to be copies.
pub struct OpenEnv { pub closure: usize, pub moves: Vec<ExprId> }
```

- `push_move` is the only function that makes an `Expr.Move`, so a move is recorded on the innermost closure, which owns it.
- `Question.Env(closure)` loses its run of expressions, and `env_found(frame) -> Option<Env>` its two parameters. `moves_capture` goes.

**What a binding is to its body** (`hir.hype`, `check.hype`):

```
pub enum Role {
    /// A name the source declares.
    Named,
    /// What the compiler made for an expression. No name in the source reaches it.
    Made,
    Pattern,
    Effect(def: DefId),
    Implementation(def: DefId),
}

impl Checker {
    /// The only place that adds a binding of a body.
    pub fn add_binding(self: &mut Self, token: TokenId, binding: Binding) -> BindingId
}
```

- Invariant: `bindings` and `binding_tokens` have one length and one order, as `add_binding` alone pushes both. No reader compares a token's text
  with a binding's name to learn who made it.

**The start of a body** (`check.hype`), in `BodyTables` as `pub start: BodyStart`:

```
/// How much was told and written before the body, so what is wrong with the body is told from the rest.
@derive(Copy)
pub struct BodyStart { pub error_count: usize, pub dyns_written: usize }
```

**What a comparison of two types found** (`check/fit.hype`):

```
/// What a comparison of two types found.
@derive(Copy, Eq)
local enum Unified {
    Same,
    /// Taken as one: an associated type of an argument not known yet decides.
    Open,
    Other,
}

local fn unify(checker: &mut Checker, found: TyId, expected: TyId, mode: Unify) -> Unified
local fn takes_and_returns(checker: &mut Checker, found: FnTy, expected: FnTy, mode: Unify) -> Unified
fn unify_args(checker: &mut Checker, found: ArgsId, expected: ArgsId, mode: Unify) -> Unified
fn bind_any(checker: &mut Checker, index: usize, var: TyId, ty: TyId, mode: Unify) -> Unified
```

- `Open` with "two types" can no longer be written. A caller that takes `Open` for `Same` says so by its `match`.

**Patterns** (`check/matched.hype`, `check/pattern.hype`):

```
@derive(Copy, Eq)
pub enum Matched {
    /// A pattern that matches every value of its type: a `let`'s, or a loop's under `Some`.
    Total(pat: PatId),
    /// A `match`, whose arms cover every value. Those from `looped` on may each be left with none.
    Match(expr: ExprId, looped: Option<usize>),
    /// An `is`, whose pattern leaves some value out, but for one of a loop's variant.
    Is(pat: PatId, is_of_loop: bool),
}
```

```
/// The pattern at `node` that is reported: it matches anything, and is of the error type.
fn wrong_pat(checker: &mut Checker, node: NodeId) -> PatId

/// The pattern of a call, `callee(args)`: a struct's, or a variant's with fields. What is wrong with it is reported, and its parts are not checked then.
fn call_pattern(checker: &mut Checker, callee: NodeId, args: NodeList, part: Part, node: NodeId) -> Result<PatId, Reported>

/// The row of the variant at `variant` of a value of `ty`: its parts alone where that is `Never`.
fn push_variant(checker: &mut Checker, variant: usize, fields: IdList<Pat>, ty: TyId, node: NodeId) -> PatId
```

- `push_variant` is the one builder of a `Pat.Variant`. It gives the parts alone where the type is `Never`, and asserts before it makes the row that the
  type is an enum's or the error type.

**What the arms cover** (`check/usefulness.hype`):

```
/// What the arms of a `match`, or one pattern, cover.
local struct Coverage {
    /// The arms and the sides of `|` that no value reaches, in their order.
    pub unreachable: Vec<Unreachable>,
    /// A value that none of them matches.
    pub missing: Option<Missing>,
}

/// `side`, which no value reaches past `covered`.
@derive(Copy)
local struct Unreachable { pub side: Side, pub covered: Side }

local struct Missing { pub value: String, pub grows: Option<DefId>, pub arms: Option<MissingArms> }

/// The patterns have more cases than are checked.
local struct TooComplex { }

local fn check(self: &Self, heap: Heap, arms: &[Arm], looped: Option<usize>, tys: &[TyId], wanted: Wanted) -> Result<Coverage, TooComplex>
```

- A failure is no finding, `missing` comes once, and an order is stated for `unreachable` alone.

**Small closed sets** (`check/statement.hype`, `check/format.hype`, `check/literal.hype`):

```
/// What a jump leaves.
@derive(Copy, Eq)
local enum Leaves { Loop, Function }

local fn jump_from_defer(checker: &mut Checker, leaves: Leaves, token: TokenId) -> bool
```

```
@derive(Copy, Eq)
struct Format { width: Option<Width>, style: Style }

@derive(Copy, Eq)
enum Style {
    Plain,
    /// The digits after a float's point.
    Fixed(digits: u16),
    /// An integer in base 16.
    Hex,
}
```

```
/// `count` as a `usize`, a constant written at `node`.
local fn usize_constant(checker: &mut Checker, count: usize, node: NodeId) -> ExprId
```

**In a turn of a `comptime for`** (`resolve/scope.hype`): `pub fn is_in_turn(self: &Self) -> bool` of `Scope`. The scope knows it, as a turn declares its name
there, and a closure and a `comptime` value keep it. `LoopFrame.Unrolled` serves `break` and `continue` alone.

### `sema`: names, types and the tables of the program

**The sources of a `fn` type** (`program/ty.hype`, `program/types.hype`, `resolve.hype`, `types/regions.hype`):

```
/// What the result of a `fn` depends on.
@derive(Copy, Eq, Hash)
pub enum FnSources {
    /// Each parameter, as the rule or `from` has it.
    Settled(Id<[ResultSource]>),
    /// As the rule of `DESIGN.md` has it for these parameters, which is not known before
    /// every struct and enum is read.
    ByRule,
    /// What `from` names, which is not held to the types yet.
    Named(Id<[ResultSource]>),
}
```

- `FnHead.result_from: FnSources` takes the place of the `Id`. `TyFacts.has_open_sources: bool` is joined as `names_value` is.
- `Declarations.fn_types: Vec<FnTypeWritten>`, with `pub struct FnTypeWritten { pub ty: TyId, pub params: NodeList, pub returned: Returned, pub file: FileId }`.
- `pub fn settle_fn_sources(program: &mut Program)` runs once, after `find_adt_regions`. It replaces every type with `has_open_sources` in the fields,
  the headers, the predicates, the associated values, what was stated and written of traits, the names for types and the defaults of parameters. Then it makes the `ImplIndex` again from
  its rows by `ImplIndex.of`, and gives it to `Solver.set_impls`, which forgets what was found by the old types.
- `coherence` keeps where an impl may stand, and the index. Whether two overlap is asked after `settle_fn_sources`, by `pub fn refuse_overlaps(resolver: &mut Resolver)`, which has the loop over `first_overlapped` and
  `converted_iterators`. Before it, `fn(&Str) -> &Str` and the same type with its `from` written are two types, and two impls for them would not be told of.
- Invariant: past `structs()` every `FnSources` is `Settled`. An assertion at the end of `settle_fn_sources` holds it.

**What is found of all structs together** (`program/adts.hype`):

```
/// What the fields of all the structs and enums together tell of each, found by
/// `resolve.adts.structs` once every one's are read.
pub struct AdtFacts {
    pub must_close: Map<DefId, MustClose>,
    pub regions: Map<DefId, AdtRegion>,
    pub in_doubt: BitSet<Def>,
}

pub struct Adts {
    pub fields: Vec<Field>,
    pub variants: Vec<Variant>,
    pub field_indices: Map<MemberKey, usize>,
    pub variant_indices: Map<MemberKey, usize>,
    pub non_exhaustive: Set<DefId>,
    pub derived: Set<DefId>,
    pub shapes: Map<TyId, Shape>,
    /// Those marked `@must_close`, noted as each is read. `find_must_close` starts from them.
    pub marked_must_close: Set<DefId>,
    /// `None` until `structs` finds them.
    facts: Option<AdtFacts>,
    /// `None` until `trait_impls` finds them, as they take every impl of `Destroy`.
    destroys: Option<Map<DefId, Destroys>>,
}

impl Adts {
    /// Panics where they are not found yet: what asks is read too early.
    pub fn facts(self: &Self) -> &AdtFacts
    /// Starts to find them, for `def_count` definitions.
    pub fn start_facts(self: &mut Self, heap: Heap, def_count: usize) -> &mut AdtFacts
    /// Panics where they are not found yet.
    pub fn destroys(self: &Self) -> &Map<DefId, Destroys>
    pub fn start_destroys(self: &mut Self, heap: Heap) -> &mut Map<DefId, Destroys>
}
```

- Invariant: nobody reads a fact before the pass that finds it starts. `facts()` and `destroys()` are the only ways to them and panic by name. They are two, as they are found by two passes: with `destroys` among the facts,
  a reader between the passes would get "none" once more. `trait_impls` starts `destroys` before the first `destroy_impl`.

**What is read as it is first named** (`program/running_type.hype`, new):

```
/// What a type is written for that is read when it is first named.
@derive(Copy, Eq)
pub enum LazyTy {
    /// What a `comptime` binding names.
    Name(def: DefId),
    /// The default of a parameter, by its place in `Defs.generic_params`.
    Default(param: usize),
    /// What an impl gives for an associated type.
    Assoc(def: DefId),
}

@derive(Copy)
pub struct RunningTy {
    pub of: LazyTy,
    /// Where it is declared, by which the first of a circle is chosen.
    pub at: Location,
    /// How many values were being computed as it was begun.
    pub depth: usize,
}

/// The first by its place of those from `of` to the last begun, all of which need each other.
pub fn first_of_circle(running: &[RunningTy], of: LazyTy) -> RunningTy
```

- `Defs.types_running: Vec<RunningTy>` is the one stack. It takes the place of `Defs.type_names_running` and of the two `Running` marks that told a circle by
  where it was entered.

**Associated types and bounds** (`types/`, `program/solver.hype`, `program/goal.hype`):

```
// program/goal.hype
/// What is known of the bounds where a type is put together.
@derive(Copy, Eq, Hash)
pub enum Bounds {
    /// They are not read yet, or are those of another place: an associated type that a bound would settle stays itself.
    Open,
    /// These, and no other: an associated type that they do not give is an error, which who asks for the trait is told of.
    InForce(Run),
}
// types/subst.hype
pub fn subst(program: &mut Program, ty: TyId, args: ArgsId, bounds: Bounds) -> TyId
pub fn subst_args(program: &mut Program, inner: ArgsId, args: ArgsId, bounds: Bounds) -> ArgsId
// types/closure.hype
pub fn subst_tys(program: &mut Program, tys: TysId, args: ArgsId, bounds: Bounds) -> TysId
pub fn subst_fn(program: &mut Program, fn_ty: FnTy, args: ArgsId, bounds: Bounds) -> FnTy
// types/stated.hype
pub fn asked_by(program: &mut Program, bound: Bound, args: ArgsId, bounds: Bounds) -> Asked
// types/normalize.hype
pub fn normalize(program: &mut Program, assoc: AssocTy, bounds: Bounds) -> TyId
```

```
// program/solver.hype
pub struct Solver {
    impls: ImplIndex,
    solutions: Map<Goal, Result<Source, Unmet>>,
    /// What each associated type was found to be, of those that hold nothing being inferred.
    assocs: Map<AssocGoal, TyId>,
    pub walk: AssocWalk,
}

// program/goal.hype
@derive(Copy, Eq, Hash)
pub struct AssocGoal { pub assoc: AssocTy, pub bounds: Bounds }
```

- Invariant: whoever puts arguments into a type says what is known of the bounds, as the parameter is required. `normalize_in`, `subst_in` and `subst_args_in` go.
- `NO_BOUNDS` alone cannot stand for "not known": with no bounds in force the `I.Item` of a parameter is an error (`types/normalize.hype:53`), and a closure of a generic function captures such types.

| Who | Says |
| --- | --- |
| `solve_impl`, `solve_thread`, `holds_asked` and what else a search asks (`types/solve.hype:189, 270, 329, 574, 601`) | `InForce(search.env)` |
| The checker: `check/call.hype:113, 229`, `check/comptime_value.hype:486`, `check/overload.hype:345`, `check/traits.hype:305, 578` | `InForce(checker.names.scope.env)` |
| A body made for its arguments: `mir.hype:625-720`, `drive/`, `check/impl_constant.hype:70` | `InForce(NO_BOUNDS)` |
| `fill_closure`, `named_type`, `named_values`, `Resolver.in_instance`, defaults and what reads headers and bounds (`resolve/`), `types/stated.hype`, `borrowck/same_regions.hype` | `Open`, as `None` is today |
| What gives its bounds already: `resolve/traits/conformance.hype:394, 403, 436`, `fill` (`types/subst.hype:295`) | `InForce` of the same |

- Invariant: each associated type is worked out once for the bounds it is asked under. What is `.Pending` leaves no entry, and `Solver.set_impls` clears both tables.
- `AssocWalk` stays, with its depth: impls that state ever larger types never come to one twice, so no mark of what is under way would end them. A walk that is `is_endless` keeps no entry, and its outermost associated type stays itself, as today.

**Unification** (`types/unify.hype`):

```
// types/unify.hype
struct Holes {
    a: Vec<Option<Sided>>,
    b: Vec<Option<Sided>>,
    /// The parameters that the walk of `holds_hole` under way has been through.
    seen_a: BitSet<Hole>,
    seen_b: BitSet<Hole>,
    /// The pairs of types, each with its side, that were found to unify.
    unified: Set<SidedPair>,
}

/// A parameter of a header, by its place.
struct Hole { }

@derive(Copy, Eq, Hash)
struct SidedPair { x: Sided, y: Sided }
```

- `Side` and `Sided` derive `Hash` as well.

- `holds_hole` leaves a parameter that it has seen, and `unify` a pair that it has unified, so both are quadratic in the headers at worst.

**The size of what a closure captured** (`program/closures.hype`):

```
// program/closures.hype
struct Captures { tuple: TyId, node_count: u32 }

/// Keeps what a closure captured, or says that it holds more than `NODES_MAX` types.
pub fn insert(self: &mut Self, types: &Types, closure: DefId, tuple: TyId, effects: Vec<ClosureEffect>)
    -> Result<(), TooLarge>
```

- Invariant: what a closure captured, in the parameters of its body, holds no more than `NODES_MAX` types, those that its captured closures hold among them.

**Which parameters a type names, and which it holds** (`types/regions.hype`, `types/held_params.hype`):

```
// types/regions.hype
/// The generic parameters that a value of the type may hold a value of: not what a `fn` takes.
pub fn params_held(program: &Program, ty: TyId, out: &mut Vec<usize>)
// types/held_params.hype
/// The generic parameters that the type names, anywhere in it.
fn params_named(program: &Program, ty: TyId, out: &mut Vec<usize>)
```

**A chain of values being computed** (`program/comptimes.hype`):

```
@derive(Copy)
pub struct Waited { pub of: ComptimeOf, pub def: DefId, pub at: Location }

pub fn depth_of(self: &Self, of: ComptimeOf) -> usize
pub fn enter(self: &mut Self, waited: Waited, height: usize)
```

**What is known of a package's bodies** (`program/package.hype`):

```
/// What is known of the bodies of a package.
@derive(Copy, Eq)
pub enum BodiesKnown {
    /// Nothing yet: they are to be checked, or something in them is wrong.
    Unknown,
    /// This check found nothing wrong.
    Passed,
    /// An earlier check of the same files found nothing wrong.
    Proven(Proven),
}

@derive(Copy, Eq)
pub struct Proven {
    /// An executable is asked of it, so what it starts at is made.
    pub is_started: bool,
    /// An editor asks for its bodies, so they are checked all the same.
    pub is_checked_too: bool,
}
```

- `Package.bodies: BodiesKnown` takes the place of four sets on `Program`, of whose sixteen combinations six had a meaning.

**Frames** (`program/frames.hype`), all of whose fields become private:

```
impl Frames {
    /// The instances of `made` that were made since this was last asked, which are asked for once.
    pub fn take_made(self: &mut Self, made_count: usize) -> Run
    /// The next type laid out that is not settled, of the `laid_count` there are.
    pub fn next_laid(self: &mut Self, laid_count: usize) -> Option<usize>
    pub fn skip_laid(self: &mut Self, laid_count: usize)
    pub fn fail_of(self: &mut Self, instance: InstanceId)
    pub fn has_failed(self: &Self, instance: InstanceId) -> bool
    pub fn leave_out(self: &mut Self, package: PackageId)
    pub fn is_left_out(self: &Self, package: PackageId) -> bool
    /// Whether `ty` was not settled before, and is now.
    pub fn settle(self: &mut Self, ty: TyId) -> bool
    pub fn note_too_large(self: &mut Self, ty: TyId, was: Filled)
}
```

**The names of a type** (`program/members.hype`): `own: Map<OwnedName, DefId>` takes the place of two maps, with

```
/// Adds what a type's block declares. Gives the one of the same name that is there, which stays.
pub fn declare(self: &mut Self, name: OwnedName, def: DefId) -> Option<DefId>
pub fn of_type(self: &Self, owner: Owner, name: Symbol) -> Option<DefId>
pub fn own(self: &Self) -> &Map<OwnedName, DefId>
```

**Errors** (`program/error/ty_pair.hype`, new; `program/told.hype`; `program/error/check_error.hype`):

```
/// Two types that differ, as an error names both.
pub struct TyPair { pub first: String, pub second: String, pub apart: Apart }

/// What tells the two texts apart.
@derive(Copy, Eq)
pub enum Apart {
    /// The texts themselves.
    Text,
    /// A part too deep to be written: the first in which the types differ.
    Part(first: TyId, second: TyId),
    /// Nothing that is written: whose the regions of a `fn` are.
    Regions,
}

pub fn ty_pair(program: &Program, first: TyId, second: TyId) -> TyPair
fn first_apart(program: &Program, first: TyId, second: TyId) -> Option<(first: TyId, second: TyId)>
```

- `ty_pair` writes both types by name, then by path, both bounded by `SAID_MAX`, and else goes down to the first part that differs, which takes at most
  `DEPTH_MAX` steps. The writer of a path is private to it, so no error writes a pair by another way.

```
pub fn keep_chain(self: &mut Self, steps: &[Step]) -> Run
pub fn chain(self: &Self, chain: Run) -> &[Step]
pub fn keep_ring(self: &mut Self, steps: &[RingStep]) -> Run
pub fn ring(self: &Self, ring: Run) -> &[RingStep]
```

```
/// The two types that `?` takes apart.
@derive(Copy, Eq)
pub enum FallibleKind { Option, Result }

TryReturn(of: FallibleKind, at: Location),
/// `found` is what the value is, where it is the one of the two that `form` does not take.
NotFallible(form: FallibleForm, found: Option<FallibleKind>, ty: TyId, at: Location),
```

- `Unmet` has `chain: Run` in place of two numbers. The two tables of `Told` are private, so a `Run` is made by who pushes.
- `Tail.OfResult` (`program/names.hype`) is asked by a `dyn` with marks too, which then takes parentheses: `fn() -> &(dyn Shape + Send)`. This goes by the decision on the marks after a result in [1.6](#16-decisions).

### `sema`: MIR and the interpreter

**The end of a value** (`mir/destroy.hype`, in the type that writes glue):

```
/// The most steps that the end of a part is written out in: past them it is a call of its type's `drop_in_place`.
comptime INLINE_STEPS_MAX: usize = 16

/// How many destructors, tables and loops the end of a `ty` is written as, INLINE_STEPS_MAX + 1 where they are more.
fn step_count(self: &mut Self, ty: TyId) -> usize

/// The end of what `place` holds by its type's own function.
fn called(self: &mut Self, place: Place, ty: TyId, next: BlockId, node: NodeId) -> BlockId
```

- `called` writes `to = &mut place`, `pointer = Rvalue.Pointer(to)` and a call of `Callee.Item(def: drop_in_place, args: [ty])` with it, as the end of a destructor is written now. The walk to what is reached finds it as any call, and `of_drop`
  has its body. `end` writes the value that it is asked for out, and asks `step_count` of its parts alone, so no function ends by a call of itself. With a `core` that declares no `drop_in_place`, all is written out.
- `step_counts: Map<TyId, usize>` lives with the program's other facts of types. Invariant: what one drop writes is at most `INLINE_STEPS_MAX` steps for each part of its
  type, and the body of a type's `drop_in_place` is written once.

**Walks as values** (`mir.hype`, `mir/move_paths.hype`, `mir/dataflow.hype`):

```
/// Each block a block's end may go on to: its cases, then the other way on.
export struct Successors { cases: &[Case], next: usize, last: Option<BlockId> }

impl Iterator for Successors { type Item = BlockId  fn next(self: &mut Self) -> Option<BlockId> }

impl Terminator {
    /// `cases` are the lists of the body it is of.
    export fn successors(self: Self, cases: &Slices<Case>) -> Successors from cases
}

/// What a point does, in order, to `effects`, which it clears first.
local fn effects(mir: &Mir, at: Point, effects: &mut Vec<Effect>)

/// What holds at the points of a body, in turn.
local struct Walk { flow: &Dataflow, mir: &Mir, state: State, effects: Vec<Effect>, at: Point, nth: usize }

impl Walk {
    /// The next effect, with what holds before it in `self.state`.
    fn step(self: &mut Self) -> Option<Seen>
}

@derive(Copy)
struct Seen { at: Point, nth: usize, effect_def: Effect }
```

```
impl Terminator {
    /// This end with each block by its number in `numbers`. Its cases are read of `from` and put in `to`.
    local fn renumbered(self: Self, numbers: &[BlockId], from: &Slices<Case>, to: &mut Slices<Case>, list: &mut Vec<Case>) -> Terminator
}
```

**The interpreter's memory** (`machine/allocation.hype`, `machine/memory.hype`):

```
// machine/allocation.hype
/// What a byte is.
@derive(Copy, Eq)
local enum Mark {
    Unset,
    Number,
    /// The byte `nth` of a pointer.
    OfPointer(nth: u3),
}

/// Bytes, and what each is.
local struct Buffer { local bytes: Vec<u8>, local marks: Vec<Mark> }

local struct Slot {
    local start: usize,
    local size: u64,
    local align: u64,
    local life: u64,
    /// What a pointer to it is written by, from the first that is written until its life ends.
    local identity: Option<u32>,
}

impl Buffer {
    local fn put(self: &mut Self, run: Run, bits: u64, mark: Mark)
    /// Writes the word of a pointer.
    local fn put_pointer(self: &mut Self, run: Run, word: u64)
    local fn copy_within(self: &mut Self, source: Run, dest: usize)
    local fn copy_from(self: &mut Self, bytes: &[u8], marks: Option<&[Mark]>, dest: Run)
}

// machine/pointer.hype, in `Base`
    /// What a pointer read after its life ended points into. `Pointer.life` is its identity then.
    Ended,

// machine/memory.hype, in `Memory`; `carried` goes
    /// What each identity in use names: a slot in its life, or data of the program.
    named: Map<u32, Base>,
    /// The identities of the data that a pointer was written to.
    of_data: Map<LinkTarget, u32>,
    /// The identities that were given.
    identity_count: u32,

impl Memory {
    /// The word a pointer is written as: its identity above, its offset below. The first of a slot's life gives the slot one.
    fn word_of(self: &mut Self, pointer: Pointer) -> Result<u64, Full>
    /// What a word that is a pointer's points to.
    fn pointer_of(self: &Self, word: u64) -> Pointer
    /// Ends the life that a slot is in, and with it the identity.
    fn end_life(self: &mut Self, base: Base)
    /// Puts the `size` bytes at `at` after those of `out`, at the cost of writing them.
    local fn append_to(self: &mut Self, at: Pointer, size: u64, out: &mut Vec<u8>) -> Result<(), Undefined>
}
```

- Invariant: what a byte is stands beside it and nowhere else, so a copy carries it and an overwrite ends it. A read of a number asks for `Number` of each byte, a read
  of a pointer for `OfPointer(0)` to `OfPointer(7)` in turn, else for eight `Number`s.
- Invariant: `named` has one entry for each slot in use that a pointer was written to, and one for each datum, so it is bounded by those. `end_life` is the one function that
  ends a life. An offset is under 4 GiB, as no block, slot or datum is larger, and as every pointer lies in what it names once `.Ref` is checked, by batch 3. `word_of` asserts it, and gives
  `Full` for the 2³²nd identity, which ends the run as a full heap does.
- A `Mark` is one byte, by the spare values of a `u3`. A test holds `size_of<Mark>() == 1`.
- `Written`, `pointers`, `pointers_in`, `replace_pointers`, `forget`, `each_pointer` and `LIST_KEPT_BYTES` go.

**Where a run goes** (`machine.hype`):

```
/// Where a run goes after the end of a block.
@derive(Copy)
enum Next { Block(target: BlockId), Frame, Ended(outcome: Outcome) }

impl Machine {
    /// Runs the end of a block.
    fn finish(self: &mut Self, frame: Frame, body: Body, id: BlockId) -> Result<Next, Undefined>
    fn call_function(self: &mut Self, frame: Frame, body: Body, callee: InstanceId, args: &[Operand], through: bool) -> Result<Next, Undefined>
    fn call_intrinsic(self: &mut Self, body: Body, intrinsic: Intrinsic, args: &[Operand], dest: Place) -> Result<Option<ExternCall>, Undefined>
    fn give_back(self: &mut Self, body: Body) -> Result<Next, Undefined>
}
```

- `Outcome.Undefined` is made once, where `run_frame` turns the `Err` of `finish` into it.

**A scalar read from memory** (`value/scalar.hype`): `pub fn read(self: Self, raw: u64) -> Option<u64>` of `Scalar` gives the bits as a register holds them, or `None` where they
are no value of it. `Machine.scalar`, `Machine.result` and `Kept.reach` all ask it. `value.hype` gets `pub fn float_of(ty: FloatType, bits: u64) -> f64`.

**The rooms of a frame** (`drive/frame.hype`, `drive/placing.hype`):

```
impl Placing {
    local fn new(heap: Heap, held: &Held, apart: &Vec<BitSet<Local>>, stays: &BitSet<Local>, result: Slot, result_size: u64) -> Placing from (held, apart, stays)
    local fn give(self: &mut Self, local: LocalId, start: u64, size: u64)
    local fn place(self: &mut Self, room: Room) -> Option<u64>
}
```

```
/// The locals of a frame that are kept, and how.
struct KeptLocals { rooms: Vec<Room>, spots: Vec<Option<Spot>>, stays: BitSet<Local>, has_room: BitSet<Local> }
/// The waits of a frame, by offsets from their own starts.
struct WaitRooms { rooms: Vec<Room>, waits: Vec<Wait>, saved: Vec<LocalId>, lent: Vec<LentCopy> }
```

- Invariant: `taken` is sorted by `start`, so one pass places a room.

### `ir` and `codegen`

**Widths of what a processor turns** (`ir/inst.hype`):

```
/// What a processor turns in a register.
@derive(Copy, Eq)
export enum TurnWidth { W32, W64 }

impl TurnWidth {
    /// That of a type without a sign, or `None` where no register turns it.
    pub fn of(ty: IntType) -> Option<Self>
    export fn bits(self: Self) -> u64
}

/// How many bytes are put in the other order.
@derive(Copy, Eq)
export enum SwapWidth { B2, B4, B8 }

// In `Op`:
RotateLeft(width: TurnWidth, value: ValueId, by: u32),
SwapBytes(width: SwapWidth, value: ValueId),
```

- `TurnWidth.of` is the only way in, so a rotation of a `u48` is refused where rotations are found, and no machine can be handed one. Both machines match on
  two cases, and AArch64's `Inst.RotateRight` takes a `Width` in place of `is_wide: bool`.
- `SwapBytes` states that the word has zeros above the bytes it swaps, which both machines may lean on.

**What `verify` holds** (`ir/verify.hype`, `ir/signature.hype`):

```
// verify.hype, in `export enum Fault`
    /// An operator or a number that an instruction holds is none that it takes.
    WrongNumber(value: ValueId),
    /// The call that code stands in the place of is not before it.
    WrongOrigin(origin: Id<Origin>),
    /// Whether the function is given where its result goes is not what its signature says.
    WrongResultPlace,

// verify.hype
/// Whether the operator and the numbers of an instruction are among those it takes.
fn is_stated(inst: Inst) -> bool

// signature.hype, in `struct Shape`
    /// Whether what it takes first is where its result goes, which nothing else reaches then.
    has_result: bool,
```

- `verify` is the owner of every rule that a pass takes for true: the operands an operator takes, small numbers (`Scaled.by`, `Concat.by`, `RotateLeft.by`), an origin
  that stands before those put in its place, and `has_result`, which `Shape.of_types` finds and `check_signatures` compares.

**The hidden tag** (`ir/build.hype`):

```
// build.hype
/// What the switch at a block's end tests.
@derive(Copy)
enum Switched { Number(value: ValueId), Variant(read: HiddenRead) }

impl Building {
    /// Takes the hidden tag last read, so that nothing is left at the end of a block.
    fn switched(self: &mut Self, value: Operand) -> Switched
}
```

- Invariant: `Building.hidden` is `None` between blocks and before each `Discriminant` of a hidden tag. Both are asserted. `hidden_read` goes.

**The steps of a build** (`ir/program.hype`):

```
// program.hype
/// What each of `WORKERS_MAX` threads makes functions with.
fn workers(steps: Steps) -> Vec<Worker>

impl Inlining {
    /// Each function as it is with its calls in it, by its place.
    fn into_functions(self: Self) -> (functions: Vec<Function>, places: Map<InstanceId, usize>)
}

/// Does what comes last to each function that `entry` still reaches, by several threads.
fn finish_reached{Threads}(
    steps: Steps,
    workers: &mut [Worker],
    entry: InstanceId,
    functions: Vec<Function>,
    places: &Map<InstanceId, usize>,
) -> Functions
```

```
/// Whether a function or a variable of a library is named.
fn loads_library(program: &Program, functions: &[Function]) -> bool

/// Refuses two functions of one name of two libraries, and two libraries by one name. Of all that is reached.
fn check_imports(steps: Steps, functions: &[Function]) -> Result<(), Unbuilt>
```

- `check_imports` runs once, after the functions of threads are in.

**Walks as iterators** (`ir/program.hype`, `ir/pieces.hype`):

```
// program.hype
/// The functions that an instruction names, in turn.
struct NamedFunctions { one: Option<InstanceId>, slots: &[InstanceId] }
impl Iterator for NamedFunctions { type Item = InstanceId }
fn named_functions(program: &Program, op: Op) -> NamedFunctions

// pieces.hype
/// The bytes of each piece of a slot that is memory still, in turn.
pub struct Left { pieces: &Pieces, next: Option<Id<Piece>> }
impl Iterator for Left { type Item = Bytes }
impl Pieces { pub fn left(self: &Self, slot: Id<Slot>) -> Left }
```

**What a block says of marks and of values** (`ir/function.hype`, `impl Function`):

```
/// Has the end of a block say that what the marks of others tell of is nowhere: none of them is on a way from it any more.
pub fn forget_after(self: &mut Self, block: BlockId, others: &[BlockId])

/// Has the first instruction of a block say it. What the block says there already is not said again.
pub fn forget(self: &mut Self, block: BlockId, other: BlockId)
```

```
/// Has a block read what `now` gives for each value that it reads. Its marks stay as they are.
pub fn replace_in(self: &mut Self, id: BlockId, now: &mut fn(ValueId) -> ValueId)

/// Whether a run of instructions writes no code.
pub fn is_silent(self: &Self, insts: Run) -> bool

/// What a jump gives the block that `way` leads to.
pub fn args_from(self: &Self, way: BlockId) -> Run
```

- Invariant: `forget` is idempotent, and a block says of a local at most once that it is gone. The marks that a chain of tests makes are linear in the chain.
- `is_silent` lets a `Holds` pass, which the threader may lose. `Searcher.is_empty` does not, as a join would make one up: it asks `op.is_remade() || op is .Fresh(..)`.

**Members of a root** (`ir/build/within.hype`):

```
// build/within.hype, in `Within`
    /// The last of those made in each root, itself among them, in lists by the one before.
    made_last: Vec<usize>,
    made_before: Vec<Option<usize>>,
```

- Each root has a list of its members, so `may_lie` walks two lists, and `settle` appends one to the other.

**The frame and the moves** (`codegen/frame.hype`, `codegen/moves.hype`):

```
// frame.hype
pub fn lay_out(self: &mut Self, function: &Function, selected: &Selected, plan: &Plan) -> bool
fn gather(self: &mut Self, function: &Function, selected: &Selected, plan: &Plan)
/// Counts the slot that a load folded into an instruction, or into a block's end, names.
fn count_loaded(self: &mut Self, function: &Function, selected: &Selected, needs: Needs)
```

```
// moves.hype
pub struct Moves {
    list: Vec<Move>,
    passed: Vec<Pass>,
    /// How many moves left read each place, by its index: a register's own, or past those the value's.
    /// All are 0 between two calls of `write`, which clears what it counted.
    readers: Vec<u32>,
    /// The move that goes to each place, by the same index. `None` between two calls.
    into: Vec<Option<u32>>,
    /// Those whose place nothing left reads.
    ready: Vec<u32>,
}
fn index_of(to: To) -> usize      // reg.index(), or REGS_MAX + value.index()
```

- The layout of a frame goes by the selection, as `emit`, `lives`, `allocate` and `check_plan` do.
- `Moves` counts readers, so each move is looked at a fixed number of times. Between two calls every counter is 0 and `into` is `None`.

**What a block's end reads** (`codegen/select.hype`):

```
// select.hype
/// The values of its own that a block's end reads: a load that it does itself is read as its address.
pub fn of_end(self: &Self, function: &Function, block: BlockId) -> Operands
fn own(self: &Self, operands: Operands, needs: Needs) -> Operands   // private from now on
```

**The debugger's places** (`codegen/locate/`):

```
// locate/cells.hype
/// The parts of the variables that are told of apart.
local struct Cells {
    local list: Table<Cell>,
    of_variable: Vec<Run>,
    of_mark: Vec<Option<Id<Cell>>>,
    marks: Groups<MarkAt>,
    bytes: Vec<Bytes>,
}

impl Cells {
    pub fn find(self: &mut Self, known: &Known)
    pub fn marks(self: &Self, variable: Id<Variable>) -> &[MarkAt]
    pub fn of(self: &Self, variable: Id<Variable>) -> Run
}

// locate/arrivals.hype
/// What each cell is as each block starts, where that is news.
local struct Arrivals {
    dominators: Dominators,
    at_start: Vec<Option<State>>,
    at_end: Vec<Option<State>>,
    list: Vec<Arrival>,
    by_block: Groups<Arrival>,
}

impl Arrivals {
    pub fn find(self: &mut Self, known: &Known, cells: &Cells)
    pub fn into(self: &Self, block: BlockId) -> &[Arrival]
}

// locate/walk.hype
/// What a walk over one function's code keeps.
local struct Walk

/// One function being walked.
struct Walking {
    known: &Known,
    cells: &Cells,
    arrivals: &Arrivals,
    by_scope: &Groups<Id<Variable>>,
    by: &mut Walk,
}
```

- `Walk` has the fields `states`, `open`, `first_of`, `before`, `after`, `regs`, `reg_of`, `ways`, `stale`, `moved`, `opening`, `found` and `aside` of today's `Locator`, with
  their types. A pass writes its own part alone, and `known` is no parameter of 24 signatures.
- Scopes, cells and marks are `Id<CodeScope>` and `Id<Cell>`, over a `Table` each. `symbols.in_object` is the one place that turns a function's scope into the object's.

**The next label** (`codegen/machine.hype`): `@derive(Copy, Eq) pub enum Next { Yes, No }`, the last parameter of `branch_by` in place of a `bool`.

**Helpers of both machines**: `export fn is_signed(self: Self) -> bool` of `IntType` (`syntax/number_type.hype`), and `Need.of_base` (`codegen/needs.hype`):

```
/// How a value of an address or a copy is read: a slot's address is the frame's.
pub fn of_base(function: &Function, value: ValueId) -> Self
```

### `link`

**A function of an object** (`link/parts.hype`):

```
@derive(Copy, Eq)
export struct Function {
    pub code: Run,
    pub name: Run,
    pub rows: Run,
    pub scopes: Run,
    pub variables: Run,
    pub caller: Caller,
    pub saved: Run,
    pub returns: Run,
}
```

- Invariant: a function has a first row, at the start of its code. `Object.add_function` asserts it as it sets `rows`.

**A Mach-O file's layout** (`link/macho.hype`), as ELF and PE have one:

```
struct Layout {
    text: Part,
    read_only: Part,
    text_segment_size: usize,
    data_const: Part,
    slots: Part,
    addresses: Part,
    data: Part,
    fixups: Part,
    symbols: Part,
    indirect: Part,
    names: Part,
    signature: Part,
    /// Where the eight bytes of each import are in memory.
    slot_addrs: Vec<usize>,
    /// The places of `__DATA_CONST` that the loader fills.
    filled: Vec<usize>,
    /// The tables whose sizes say where what follows them is.
    fixups_file: File,
    symbols_files: Symbols,
}

impl Layout {
    fn new(heap: Heap, object: &Object, libraries: &Libraries, data: &DataLayout, macos: Option<u16>) -> Result<Self, LinkError>
    fn addrs(self: &Self) -> Addresses
}
```

- `pub fn entry(self: &Self) -> usize` of `Object` is where all three formats learn the entry.

**What a PDB may be** (`link/pdb.hype`):

```
/// The most bytes that the streams have together, but for the module's symbols.
fn size_max(object: &Object) -> usize
```

- `write` refuses `1 << 31` or more before the work, and asserts after it that the streams are no longer than was said.

**Scopes** (`link/scopes.hype`):

```
@derive(Copy, Eq)
pub enum Step { Open(scope: Id<Scope>), Close(scope: Id<Scope>) }

impl ScopeTree {
    /// Whether a scope with code is inside this one.
    pub fn has_inside(self: &Self, function: &Function, scope: Id<Scope>) -> bool
}
```

**ELF's tables** (`link/elf/dynamic.hype`): `Dynamic.new(heap: Heap, object: &Object, target: Target) -> Self` makes the contents, and
`fn tables(self: &Self, offset: usize) -> Tables` says where they are, so `Layout.new` makes them once.

**An attribute of XML** (`link/pdb/rules.hype`): `fn put_attribute(text: &Str, out: &mut String)` escapes `&`, `<`, `>` and `"`.

### `syntax`, `source`, `collections`

**The end of a token** (`syntax/lexer.hype`):

```
/// Where `token` of `text` ends, the token after it starting at `next`: it is lexed again.
pub fn token_end(text: &Str, token: Token, next: usize) -> usize
```

- Invariant: no token ends after the next one starts. The arm for `Invalid` lexes over the text up to `next`.

**A list that was read** (`syntax/parser.hype`):

```
// syntax/src/parser.hype
/// The nodes of a list, and how many items were written in it, those that cannot be read too.
pub struct Listed { pub nodes: NodeList, pub written_count: usize }

pub fn list_finish(self: &mut Self, mark: usize) -> Listed
pub fn comma_listed(self: &mut Self, close: TokenKind, item: &fn(&mut Parser) -> NodeId) -> Listed
pub fn brace_listed(self: &mut Self, item: &fn(&mut Parser) -> NodeId) -> Listed
```

- Invariant: the errors of a text are the same whether what cannot be read is kept or left out. Who judges how many items were *written* reads `written_count`.

**Brackets in a substitution** (`syntax/lexer.hype`): the state of a substitution has the kinds of the brackets that are open, as

```
// syntax/src/lexer.hype
@derive(Copy)
struct Subst {
    of: Quoted,
    open: usize,
    /// The `{` that no `}` closed yet. A `}` with none closes the substitution.
    brace_count: usize,
    /// The `(` and `[` that are open. A `:` with no bracket open starts the format.
    group_count: usize,
}
```

**Columns in one pass** (`source/source_file.hype`):

```
// source/src/source_file.hype
/// Counts lines and columns of offsets that come in order, each from the one before it.
export struct LineCols { file: &SourceFile, offset: usize, at: LineCol }

impl LineCols {
    export fn new(file: &SourceFile) -> LineCols
    /// The line and column of `offset`. One before the last counts from its line's start.
    export fn at(self: &mut Self, offset: usize) -> LineCol
}
```

**Groups** (`collections/groups.hype`):

```
/// Takes `items` in place of those it has, for the keys below `count`.
export fn fill(self: &mut Self, count: usize, items: &[(key: usize, item: T)])
```

- The two passes read one slice, so they cannot differ. `blank` and the closure go.

### `packages` and `manifest`

**From a folder to a folder** (`packages/folder.hype`, `packages/package_graph.hype`):

```
impl Folder {
    /// The folder that `path`, written in a file of this one, leads to. A `..` after a name is the folder above what that
    /// name leads to, on every system. It is shown by the shortest of its paths that leads there.
    pub fn reach{Fs}(self: &Self, heap: Heap, path: &Str, reader: Reader) -> Result<Folder, LoadError>

    /// The folder `up_count` above this one, whose real path is known.
    pub fn above{Fs}(self: &Self, heap: Heap, real: &Str, up_count: usize, reader: Reader) -> Folder
}
```

```
/// The node of the package that `path`, written in a file of `from`, leads to: one with an error where nothing is there.
pub fn reach_from{Fs}(self: &mut Self, from: Stated, path: &Str) -> usize
/// The folder that the path of a dependency of `node` starts from.
pub fn base_of(self: &Self, node: usize, dependency: &Dependency) -> Stated
```

- `enum Stated { Package(node: usize), Workspace(place: usize) }` is today's `Stating`, moved to `package_graph.hype`: a file of the graph.
- Invariant: what is opened is reached from a real path, and what is shown can be opened. `Folder` is made by `asked`, `reach`, `above`, `of_real` and `nowhere`, and none of them
  takes a joined text.

**The choice of releases** (`manifest/choice.hype`):

```
export struct Choice {
    heap: Heap,
    fixed: Map<String, Fixed>,
    nodes: Vec<Node>,
    /// How many of `nodes` were given.
    read_count: usize,
    places: Map<Origin, usize>,
    names: Map<String, Vec<usize>>,
    histories: Map<History, bool>,
}

/// A package to read, which the manifest `by` asks for.
@derive(Copy)
export struct Wanted { export origin: &Origin, export by: &Str }

/// Whether the package `later` has the commit of `earlier` in its history, each by its place in the choice.
@derive(Copy, Eq, Hash)
export struct History { later: usize, earlier: usize }

export enum Step { History(history: History), Settled(settled: Settled) }

impl Choice {
    export fn wanted(self: &Self) -> Option<Wanted>
    /// What the package that `wanted` gave states.
    export fn give(self: &mut Self, fetched: &Fetched) -> Result<(), Conflict>
    /// After every package was given.
    export fn settle(self: &Self) -> Result<Step, Conflict>
    export fn asks_for(self: &Self, history: History) -> (later: Wanted, earlier: Wanted)
    export fn tell(self: &mut Self, history: History, holds: bool)
}
```

- `Choice` does no I/O and takes no closure. `give` asserts that something was wanted, and `settle` that all was given. Each question carries both packages with the manifest
  that asks for each.

**A workspace's file** (`packages/package_graph.hype`): `enum WorkspaceFile { Read(workspace: Workspace), Wrong(report: Report), Told }`.

**Folders that are written in** (`packages/whole_file.hype`, `packages/cache.hype`):

```
/// Takes away the folders of `folder` that runs which were killed left there: those older than `age_s`.
pub fn sweep_scratch{Clock, Fs}(heap: Heap, folder: &Str, age_s: i64)
```

- `enum CacheKind { Repository, Commit, History }` with `fn folder(self: Self) -> &Str`, which `place`, `text`, `keep` and `keep_text` take. What the cache tells as fetched is the sum of its kinds.

**Bounds of a name and a path** (`manifest/portable_name.hype`):

```
/// The most bytes of one name: what ext4, APFS and NTFS take.
comptime NAME_MAX: usize = 255
/// The most bytes of a path in a repository, far more than one has.
comptime PATH_MAX: usize = 1024
```

**An error of a program that did not run**: `ReleaseError.NotRun(program: String, cause: IoError)`. `export enum OlderBuildError` in `testing/bench_run.hype` takes the three cases that only benches make.

### `driver` and `testing`

**A program that was built** (`driver/built_program.hype`, new):

```
/// An executable that is built of a package, and what a debugger reads, each as it was when it was written.
@derive(Decode, Encode)
pub struct BuiltProgram { path: String, executable: Written, debug_path: String, debug: Written }

impl BuiltProgram {
    pub fn new(path: String, executable: FileInfo, debug_path: String, debug: FileInfo) -> BuiltProgram
    pub fn path(self: &Self) -> &Str
    /// Whether both files are still those that were written.
    pub fn is_there{Fs}(self: &Self) -> bool
}

/// By what a file that the compiler wrote is known to be as it was.
@derive(Copy, Decode, Encode, Eq)
struct Written { size: u64, modified_s: i64, modified_ns: u32 }
```

- Invariant: it says what was *written*. Its fields are private, and the only ways in take the `FileInfo` of the write, or a record whose files were found unchanged.

```
// packages/whole_file.hype
/// Gives what the file was as it was written, before it was put in its place.
export fn write{Clock, Fs}(heap: Heap, path: &Str, bytes: &[u8], mode: OpenMode) -> Result<FileInfo, IoError>
// driver/made.hype, in `impl Made`
pub fn program{Clock, Fs}(self: &Self, keys: &Option<PackageKeys>, nth: usize, output: &Str) -> Option<BuiltProgram>
pub fn keep_program{Clock, Fs}(self: &mut Self, keys: &Option<PackageKeys>, nth: usize, program: &BuiltProgram)
```

**What a run of tests found** (`driver/found_tests.hype`):

```
struct FoundPackage {
    /// Its place among those that the command is asked for.
    root: usize,
    name: Option<String>,
    /// Those of its tests that are known to pass, whether they are asked for or not.
    passed: Vec<String>,
    /// `None` until it is built.
    program: Option<BuiltProgram>,
}
```

- Invariant: the store is asked once for each package, before the check. `passed` and `program` hold its answers.

**The key of an executable** (`driver/package_key.hype`, in `Keying`):

```
/// Adds the release of each package that the one at `place` reaches, which a panic of its program names.
fn put_releases(self: &Self, place: usize, writer: &mut KeyWriter)
```

**A process of a test** (`testing/test_process.hype`):

```
export struct Run { child: Child, output: Tail, error: Tail, room: Vec<u8> }
export enum Read { Ended(outcome: Outcome), Late(run: Run) }

impl Run {
    export fn start{Processes}(heap: Heap, place: TestPlace, args: &[&Str], input: &[u8]) -> Result<Run, IoError> from Processes
    /// Reads what it writes until it ends, or `until` is past. One that is lost is ended.
    export fn read{Processes}(self: Self, until: Option<Instant>) -> Result<Read, IoError>
    export fn to_end{Processes}(self: Self) -> Result<Outcome, IoError>
    /// Kills it.
    export fn stop{Processes}(self: Self)
}

export fn run_to_end{Processes}(heap: Heap, place: TestPlace, args: &[&Str]) -> Result<Outcome, IoError>
```

- `Late` with its stored closure and `run_while` go: who wants to tell something calls `read` with a time, and goes on.

### `lsp`, `fmt` and `ide`

**A document's place** (`lsp/document.hype`):

```
pub struct Document {
    pub source: SourceFile,
    pub version: Option<i32>,
    pub kind: FileKind,
    pub place: Place,
    pub is_new: bool,
}

pub enum Place {
    /// At a path that may lead through links, which nobody has followed yet.
    Asked(path: String),
    /// At its one path from the root, whose URI is `uri`.
    Known(uri: String, path: String, home: Home),
    /// At a path that led to nothing as it was followed: the folder may be made later.
    Missing(path: String),
    NoPath,
}

pub enum Home { Unasked, Folder(folder: String), Alone }

impl Document {
    /// Whether what it is checked in is still to be found.
    pub fn is_unsettled(self: &Self) -> bool   // Asked, or Known with Unasked
    /// Its folder, where it is in a program's.
    pub fn folder(self: &Self) -> Option<&Str>
    pub fn is_alone(self: &Self) -> bool       // NoPath, Missing, or Known with Alone
    /// Has its home asked again, or its place where that led to nothing.
    pub fn ask_again(self: &mut Self)
}
```

- Invariant: a home is asked for only where the path is known, as `Known` alone has one.

**A trial** (`lsp/server.hype`):

```
/// Changes that a program is read for, to be held to them.
export struct Trying { id: Json, changes: AskedChanges, trial: Trial, answer: String, file_count: usize }

export enum Reason {
    Check,
    Completion(id: Json, name: String, asked: AskedText),
    Trial(trying: Trying),
}

export fn outdated(self: &mut Self, folder: &Str, program: Program, trying: Trying, out: &mut String)
fn finish_trial(self: &mut Self, folder: &Str, trying: &Trying, mut program: Program, out: &mut String)
```

- The fields of `Trying` are private, so the driver can only hand it back.

**An error list** (`lsp/error_list.hype`):

```
/// Adds an error in one of `files` that a check found. A note with no place, and each one where the editor takes none beside it, is a line of the message.
pub fn add_checked(self: &mut Self, files: &Table<SourceFile>, diagnostic: &Diagnostic, documents: &Documents)

pub fn add_syntax(self: &mut Self, source: &SourceFile, ast: &Ast)

fn add(self: &mut Self, source: &SourceFile, at: Span, severity: Severity, message: String, related: Vec<RelatedInformation>)
```

**Places in order** (`lsp/position.hype`):

```
/// Finds the places of offsets, each no less than the one before.
pub struct PlaceWalk { file: &SourceFile, encoding: Encoding, line: usize, at: usize, units: usize }

impl PlaceWalk {
    pub fn new(file: &SourceFile, encoding: Encoding) -> PlaceWalk
    pub fn next(self: &mut Self, offset: usize) -> Position
}

pub fn position(file, offset, encoding) -> Position   // starts at its own line, then the one step
```

**Which files have the one style** (`ide/file_kind.hype`): `export fn has_style(self: Self) -> bool` of `FileKind`, true of a module and a manifest.

**Parentheses** (`ide/actions/slot.hype`):

```
/// Where a value is written, as far as that says which take parentheses.
@derive(Copy, Eq)
pub enum Slot {
    /// A statement, an argument, a part of a list.
    Free,
    /// After the `=` of a `let` by a pattern.
    TakenApart,
    Head,
    Fallback,
    /// Before an `else` or a `catch`.
    Tried,
    Operand(op: BinaryOp, is_left: bool),
    Tested,
    Negated,
    /// Before a `.`, a `(`, a `[` or a `?`.
    Postfix,
}

impl Slot {
    pub fn of(ast: &Ast, parents: &Parents, place: NodeId) -> Slot
    pub fn is_apart(self: Self, value: Node) -> bool
}
```

- Invariant: `is_apart` agrees with the parser. One test writes each kind of node in each slot, parses it and compares the tree.

**The record of an editor** (`sema/program/record.hype`, `ide/names.hype`):

```
// sema/src/program/record.hype, in Record
/// The definition that each node declares, the first of its instances.
defs: Map<NodeKey, DefId>,

export fn def_of(self: &Self, node: NodeKey) -> Option<DefId>
```

```
/// The names of a file in the order of their places.
pub struct FileNames { names: Vec<NameUse> }

impl FileNames {
    pub fn new(program: &Program, file: FileId) -> FileNames
    /// What the name that starts at `start` stands for: two where it is short for two.
    pub fn at(self: &Self, start: usize) -> &[NameUse]
    pub fn within(self: &Self, span: Span) -> &[NameUse]
}
```

- `defs` is written where a definition is made for an editor, so a build pays nothing.

**What a rewriting gives** (`ide/actions/rewrite.hype`):

```
pub struct Finished { pub changes: Vec<Change>, pub standing: Standing }
pub fn finish(mut self: Self) -> Result<Finished, String>
```

- Invariant: the changes are in the order of their places, that of the `use` lines among them. `finish` sorts once and asserts that no edit is left, and `changed` asserts the order.

**What an action asks of** (`ide/actions.hype`), made once a request and lent to each action:

```
struct Asked { program: &Program, file: FileId, selection: Span, code: Option<Code>, parents: Parents }
```

**Whether all of a part was checked** (`sema/code.hype`): `pub fn is_whole(self: &Self, node: NodeId) -> bool` of `Code` is false where a `comptime if` or a `comptime for` in it has a part that is in no
`Hir`. `Motion` gets `is_once: bool`, set where a part of the expression is a `Move`.

## 1.3 Ownership graph

`handle X → Y` is an id into a table of `Y`. What a graph names and [1.2](#12-data-structures) does not is as it is today.

```
hype (command, one thread)
├─ owns Made ── owns MadeStore                         what earlier commands left, on the disk
├─ owns FoundTests                                     `hype test`
│  ├─ owns PackageGraph
│  │  ├─ owns Vec<PackageNode> ── owns Folder { shown, at, real }, ManifestState
│  │  │  ├─ handle Option<usize> → workspaces
│  │  │  └─ handle Vec<usize> → nodes
│  │  └─ owns Vec<WorkspaceNode> ── owns WorkspaceFile
│  ├─ owns Stage: ReadPackages | CheckedPackages
│  │  ├─ owns PackageTexts                             moved into the Session by the check
│  │  ├─ owns Session ── owns Program
│  │  └─ owns Option<PackageKeys>
│  └─ owns Vec<FoundPackage> ── owns Option<BuiltProgram>
└─ choose, for one call
   ├─ owns Choice ── owns Vec<Node>, Map<History, bool>
   │  └─ lends Wanted { &Origin, &Str }                ends before `give`
   └─ owns Releases ── owns Option<Cache>, Option<Git>, Map<ContentHash, Kept>

Program
├─ owns Sources ── owns Table<Package> ── owns BodiesKnown
│  └─ owns Table<SourceFile> ── owns digest: Once<…>
├─ owns Trees ── owns Ast for each FileId ── owns Tokens, Vec<SyntaxError>, broken: Vec<Span>
├─ owns Defs ── owns types_running: Vec<RunningTy>
│  └─ owns bodies → Lowered ── owns Mir
├─ owns Members ── owns own: Map<OwnedName, DefId>     handle DefId → Defs
├─ owns Types                                          handles TyId, ArgsId, TysId
│  └─ FnHead.result_from: FnSources                    handle Id<[ResultSource]> → Types
├─ owns Adts ── owns Option<AdtFacts>                  made once, by structs()
│  └─ owns destroys: Option<Map<DefId, Destroys>>      made once, by trait_impls()
├─ owns Solver
│  ├─ owns ImplIndex                                   handle ImplId → Defs
│  ├─ owns solutions: Map<Goal, …>
│  ├─ owns assocs: Map<AssocGoal, TyId>
│  └─ owns walk: AssocWalk
├─ owns Closures ── owns Captures { tuple, node_count }
├─ owns Comptimes ── owns chain: Vec<Waited>           handle ComptimeOf → Defs | Instances
├─ owns Frames, Layouts, Instances
├─ owns Told ── owns Vec<SemaError>, Vec<Step>, Vec<RingStep>
│  └─ handle Run → the two lists, from an error
└─ owns Record { names, defs, bodies, … }              for an editor alone

Checker                                                made for a module, or for one body
├─ owns names: Resolver ── borrows &mut Program        for the module or the body
│  ├─ owns scope: Scope                                a turn's Local.Reflected is here
│  └─ owns Option<Declarations> ── owns fn_types       until structs() takes it
├─ owns body: BodyTables
│  ├─ owns start: BodyStart
│  ├─ owns hir: HirTables                              handles ExprId, PatId, BindingId
│  ├─ owns infer: InferTable
│  └─ owns pending ── owns Vec<OpenEnv>, Vec<Matched>  handles ExprId, PatId → hir
├─ owns flow: Flow                                     one for each closure, jumps alone
└─ owns walk ── owns Vec<ClosureFrame>
   ├─ owns captures                                    handle BindingId → hir
   └─ owns moves: Vec<CaptureMove>                     handle ExprId → hir

Borrowck                                               for one body
├─ borrows Program, Lowered, SameRegions, ClosureFacts
└─ owns Solved ── owns two_phase                       only loans whose holder a call takes

Machine                                                for one run
├─ borrows Program
├─ owns Vec<Frame>                                     handles InstanceId → Program, SlotId → Stack
└─ owns Memory
   ├─ owns Stack ── owns Buffer { bytes, marks }, Vec<Slot>
   ├─ owns Vec<Allocation> ── owns Buffer, Slot
   └─ owns named: Map<u32, Base>                       handle identity → slot or datum

Functions.build
├─ owns Vec<Worker>                                    [thread boundary: each lent &mut to one thread for a round]
│  ├─ owns Builder ── owns Leaves, Within
│  └─ owns Rewriter, Threader, Searcher, Hoister, Inliner, two Functions
├─ owns Inlining ── owns Vec<Once<Made>>               [read by all threads]
└─ borrows Program, Forms (&mut, of the caller)

object_of
├─ owns Registers                                      [borrowed by every Writer]
├─ owns Vec<Writer<M>>                                 [thread boundary: each lent &mut to one thread]
│  └─ owns M, Selected, Plan, Frame, Allocator ── owns Moves
│     └─ owns Locator ── owns Cells, Arrivals, Walk
└─ owns Symbols ── owns Object                         handles FunctionId, DatumId, ImportId
   └─ Object owns functions, rows, scopes, …           handle Run, from a Function

link
├─ borrows Object
├─ elf.Layout | macho.Layout | pe.Layout               owns its tables, once
└─ dwarf.functions.Writer                              [thread boundary: borrows &mut Written of its part]
   └─ owns ScopeTree

lsp server (one thread)
├─ owns Documents ── owns Document ── owns SourceFile, Place ── Known owns Home
├─ owns Workspaces ── owns Workspace ── owns Program
└─ Work.Read(Reason.Trial(Trying))                     moved to the driver, and back
actions
├─ owns Asked ── borrows Program; owns Option<Code>, Parents
└─ owns Rewrite → Finished { changes, standing }       moved out
```

### Every case of shared ownership and of a closure that is handed down

A search of all 15 packages for reference counts finds none, and no raw pointer outside of tests. What several holders share:

| Where | What | Verdict |
| --- | --- | --- |
| `codegen/compile.hype:124`, `ir/program.hype:377, 485`, `driver/package_loader.hype:72` | `Atomic<usize>`, the next piece of work | Kept. Several threads take from one count, and it lives on the stack of the call that starts them |
| `ir/inline.hype:112` | `Once<Made>` for each function | Kept. The thread that needs one first makes it, and the others read it. No order of the work gives it one owner, as recursion decides who comes first |
| `source/source_file.hype:69` | `Once` for a file's digest | Kept. One owner; it is filled through a `&`, as most files are never asked |
| `driver/metrics.hype`, `testing`'s reports | `Mutex` | Kept. Threads that end in any order write to one report |
| `testing/failed_case.hype` | `Mutex<Option<IoError>>` | Kept, and gets the position beside the error, so the lowest one wins and not the first |
| `testing/bench_run.hype:134` | `Atomic<bool>` on one thread | Goes, with the stored closure `Late`: a `mut bool` |

Closures, by what becomes of them:

| Where | Verdict |
| --- | --- |
| `Groups.fill`, a closure that is given a closure, run twice; 9 callers | Replaced by a slice of pairs, where the measurement of its batch allows it |
| `MovePaths.effects`, `Dataflow.walk`, `EntryStates.visit`, `Mir.successors`, `Mir.each_operand`, `Mir.places` | Replaced: a list the caller keeps, `Walk.step`, `Successors`, and an iterator over operands |
| `Memory.each_pointer` | Goes with the list it walks |
| `Choice.read<E>`, `Candidates.settle<E>`, `latest<E>`, `is_later<E>` | Replaced by `wanted`, `give`, `settle` and `tell` |
| `Late.tell` (stored), `run_while`'s `wanted` | Replaced by `Run.read(until)` |
| `packages_of`, `params_in`, `each_named`, `Pieces.each_left` | Replaced: a list, or an iterator |
| `Selected.passing`, `Stretches.push`, `fit_joined`, `Memory.keep` of `ir` | Replaced by plain code around the call |
| `EntryStates.run`: `pass`, `join`; `Loans`' `each`; `Solver.own` of the regions | Kept. Two users that differ, or a list for each block in their place |
| `regions_of_type`, `declared_regions`, `GivenRegions.each`, `nested_regions` | Kept. They run for each local of each body and make no list |
| `Op.by`, `End.to`, `Writer.finish`, `Layers.order`, and small predicates | Kept. Mappings, run at once |
| `pause`, `each_turn`, `made_list`, jobs of `Threads.each` | Kept. They enter a context, or are a job |
| `lives.hype`'s reads, `run_line.hype`'s `write` | Kept. The first follows `Groups.fill`, the second has two callers and no defect |

## 1.4 Call graph

`!` marks I/O, `?` a call that fails, with its error.

```
main                                                                         driver
├─ PackageGraph.resolve ! ? LoadError                                        packages
│  ├─ follow_folders → reach_from → Folder.reach ! ? LoadError
│  │  └─ local_workspace → Folder.above
│  └─ choose ? LoadError                                                     packages/chosen_releases
│     ├─ used_folders
│     ├─ loop Choice.wanted → Releases.repository ! → read_release → Choice.give ? Conflict
│     │                       └─ Cache.with_scratch ! → whole_file.sweep_scratch !
│     ├─ loop Choice.settle ? Conflict → Step.History → Releases.holds(later, earlier) ! → Choice.tell
│     └─ give_needs
├─ check → read_program → … → check_part                                     below
├─ build
│  ├─ Functions.build ? Unbuilt → object_of ? CodegenError → link ? LinkError
│  └─ executable.write ! ? BuildError → whole_file.write ! → FileInfo → BuiltProgram.new
│     └─ Made.keep_program(&BuiltProgram) !
└─ test
   ├─ FoundTests.find ! → Made.roots, passed, program                        once a package
   ├─ FoundTests.build → CheckedPackages.write_executable → BuiltProgram
   ├─ test_run.run ! → Run.start ?, read ?, to_end ?                         child processes
   └─ FoundTests.keep_passed → BuiltProgram.is_there ! → Made.keep_passed !

read_declarations(&mut Program)                                              sema/drive/read
├─ impl_targets → bounds → assoc_values                                      `fn` types ByRule or Named
├─ coherence → is_placed, ImplIndex.of
├─ structs → Adts.start_facts → find_* → find_adt_regions → settle_fn_sources → ImplIndex.of
├─ refuse_overlaps → overlaps → unify → holds_hole                           seen once each
└─ trait_signatures → trait_impls → Adts.start_destroys → find_destroys      `fn` types Settled as read

types.ty_behind
├─ member_ty → own_assoc_ty | assoc_ty                                       the rule on headers stands here
└─ named_ty | default_ty | assoc_value → circle → first_of_circle

check_definitions(checker, part, next, end, pause) → definition              sema/check/definition, for drive.check_part
├─ body → Checker.expr
│  ├─ call_function, call_fn, fn_arguments → given → reserve
│  ├─ closure → env_found(frame)
│  ├─ taken, move_, drop_, captured_value, pattern → push_move
│  ├─ pattern_of_value → unit_variant_pattern | payload_pattern | call_pattern ? Reported → push_variant
│  └─ unify → Unified
├─ settle_body → settle_env, settle_matched → coverage_of → Usefulness.check ? TooComplex
└─ lower_body                                                                sema/check/lowering
   ├─ Lowerer.run → lower_call → lower_unit_call → write_unit
   ├─ Dataflow.run, check → Walk.step                                        one push for each effect
   ├─ Borrowck.run
   └─ Elaborator.run → Terminator.renumbered

subst(ty, args, bounds) → normalize(assoc, bounds)                           sema/types
├─ Solver.assocs                                                             found already
├─ stated_in                                                                 an open parameter: no search
└─ solve ? Unmet → solve_thread → subst(field, args, InForce(search.env))

Reach.enqueue → instantiate ? Reported → write_body → Destroyer.run          sema/drive
└─ end → step_count → called | written out

Machine.call → run_frame → assign ? Stop | finish ? Undefined → Next         sema/machine
├─ .Ref → Memory.check ? Undefined
├─ store → Memory.word_of ? Full; load → Memory.pointer_of
├─ write_panic → Memory.append_to ? Undefined
└─ result ? Unkept → Kept.reach → Memory.check, Scalar.read

SemaError.diagnostic → ty_pair → ty_name, path, first_apart                  sema/program/error

Functions.build ? Unbuilt                                                    ir
├─ workers
├─ build_all → build_reached [threads] → Building.block → switched
│  ├─ loads_library → link_threads → build_reached
│  └─ check_imports ? Unbuilt
├─ Inlining.run [threads] → into_functions
└─ finish_reached [threads] → simplify, thread, search, hoist → verify, check_signatures

Writer.write [threads] ? CodegenError                                        codegen
├─ Selected.select → Allocator.allocate → Moves.write
├─ Frame.lay_out(function, selected, plan) → gather → count_loaded
├─ Emitter.emit → Machine.branch_by(step, yes, no, Next)
└─ Locator.fill → Cells.find → Arrivals.find → Walking.walk

elf.link | macho.link | pe.link ? LinkError                                  link
└─ Layout.new → patch_data → headers → dwarf.sections [threads] | pdb.write → size_max → identify

Ast.parse → Lexer → Parser → comma_listed → Listed                           syntax
Tokens.span → token_end(text, token, next)
render_errors → sort by Diagnostic.order → LineCols.at → Diagnostic.render   the page's width a line

Server.receive → Documents.change                                            lsp
├─ answer_formatted → FileKind.has_style → format
└─ drawn_colors, drawn_hints → PlaceWalk.next                                one walk an answer
Server.work → Work.Read(Trial(trying)) → driver ! → Server.outdated | read
Server.check → ErrorList.add_checked(files, diagnostic, documents)

actions(program, file, selection) → Asked                                    ide
├─ each refactoring, fix → Code.is_whole, unread_name → Rewrite → Slot.is_apart
└─ Rewrite.finish → Finished
```

## 1.5 Module layout

The packages keep their order. `collections`, then `target` and `source`, then `syntax`; `manifest` and `packages` above it on one side, `sema` (which reads `manifest`), `ir`, `codegen` on the other, with `link` beside `ir`; then `fmt`, `ide`, `testing`, `lsp`, and `driver` over all. Within a package:

The methods of a type stand in the module that declares it ([`DESIGN.md`](../DESIGN.md), "A type's methods are written in the module that declares it"). So a method that moves becomes a function whose first parameter is what `self` was, and its calls
change with it: `checker.definition(def)` is `definition(checker, def)`. The body stays verbatim but for `self`. This is so of `definition.hype`, `lowering.hype`, `name.hype`, `impl_targets.hype`, `instantiate.hype`, `diagnostics.hype` and `chosen_releases.hype`.

| New file | Holds | From |
| --- | --- | --- |
| `sema/check/definition.hype` | `check_definitions`, which is `Checker.run`, `check_body`, `definition`, `function`, `body` and what reads a body's head | `check.hype:155-478, 648` |
| `sema/check/lowering.hype` | `lower_body`, `keep_mir`, `lower_checked` | `check.hype:480-646` |
| `sema/check/name.hype` | `name`, `named_value`, `generic_value`, `module_before_dot`, `named_before_dot`, `with_own` | `check.hype:899-1089` |
| `sema/check/generic_args.hype` | `declared`, `item_args`, `method_args`, `args_of_header`, `push_args`, `take_args`, `forget_*` | `check/call.hype:109-390` |
| `sema/check/before_dot.hype` | `type_before_dot` to `own_method` | `check/call.hype:703-915` |
| `sema/check/captures.hype` | `ClosureFrame`, `CaptureMove`, `env_found`, `settle_env`, `capture` and the like | `check/closure.hype` |
| `sema/check/function_value.hype` | `function_value`, `extern_*`, `own_ty`, `fn_of`, `other_fn`, `written_fn` | `check/closure.hype:435-740` |
| `sema/check/call_fn.hype` | `call_fn`, `fn_arguments` | `check/closure.hype:1330-1448` |
| `sema/check/usefulness/cases.hype`, `witness.hype` | `Cases`, `Alternative`, `ChosenSide`; `Witness`, `write_witness`, `write_arm` | `check/usefulness.hype` |
| `sema/resolve/impl_targets.hype` | `impl_targets`, `place_items` | `resolve.hype:925-1128` |
| `sema/resolve/value_args.hype` | `value_arg` and the four it uses | `resolve/types.hype:703-850` |
| `sema/types/bounds.hype`, `called.hype` | what a bound leads to; `Called`, `instance_of` | `types/solve.hype` |
| `sema/types/fill.hype` | `fill`, `is_broken` | `types/subst.hype:168-442` |
| `sema/types/held_params.hype` | `find_adt_regions`, `find_held_params`, `params_named` and what they use | `types/regions.hype:26-264` |
| `sema/drive/reach.hype`, `instantiate.hype` | the walk to what is reached; the making of one body, with `specialize.hype`, which goes | `drive/instances.hype` |
| `sema/drive/placing.hype` | `Room`, `RoomOf`, `Taken`, `Placing` | `drive/frame.hype:568-635` |
| `sema/borrowck/used.hype` | `Use`, `Depth`, `UseKind` | `borrowck/loans.hype` |
| `sema/program/diagnostics.hype`, `run_place.hype` | what is shown of errors; `RunFile`, `RunPlace`, `PanicLine` | `program.hype:761-868, 1303-1313`, `program/names.hype` |
| `sema/program/lang_shapes/builder.hype`, `text.hype` | `ShapeBuilder`; `LangShape` and its text | `program/lang_shapes.hype:295-1040` |
| `sema/program/running_type.hype`, `error/ty_pair.hype` | as declared | new |
| `codegen/written.hype` | `CodeLine`, `ScopeAt`, `CalledAt`, `VariableAt`, `LinePlace`, `WrittenFunction`, `NamedSpan` | `codegen/writer.hype:62-130`, `locate.hype` |
| `codegen/locate/cells.hype`, `arrivals.hype`, `walk.hype` | as declared | `codegen/locate.hype` |
| `link/pdb/strings.hype`, `module.hype`, `symbol_streams.hype`, `program.hype`, `named.hype` | the parts of a PDB, each with its numbers | `link/pdb.hype`, `pdb/symbol_table.hype` |
| `link/pe/section.hype`, `imports.hype`, `resources.hype`, `relocations.hype` | the parts of a PE file | `link/pe.hype:177-360` |
| `packages/programs.hype`, `chosen_releases.hype` | `all`, `only`, `executable_name`; `choose` | `packages/package_graph.hype` |
| `packages/package_texts.hype` | `PackageTexts`, `PackageText`, `ModuleText` | `driver/package_texts.hype` |
| `driver/built_program.hype`, `made/records.hype`, `made/known_proofs.hype` | `BuiltProgram`; the records on the disk; `KnownProofs` | `driver/made.hype` |
| `ide/declared_text.hype` | `docs_of`, `docs_text`, `declaration` | `ide/hover.hype` |
| `ide/actions/write_parts.hype`, `write_effects.hype`, `write_mut.hype`, `write_functions.hype` | the four jobs of `fixes.hype` | `ide/actions/fixes.hype` |

The graph of modules, by the imports of all packages: there is no cycle between packages, and none inside `collections`, `driver`, `ide`, `link`, `lsp`, `packages`, `source`, `target` and `testing`. The others:

| Cycle | Verdict |
| --- | --- |
| `sema`, one ring by decision, with the uses upward listed in `tests/harness/tests/hype/layers.rs` | Kept. The list names `drive.reach` and `drive.instantiate` in place of `drive.instances` |
| `sema/resolve`: `bounds` ↔ `assoc`, by imports that only name bindings | Cut: the five imports go |
| `sema/types`: `solve` ↔ `vtable`, `solve` ↔ `stated` | The first is cut by `bounds.hype`. The second stays: what a bound states is found by a search, and a search asks what is stated |
| `sema/borrowck`: `loans` ↔ `blame`, `withs` ↔ `closure_facts` | Cut: `used.hype`, and `Asked` with the facts it is of |
| `sema/value`: `nan` ↔ `bin_op`, `conversion`, `un_op`, by one test | Cut: the test moves to `bin_op.hype` |
| `ir`: `build/within` → `build` for the size of a tag | Cut: `Access.of_tag` in `inst.hype` |
| `ir`: `function`, `inst`, `variable` | Kept. By the types of their ids alone |
| `manifest`: `reader` → `dependency`, `package_option`; `written` → `files.OfRoot` | Cut: `each_is_named` moves to `root_rules.hype`, `OfRoot` to `written.hype` |
| `manifest`: `choice` ↔ `candidates` ↔ `conflict` | Cut: `candidates.hype` goes, `NODES_MAX` moves to `conflict.hype` |
| `syntax`: `lexer` → `syntax_errors` → `ast` → `parser` → `ast`, eight modules | Cut at `lexer` → `syntax_errors`: `sort` becomes the lexer's own. What is left are `ast` with `parser`, and `tokens` with `lexer`: a type and what makes it |
| `fmt`: `formatter.*`; `codegen`: each machine's `assembler`, `runtime` and `vector` | Kept. A type and its parts |
| `codegen`: `symbols` → `writer`, `locate` | No cycle, and against the layers. Cut by `written.hype` |

## 1.6 Decisions

Those that the user chose say so, and nothing is open. Each goes to the `AGENTS.md` of its folder, or to a doc comment, with the batch that builds it.

- **A coerced `&mut` is lent for the whole call.** Two phases are for an argument that is itself the reborrow, as in [rustc](https://doc.rust-lang.org/nightly/nightly-rustc/src/rustc_hir_typeck/coercion.rs.html), whose
  `coerce_unsized` asks for no two-phase borrow, and as in C. The [guide](https://rustc-dev-guide.rust-lang.org/borrow-check/two-phase-borrows.html) lists the cases: a receiver, a reborrow in an argument and a compound assignment. Refused: following the holder through the coercion, which
  takes a little more (`fill(xs, xs.len())` of an array) and differs from both.
- **The end of a large part is a call of its type's own function**, as rustc's [drop glue](https://rustc-dev-guide.rust-lang.org/mir/drop-elaboration.html) is a function of a type. Up to 16 steps are written out in place. Refused: a call for each part, which costs one
  where a part ends by one free. The 16 is a guess, to be set by the size and the time of a build of the compiler.
- **An associated type that was found is kept**, by the bounds in force, as rustc's [`ProjectionCache`](https://doc.rust-lang.org/beta/nightly-rustc/rustc_infer/traits/struct.ProjectionCache.html) does. The limit on the depth stays beside it, for types that grow at each step. Refused: a limit on the work, which would refuse right programs at a number nobody can explain; a mark for what is under way in place of the depth, which finds circles alone.
- **Unification visits a bound parameter once**, the known cure for its [exponential case](https://www3.risc.jku.at/education/courses/ss2020/unification/slides/02_Syntactic_Unification_Improved_Algorithms.pdf). Refused: the linear algorithm, which needs [terms that share](https://arxiv.org/pdf/1907.06101) and a
  second representation, for headers of a few parameters.
- **Parallel moves go by the count of readers**, as in the [verified algorithm](https://xavierleroy.org/parallel-move/) of Rideau, Serpette and Leroy: what nobody reads is written first, and a ring is broken by one scratch register of its class. Refused: a bound on the moves of a jump, which would put values in
  memory twice.
- **A loop that does nothing is left out only where its counter reaches the limit.** LLVM asks the same of a loop before it [deletes it](https://llvm.org/docs/doxygen/LoopDeletion_8cpp_source.html): a known count, or a promise of the language that it ends. Hype makes no such promise.
- **The sources of a `fn` type are settled once all structs are read**, as the marks of arguments are. Refused: a table that has its size earlier, which turns the panic into the wrong answer; reading the fields before the headers, which moves the question to the fields. Whether impls overlap is asked after it, as two spellings of one `fn` type are one only then.
- **What is known of the bounds is a required argument, `Open` or `InForce`.** Refused: a second name without them, which was wrong in a generic body; `NO_BOUNDS` where they are not known, which makes an error of each open associated type.
- **A rotation and a swap have types of their own.** Refused: one more condition where rotations are found, by which each machine still works out the width for itself.
- **A built program is known by the file that was written**, its size and time taken before the rename. Refused: a lock on the folder of a build, by which one command waits for another; a name with the key in it, by which a debugger and a person lose the path.
- **A choice gives its next question, and takes no closure**, as `packages/AGENTS.md` says already. Cost: `settle` begins again after each answer, at most two for each package, and packages with tags alone ask none.
- **What `git` says is kept from its end**, as the reason comes last.
- **`x.drop()` ends the value there, and its operand's temporaries with the statement**, as `DESIGN.md:603` and `:610` say of each, and as a Rust [`drop(x)`](https://doc.rust-lang.org/reference/destructors.html#temporary-scopes) does: no scope for temporaries is that of a call. Refused: the temporaries end with it too,
  which `:610` does not say; all of it at the end of the statement, as today, by which `match lock.drop() { () => work() }` works under the lock.
- **To compare an address in a comptime value is an error**, with 0 as well. `library/core/ptr.hype` says that to compute with one is undefined, and that a pointer is never null, so there is nothing to ask; C refuses it. Refused: an answer for a whole `usize`, a special case of `==` in two interpreters
  for a question with one answer.
- **The interpreter keeps a mark for each byte, and a pointer's identity in its word**, as C does. It takes the place of the list that `sema/AGENTS.md` chose "as a list is pushed to at its end", which is not so of a map or of an array filled from behind: 200,000 pointers written from the end took H 29.7 s that no fuel counts, and C 0.21 s.
  And H reads the leftover bytes of a pointer as a number, which C refuses. Refused: the list with a mark beside it, as rustc has its map with [bytes of pointers](https://github.com/rust-lang/rust/pull/144081): what is moved in the list would have to cost fuel, so a map of some 25,000 references would run out of it, and a pointer copied
  in two halves would be one in C and none in H. Cost: a map of the identities in use.
- **A name bound on both sides of a `|` has the first type that is no `Never`**, as `DESIGN.md:1070` takes a `Never` wherever any type is expected. Today `Ok(x) | Err(x)` of a `Result<i32, Never>` is right and `Err(x) | Ok(x)` a mismatch, in both compilers. Refused: a mismatch in both orders, as Rust has it, whose `!` in a pattern is held to
  a type and Hype's is not (`DESIGN.md:1072`).
- **What `ir` and `codegen` ask of a `Program` stays its methods**, some 40 of them. Refused: a file of functions for them, as the language keeps methods with their type, and each call would read worse for a shorter file.
- **The marks after a result are the function's**: in `fn() -> &dyn Shape + Send` the function is `Send`, whatever its result is, and a `dyn` with marks of its own stands in parentheses there, `fn() -> &(dyn Shape + Send)`, as it is written in errors too. The user's choice. `DESIGN.md:1020` gets it. Refused: the `dyn`'s, as
  both parsers have it today, by which a type put in for a parameter changes whose the marks are; an error that asks for parentheses, as [Rust](https://doc.rust-lang.org/error_codes/E0178.html) has for `fn() -> Foo + 'a`, in types that have one meaning. Cost: `fn() -> dyn Shape + Send` changes its meaning.
- **A line that starts with `>` goes on from the one before**, as both compilers have it, and `DESIGN.md:299` gets it. The user's choice. Refused: only where a list of types is open, which the lexer, which ends the lines, does not know; the document's three alone, by which a long list of types is not closed on its own line.
  Cost: `let x = a` with a `> b` below it is a comparison.
- **`std.lossy.shown` is exported and puts U+FFFD where the web's [UTF-8 decoder](https://encoding.spec.whatwg.org/#utf-8-decoder) does**: one for a character cut short, and one for each byte that can go on none, so `e2 82` gives one and `ed a0 80` three, as in Python. `source/readable.hype` goes. The user's choice. Refused: `std`'s rule of today,
  one for `ed a0 80`, in public; the function kept private, and the rule in two places. Cost: one more name that `std` keeps, and half of a pair in a name on Windows is shown as three.

# 2. Plan

Each batch leaves the gate green: `cargo gate-self`, and the [C gate](../../compiler/c/AGENTS.md#verification) where **C** is said, as both compilers are held to the same cases. A
batch names what it needs. Whoever addresses an item deletes it, and an empty batch with it. A decision of [1.6](#16-decisions) goes to the `AGENTS.md` of its folder with its batch.

"Moves" batches change names, paths, imports and visibility alone, and the moved code stays verbatim, but for a method that becomes a function by [1.5](#15-module-layout).

## Batch 1. Loans of a coerced `&mut`

Files: `sema/check.hype`, `check/fit.hype`, `check/call.hype`, `check/closure.hype`, `borrowck/loans.hype`. **C** for the closure alone.

- [ ] **Safe code reads freed memory** (run; C refuses). `check.hype:753` lends each argument as `Borrow.TwoPhase`, `check/fit.hype:398-414` then wraps it for a `&mut [T]`, a `&mut dyn Trait` or fewer marks, and `borrowck/loans.hype:153` activates only a loan
  whose holder is the operand itself. So the loan stays a mere reservation: `both(v, &v[0])` with a `&mut dyn Grow`, `fill(xs, &xs[0])` and `two(xs, xs)` of slices are accepted. Make every loan `Borrow.Mutable`, drop the parameter `lend`, and have `call_function`,
  `call_fn`, `fn_arguments` and the overloads call `reserve` on each finished operand. `&mut v` that the source writes is not reserved, as today.
- [ ] **The same for a closure called by its name** (run; H and C accept it). `check/closure.hype:1168-1183`, `lent_as_fn`, writes the two-phase loan under an `Unsize` itself, so `let seen = &count`, `count(1)` and a use of `seen` pass. It becomes `Borrow.Mutable`. **C**: the same program is refused.
- [ ] `pass_statement` asserts that no operand of a statement holds a two-phase loan.
- [ ] Tests: `tests/cases/check/err_borrows.hype` gets, for each of a slice, a `dyn` and fewer marks, one with a `&` beside the `&mut` and one with two `&mut`; `err_closure_values.hype` the closure.

## Batch 2. Operators of narrow types

Files: `ir/{inst,simplify,thread,verify,dump,run,writer}.hype`, `codegen/x86_64/`, `codegen/aarch64/`, `syntax/number_type.hype`, `codegen/needs.hype`.

- [ ] **A rotation of 33 to 63 bits is compiled wrong** (run on x86-64: `x << 10 | x >> 38` of a `u48` gives 67109376 for 1536; on AArch64 read: a wrong number, or the compiler panics). `ir/simplify.hype:299` lets every width from 32 on pass. `Op.RotateLeft` takes a `TurnWidth`, and `rotation` starts with
  `TurnWidth.of(ty)?`.
- [ ] `Op.SwapBytes` takes a `SwapWidth` and states that its word has zeros above. AArch64's `rev16` (`aarch64/inst.hype:722`) breaks what the comment says now, for a word that nothing makes.
- [ ] **A loop that panics or never ends is left out** (run: `while u64.from(at) < n { at += 1 }` with a `u8` and 300 goes on, C panics). In `idle`, `ir/thread.hype:713`, the arm asks also that
  `simplify.bound(function, test.rhs) <= simplify.largest_word(ty)`.
- [ ] `Bits(Bits(w))` through an `F32` or an `F16` keeps the high half of `w` (`ir/simplify.hype:269-276`; open, as no maker of such a word was found). Fold where the inner class is `F64`, and else where the bound of the word fits it, and cut a constant to its class.
- [ ] `Class.float(self) -> Option<FloatType>` in `ir/inst.hype` takes the place of three matches (`verify.hype:311`, `run.hype:222`, `dump.hype:428`). `IntType.is_signed` and `Need.of_base` take the place of four functions of the machines.
- [ ] Tests: `tests/cases/run/rotations.hype` gets a `u48` by 10 and 38 and a `u33` by 1 and 32, for each join; the table of `ir/writer.hype` the `u48` that is none; `tests/cases/ir/idle.hype` a `u8` against a `u64` by `+=` and by `wrapping_add`; a new `tests/cases/run/panic_idle_narrow.hype`; both
  `assembler/tests.hype` a step of each new operator. The random functions of `ir/run/tests.hype` draw the type of what they count from six, have `MulWide` in the interpreter, and draw the architecture (`:450`, `:721`).

## Batch 3. What a reference of a comptime value refers to

Files: `sema/machine.hype`, `machine/{memory,kept}.hype`, `value/scalar.hype`. **C** for the length of a slice, and for the values of a kept struct.

- [ ] **Safe code faults at run time** (run: a `&u32` to 4096 is kept, and `*X` ends the program by a segmentation fault; C refuses it as it is made). `.Ref`, `machine.hype:844`, checks nothing. After the place is found it asks `memory.check(at, size)`, with the length of a slice
  counted. The question for the alignment stays.
- [ ] **A slice longer than its data is kept** (run, both compilers: 1,000 values of a table of 2 print what lies behind it). `machine/kept.hype:203-222` returns before it checks. Compute the size first, and for a `.Ref` check it and the alignment before either return.
- [ ] A `bool`, a `char` or a `u3` in a kept struct is not held to its type (read). `Kept.reach` reads those one by one by `Scalar.read`, which `Machine.scalar` and `Machine.result` use too.
- [ ] A block that was asked for with an alignment of 16 is refused as if it held a `fn` (read, `kept.hype:127`). `BlockData.align` is the largest of what the block is kept for, and `ALIGN_MAX` goes.
- [ ] Tests: one value for each in `tests/cases/check/err_comptime_undefined.hype`; a table over what a kept reference leads to in a new `machine/kept/tests.hype`; a table over `Scalar.read`.

## Batch 4. The memory of a run

Files: `sema/machine/{allocation,memory,pointer,stack}.hype`, `machine.hype`, `machine/memory/tests.hype`, `sema/AGENTS.md`. Needs batch 3. C is right already.

- [ ] **The leftover bytes of a pointer are read as a number** (run: H computes, C refuses). A byte has a `Mark`, a pointer's word its identity and offset. A copy out of data writes the bytes of its links so.
- [ ] **Pointers written out of order take quadratic time that no fuel counts** (run: 25,000 in 0.51 s, 50,000 in 1.8, 100,000 in 6.8, 200,000 in 29.7; C 0.21). The list goes, with `Written`, `replace_pointers`, `forget`, `LIST_KEPT_BYTES` and `each_pointer`. With it goes a freed block that kept its list
  (`memory.hype:182`, read).
- [ ] The text of a panic costs nothing and has no bound (read, `machine.hype:653`). `Memory.append_to` charges it, and refuses past `HEAP_BYTES_MAX`.
- [ ] **`== 0` of an address is answered** (run; C refuses the value). `is_with_null`, `machine.hype:781`, goes, so the operand's own error is told. A `u8` out of a pointer's last byte was "not zero" by it as well.
- [ ] Tests: the read of leftover bytes in `memory/tests.hype:165`, and two halves of a pointer put together; `heap_alloc` and `heap_free` at alignments of 0, 3 and 8192, the last byte of the heap, `p.address() == 0` in `err_comptime_undefined.hype`, a block in a freed one, and each way to free wrongly; 100,000 pointers from the end within the time of the test.

## Batch 5. `fn` types wait for the structs

Files: `sema/program/{ty,types,adts}.hype`, `resolve.hype`, `resolve/{adts,types,borrowed_from,type_names,signatures}.hype`, `types/regions.hype`, `program/adt_region.hype`. **C** for the order of declarations.

- [ ] **The compiler panics on a `fn` type with a struct in a header, a bound or an associated type** (run: `impl Takes<&fn(u8) -> Made> for Maker { }` stops at `collections/bit_set.hype:21`; C accepts it).
- [ ] **A right program is refused for a `fn` type in a field** (run: `next: &fn(&Str) -> View` is taken to give what is `static`; C accepts it only where `View` stands before the struct that names it. `f: &fn(View) -> &Str` is refused by H alone). Both have the cause that
  `declared_sources` (`resolve/borrowed_from.hype:62, 198`) asks before `find_adt_regions`. Write `FnSources.ByRule` or `Named` as the type is read, and settle them all by `settle_fn_sources` in `structs()`.
- [ ] `named_sources` splits: an unknown name, one written twice and `static` beside another are told as they are read; `NoResult`, `NoReference`, `Known` and `SeveralSources` from `Declarations.fn_types`.
- [ ] `AdtFacts` by `Adts.facts()`, `destroys` by `Adts.destroys()`, and `marked_must_close`. `non_exhaustive` and `derived` become a `Set`. The reads of both before they are found were searched for and none but those of `fn` types was seen: a panic of theirs in the gate names another.
- [ ] `refuse_overlaps` after `structs`, out of `coherence`. Test: an impl for `fn(&Str) -> &Str` and one for the same type with its `from` written overlap.
- [ ] Tests: a new `tests/cases/check/fn_type_sources.hype` with both programs, the structs in both orders, and one name for the type used by a field and a signature; `err_result_sources.hype` a `from` that says what the rule does, and two parameters that each hold a reference.

## Batch 6. What the arms and the patterns say

Files: `sema/check/{pattern,matched,usefulness,statement,iteration,construct,fallible,comptime_value,number}.hype`, `resolve/scope.hype`. **C** for what is marked.

- [ ] **A loop's variant pattern on a `Never` stops both compilers** (run: H panics at `program/adt.hype:148`, C ends by a segmentation fault). `payload_pattern`, `check/pattern.hype:903`, pushes the row by hand. All three builders end in `push_variant`. **C** as well.
- [ ] **A `for` over a range whose type a later argument states stops both compilers** (run: H at `program/reported.hype:15`, C says that it is wrong itself). `check/iteration.hype:200`: the arm `.Infer(..)` calls `not_known`, and so does `bit_count`. **C** as well.
- [ ] **A `comptime if` in a closure or a `comptime` value of a turn has every branch checked** (run; C accepts). `is_chosen_alone`, `check/comptime_value.hype:667`, asks `Scope.is_in_turn`. `outer_scope` hands a hidden `Reflected` on too.
- [ ] `u32.from(x)` of what nothing states says "converts a number, and this is a type not known yet" (run, both). `conversion` in `check/number.hype` calls `known`. **C** as well.
- [ ] **`Err(x) | Ok(x)` of a `Result<i32, Never>` is a mismatch, and the other order is right** (run, both). `bind` takes the later side's type where the first is a `Never`. **C** as well, and `DESIGN.md:1072` says so of a `|`.
- [ ] `Matched`, `Coverage`, `Leaves`, `wrong_pat`, `call_pattern` and `variant_form` as declared. Two panics and six copies of one way out go. The errors keep their order: what is unreachable, then the missing value.
- [ ] `unreached_sides` (`usefulness.hype:570`) first asks whether every case of the arm is useful, and `bound_by` (`pattern.hype:1245`) compares the names of one arm alone.
- [ ] Tests: `never.hype` and `run/never_values.hype` with `v(_)`, `v(a)` and a part of a tuple, and both orders of `|`; `reflection.hype` with the closure and the value; `err_iteration.hype`; 1,024 and 1,280 cases in `err_too_many_cases.hype`; 100 and 101 arms left out in `ide/actions_tests.hype:150`.

## Batch 7. Moves: `usefulness.hype`

Needs batch 6, which changes what moves.

- [ ] `check/usefulness/cases.hype` and `check/usefulness/witness.hype` as in [1.5](#15-module-layout).

## Batch 8. Moves: `closure.hype`, `call.hype`

- [ ] `check/captures.hype`, `function_value.hype`, `call_fn.hype`, `generic_args.hype` and `before_dot.hype` as in [1.5](#15-module-layout).
- [ ] The four types called `Asked` get names of their own: `PutOffQuestion` in `check/pending.hype`, `AskedEffect` in `check/named_effects.hype`, `StatedBound` in `program/trait_ref.hype`. That of `check/reflection.hype` stays.

## Batch 9. What a closure does itself

Files: `sema/check/{captures,closure,call,fit,pattern,pending,unread}.hype`, `hir.hype`, `check.hype`, `check/effects.hype`, `code/called.hype`, `mir/lower/bindings.hype`. Needs batch 8.

- [ ] **A closure around one that moves its own copy is taken for one that is called once** (run; C accepts). `env_found` and `settle_env` count the moves in a run of expressions that holds the inner closure's too. `push_move` records each on the innermost frame.
- [ ] A binding the compiler made is told to an editor as one of the text (read, `check/closure.hype:772`, `check/written_names.hype:17`): with `fn width(width: i32)` given as `apply(width)`, a hover shows two things and a definition leads to the use. `Role.Made`, and `add_binding` as the one maker. Search for each `push_binding(` whose
  word is no name.
- [ ] `Unified` in `check/fit.hype:632-814`: the four closures over `all` become loops.
- [ ] `own_args` (`check/traits.hype:488`) takes an `Inference` and no `Result`; both callers fail first. `push_packages(program: &Program, arg: Arg, packages: &mut Vec<PackageId>)` in `check/kept.hype` takes the place of `packages_of`.
- [ ] Tests: `check/closure_values.hype` with the closure called twice, lent twice, and with a type stated later, and its sum in `run/closures.hype`; in `ide/tests.hype` the hover, the definition and the hints of `width` in `apply(width)`, and of a variable named `closure` that is given away.

## Batch 10. Lowering, and the end of a value

Files: `sema/mir/lower.hype`, `mir/lower/`, `mir/destroy.hype`, `mir.hype`. **C** for all.

- [ ] **The compiler panics on a `()` that `assert`, `write`, `forget` or `drop_in_place` gives on one way alone** (run: `mir/dataflow.hype:386`; C accepts the program). `mir/lower/calls.hype:37-92`: the four arms are gathered in

  ```
  /// Lowers a call of what gives `()` by no statement of its own. Whether `intrinsic` is such.
  fn lower_unit_call(lowerer: &mut Lowerer, intrinsic: Intrinsic, generics: ArgsId, mark: usize, node: NodeId) -> bool
  ```

  and its one caller writes the unit.
- [ ] **`x.drop()` in a larger expression ends the value late** (run, both: `f(a.drop(), g())` runs `g` first). `mir/lower.hype:325`: lower the value into a temporary of its own, and end that by `drop_local` at once. The end of the statement finds it empty, and the elaboration leaves that end out. Its operand's temporaries stay.
- [ ] **A drop is exponential in the depth of nested types** (run, both: enums of two variants 8, 10, 12, 14 and 16 deep give executables of 42 KB, 65 KB, 155 KB, 518 KB and 2.0 MB, four times for each two levels). `mir/destroy.hype:72, 189`: past `INLINE_STEPS_MAX` a part ends by `called`. Set the number by the size and the time of a
  build of the compiler.
- [ ] `lower_cases` (`mir/lower/matches.hype:296`) takes `untested: Option<BlockId>` in place of `is_last_arm`, and gives nothing. `is_old`, `is_top` and `is_whole` (`late_places.hype:157`, `patterns.hype:235`, `lowered.hype:114`) become `enum Since { Nothing, CodeRan }`, `end_taken` with a private `end_part`, and `enum Taken { Moved, Apart }`.
- [ ] `constant_data` in `lower_ref` (`mir/lower/values.hype:233`) adds a global that nobody names where a `yes` is all that is asked. `fn is_constant(...) -> bool` for that use.
- [ ] `substitute` ends with `self.env = NO_BOUNDS`, which makes its comment true. The comments at `mir/destroy.hype:143` and of `has_destructor` say what `DESIGN.md` does: a destructor runs for every instance, and `solve` failing there is a `panic`.
- [ ] Tests: `tests/cases/mir/` with a function for each of the four; a `run/` case beside `end_order.hype` for `f(a.drop(), g())`, `(a.drop(), b.drop())` a `match` on a drop, and `make(&tmp()).drop()`, whose `tmp()` ends with the statement; 40 nested enums in `tests/harness/tests/hype/limits.rs`; `step_count` at 16 and 17.

## Batch 11. Associated types, unification, captures

Files: `sema/types/{subst,normalize,stated,closure,solve,unify,regions}.hype`, `program/{solver,goal,closures}.hype`, `check/resolved.hype`, and every caller of `subst`. **C** for the three that do not end.

- [ ] **`Send` of a struct forgets the bounds in force** (run; C accepts). `types/solve.hype:329` puts a field together without them. `subst`, `subst_args`, `subst_tys`, `subst_fn`, `asked_by` and `normalize` take a `Bounds`, and the names with `_in` go. Each caller says what the table in [1.2](#12-data-structures) has for it.
- [ ] **What an impl states with an associated type inside is left open** (run; C accepts). `types/normalize.hype:38` puts the bounds into what the impl gave before it returns. The second pass of `check/resolved.hype:129` goes.
- [ ] **An associated type used twice takes twice the time a level** (run: H 0.08 s at 14 levels, 0.55 at 18, then "more than 65536 types"; nothing stops a type that stays small). `Solver.assocs`, beside `AssocWalk`. Where the `Self` is a parameter, `stated_in` is asked before any search.
- [ ] **Overlapping headers double with each parameter** (run: 18 parameters 0.04 s, 24 take H 1.24 and C 2.13). `Holes.seen_a`, `seen_b`, `unified`.
- [ ] **Closures that call the two before them do not end** (run: 16 take 0.23 s, 20 take 9.8, 24 over 60; C the same). `Closures.insert` counts through the captures and fails with `TooLarge`; `keep_captures` reports `TypeTooLarge` at the closure and gives the error type.
- [ ] A parameter that a bound names only in what a `fn` takes is not exact (read, `types/regions.hype:348`; C has it right). `params_named` and `params_held`.
- [ ] One iterator over the arguments that a value holds, `held_args`, takes the place of three loops (`types/ownership.hype:138, 194, 233`).
- [ ] Tests: `run/stated_bounds.hype` with both programs and a `Zipped` of a `Zipped`, `err_threads.hype` with the twin that has no `Send`; `err_large_types.hype` with associated types 14 and 40 deep, two impls that state each other's, one that states a larger type at each step, and 50 closures; a closure of a generic function that captures an `I.Item`; the chain of 40 parameters, and its twin that does not overlap, as a unit test of `types/unify.hype`; `err_exact.hype` with a bound on `fn(T)`.

## Batch 12. Moves: `types/`

Needs batch 11.

- [ ] `types/bounds.hype`, `called.hype`, `fill.hype` and `held_params.hype` as in [1.5](#15-module-layout).

## Batch 13. A build that uses all its memory

Files: `ir/{function,search,thread,hoist,memory,rewrite}.hype`.

- [ ] **Marks grow with the fourth power of a chain of tests** (run: `let` and `if` 25 times 0.03 s, 50 times 0.11, 100 times 2.27, 200 times out of memory at 8 GB; C 0.02). `ir/search.hype:129-137` calls `Function.forget_after` once, and `forget` says nothing twice.
- [ ] Where alike cases are joined, the marks of the blocks behind them stay, so a debugger shows one case's local in another (read, `ir/search.hype:224`). `stand_for_both(function: &mut Function, block: BlockId, other: BlockId)` forgets for the two blocks and for the two that each goes on to.
- [ ] A `Holds` in a case that others are joined to is taken for true in them (open; count such cases over a build of the compiler). `is_empty` and `is_short` ask `op.is_remade() || op is .Fresh(..)`, which is right in any case.
- [ ] `Function.replace_in`, `is_silent` and `args_from` take the place of the copies in `thread.hype:624, 722, 762`, `hoist.hype:141` and `rewrite.hype:405`. `Memory.keep_newest(count: usize)` takes that of `keep`. `thread.hype:153` asserts what `Dominators.find` gives.
- [ ] Tests: in `search.hype`, 8 cases with one mark each and the exact count of marks, three alike cases with marks of other constants, and two cases that differ in a `Holds`; the trace of `ir/run.hype` records at each call what each variable is shown as, and a finished function shows the same or `Nowhere`.

## Batch 14. Building the form

Files: `ir/{build,program,verify,signature,inst,pieces}.hype`, `ir/build/within.hype`.

- [ ] **`offset_from` of a type of no bytes stops the compiler** (run: `ir/build.hype:1099`; C builds the program). `distance` gives `Op.Undefined` for a stride of 0.
- [ ] **One function runs for two of one name** (run: H builds a program with `pthread_join` imported from two libraries, C refuses it). `check_imports` runs after `link_threads`.
- [ ] The rules of the form that are comments alone go into `verify`: `is_stated`, `WrongNumber`, `WrongOrigin`, `WrongResultPlace`, and no vector in a test.
- [ ] `Switched`, with `hidden` asserted `None` at a block's end. The load of a slot that is never written goes.
- [ ] `workers`, `into_functions` and `finish_reached` take `Functions.build` apart (`program.hype:110-195`). `NamedFunctions` and `Left` take the place of two closures. `Access.of_tag` goes to `inst.hype`, which cuts `within` → `build`.
- [ ] `Within` keeps the members of a root in lists: `may_lie` is cubic in them (read; 1,024 members are some 5 × 10⁸ steps).
- [ ] Tests: a case beside `pointer_offsets.hype`; a third program in `an_executable_for_linux_loads_the_libraries_its_functions_name`; `Op.operands` against `Op.by` for every variant, none left out; `WrongMark` and each new fault, by a `Builder` in `ir/run/builder.hype`; the signature of an `async` function.

## Batch 15. A program that was built

Files: `driver/{made,executable,checked_packages,found_tests,package_key,main}.hype`, `driver/built_program.hype`, `packages/whole_file.hype`.

- [ ] **A test that fails is told as passed** (run: `ok (cached)`, where a second `hype test` had replaced the executable). `driver/found_tests.hype:192` records by path. `keep_passed` writes only where `is_there()` holds after the last test, and else tells that the executable was replaced while its tests ran.
- [ ] A record may describe the file of another build (read, `executable.hype:112`, `made.hype:453`). `whole_file.write` gives the `FileInfo` from before the rename.
- [ ] Two answers of the store end in `panic("it has some")` (read, `found_tests.hype:99, 180, 231, 250`). `FoundPackage` holds what was asked once. `take_passed`, `needs_executable` and `has_program` go.
- [ ] The key of an executable lacks the releases that its panics name (read, `package_key.hype:288`). `put_releases`.
- [ ] An editor reads the record of every root at each check (read, `made.hype:294`). Ask the store only where the proof is not in memory.
- [ ] Tests, in `tests/harness/tests/hype/kept.rs`: a package whose test waits while the harness changes and builds it; two members and a dependency that goes from a tag to a commit with the same files, held to the bytes of a build with an empty cache; a root in `what_one_server_read_is_not_read_again`. In `driver`, `find` and `build` with the executable removed between them.

## Batch 16. Moves: `driver`

Needs batch 15.

- [ ] `driver/made/records.hype`, with two `From` between `KeptRuns` and `TestRuns`, and `driver/made/known_proofs.hype`.
- [ ] `PackageTexts` goes to `packages/package_texts.hype`. `known_by` stays, as `fn known_texts(heap: Heap, texts: PackageTexts, program: &mut Program) -> PackageTexts` in `driver/editor.hype`.

## Batch 17. What an editor rewrites

Files: `ide/actions/{rewrite,put_value,take_function,put_body,fixes,slot,form}.hype`, `ide/{change,names,parameters,used_lines,errors,actions}.hype`, `sema/code.hype`, `sema/code/`, `sema/program/record.hype`.

- [ ] **The server ends as an action is picked** (run: `ide/change.hype:16`, where a `use` stands behind the item). `Finished`, sorted once.
- [ ] **A refactoring leaves a name that nothing declares** (run: "Put the value where it is read" beside a branch that is not chosen). `put_value`, `take_function` and `put_body` ask `unread_name` and `Code.is_whole` before they are offered.
- [ ] An effect is written into a generic bound (read, `actions/fixes.hype:154`): start after the parameter's last token.
- [ ] The active parameter is lost in a closure (read, `parameters.hype:168`): `|…|` is a bracket. `from a, b` is shown for `from (a, b)` (`:126`): show it as it is written.
- [ ] `let .Only(n) = match …` gets no parentheses (read, `actions/slot.hype:73`): `Slot`, in place of `Side` and `is_open`.
- [ ] The `else if` of a `comptime if` is offered the forms of a running one (read, `actions/form.hype:98`): walk up through the chain. `guards_alike` gives `false` where it finds no expression, and takes `enum Binding { Kept, Lost }`.
- [ ] A refused rename may name an old error (read, `errors.hype:17`): compare the messages with the new name put for the old.
- [ ] A value that is moved counts as one that may be evaluated again (read, `sema/code.hype:79`): `Motion.is_once`.
- [ ] Open: a package that a manifest names twice may give `one.two.module` (`used_lines.hype:125`; is it refused as the graph is read?), which the first name in order settles. A function taken out of a generic one is refused where `I.Item` alone names the parameter (`take_function.hype:401`): `is_said` asks for the name with no `.` behind it.
- [ ] `Record.defs`, `FileNames` and `Asked`: `def_of` goes through some 15,000 definitions for each name, `rename` asks it for each file and each of what is meant, and ten actions each look for the body at the cursor. `with_its_kin` gives a `Set<Meaning>`.
- [ ] `is_value(node: Node) -> bool` in `slot.hype` for the two lists of what is none. `scan.is_word` is exported and used by `completion.hype:73`. `Refactoring.variants` takes the place of the list `REFACTORINGS`. `AGENTS.md:22` names `references.unseen`.
- [ ] Tests: one `TestProgram` in `program_of_tests.hype` for three copies, each input above, and the parentheses against the parser.

```
pub struct TestProgram { pub manifest: &Str = NAMED, pub main: &Str, pub shapes: &Str = "", pub has_other: bool = false }
impl TestProgram {
    pub fn read(self: &Self, heap: Heap) -> Program
    pub fn checked(self: &Self, heap: Heap) -> Program
}
```

## Batch 18. Moves: `ide`

- [ ] `ide/declared_text.hype`, and the four files of `actions/fixes.hype`. `past_modules` goes to `names.hype`.
- [ ] Of several things with one name, the narrower is renamed: `Written` of `actions/form.hype` to `Rewritten`, `Form` there to `TestForm`, and `names_in` to `name_starts` in `standing.hype` and `is_named_in` in `actions/names_in.hype`.

## Batch 19. The end of a token, and what was written

Files: `syntax/{lexer,tokens,parser,syntax_errors,error}.hype`, `syntax/parser/expression.hype`, `lsp/error_list.hype`. **C** for the brackets, and for the marks after a result.

- [ ] An editor hides errors of the items below a `"""` in a substitution (run, in part: the server does not tell of them). `token_end` gets where the next token starts.
- [ ] The editor tells a second, false error (run). `from`, `use_path`, `parenthesized` and `only_plain` judge by `written_count`.
- [ ] A missing `)` in a substitution is told as a string that is not closed (run, both). `subst` and `set_depth` (`syntax/lexer.hype:446-482`) keep which brackets are open.
- [ ] Two errors at one place have another order in the server: `ErrorList.add_syntax` sorts by `Diagnostic.order`, `in_order` goes, and `sort` moves into `lexer.hype`, which cuts the ring of eight modules.
- [ ] The marks after a result are the function's, by [1.6](#16-decisions): `fn_type_result` (`syntax/parser/expression.hype:1046`) reads a `dyn` with no marks, at any depth of `&` before it, and leaves the `+` to the function. `types.ast:104-114` changes, `DESIGN.md:1020` says it, and a case has `fn() -> &(dyn Shape + Send) + Sync`.
- [ ] Four binary searches become `count_before` (`tokens.hype:57`, `ast.hype:175`, `parser/type_lists.hype:44`, `source/source_file.hype:124`), and that of `codegen/shifts.hype:33`.
- [ ] The comment of `TooDeep` leaves the chain out, that of `Interner` says that its hash stays, `StatedBeforeArgument` and `source/page.hype` get one. `DESIGN.md:299` names `>`.
- [ ] Tests: no token of any text of the lexer's tests ends after the next starts; each `syntax/err_*.hype` gives the same errors `Kept` and `LeftOut`; `print("${f(a}")`; `is_too_large(len: usize)` at the bound; `BitSet.set`.

## Batch 20. Errors on one line

Files: `source/{diagnostic,source_file}.hype`, `syntax/syntax_errors.hype`, `driver/session.hype`, `lsp/{position,drawn}.hype`.

- [ ] **Many errors on one line take the square of its length** (run: 50 KB take 12.2 s, 100 KB 52.8; C 4.5 and 49). `push_marked` walks from the mark until it has the page's width each way, and `LineCols` counts on from the last error.
- [ ] The colors of a long line are quadratic too (read, `lsp/drawn.hype:77, 117`): `PlaceWalk`, and `export fn line_of(self: &Self, offset: usize) -> usize` of `SourceFile`.
- [ ] Tests, before the change: a narrow page whose cut falls inside a wide character, inside the escape of a hidden one, and before a mark that combines.

## Batch 21. The server's files

Files: `lsp/{document,documents,server,workspaces,error_list,abilities,document_answers}.hype`, `ide/{file_kind,outline}.hype`, `source/uri.hype`, `fmt/use_run.hype`, `driver/lsp_run.hype`.

- [ ] **A format on save rewrites a program's data** (run: an edit for `save.hon`, which `fmt/AGENTS.md` leaves alone). `answer_formatted` asks `has_style`. The harness opens its manifests as `untitled:{nth}/package.hon`.
- [ ] **A manifest that changes on the disk is not told of** (run: only `**/*.hype` is watched). `**/{package,workspace}.hon` as a second watcher.
- [ ] The outline names a token outside of a half-written field (read, `ide/outline.hype:83, 102`): what has an `Error` for its name is left out, and `push` asserts that a name lies in its item.
- [ ] A share of Windows has no URI, or one that no editor takes (read, for Windows alone and not run; `source/uri.hype:24`): the first name of a path that starts with `//` is the authority, both ways.
- [ ] `UseRun` loses a run that a comment ends (read, `fmt/use_run.hype:60`; no caller gives one): `start` begins at the first item and moves on as the lines are cleared.
- [ ] `Place` and `Home`, `Trying`, and `ErrorList.add_checked` as declared. The first line of the doc comment at `fmt/formatter/item.hype:328` goes to `write_params`, and `lsp/framing.hype:94` says 29.
- [ ] Tests: rows for `save.hon`, both watchers and a manifest that comes, `struct S { pub }` and `impl` as exact symbols, the URIs, and `"use a\n// c\n"`.

## Batch 22. Folders, fetches and the choice

Files: `packages/{folder,package_graph,listing,cache,made_store,whole_file,git,releases,load_error}.hype`, `manifest/{choice,portable_name,release,content_hash,reader,written,root_rules}.hype`, `testing/bench_run.hype`. **C** for `..`.

- [ ] A fetch that was killed stays for good and is told as fetched (read, `cache.hype:94, 207`). `sweep_scratch`, by an age of a day here and of an hour for `made/`, and `CacheKind`.
- [ ] `..` behind a link leads to another folder on Windows (open: read, and not run on Windows). `Folder.reach` and `above`, and `Stated`. `Folder.at` goes. The test of a path through a link gets a junction there.
- [ ] What `git` says is cut at its end, where the reason stands (read, `git.hype:387`): keep the last `ERROR_MAX` bytes from the start of a line.
- [ ] A path from a repository may take a gigabyte before it is checked (read, `portable_name.hype:52`): `NAME_MAX`, `PATH_MAX`.
- [ ] A question about history names the wrong manifest (read, `releases.hype:160`): `Choice` as declared, with `Releases.holds(later: Wanted, earlier: Wanted)`. `Unchosen<E>`, `settled` and `candidates.hype` go.
- [ ] A commit and a hash are taken in capitals, which the error denies (read, `release.hype:55`, `content_hash.hype:19`): refuse them.
- [ ] `WorkspaceFile`; `ReleaseError.NotRun`; `OlderBuildError`; `of_path` beside `LoadError`; `each_is_named` to `root_rules.hype`, `OfRoot` to `written.hype`; `ManifestState` and `OpenFolder` for the private ones of two equal names. One `member_paths(self: &Self, place: usize) -> Vec<String>`.
- [ ] `std.lossy.shown` is exported, and the compiler's callers take it for `source/readable.hype`, which goes. `character_end` (`library/std/lossy.hype`) holds the byte after the first to what may follow it: `a0..=bf` after `e0`, `80..=9f` after `ed`, `90..=bf` after `f0`, `80..=8f` after `f4`; `c0`, `c1` and `f5` on start none.
  `console_text.hype` reads by `shown_at`, and so changes with it. **C**: `compiler/c/src/source/text.c:174`, which puts one for each byte, follows the same rule. Tests in `lossy.hype`: `ed a0 80`, `e0 80 80` and `f0 90 80 57` give 3, 3 and 1 with a `W` behind, `f4 90 80 80` gives 4, `c0 80` gives 2, `e2 82` one.
- [ ] Tests: a folder of two days in `scratch/` with a set clock, and the told size; names of 255 and 256 bytes, paths of 1,024 and 1,025; an `ssh` with 100 KB of banner; two manifests, a moved tag and the exact error; `TooManyNames`; a damaged file of `histories/`; a repository of SHA-256. The comment at `releases.rs:263` goes to the test it is of.

## Batch 23. Moves: `package_graph.hype`

Needs batch 22, which takes much of it away.

- [ ] `packages/programs.hype` and `packages/chosen_releases.hype`, with `choose` made of `used_folders`, the loop and `give_needs`.

## Batch 24. Two types in one error

Files: `sema/program/{names,told,package_proof}.hype`, `program/error/`, `check/{fit,fallible}.hype`, `resolve/traits/conformance.hype`. **C** for the first three.

- [ ] **An error of 819 KB** (run, both: two types of 15 nested pairs). `ty_pair`. Where the texts agree, a note says "`u8` stands where `u16` is asked for".
- [ ] Two errors name two types by one text (read, `error/trait_error.hype:780`, `error/check_error.hype:225`): both call `ty_pair`.
- [ ] A part of a text is called a value of an array (run, both). `check/fit.hype:219` loses its guard, and in C `STR_TYPE` is asked before `array_place`.
- [ ] Two types have one text (run, both: `fn() -> &dyn Shape + Send`). By the decision on them, a `dyn` with marks takes parentheses where `Tail` is `OfResult`. Needs batch 19.
- [ ] `Unmet.chain: Run` with `keep_chain` and `keep_ring`; `FallibleKind`; `VariantForm` becomes `FieldsForm`. The four lines at `program/package_proof.hype:84` go, as nothing reaches them.
- [ ] "generic parameters" and "the first is here" are the one wording of each (`error/resolve_error.hype:180, 345`, `error/lang_error.hype:84`, `error/trait_error.hype:702`).
- [ ] Tests: `err_long_types.hype` with two types of 9 levels that differ in a number, and in a module; a `Tile` of two modules in both errors; `err_threads.hype`; `LANG_OPERATORS` against the variants of `BinOp`.

## Batch 25. Circles, headers and values

Files: `sema/resolve/{types,type_names,adts}.hype`, `resolve/traits/assoc.hype`, `program/{running_type,comptimes,defs}.hype`, `check/impl_constant.hype`. **C** for all.

- [ ] A bound names `Self.Item` in an impl (run: with `type Item = I.Item` H tells of a right line and C of none; with `i32` both accept what `DESIGN.md:820` refuses). The rule stands once, in

  ```
  /// The associated type `name` of `base`, written at `node`. A header and a bound name none.
  fn member_ty(resolver: &mut Resolver, base: NodeId, of: TyId, name: TokenId, node: NodeId) -> TyId
  ```
- [ ] Which error a circle of types gets hangs on where it is entered (run, both). `LazyTy`, one stack, `circle(resolver, of) -> TyId`.
- [ ] A circle of constants of a generic impl may name one that is in none (read, `program/comptimes.hype:86`; C differs). `Waited`.
- [ ] The value of a wrong parameter is compared by a call that marks the type as wrong (`resolve/types.hype:728`): one arm for each case of `param.kind`.
- [ ] `is_self_name(self: &Self, token: TokenId) -> bool` of `Resolver` takes the place of ten spellings. `variable_signature` (`resolve/signatures.hype:65`) takes `attributes` out of a node and reads it nowhere, and `copy_impl` (`resolve/traits/conformance.hype:613`) matches one type twice: one `match` gives `(def:, args:)`.
- [ ] Tests: both inputs in `err_header_types.hype`; both circles in `err_type_names_in_circles.hype`, with and without the struct that enters it elsewhere; `Comptimes` with the chain `X<A>, Z, X<B>, Y`.

## Batch 26. A closure that needs constant data

Files: `sema/borrowck/{closure_facts,signature,gather}.hype`. **C** as well.

- [ ] A closure that gives a captured text where constant data is asked is refused, and its function is not (run, both; `DESIGN.md:672` holds a closure to its function). `ClosureRegion.Constant`, which only a `short` is, handed on by `given_ties` and reported in the function.
- [ ] `Groups` for the rows of `Sources`, `Assumed` and the solver; `ClosureEnv` as declared here; `used.hype`, and `Asked` with the facts.

```
/// The closure that a body is of, as its first parameter holds it.
@derive(Copy)
local struct ClosureEnv {
    pub ty: TyId,
    /// How many regions of the parameter come before the closure's own: that of the reference to it.
    pub first: usize,
}
local fn closure_env(self: Self) -> Option<ClosureEnv>
```

- [ ] Tests: `inside` in a case that passes, and one with a `String`'s text in `err_constant_items.hype`.

## Batch 27. Walks over a body

Files: `sema/mir.hype`, `mir/{move_paths,dataflow,entry_states,elaborate,body_builder,prepare,held,lowered}.hype`, `borrowck/liveness.hype`, `ir/build/within.hype`.

- [ ] `Successors`, `effects` into a list, and `Walk.step`, for closures that go through six layers and cannot stop. `Mir.places` becomes a loop in `prepare`. Held by the time of `hype check` of the compiler, which must not rise.
- [ ] `Terminator.renumbered` for three copies.
- [ ] `mover` (`dataflow.hype:378`) is quadratic in blocks for each error (read): a list of predecessors, made at the first error of a body.
- [ ] Tests: a table of small graphs for `Dataflow`, with what holds of one path at each block.

## Batch 28. The register allocator's neighbours

Files: `codegen/{moves,allocate,frame,select,check_plan,emit,lives,machine}.hype`, `codegen/{x86_64,aarch64}/assembler.hype`, `x86_64/shorten.hype`.

- [ ] **Moves between places in memory are superlinear** (run: 2,000 locals that shift 0.30 s, 8,000 take 7.56 and C 0.31). `Moves` by readers. If the usual list of 2 to 6 gets slower, a list of at most `REGS_MAX` keeps the scan.
- [ ] A frame does not count the loads that a test or a sum does itself (read, `frame.hype:151`): `count_loaded`. The code of AArch64 must not change.
- [ ] `Selected.of_end`, `passed_from(self: &mut Self, start: usize) -> Needs`, `Next`, and `Stretches.push(self: &mut Self, code: &Code, kind: Kind, start: usize)`.
- [ ] `types.size_of` and `Names.clear` go, which nobody calls. The comments at `x86_64/reg.hype:8`, `assembler.hype:369, 1207`, `aarch64/assembler.hype:273` and `codegen/AGENTS.md:70` are false.
- [ ] Tests: one `chosen<M: Machine>(heap: Heap, function: &Function, registers: Registers) -> Chosen` in `draft.hype` for five copies; `Fault.WrongClass(value: ValueId)`, and a case for each of `MisreadAtEnd`, `WrongWay`, `NotInMemory` and `NoRegister`; rings of two classes; what `enter_loop` keeps; the length of `Checks.list`; for each machine a table of the result's
  register against the form of `mul_add` and `select`. The test at `x86_64/assembler.hype:1461` goes to `assembler/tests.hype`.

## Batch 29. Moves: `codegen`

- [ ] `codegen/written.hype`.

## Batch 30. The debugger's places

Files: `codegen/locate.hype`, `codegen/locate/`, `codegen/{writer,symbols}.hype`. Needs batch 29. The bytes of the debug info stay the same, which the gate holds.

- [ ] `Locator` has 25 fields of three jobs. `Cells`, `Arrivals` and `Walk` take them, each in its file, and `Locator` owns the three.
- [ ] `Id<CodeScope>` and `Id<Cell>` for bare numbers, and `Walking` in place of a parameter in 24 signatures.
- [ ] Tests: those of `locate.hype` go with what they are of.

## Batch 31. What a file says of its functions

Files: `link/{parts,object,scopes,macho,elf,pdb}.hype`, `link/dwarf/`, `link/elf/dynamic.hype`, `link/pdb/rules.hype`, `sema/program/cpp_names.hype`.

- [ ] **A text as a type argument breaks the debugger's rules of the whole program** (run: `Name="…closure$0&lt;"a&b"&gt; &gt;"`). `put_attribute`; and in `cpp_names.hype:75` a text among the arguments gets a form that C++ has for one, which is to be looked up in the debugger's own grammar first.
- [ ] `Function.rows`, `ScopeTree.has_inside`, `size_max` with its assertion, `Object.entry`, `macho.Layout` with a `new`, `Dynamic.tables`. `FunctionRows`, `functions_with_rows`, `all_functions`, `is_open`, `fits` and `fit_joined` go. The comment at `dwarf.hype:92` is of other parameters.
- [ ] Tests: `rules` in `debug_info.rs:218` holds that a name has no bare `"` or `&`, with an `Option` of such a closure in `HELD`; `fixture.hype` with `pub fn started(heap: Heap, code: &[u8], caller: Caller) -> Object` for six copies.

## Batch 32. Moves: `pdb.hype`, `pe.hype`

- [ ] The files of [1.5](#15-module-layout). `pdb.write` then takes `sections: &[Section]` and parses no header back.

## Batch 33. The tables of the program

Files: `sema/program/{package,frames,members,options,package_proof,progress}.hype`, `program.hype`, `drive.hype`, `drive/frame.hype`, `check/{offered,kept}.hype`.

- [ ] `BodiesKnown` for four sets. `start_proven` panics for a package that is not proven, as `driver/made.hype:210` gives the proofs first.
- [ ] `Frames` with private fields and one line that says why the made ones stay counted. `Members.own` for two maps.
- [ ] `BoundedAssoc` is `TraitItem`. `Package.options: Option<ModuleId>`, set where the module is made, for a search through all of a package's. `items_of` at four sites (`adt.hype:199`, `vtable.hype:145`, `used_effect.hype:172`, `check/construct.hype:533`). `Program.target()` goes. Four comments are of something else (`program.hype:721`, `defs.hype:57`, `generic_param.hype:68`,
  `traits.hype:44`).
- [ ] Tests: a proven package that is started, by both orders of `check_proven` and `start_proven`.

## Batch 34. Moves: `program.hype`, `check.hype`, `resolve.hype`, `lang_shapes.hype`

- [ ] The files of [1.5](#15-module-layout) from these four, and `program/run_place.hype`. `is_shape` goes to `program/fn_shape.hype`, `core_files`, `trait_safety` and `Params` to their one user, `ParamsOf` and `Visit` to theirs.
- [ ] The five imports that only name bindings go (`resolve/traits/assoc.hype:22`, `check/pattern.hype:44`), and `asked` and `variant` become private.
- [ ] Of two types of one name in `program/`, the narrower is renamed: `ConditionSplit`, `MarkedPlace`, `CursorSlot`, `StatedCondition`, `CheckStep`. In `check/`, `LoopOver` and `MarkerRead` for a `Through` and a `Read`.

## Batch 35. Small types of the checker

Files: `sema/check/{definition,lowering,format,literal,reflection,statement,iteration,place,number,fallible}.hype`, `program/lang_shapes/`, `program/intrinsic_shapes.hype`. Needs batch 34. **C** for the message of `.2x`.

- [ ] `BodyStart` for two counts handed through four functions.
- [ ] `Format.style`: `.2x` is no form, and is told so.
- [ ] `usize_constant` and `Checker.usize_ty` for seven sites in three ways. `convert` for `low_bits`, `IntType.unsigned()` for its copy (`format.hype:256`), `Parse` for `count_of` if it refuses the same, and `behind_references` for three loops.
- [ ] `ShapeBuilder`, so a finished table is not added to.
- [ ] Small: `x[mark..]` at `check/pattern.hype:1035` and `check/construct.hype:192`; `resolved` on what `checker.ty` gave (`scrutinee`, `conversion`); `Marks` (`check/literal.hype:189`) needs no `Show` and is `local`.

## Batch 36. Moves: `drive/`, `value/`

- [ ] `drive/reach.hype`, `instantiate.hype` and `placing.hype`, and the exceptions of `layers.rs` with them. The test of `value/nan.hype` goes to `value/bin_op.hype`. `Returned`, `Unkept`, `BlockData`, `result` and `text_of` go to `machine/kept.hype`.

## Batch 37. Frames, and the steps of a run

Files: `sema/drive/{frame,placing}.hype`, `machine.hype`, `value.hype`. Needs batches 4 and 36. **C** for the time of a frame.

- [ ] **A frame is laid out in cubic time** (run: 500 locals over a wait 0.15 s, 1,000 take 0.98, 2,000 take 7.42; C 10 s at 500 and over 60 at 1,000). `Placing.taken` sorted by `start`, one pass a room, and a set of waits for each local. **C** as well.
- [ ] A closure in a type that is too large may be looked for without end (read, `drive/frame.hype:271`): a `Set<TyId>` of what was seen.
- [ ] `KeptLocals` and `WaitRooms` for 178 lines of `laid_out`.
- [ ] `Next`, `finish`, `call_function`, `call_intrinsic` and `give_back` for ten ways to say how a run ends. `float_of` for four copies.
- [ ] Tests: 2,000 locals within the limits of `limits.rs`; the nested struct before an `async` closure in `build/frames_too_large.hype`.

## Batch 38. Runs of a test

Files: `testing/{test_process,test_run,bench_run,failed_case,case_search,bench_report}.hype`, `driver/{protocol_test,update_run}.hype`.

- [ ] `Run.start`, `read`, `to_end` and `stop` for a stored closure.
- [ ] A try that the system did not start is noted as one that passed (read, `failed_case.hype:203`): `failed: Mutex<Option<(nth: usize, cause: IoError)>>` with the lowest one, and `Stopped(NotRun(cause))` where it lies before the first that fails.
- [ ] The columns of `hype bench` are counted in characters (read, `bench_run.hype:73`, `bench_report.hype:122`): `std.terminal.width.cells`.
- [ ] Tests: a try not started below one that fails, with 16 at once; a wide name beside a narrow one. `update_run.hype` takes its folder away.

## Batch 39. Measured first

Each has a cost that was not shown. Make the run, and take the item or delete it.

- [ ] `Groups.fill` over a slice (`collections/groups.hype:23`). Count the instructions of a build of the compiler, as `docs/PERF.md` does. If they rise, keep the closure and assert in the second pass that each start ends where the next key's began.
- [ ] A value on its last read is written to memory for nothing (`codegen/allocate.hype:654`): `farthest` takes a value that is not read again at once, and `take` spills only what is. Drop it under 0.1% of `plan.spilled` over a build of the driver.
- [ ] A `u32` constant from 2³¹ on takes a register, as both machines ask of its 64 bits (`x86_64/assembler.hype:102`, `aarch64/assembler.hype:127`). Count such steps of 32 bits in a build.
- [ ] Each row of a debug line walks up all scopes around it (`link/scopes.hype:71`, `object.hype:326`). Time a Windows build of a function of 10,000 `let`s. If it is over a tenth of the build, `ScopeTree.fill` keeps the path of the row before, and the nearest call of each scope.
- [ ] `dyn_slot` (`sema/types/vtable.hype:260`) makes the list of all slots for one position. Drop it under half a percent of a check of the workspace.
- [ ] A fetch loads every file of a commit to read its `.hype` and `.hon` (`packages/git.hype:259`). Time `--filter=blob:none` and a fetch of the listed ids against today's, for a repository of source alone and one with 500 MB beside it.

## Looked at, and not taken

- The end of a scope written again at each `return` and `?` (`mir/lower/scopes.hype:179`): 100 lines with a `?` make 4,950 drops. rustc shares these tails. After batch 10 each is a call or a few steps, so its size is to be looked at then.
- An iterator over the parts of a type, for four closures of `any_part` that give `false`: it runs where each type is interned.
- `Target` with musl on Windows: no caller builds one, and `.os` is read at 16 places. Take it with a third C library.
- `Symbols` of `codegen` taken in two: the churn is more than what a reader gains.
- Several `"""` on one line, and the marks of 5,000 `let`s before a copied `if`: square, and nobody writes either.
- `forget` on a refused merge, one type for the lists of `ir`, a trait for both assemblers, an enum for what a refactoring fails by: each would cost one more thing to learn than it saves.
