# Soundness: rules of the language that are broken

Paths of the compiler in Hype are under `compiler/hype/sema/src/`, those of the C bootstrap under `compiler/c/src/sema/`, unless a path
says more. "Both" is these two compilers. The places are those of commit `b7d0f43e`.

## 1. Root causes

**A signature is read twice, and one way only.** What a signature states is worked out once for the caller (`relate_declared`, `call`)
and once more for the body (`known_by_params`, `know_source`), in code that shares nothing. Neither asks what the *result* could store: the
body's check walks the regions of the parameters and never those of the result, so a `&mut &Str` may go out of a function as if it were
only read. The same gap stands between an impl and its trait, and before a destructor, which no call shows.

**A checked place is a path that is walked again later.** The lowering checks an index, or holds what is matched, and keeps the path. Code
that runs in between changes a reference on that path, and the path then leads elsewhere, past the check. Two paths are also compared by
their lengths, which are not the same measure once a range stands before an index.

**An answer goes by how the source is spelled.** Whether a value is data known at compile time is asked of the syntax node, whether a body
reads a type's reflection of a bare name without parentheses, and which function a name means of every bound, the hidden ones of effects
too. Another spelling of the same thing gets another answer. The writer of constants likewise asks what an array comes from, and not what it is given as.

**What was not read is taken for absent.** A signature not read yet is no slot of a table and no reason to refuse a `dyn`; an associated
type and a `Self` of a supertrait are not looked at; a moved value read by an intrinsic loses its move; an effect that is not passed is not
held by the closure that needs it. Each gives a program that is wrong with no error.

**Three small rules are not what the document says or are not said.** An operator's function may be `unsafe`, a width may be written `05`,
and the reason given for `@exact` is a program that the language calls undefined.

## 2. Target

### The rules, as they go into `docs/DESIGN.md`

| Batch | Where | Sentence |
|---|---|---|
| 2 | Lifetimes, at "A function cannot store one reference parameter in what another parameter reaches" | "Nor does a result give a way to store one: where a caller could write through the result into what a borrowed parameter holds, as `fn first(self: &mut Self) -> &mut &Str` of a `struct Names { first: &Str }` gives, the function is an error, as its signature does not say that the two lifetimes are one. A parameter given by value has no such limit: `fn more(words: Vec[&Str]) -> Vec[&Str]` gives back what it was given, and the two are one. In Rust the signature says it, `&'a mut &'b str`, or the body is refused." |
| 3 | Order of evaluation, after "What is written first runs first" | "An index is checked against what stands there once all of the place is evaluated: in `xs[0][{ xs = &short 2 }]` the position 0 is checked again in the new `xs`." |
| 4 | `match`, at "one written later may not change one before it" and at the guard's rule | "Nor may it change a reference that what is matched is reached through: of `match r.kind`, a guard assigns neither `r.kind` nor `r`, and it may change another field of `*r`." |
| 6 | Destructors, after `impl Destroy for T` | "It is there for every value of its type and asks no more than the type does: `impl Destroy for Tagged[i64]`, `impl[T] Destroy for Pair[T, T]` and `impl[T: Show] Destroy for Held[T]` of a `struct Held[T]` are errors, as no call shows a caller what a destructor asks." |
| 6 | Generics, at "A struct or an enum bounds its parameters as a function does" | "The bound is held where a value is made, its lifetimes included, and until the value ends: a parameter in a bound that relates it to another type, as both of `struct Late[T, P: Put[T]]`, is exact, as one marked `@exact` is, and the mark is an error there." |
| 7 | Data known at compile time, at "`&mut NAME` is an error" | "So is a `&mut` of what `f.attr(X)` or `T.attr(X)` gives, as each is such data." |
| 8, 11 | `dyn`, after the rule for which trait has one | "It holds of the traits it builds on too, and none of them takes `Self` as an argument." |
| 18 | `dyn`, after the sentence of batches 8 and 11 | "A `dyn` states each associated type of its trait and of those it builds on, `dyn Iterator[Item = i32]`, and one left out is an error. A function may name `Self.Item`, which is then known. One that takes `self` by value is no obstacle whatever its own parameters are." |
| 19 | Generics, after "A trait says what its associated type may be" | "A bound may state what an associated type is, `I: Iterator[Item = i32]`, after the trait's arguments, and `I.Item` is an `i32` in what is under it. So may a trait's own: a `trait Numbers: Iterator[Item = i32]` has a `dyn Numbers` with nothing to state. Its lifetimes are those of `I`." |
| 10 | Lifetimes, at "An impl's function is held to the trait's own signature" | "So is what it stores: of `trait Sink[T] { fn put(self: &mut Self, x: T) }`, an `impl[T: Shape] Sink[T] for Shelf` may not keep `x` in a `Box[dyn Shape]` of the `Shelf`, as `Sink` does not say that `self` keeps it." |
| 14 | Effects, at "A closure's effects are inferred from its body" | "It holds the implementation also where it calls an external function that `uses` the effect and is passed nothing." |
| 15 | Lifetimes, in "`@exact` before a type parameter" | The example becomes `struct State[@exact T] { value: T, waiters: Waiters[Erased] }`. The reason becomes "for a type whose fields hide, behind a pointer to bytes, what takes or gives a `T`". The last clause, "as the change goes through a cast", goes. |
| 15 | Operators and the types the compiler knows | "A function that the compiler calls for the program is neither `unsafe` nor `async`, but for those whose shape says so, as no call is written where the word could stand." |
| 16 | Strings, at the rule for what stands after `:` | "A `0` before the width of a number writes zeros in place of the spaces, after the sign: `${n:05}` of -7 is `-0007`. A width of `0` is an error, as it says nothing." |

### Data structures

The borrow check, `borrowck/contract.hype`, new:

```hype
/// A region of a source that one of the result is held to, by its position among the parameter's.
@derive(Copy, Eq)
pub(parent) struct Tie { pub at: usize, pub ways: Ways }

@derive(Copy, Eq)
pub(parent) enum Ways {
    /// The source's outlives the result's.
    Outlives,
    /// The two are one, as a caller could store through the result.
    Same,
}

/// A region of the result, as far as a tie asks of it.
@derive(Copy)
pub(parent) struct ResultRegion {
    pub variance: Variance,
    /// Whether the signature a caller goes by writes it, of no type parameter or associated type.
    pub is_written: bool,
    /// Whether it stands behind a reference of the result. Batch 17 adds it.
    pub is_behind: bool,
}

/// One thing a signature states: `long` outlives `short`.
@derive(Copy, Eq)
pub(parent) struct Stated { pub long: RegionId, pub short: RegionId }

/// A signature with the regions one side has for it: a call its own, a body its universal ones.
pub(parent) struct Signed {
    pub of: Instance,
    pub params: &[PlaceRegions],
    pub result: PlaceRegions,
    pub groups: &[ArgRegions[RegionId]],
}

pub(parent) fn source_ties(program: &Program, source: ResultSource, declared: TyId, ty: TyId, of: ResultRegion, out: &mut Vec[Tie])
pub(parent) fn state_contract(borrowck: &Borrowck, heap: Heap, signed: &Signed, out: &mut Vec[Stated])
```

- `Tie`: the one answer to "what does this region of the result depend on". The caller, the body, a closure as it is made and a closure as it
  is called all ask `source_ties`; no other code matches on `ResultSource` and a type together.
- `Ways.Same` holds only between two exact (invariant) regions that the declared signature writes. `source_ties` asserts it.
- `Stated`: a caller turns each into `regions.outlives(long, short, at)`; a body keeps the list as what it may assume. The body's list never
  goes into the solved constraints, else a body would prove itself right. The type is separate from a constraint for that reason.
- `Signed.params.len()` equals the count of the parameters of `of`; `state_contract` asserts it.

`Borrowck` (`borrowck.hype`): the field `ties: Vec[Tie]` and, from batch 9, `stated: Vec[Stated]`, both scratch, cleared by whoever fills them.
Batch 9 deletes the fields `sources` and `written` if nothing else reads them. From batch 10 `lent` and `taken` are one field:

```hype
/// The regions of what a value of a type parameter refers to, which the body does not see.
@derive(Copy)
pub(parent) struct ParamRegion { pub param: usize, pub lent: RegionId, pub taken: RegionId }
```

- One for each type parameter in scope, whether a value of it is handed over or not. A parameter that no signature hands over has both regions
  all the same, and what reaches the end of a universal region from them is an error unless the declared signature allows it.

Errors, `program/error/borrow_error.hype`:

```hype
    /// A result, given at `at`, through which a caller could store a shorter reference in what it reaches.
    ResultReaches(at: Location, reaches: Reached),

/// What a result reaches that a caller could change through it.
@derive(Copy, Eq)
pub enum Reached { Param(name: Symbol), Constant, Result }
```

- `Borrowck.holder_name` panics for a region of the result (`borrowck.hype:1175`), so a region of the result that is too long has its own error
  and never goes through it.

HIR, `hir.hype:115`:

```hype
export enum Borrow {
    Shared,
    Mutable,
    TwoPhase,
    /// What a `match` holds while a later value or a guard runs: a `&` whose place, and each reference it is
    /// reached through, stays as it is.
    Matched,
}
```

- Only `Lowerer.hold` makes a `Matched`. It prints as `&` in a `.mir`, so no expected file changes.

Traits, `program/vtable.hype` and `program/error/trait_error.hype`:

```hype
/// What keeps a trait from a `dyn`: a function, an associated type or a trait it builds on, and why.
@derive(Copy, Eq)
pub struct DynRefusal { pub at: DefId, pub why: DynWhy }

pub enum DynWhy {
    Generic, NoSelf, SelfType, Effect, Async,
    /// A trait it builds on takes `Self` as an argument.
    SelfInSuper,
    /// It has the associated type `item`, which the `dyn` does not state.
    AssocType(item: DefId),
}

pub fn dyn_refusal(program: &mut Program, dyn_ty: DynTy) -> Option[DynRefusal]

    // of `TraitError`
    /// An impl of `Destroy` for some arguments of its type alone: `ty` stands where a parameter of the impl's, there once, has to.
    DestroyOfSome(ty: TyId, at: Location),
    /// A bound of an impl of `Destroy` that its type does not state.
    DestroyAsksMore(bound: TraitRef, at: Location),
```

```
    // batches 18 and 19, in `program/stated_type.hype`
    /// That the associated type `item` is `ty`: `Item = i32` in a bound or a `dyn`.
    @derive(Copy, Eq, Hash)
    pub struct StatedType { pub item: DefId, pub ty: TyId }

    // of `DynTy`: one for each associated type that no bound of a supertrait states, in the order of `dyn_traits` and then as declared
    pub stated: ArgsId,
    // of `Bound`: a run of `Program.stated_types`
    pub stated: Run,

    // of `TraitError`
    /// `name` is no associated type of `trait_def` or of one it builds on.
    StatedUnknown(trait_def: DefId, name: Symbol, at: Location),
    /// It is stated already, here or by a supertrait's bound at `before`.
    StatedTwice(item: DefId, at: Location, before: Location),
    /// `item` of `ty` is `found`, and what is asked at `at` states `stated`.
    StatedOther(ty: TyId, item: DefId, found: TyId, stated: TyId, at: Location),
    /// What is stated names itself, straight or through another bound.
    StatedOfItself(item: DefId, at: Location),
```

- The table of refusals in `Program` holds `Option[DynRefusal]` by trait. Each answer is computed with every signature read: a signature still
  `Pending` or `Running` is a panic in `dyn_slots` and `find_dyn_refusal`, not a `continue`.

What comptime keeps, `machine.hype` and `machine/kept.hype`:

```hype
    /// `kept` are the types of the values in the blocks, each once.
    Constant(value: Constant, blocks: Vec[BlockData], kept: Vec[TyId]),
```

- The types come from the values that were reached, not from the static type, so a comptime `for` that makes the fields, and a `None`, are each
  answered for what is there. `moved_behind` goes.

The lowering, `mir/lower.hype`: a field `given: Vec[Given]` of `Lowerer`, pushed where a binding gets its place. The function `given()` goes.

C, `loans.h`:

```c
typedef enum { TIE_NONE, TIE_OUTLIVES, TIE_SAME } Tie;
/* How the region at `position` of the type of `source` relates to the result's region `of`. */
Tie source_tie(const Binding *source, size_t position, RegionInfo of);
```

- `relate_sources` and `promised` both read it. `permits` goes.
- `Instruction` gets `bool matched`, which `protect` alone sets, and `Loan` a copy of it.
- `static const Projection *step_out(const Projection *path)` in `access.c` gives the parent of a step, passing over a range that an index
  follows. `length`, `overlaps`, `overwritten` and `through_destructor` walk by it alone.

### Ownership graph

```
Borrowck                                       one for each body, dropped at its end
├─ borrows &Program, &Lowered, &Mir, &SameRegions   from the check of the body, for the whole run
├─ owns regions: Regions                       the constraints and what solves them
├─ owns loans: Table[Loan]                     (borrow: Borrow.Matched is a value in it)
├─ owns params: Vec[ParamRegion]
│  └─ handle RegionId → Regions
├─ owns ties: Vec[Tie], stated: Vec[Stated]    scratch, cleared by who fills them
│  └─ handle RegionId → Regions
└─ lends Signed                                 made for one call of state_contract, borrows from the caller's stack

Lowerer
├─ borrows &mut Program, &Hir
└─ owns given: Vec[Given]                      moved into Lowered at the end
   └─ handle LocalId → Lowered.mir

Program
└─ owns the table of refusals of `dyn`, by DefId → Option[DynRefusal]
   └─ handle DefId → the table of definitions in Program

Machine.result
└─ gives Returned.Constant, owned by the caller: value, blocks, kept: Vec[TyId]
```

C: everything of `Loans` is owned by its arena, which ends with the check of the function. `ParamRegions`, `Loan` and `Lifetime` point into it.

There is no shared ownership in this area's code today, in either compiler, and none is added. No thread boundary is crossed: one body is checked by
one thread, from its lowering to its errors.

### Call graph

```
Borrowck.run(&mut Program, &mut SameRegions, Body, &Lowered, …, &mut Vec[SemaError])          borrowck.hype
├─ Borrowck.lend_params(&mut self, Heap)                              fills params: every type parameter
├─ Borrowck.constrain(&mut self, Heap)
│  ├─ Borrowck.call(&mut self, Heap, Callee, OperandsId, Place, Point)
│  │  └─ state_contract(&Borrowck, Heap, &Signed, &mut Vec[Stated])   contract.hype, into the scratch
│  │     ├─ declared_regions(…)                                       program/regions.hype
│  │     └─ source_ties(&Program, ResultSource, TyId, TyId, ResultRegion, &mut Vec[Tie])
│  ├─ .Erase, .Own: source_ties(…) over the closure's captures
│  └─ Borrowck.lend(…)                                                a Matched before the first pointer makes a loan
├─ Regions.solve(…)
├─ Borrowck.check_signature(&self, Heap, &mut Vec[SemaError])         [fails: BorrowError]
│  ├─ state_contract(…)                                               into a list of its own, never into Regions
│  └─ for every region of the result and of each parameter: what it reaches that no Stated says
└─ Borrowck.check_loans(&self, Heap, &mut Vec[SemaError])             [fails: BorrowError]
   └─ forbids(&self, LoanId, Use, &LoanState) -> bool
      └─ conflicts(&self, Place, Place, Depth) -> bool                one cursor for each path

Lowerer.place_named(&mut self, Heap, ExprId) -> Place                 mir/lower.hype
├─ position(…)                                                        may run any code
├─ check_again(&mut self, Place, NodeId)                              the base, where a position is not inert
└─ check_step(…) or range_of(…)

Program.read_program(&mut self, ModuleId)                             program.hype
├─ read_declarations(…)
│  ├─ …, structs, lang_shapes                                         [fails: LangError]
│  ├─ trait_signatures(&mut Resolver)                                 new: the signature of each function of each trait
│  └─ trait_impls(&mut Resolver)
│     └─ destroy_impl(…)                                              [fails: TraitError]
├─ refuse_dyns(&mut Resolver, 0)                                      before any value is computed  [fails: TraitError]
└─ settle_values(&mut Resolver)

compute(…) -> Comptime                                                check/comptime_value.hype
├─ Machine.result(&self, &Program, TyId) -> Result[Returned, Unkept]
└─ is_copy(&mut Program, TyId, Run) of each `kept`                    [fails: ComptimeError.ComptimeMoved]
```

None of these does I/O, and none is on a path that runs per frame. `state_contract` runs once a call of the program that is compiled, so it fills a
list that `Borrowck` keeps and makes none of its own.

C, the same shape: `check_loans` → `constrain_call` → `relate_sources` → `source_tie`; `check_signature` → `promised` → `source_tie`;
`indexed` → `recheck` → `length_of`; `resolve_impls` → `check_header`; `dynamic_type` → `check_methods`.

### Module layout

| File | Holds |
|---|---|
| `borrowck/contract.hype` | new: `Tie`, `Ways`, `ResultRegion`, `Stated`, `Signed`, `source_ties`, `state_contract` |
| `borrowck/instance.hype` | `declared`, `param_region`; `known_by_params` goes in batch 9 |
| `borrowck.hype` | the run, the constraints, the loans, the errors |
| `loan_signature.c` | `source_tie` beside `promised` |

```
borrowck ──> borrowck/contract ──> borrowck/instance ──> program/regions ──> program/adt_region
   │                 └──────────> borrowck/regions
   └──> mir ──> hir
```

`contract` takes `&Borrowck` for its regions only as `instance` does today. That ring of `borrowck` and its parts is one unit; cutting it belongs to
`sema-bodies`. No new edge goes from `program/` to `borrowck/`.

### Decisions

- **The result is held to the body's contract as a parameter is.** The check goes over every universal region, the result's among them. Rust does so:
  ["if some universal region `'a` includes an element `end('b)`, then `'a: 'b` must be declared"](https://rustc-dev-guide.rust-lang.org/borrow-check/region-inference/lifetime-parameters.html),
  and Polonius has an undeclared relation between two placeholders [as an error](https://rust-lang.github.io/polonius/rules/relations.html).
  Refused: a check at the caller alone, as it reads only the signature.
- **An exact region of a parameter given by value is the source's own.** Without this the plain rule refuses `fn more(words: Vec[&Str]) -> Vec[&Str] { words }`,
  which is accepted and right today. It costs a caller nothing, since the value has left it. In Rust `Vec<&'a str> -> Vec<&'a str>` says it. My own reasoning, from
  [invariance](https://doc.rust-lang.org/reference/subtyping.html).
- **A closure's result is tied to the exact regions of its captures, and to those alone.** Refused: to all it captures, by which the loan of a captured local lasts as
  long as anything the closure gave. My own reasoning.
- **A contract is a list of `Stated`, made by one function for both sides.** C has this in part (`assume_contract`). Refused: bit sets with a loop to a fixed point,
  as today, a second algorithm beside the regions' own.
- **An impl that hides a type parameter is refused as a function is that takes it.** Rust closes the hole by the bound that every `Box<dyn Trait>` carries: its
  [default is `'static`](https://doc.rust-lang.org/reference/lifetime-elision.html#default-trait-object-lifetimes) and `T` must outlive it. Hype writes no such bound, so the
  trait's signature must show it. Cost: `impl[E: Error] From[E] for Box[dyn Error]` cannot be written; a function can.
- **An index is checked again; it is no loan.** Rust refuses the program: it lends the base while the index runs, so that
  ["the bounds check can't be invalidated using an expression like `x[1][{x = y; 2}]`"](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/expr/as_place.rs).
  Hype already checks an assignment's place again, and a loan would refuse `self.rows[1][self.step()]`, which is right and is written. Cost: a second comparison, only where the
  index runs code.
- **What is matched is held by a loan of a kind of its own.** Rust does the same with [fake borrows](https://github.com/rust-lang/rust/blob/master/compiler/rustc_mir_build/src/builder/matches/util.rs):
  a `&` of `*x` does not keep `x` from being assigned, so each prefix is lent too, and the error is [E0510](https://doc.rust-lang.org/error_codes/E0510.html). Here one loan is asked for
  every use, shallow or deep. The depth is still what the comparison of two places is given, as `compiler/hype/sema/AGENTS.md` has it, and no flag of its own. Refused: a plain `&` of each prefix, which refuses a guard that changes another field.
- **`&mut` data is refused by what the value is.** A `Global` or a `Constant` is data by any spelling. Only a literal asks whether a name stands there, since `&mut 5` is a new value.
- **What is lent as a `dyn` is no data.** The writer of constants goes on only where an array is given as a slice; else the lowering makes the value and its table, as C does. Refused: a link to a table in the data,
  which `ConstantWriter` has no form for, as tables are made for each instance once the types are known. My own reasoning.
- **A trait's `dyn` is judged before any value is computed**, with all signatures read. Refused: to read them on demand, which the reading of a signature that names the `dyn` waits on itself.
- **A supertrait that takes `Self` has no `dyn`**, as Rust's [E0038](https://doc.rust-lang.org/error_codes/E0038.html), "uses `Self` as a type parameter in the supertrait listing".
- **What comptime keeps is asked of the values.** `None` of an `Option[&Atomic[i32]]` is taken, as the document's own rule speaks of what the result refers to. Rust asks the value too:
  [a shared borrow of something with interior mutability](https://doc.rust-lang.org/reference/const_eval.html) is refused in a constant, and a `None` is not. C does it already.
- **An intrinsic that reads through a moved value moves it first.** Refused: to forbid the form, as `text.move().len()` is right for any other function.
- **A function does not give back a way to store in what its argument holds**, for good. Refused: a rule by which the reference inside lives as long as the one in the argument, as Rust's `fn first<'a, 'b>(self: &'a mut Names<'b>) -> &'a mut &'b str` says it, as nobody writes the lifetimes here and the rule would have to be known. Cost: no `first_mut` over a struct of references and no builder through `&mut Self` over one; such a type is taken and given by value, or has a type parameter in place of the `&Str`.
- **A destructor says what its type says, as in Rust, and a type's bounds hold until its value ends.** Three parts that need each other: the header of an `impl Destroy` has the type's own parameters and no bound the type does not state ([E0366](https://doc.rust-lang.org/error_codes/E0366.html), [E0367](https://doc.rust-lang.org/error_codes/E0367.html)); a type's bounds are held, lifetimes included, where a value of it is made, as rustc's
  [`prove_aggregate_predicates`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_borrowck/src/type_check/mod.rs) does; and a parameter in a bound that relates it to another type is exact. Rust has no third part: rustc 1.101 accepts `late.from = &short` on a value made with `&long`, and the destructor stores `short` where `long` stood. Refused: a bound
  with an argument forbidden to a destructor, smaller in both compilers, by which one that stores through a `P: Put[T]` can never be written; a check wherever a value ends, an error on a line where nothing is written. Cost: `A: Alloc` on 18 types of `core` and `std` and 18 headers, and no destructor for some arguments alone. A prototype of 110 lines in `hype` refuses the seven programs that read ended memory, passes the workspace's 720 tests, and shows no difference in the time of a check.
- **A `dyn` and a bound state an associated type, `dyn Iterator[Item = i32]` and `I: Iterator[Item = i32]`.** A `dyn` states each one its trait and those it builds on have, less those that a supertrait's bound states, as Rust asks with [E0191](https://doc.rust-lang.org/error_codes/E0191.html); a bound may. Refused: no `dyn` for such a trait, by which `Iterator` has none; the `dyn` allowed and only refused in a generic call, a case of its own to know; the `dyn` alone, as whoever has the syntax there looks for it in a bound.
  Cost: new syntax in both compilers and the grammars, and a fact the solver has to know wherever a type is made plain.
- **A function that takes `self` by value never keeps a trait from having a `dyn`, whatever its own parameters are**, as it is not called through one: `Iterator.map[R]`. As in Rust, where [a receiver of type `Self`](https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility) implies `Self: Sized`, which takes a function out. Refused: an error for the parameters all the same, as today, by which `map`, `zip` and `collect` take the `dyn` from `Iterator`.
- **A reference in a stated type has the lifetimes an associated type has**: of the type that implements the trait in a bound, and of the `dyn` in a `dyn`, one and exact. `I: Iterator[Item = &u8]` says the shape of what `next` gives, and how long it lives is `I`'s matter. Refused: any lifetime, as of a reference that a bound writes as an argument, which no `Iterator` could give. It follows from `docs/DESIGN.md:606` and `:613`. My own reasoning.
- **What is stated is kept beside the trait's arguments, by position and not by name**, so two ways to write one `dyn` are one type. Refused: more arguments in `args`, by which every reader that counts a trait's parameters has to tell the two apart.
- **A closure in an `extern fn` with a body is refused where it calls an external function that `uses` an effect**, but under a `with` of the body's own, whose implementation it holds. No implementation is passed by C, so nothing would keep the closure in the function. Refused: the closure allowed and held in the body, a second way to tell that one is held, for this case alone. Cost: now and then a small closure is written out.
- **`${n:05}` writes zeros before the digits**, `00007` and `-0007`, for a number in any form: `${b:02x}`, `${x:08.2}`. C, [Rust](https://doc.rust-lang.org/std/fmt/#sign0), [Python](https://docs.python.org/3/library/string.html#format-specification-mini-language), Java, Go and C# all read it so, and today it gives spaces with no word. An infinity and a NaN have spaces, as in C, since they have no digits. A width of `0` alone, and a zero before the width of what is no number, are errors, as neither says anything. Refused: an error for each, by which the form everybody knows is not there. Cost: one flag in the pieces of a number.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

Each batch changes both compilers where both are wrong, with one case in the shared suites, and the two give one text for one error. The bootstrap writes the expected files
(`HYPE_BLESS=1 cargo gate-test <name>` in `tests/harness`), and `gate-self` holds `hype` to them. No existing message of a `.err` changes, except where an item says so. `hype` stays buildable
by the bootstrap after each batch: a count over the repository found nothing that batches 2, 6, 10, 11 and 16 refuse. For batches 4, 5, 12 and 14 nothing was counted, so there the build of `hype` is what tells. Batch 1 refuses nothing that is accepted.

Each case below is one package. "Refused" cases end in `tests/check/*.err`, with the place given; "accepted" ones in `tests/run/*.out`, with the status.

#### soundness-1. An array given as a `dyn` is no data
Files: `mir/constant_writer.hype`, `check/traits.hype`, `tests/run/show.hype`, `tests/run/constant_tables.hype`, `tests/check/err_dyn.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `mir/constant_writer.hype:99`: a `&[…]` of constants that becomes a `&dyn Trait` inside a larger constant that is itself lent by `&` is written as data with the array's length where the table of the `dyn` belongs, so a call through it jumps to a wrong address and the program ends by signal 11. `hype` alone; C is right (`promotable`, `constants.c:45`). The arm `.Unsize(array)` of
      `ConstantWriter.write` asks whether the type it comes from is an array, and never what it goes to. Target: it goes on only where the pointee of `ty`, the type of `expr`, is `.Slice(..)`, and else fails with `NotConstant`. This closes it for a named constant too: `&[&ROW]` and `&[LENT]`, where `LENT` is itself a `&Array[i32, 3]`, come through the same arm and end by signal 11 today.
      A `fn` cannot come through it: its source is a closure, which the arm refuses already.
      Test: in `show.hype`, a text whose only piece is an array of constants, `"${["abc"]}"`, gives `["abc"]`. In `constant_tables.hype`, with `trait Shape { fn sides(self: &Self) -> i32 }` implemented for `Array[i32, 3]` as `self[0]` and `fn sides(shapes: &[&dyn Shape]) -> i32 { shapes[0].sides() }`: `sides(&[&[4_i32, 5, 6]])` gives 4; `sides(&[&ROW])` of
      `comptime ROW = [7_i32, 8, 9]` gives 7; `sides(&[LENT])` of `comptime LENT: &Array[i32, 3] = &[10, 11, 12]` gives 10. Controls beside them: `&[&[1_i32, 2], &[3]]` for a `&[&[i32]]` is still data, which a function gives back, and its second row's length is 1; `"${1_i32} ${["abc"]}"` gives `1 ["abc"]`.
- [ ] `check/traits.hype:594`: with `fn side(shape: &dyn Shape)`, `side(&[4, 5, 6])` gives a second error, "`{error}` does not implement `Shape`", after the one that a number needs a type. The type hidden is noted while the numbers have none; it is the error by the time `settle_hidings` asks for its trait, which passes over an error in the arguments of the `dyn` and not over one in the hidden type.
      C tells the first alone. Target: `settle_hidings` goes on to the next where the resolved type `holds_error`, as `goal_of` does for a bound; `settle_crossings` (`check/traits.hype:623`) has the same gap by reading and gets the same line. Test: in `err_dyn.hype`, `side(&[4, 5, 6])` gives one error, the one of the number, at `4`; the same for a `&(dyn Shape + Send)`. `side(&[4_u8, 5])`, whose type has no impl, is still refused.

#### soundness-2. A result gives no way to store in what a parameter holds
Files: `borrowck.hype`, `borrowck/contract.hype`, `program/error/borrow_error.hype`, `loan_signature.c`, `loan_call.c`, `loans.c`, `loans.h`, `docs/DESIGN.md`, `tests/check/err_from.hype`, `tests/run/borrowed_fields.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `borrowck.hype:1007`, `loan_signature.c:298`: the walk over what a body may not store starts at the first parameter, so a region of the result that must outlive a parameter's, another of the result's or constant data is never
      reported. Target: both loops start at the result (slot 0), less the positions that a type parameter or an associated type gives (`param_region`; `BY_PARAMETER`, `BY_ASSOCIATION`), and report `BorrowError.ResultReaches`:
      "the result reaches what `self` holds, through which a caller could store a shorter reference there, and no signature can show that". In C, `violation` gets the same three cases.
      Test: in `err_from.hype`, each refused at the expression that gives the result: `fn first_mut(self: &mut Self) -> &mut &Str { &mut self.first }` of `struct Names { first: &Str }`; `fn skip(self: &mut Self, count: usize) -> &mut Self` of `struct Parser { text: &Str, at: usize }`;
      `fn view(m: &Mutex[&i64]) -> &Mutex[&i64] { m }`; `fn same(v: &mut &i64) -> &mut &i64 { v }`. Accepted, in `borrowed_fields.hype`: the same `first` and `skip` with a type parameter, `struct Names[T] { first: T }` and `fn first_mut(self: &mut Self) -> &mut T`, and a `fn first(self: &Self) -> &Str`; the program reads
      back what it stored. A caller of `Names[&Str]` that stores a text of an inner block and reads it after is refused, as today.
- [ ] `borrowck.hype:912`, `loan_call.c:171`, `loan_signature.c:30`: with the walk above, a function that gives back a parameter it was given by value would be refused, since the caller and the body are told one direction only. Target: `source_ties` and `source_tie` give `Same` for an exact written region
      of the result and an exact one of a source given by value; the caller relates both ways and the body may assume both. `source_regions` goes.
      Test: accepted with status 0: `fn more(words: Vec[&Str]) -> Vec[&Str] { words }`, `fn passed(shape: Box[dyn Shape]) -> Box[dyn Shape] { shape }`, and a `more` that pushes `"end"` first. Refused at the caller: `let all = more(words)`, then `all.push(short.as_str())` of a `short` that ends before `all` is read.
- [ ] `borrowck.hype:379`, `borrowck.hype:414`, `borrowck.hype:1244`, `loans.c:207`: a closure that gives back a `&mut &i64` it captured is made and called with the same one-way relation, so `put(call(|| lent), &near)` stores a reference that ends. Target: as a closure becomes a `fn`, and in the closure's own body, the exact regions of
      its result are one with the exact regions of its captures (`source_ties` over `captures(...)`, starting from covariant); the others as today.
      Test: refused in `err_from.hype`: with `fn call[T](f: &fn() -> T) -> T { f() }`, `put(call(|| lent), &near)` where `near` ends before `lent` is read, at `&near`. Accepted: the same with a `near` that outlives `lent`; and a closure that gives a `&i64` of a captured local, after which the local is changed.
- [ ] `borrowck/contract.hype`: the neighbours of the four functions have no case. Test, refused in `err_from.hype`: `impl First for Names` of `trait First { fn first_mut(self: &mut Self) -> &mut &Str }`, at the result; `fn new(out: &mut Vec[&Str]) -> Self` of `struct Collector { out: &mut Vec[&Str] }`, in the words of today; `fn joined(a: &mut &Str, b: &mut &Str) -> &mut &Str from a { b }`, at `b`. Accepted in `borrowed_fields.hype`: `fn sorted(words: &Vec[&Str]) -> Vec[&Str]`, and `struct Collector[T] { out: &mut Vec[T] }` with its `new`, which prints what it collected.
- [ ] `docs/DESIGN.md:635`: the document says that no signature could show a stored reference and does not speak of the result. Target: the sentence of batch 2 in section 2. Test: none, a document.

#### soundness-3. An index is checked against what stands there
Files: `mir/lower.hype`, `compiler/c/src/sema/bounds.c`, `docs/DESIGN.md`, `tests/run/panic_index_nested_changed.hype`, `tests/run/panic_index_nested_written.hype`, `tests/run/index_of_own_base.hype`, `tests/mir/`
Needs: nothing      Waits for the owner: nothing
- [ ] `mir/lower.hype:2762`, `mir/lower.hype:2768`, `bounds.c:88`: `xs[0..3][{ xs = &short 2 }]` checks the range in the old `xs`, runs the index, which puts a shorter slice there, and reads by the unchecked range. Both compilers read past the end, and `rows[2][{ rows = &mut short 1 }] = 7` writes there. Target: where a position is not inert,
      `check_again(base, node)` runs after the positions and before the last step is checked. In C `recheck(b, base, e)` before each `length_of`, under the same `!inert(arg)`, so the two print one `.mir`.
      Test: new `tests/run/panic_index_nested_changed.hype`, whose `main` prints `3` and then reads `xs[0..3][{ xs = &short 2 }]`: "panic: index out of bounds" on the line of the read, status 101. The write is a second file, `panic_index_nested_written.hype`, with the same end. Accepted, in a third file `index_of_own_base.hype`:
      `self.rows[1][self.step()]`, where `step` changes a counter of `self`, gives 3. One `.mir` holds that `xs[0][n]` has no second check.
- [ ] `docs/DESIGN.md:298`: the order says that a place is evaluated first, and not what the check sees. Target: the sentence of batch 3. Test: none, a document.

#### soundness-4. What is matched stays where it is
Files: `hir.hype`, `mir.hype`, `mir/lower.hype`, `mir/constant_writer.hype`, `borrowck.hype`, `arms.c`, `loans.c`, `loans.h`, `access.c`, `docs/DESIGN.md`, `tests/check/err_matches.hype`, `tests/run/guarded_patterns.hype`, `compiler/hype/sema/AGENTS.md`
Needs: sema-bodies-2, for the third item      Waits for the owner: nothing
- [ ] `mir/lower.hype:2005`, `borrowck.hype:1730`, `arms.c:130`, `access.c:16`: what is matched is held by a plain `&`, and an assignment to a reference on its path is a shallow use that such a loan allows. So a guard may write `r = &mut other`, and the arm reads a payload of the wrong variant. Target: `Borrow.Matched`, made by `hold`; in `forbids`
      a shallow use counts as a deep one against it. In C `matched` on the instruction: `access_place` asks `overlaps` as for a deep use against it, so the exit at a `DEREF_PATH` for `ASSIGN` and `END` is not taken, and still tells the use as it is.
      Test: refused in `changes` and `later` of `err_matches.hype`, each at the assignment: `match rows[2], { rows = &short 1_u8 } { row, _ => row[0] }`; `match r.of { .Num(n) if { r = &mut b true } => …, _ => … }`; `match *r` with `r` assigned in the guard; `match held.inner.kind` where `inner` is a `&mut` field and the guard assigns it.
      Accepted in `guarded_patterns.hype`: `match a.kind { .Num(n) if { a.count += 1 n > 0 } => n + a.count, _ => 0 }` of `n` 5 and `count` 0 gives 6.
- [ ] `borrowck.hype:567`, `loans.c:111`: no loan at all is made of a place behind a raw pointer, so the pointer itself may be assigned while `(*p).kind` is matched. Target: a `Matched` lends the part of the path before the first raw pointer's step. Test: refused: `unsafe { match (*p).kind { .Num(n) if { p = other true } => n, _ => 0 } }`, at `p = other`. Accepted: a guard that writes
      `(*p).count`, as the pointer's own rules have it.
- [ ] `mir/lower.hype:837`: with a slice as what is matched, `match text[0..6], shorten(&mut text)` is held by nothing in `hype`, since `is_read` does not know `.Slice` and the compiler panics first. sema-bodies-2 adds the arm. Target here: only the test. Test: refused in `later`, at `shorten(&mut text)`, as C does today.
- [ ] `docs/DESIGN.md:708`, `docs/DESIGN.md:710`: Target: the sentence of batch 4. Test: none, a document.
- [ ] `compiler/hype/sema/AGENTS.md:99`: the decisions on loans do not say how what is matched is held. Target: under "Mir", the decision "What is matched is held by a loan of a kind of its own" of section 2. Test: none, a document.

#### soundness-5. Two paths are compared step by step
Files: `borrowck.hype`, `access.c`, `tests/check/err_borrows.hype`
Needs: soundness-4 (same functions)      Waits for the owner: nothing
- [ ] `borrowck.hype:1648`, `borrowck.hype:1682`, `access.c:9`: `xs[0..2][0]` has one step more than `xs[0]` and names the same element. Whether a loan lies behind the place used is told by the *count* of steps, so an assignment to `xs[0]` is allowed while `xs[0..2][0].as_str()` is still read. Target: `conflicts` walks both paths with a cursor each, passing over a `Range` that
      another position follows, and hands the cursor in `lent` where `used` ends to `Shallow` and to `is_destroyed_through`. In C all four functions step by `step_out`.
      Test: refused in `err_borrows.hype` beside `element_replaced`: `mut xs = [&mut a, &mut b]`, `let r = xs[0..2][0].as_str()`, `*xs[0] = String…`, `show(r)`, at the assignment; and `let r = &xs[0].of.first`, `xs[0..2][0] = Emptying(of: &mut c)`, `show(r)` with a destructor, at the assignment. Accepted: both with `r` read before the assignment. A unit test in `borrowck.hype` over a table: each pair of
      {field, other field, index, range, range then index, deref} with each depth, the answer written out.

#### soundness-6. A destructor says what its type says
Files: `resolve/traits.hype`, `program/error/trait_error.hype`, `program/regions.hype`, `borrowck.hype`, `borrowck/same_regions.hype`, `conformance.c`, `variance.c`, `same_regions.c`, `loans.c`, `library/core/src/{arena,box,deque,map,ordered_map,set,string,vec}.hype`, `library/std/src/channel.hype`, `docs/DESIGN.md`, `tests/check/err_destroy.hype`, `tests/check/err_async_tasks.hype`, `tests/run/destroy.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `library/core/src/`, `library/std/src/channel.hype`: `Arena`, `Box`, `Deque` and its two iterators, `Map`, `OrderedMap` and its three, `Set`, `Among`, `Union`, `String`, `Vec`, `Drain`, `Channel` and its `State` do not state that `A` is an `Alloc`, which their destructors ask. Target: each states `A: Alloc`, and so do the 18 headers that name them, as `unsafe impl[T: Send, A: Alloc + Send] Send for Vec[T, A]`. Test: those there are; `err_async_tasks` quotes a header of `Channel` and is blessed anew.
- [ ] `resolve/traits.hype:770`, `conformance.c:243`: `impl[T: Copy] Destroy for Late[T, T]`, of `struct Late[A, B] { from: A, to: &mut B }`, writes `*self.to = self.from` where the value ends. No call is checked, so `A` and `B` may have different lifetimes, and a text that ended is read. Target: `destroy_impl` holds each type argument of the header to a parameter of the impl's that stands there once (`DestroyOfSome`), and each bound of the impl to one that
      the type states of the same parameters, a supertrait of a stated one included (`DestroyAsksMore`).
      Test: refused in `err_destroy.hype`: the impl above, at the second `T`; `impl Destroy for Tagged[i64]`; `impl[T: Show] Destroy for Held[T]` of a `struct Held[T]`, at the bound. Accepted: the same of a `struct Held[T: Show]`, and with the parameters under other names. In `tests/run/destroy.hype` the destructor of `Tagged[i64]` becomes one of a `struct Tagged { tag: i64, … }`, and the line on an impl for some arguments goes.
- [ ] `borrowck/same_regions.hype:228`, `borrowck.hype:424`, `same_regions.c:484`: what the bounds make one is asked of calls and of what a `dyn` hides, and not where a struct or a variant is made, so `Late(from: &short, sink: Slot(to: &mut kept))` of `struct Late[T: Copy, P: Put[T]]` is accepted, and its destructor stores `short` in `kept`. Target: `read` and `check_same` take an `.Aggregate` and a `.Variant` of a type with arguments as a call of it, and the borrow check joins
      the regions of its arguments there; C alike in `plan_regions` and `join_call`.
      Test: refused in `err_destroy.hype`, at `&short`: the program above; a variant `Late.Held(…)` of an enum with the same bound; at the value, `struct Late[P: Put[View]]` of a `struct View { n: &u8 }`, with the words of today for a bound met for one reference alone. Accepted in `tests/run/destroy.hype`: the same with a `long`, which is read back.
- [ ] `program/regions.hype:55`, `variance.c:152`: a value made with a `&long` is moved to a variable whose lifetimes are shorter, and `late.from = &short` is accepted there, by which the bound no longer holds as the destructor runs. Target: `find_held_params` makes invariant each parameter that stands in a bound of the type with an argument beside `Self`, before it reports a mark that says nothing.
      Test: refused, at `&short`: `let first = Late(from: &long, …)`, `mut late = first.move()`, `late.from = &short`; the same with a `struct Late[T, S: Get[T]] { source: S, to: &mut T }` whose `source` is put anew. Accepted: `late.from = &other` of one that outlives `kept`. `@exact` on such a parameter is an error, as on one behind a `&mut`.
- [ ] `docs/DESIGN.md:146`, `:614`, `:769`: Target: the two sentences of batch 6. Test: none, a document.

#### soundness-7. Data known at compile time is not changed
Files: `check/place.hype`, `mir/lower.hype`, `machine.hype`, `machine/kept.hype`, `check/comptime_value.hype`, `program/ownership.hype`, `docs/DESIGN.md`, `tests/check/err_lent_constants.hype`, `tests/check/err_comptime_heap.hype`, `tests/run/comptime_heap.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `check/place.hype:417`: `widen(&mut T.attr(Size))` is accepted by `hype`, as the value is a `Global` but the node is a call and not a name. The program writes to memory that is only read and dies by signal 11. C refuses it. Target: `is_comptime` is true for `.Global` and `.Constant` whatever the node is; only a `.Literal` asks for `.Name` or `.Field`. The lowering of `.Ref` asserts that a place lent as `Mutable` or `TwoPhase` is not
      `is_of_data`. Test: refused in `changed` of `err_lent_constants.hype`: `widen(&mut T.attr(Size))`, `T.attr(Size).w = 2` and `&mut f.attr(Size)` in a `comptime for`, at the place. Accepted: `mut size = T.attr(Size)`, then `widen(&mut size)`; `&mut 5`.
- [ ] `check/comptime_value.hype:96`, `program/ownership.hype:48`: whether a kept result refers to what changes is asked of the static type, and a struct whose fields a `comptime for` makes shows none. `KEPT = fn(heap: Heap) -> Refs[P]`, with `b: Atomic[i32]` in `P`, is accepted and dies by signal 11; with the fields in the other order it is refused. Target: `Kept.reach` adds the element type of each block it keeps, once; `Returned.Constant`
      carries them; `compute` asks `is_copy` of each and reports `ComptimeMoved`. `moved_behind` goes.
      Test: refused in `err_comptime_heap.hype`, for both orders of the fields of `P`, with the type `Atomic[i32]` named. Accepted in `comptime_heap.hype`: `Refs` of a `P` with two `i32`, read back; a result `Option[&Atomic[i32]]` that is `None`.
- [ ] `program/ownership.hype:71`: the same walk panics on `struct Outer { inner: Option[&Gen[u8]], n: i32 }`, as it asks for the fields of a struct that is not filled yet (`program/adt.hype:95`). C accepts it. Target: the item above removes the walk. Test: accepted in `comptime_heap.hype`: `comptime KEPT = fn(heap: Heap) -> &Outer` with `inner: None` and `n: 1`; `KEPT.n` is 1.
- [ ] `docs/DESIGN.md:1090`: Target: the sentence of batch 7. Test: none, a document.

#### soundness-8. A table is made with every signature read
Files: `program.hype`, `resolve/traits.hype`, `resolve/dyn_types.hype`, `program/vtable.hype`, `program/instances.hype`, `tests/check/err_dyn.hype`, `tests/run/dyn.hype`, `compiler/hype/sema/AGENTS.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `program/vtable.hype:203`, `program.hype:823`: a value computed while the program is read makes a table while some functions of the trait have no signature yet. Those are left out, so a slot holds another function: `comptime SIZE = size()`, which calls `last` through a `&dyn Named`, gives 2 instead of 1. Target: `trait_signatures` reads the signature of each function of each trait in `read_declarations`, after `lang_shapes`
      and before `trait_impls`; `dyn_slots` and `find_dyn_refusal` panic on a signature that is `Pending` or `Running`, and pass over one with an error, which is told. Test: accepted in `tests/run/dyn.hype`: the trait `Named` with a default `more`, then `id`, then `last`; `struct Room { bytes: Array[u8, SIZE] }`; the program gives the 1 that `last` gives, at compile time and as it runs.
- [ ] `program.hype:824`: `refuse_dyns` runs after `settle_values`, so a wrong `dyn` in what a value computes is accepted by `hype` (`fn made() -> usize` in the trait), or ends the compiler in `assert_reported` (`fn map[T]`). Target: `refuse_dyns(…, 0)` stands between `read_declarations` and `settle_values`. Test: refused in `err_dyn.hype`, at the `dyn`, with the messages the file already has for `NoSelf` and `Generic`: both traits, each used
      through a `dyn` by a function that a `comptime` calls, whose value is the length of an array in a field.
- [ ] `program/instances.hype:111`: where `Reach.run` ends with nothing reported, the assertion says only that an error is missing. Target: the panic names the function reached. Test: none: it is a message of a broken compiler.
- [ ] `compiler/hype/sema/AGENTS.md:16`: no decision says when a `dyn` is judged. Target: under "Checking", the decision "A trait's `dyn` is judged before any value is computed" of section 2. Test: none, a document.

#### soundness-9. One contract for the caller and the body
Files: `borrowck/contract.hype`, `borrowck.hype`, `borrowck/instance.hype`, `compiler/hype/sema/AGENTS.md`
Needs: soundness-2      Waits for the owner: nothing
- [ ] `borrowck.hype:832`, `borrowck/instance.hype:63`, `borrowck.hype:1252`: what a signature states is worked out twice, with the same walk over `declared_regions` written out in each, and the two are kept alike by a comment. Batches 10 and 17 would each change both. Target: `state_contract` makes the list of `Stated`; `call` turns it into constraints, and `check_signature` walks it from each `long`. `known_by_params`, `know_source` and the loop to a
      fixed point go. No change of behaviour. Test: every existing `.err` and `.mir` is unchanged. A unit test in `contract.hype`: the list for `fn f[T](a: &mut Vec[T], b: T) -> &T from a`, written out, is the same for a call and for the body once the regions are renamed.
- [ ] `compiler/hype/sema/AGENTS.md:99`: nor do they say that a signature is read once for both sides. Target: under "Mir", the decision "A contract is a list of `Stated`" of section 2. Test: none, a document.

#### soundness-10. An impl tells what its trait tells
Files: `borrowck.hype`, `borrowck/contract.hype`, `loan_signature.c`, `loans.c`, `docs/DESIGN.md`, `tests/check/err_dyn_args.hype`, `tests/run/dyn_args.hype`
Needs: soundness-9      Waits for the owner: nothing
- [ ] `borrowck.hype:258`, `borrowck.hype:1054`, `loan_signature.c:271`, `loans.c:302`: `impl[T: Shape] Sink[T] for Shelf { fn put(self: &mut Self, x: T) { self.shapes.push(Box.new(self.heap, x.move())) } }` hides an `x` in a `dyn` of `self`, and the trait's `put` says nothing of it, so a caller drops what `x` refers to and the shelf reads it. The impl's own signature is asked, and not the trait's. The same for a value given as an associated type,
      `impl[T: Shape] Make[T] for Boxer { type Out = Box[dyn Shape] … }`. Target: every type parameter in scope has a `ParamRegion`; a universal region it reaches, the result's too, is an error unless the *declared* type writes a `dyn` or a `fn` there (`Written(hides: true)`) and the declared signature hands over a parameter with that type parameter in it. A closure keeps the rule it has.
      Test: refused in `err_dyn_args.hype`: both impls, at the value that is hidden, with the message for a parameter stored in another; an `impl[T: Shape] Sink[T]` that keeps a `Box[fn()]` over `x`. Accepted in `dyn_args.hype`, with what each prints: `impl[T] Sink[T] for Slot[T]`; `fn put[T: Shape](shelf: &mut Shelf, x: T)`, which stays refused at the caller where `x` ends first; `fn boxed(solid: Box[dyn Solid]) -> Box[dyn Base]`.
- [ ] `tests/check/err_dyn_args.hype`: nothing holds the form in a plain function, which both compilers refuse today: `fn f[T: Named](x: T, names: &mut Vec[&Str], heap: Heap)` that makes a `Box[dyn Named]` of `x` and pushes its `name()`. Target: the case, so that the item above does not lose it. Test: refused at the `push`, "`held` ends while a reference to it is still used".
- [ ] `docs/DESIGN.md:607`: Target: the sentence of batch 10. Test: none, a document.

#### soundness-11. Which trait has a `dyn`
Files: `program/vtable.hype`, `program/error/trait_error.hype`, `resolve/dyn_types.hype`, `dynamic.c`, `docs/DESIGN.md`, `tests/check/err_dyn.hype`
Needs: soundness-8      Waits for the owner: nothing
- [ ] `program/vtable.hype:231`, `dynamic.c:81`: `trait Both: Put[Self]` has a `dyn` in both compilers, whose table is of a `Put[dyn Both]` that no type implements. `hype` ends in an assertion, and C says at `build` that it "calls a function with no generated body". Target: `find_dyn_refusal` asks `names_self` of the arguments of each trait held after its first, and gives `DynWhy.SelfInSuper`: "`dyn Both` calls its trait's functions through a table, and
      `main.Both` builds on a trait of its own `Self`". C: the same question in `check_methods`. Test: refused in `err_dyn.hype`, at the `dyn`: `&mut dyn Both`, and a `trait Over: Both`. Accepted: `trait Both: Put[i64]`. The error for `Self` past `self` in a function keeps its words.
- [ ] `program/vtable.hype:233`, `dynamic.c:55`: a `&dyn Tagged` of `trait Tagged { type Tag … }` given to a generic function that names `X.Tag` panics `hype` (`mir/destroy.hype:136`); C takes it in `check` and says in `build` that a function with no generated body is called. Target: `DynWhy.AssocType`, "`dyn Tagged` does not say what its `Tag` is", with a note at the type; the same in C. Batch 18 gives the way to say it. Test: refused in `err_dyn.hype`, at the `dyn`, for the trait itself and for one that builds on it.
- [ ] `docs/DESIGN.md:771`: Target: the sentence of batches 8 and 11. Test: none, a document.

#### soundness-12. What a body was given and what it moved
Files: `mir/lower.hype`, `primitives.c`, `tests/check/err_withs.hype`, `tests/check/err_moves.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `mir/lower.hype:3113`: `given()` looks at the bindings when the body is done, and a `defer` that is lowered at two exits has overwritten the first place of a binding. So `defer say({ with Fs = Disk(at: 0) { Fs.with_each(|| Fs.read()) 2 } })` before a `return 1` is accepted by `hype` and refused by C. Target: `declare` and the two pushes to `elsewhere` push to the field `given`; `given()` goes. Test: refused in `err_withs.hype` with the `return`, at
      the same place and in the same words as without it, once and not twice.
- [ ] `mir/lower.hype:1807`, `mir/lower.hype:1741`, `primitives.c:267`, `mir.c:12`: `text.move().len()` compiles to a read behind `text` and forgets the move, so `let count = text.move().len()` and then `text.len()` is accepted by both. Target: `in_place` puts an `Operand.Move` in a temporary, and `size_of_value` and `align_of_value` evaluate their operand; in C the argument of an intrinsic that is a `TAKE` goes through `in_temp`. Test: refused at the second `text`:
      after `text.move().len()`, `text.move().as_ptr()` and `size_of_value(&text.move())`. Accepted: `text.len()` twice; and `text.move().len()` of a type with a destructor prints that the value ended before the next line. `.mir` files with such a move gain a temporary: bless and read them.

#### soundness-13. Reflection and bounds by what is meant
Files: `program/specialize.hype`, `resolve/reflection.hype`, `check/traits.hype`, `reflection.c`, `traits.c`, `tests/run/reflection.hype`, `tests/run/effects.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `program/specialize.hype:39`, `reflection.c:71`: a body that writes `(T).name` or `(T).is_number` is not seen to read a type's reflection, so it is compiled once with the parameter itself, and gives the wrong text: both compilers end with status 3. Target: `ParamsNamed.param_at(node)`, which goes through `.Paren`, is asked by the reads of a property and of a marker; C's `parameter_field` goes through `N_PAREN`. `read_of` panics where the type
      is still a parameter outside an instance, but for `declared_members`. Test: accepted in `reflection.hype`: `fn wrapped[T]() -> &Str { (T).name }` gives `i64` and `bool`, `((T)).is_number` gives `true` and `false`, and `(T).has(X)` what `T.has(X)` gives.
- [ ] `check/traits.hype:348`, `traits.c:139`: in an instance, the bounds of the hidden parameter of an effect are taken for the program's own. So in `fn read[T](x: &T, fake: &Fake) -> i64 uses Clock`, whose body has a `comptime for`, `fake.now()` calls `Clock.now` and not the method of `Fake`: -1 is expected and both give the clock's. Target: `bounds_on` passes over a bound whose trait `is_effect`, as `bounds_of` does over the bounds of
      an effect's parameter. Test: accepted in `effects.hype`: `fake.now()` is -1 under `with Clock = Other()` and under `with Clock = Fake(at: 7)`. A `T: Named` keeps its `name()` in the same body.

#### soundness-14. A closure holds the effect it needs, passed or not
Files: `check/effects.hype`, `check/closure.hype`, `effects.c`, `docs/DESIGN.md`, `tests/check/err_effect_references.hype`, `tests/check/err_called_by_c.hype`, `tests/check/called_by_c.hype`, `tests/run/effects.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `check/effects.hype:236`, `effects.c:300`: a closure that calls an `unsafe extern fn … uses Out` captures nothing, as nothing is passed. So `fn made(heap: Heap) -> Box[fn(i32)] uses Out { Box.new(heap, |n| says(n)) }` gives out a function that prints wherever it is called, with no `uses` to show it. Both compilers take it, seen by a run; over a Hype function that `uses Out` both refuse the same. Target: with a binding in force inside a closure, `capture` holds it for `.Nothing` too, and nothing is
      passed; with none, in an `extern fn` with a body, the closure is an error: "no `Out` is in force in a function that C calls, for this closure to hold". That is Hype's alone, as C leaves out each file with a function that C calls. C: the same capture at `EXTERNAL_EFFECT`. Test: refused in `err_effect_references.hype`, at the closure, for `says` and for a Hype function `wraps`, in the same words. Accepted in `effects.hype`: `fn made() -> …` in which the closure is called before the function ends, and a `Box[fn(i32) uses dyn Out]`. In `err_called_by_c.hype`: refused, the closure `|m| unsafe { says(m) }` in an `extern fn called(n: i32) uses Out`; accepted in `called_by_c.hype`, the same under a `with Out = Quiet()`, and `says(n)` called by the body itself.
- [ ] `docs/DESIGN.md:67`: Target: the sentence of batch 14. Test: none, a document.

#### soundness-15. What the compiler calls is plain, and what `@exact` is for
Files: `resolve/lang.hype`, `lang_shape.c`, `docs/DESIGN.md`, `tests/check/err_lang.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `resolve/lang.hype:210`, `lang_shape.c:549`: an operator's trait may have an `unsafe fn add`, and then `a + b` runs `unsafe` code with no `unsafe` written. `is_box_get` and `is_parse_number` ask one of the two and not the other. Target: `is_callable(signature: Signature) -> bool`, safe and not `async`, is asked once for every function that a shape names, `is_runtime_typed` too; in C `trait_shape` asks for `unsafe` as the check of a function does. C leaves out each file with the word `async`, so that half is Hype's alone. Test: refused in
      `err_lang.hype`, at the item, with the message for a wrong shape: `unsafe fn add`, and an `unsafe` function for `box_get`. An `async fn` for `box_get` goes to `err_async_lang.hype`, a case of Hype alone. Every shape of `core` is accepted as it stands.
- [ ] `docs/DESIGN.md:614`: the example is `struct Mutex[@exact T] { word: u64, value: T }` "for a type that changes a `T` through a `&`", and line 255 calls such a change undefined for every type but `core`'s own. Read together they tell a package to write what it may not. Target: the wording of batch 15, after `State` in `library/std/src/monitor.hype:16`. `@exact` stays for every package. Test: none, a document.

#### soundness-16. A zero before a width is written
Files: `library/core/src/fmt.hype`, `check/format.hype`, `format.c`, `docs/DESIGN.md`, `tests/check/err_fmt.hype`, `tests/run/show.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `check/format.hype:43`, `format.c:43`, `core/fmt.hype:104`: `${7:05}` gives `[    7]`. Target: `enum Fill { Spaces, Zeros }` beside the width in the pieces of a number, `Zeros` where the width is written with one `0` before it. The sign is written first, then the zeros, then the digits; an infinity and a NaN are filled with spaces. `Format.read` and `read_format` refuse a width of `0`, one with two zeros before it, and a zero for a text, a `char`, a `bool` or a value with `Show`, in the words for a wrong format.
      Test, in `tests/run/show.hype`: `7` by `05` is `00007`, `-7` is `-0007`, `-3.14159` by `08.2` is `-0003.14`, `255` by `04x` is `00ff`, `1234` by `02` is `1234`, the least `i64` by `030` has 30 characters, an infinity by `06` is `   inf`. In `err_fmt.hype`: `${n:0}`, `${n:005}`, `${text:05}`. `.0`, `.02` and `10` stay right.
- [ ] `docs/DESIGN.md:889`: Target: the sentence of batch 16. Test: none, a document.

#### soundness-18. A `dyn` states its associated types
Files: `compiler/hype/syntax/src/{node,parser/expression}.hype`, `compiler/hype/fmt/src/formatter/expression.hype`, `program/ty.hype`, `program/stated_type.hype` (new), `program/{solve,subst,vtable,regions,names,cpp_names}.hype`, `program/error/trait_error.hype`, `resolve/{types,dyn_types,type_names}.hype`, `check/fit.hype`, `borrowck/same_regions.hype`, `compiler/c/src/syntax/`, `compiler/c/src/sema/{dynamic,traits,associated,same_regions}.c`, `editors/`, `docs/DESIGN.md`, `tests/syntax/`, `tests/fmt/`, `tests/check/err_dyn.hype`, `tests/run/dyn_args.hype`
Needs: soundness-8, soundness-11, sema-tables-8      Waits for the owner: nothing
- [ ] `parser/expression.hype`, the C parser, `editors/`: `dyn Tagged[Tag = i32]` is "an assignment gives no value". Target: in the brackets after a name, `NAME = type` is a node `StatedType(name, value)`, after every argument that has none. Where the brackets are not a trait's in a `dyn` or a bound, the resolver says "only a trait's associated type is stated". The formatter writes one space on each side of the `=`. The grammars take it.
      Test: `tests/syntax/` with one, two, and one after an argument; refused: one before an argument, `xs[i = 1]` in a body and `Vec[T = u8]`, in the new words. `tests/fmt/` with one that has to be broken over lines.
- [ ] `program/ty.hype:100`, `resolve/dyn_types.hype`: a `DynTy` has no room for it. Target: `stated`, filled in order whatever order it is written in, each held to the bounds and the marks of the associated type. One missing is `DynWhy.AssocType`; `StatedUnknown` and `StatedTwice` as declared. `subst` puts in for the parameters in it, `names` and `type_names` print it.
      Test: refused in `err_dyn.hype`: nothing stated, an unknown name, one stated twice, an `i32` where `type Tag: Named` asks for a `Named`. Accepted: `dyn Two[B = u8, A = i32]` given where `dyn Two[A = i32, B = u8]` is taken; a `dyn Tagged[Tag = T]` in a generic function.
- [ ] `program/solve.hype:1276`, `check/fit.hype`, `associated.c`: Target: `normalize` of an associated type of a `dyn` gives what is stated, and a reference to a `Crate` is taken as a `dyn Tagged[Tag = i32]` only where `Crate`'s `Tag` is an `i32`, else `StatedOther`; from a `dyn` to one of a supertrait the two state the same. Test: the program of batch 11's second item is accepted with `[Tag = i32]` and gives 0; a `Crate` whose `Tag` is an `i64` is refused at the reference; a `dyn Sub[Tag = i32]` as a `dyn Tagged[Tag = i32]`.
- [ ] `program/vtable.hype:256`, `dynamic.c:55`: a function that names `Self.Item` past its `self`, and one that takes `self` by value and has parameters of its own, take the `dyn` from the trait. Target: `names_self` passes over an associated type of `Self`, and `dyn_why` asks for a `self` by value before it counts parameters. C alike. Test, in `tests/run/dyn_args.hype`: `fn total(it: &mut dyn Iterator[Item = i32]) -> i32` over `next()`, given 1, 2 and 3: 6; `count()` of the rest: 0; the same function given a filtered iterator. Refused: `it.map(…)` through the `dyn`, in the words of today
      for a `self` by value; a trait whose `fn put[T](self: &mut Self, value: T)` has parameters of its own.
- [ ] `borrowck/same_regions.hype`, `program/regions.hype`, `same_regions.c`: Target: the regions of a stated type are regions of the `dyn`, invariant, and `erased` makes them one with those the implementing type gives. Test: refused: `it.next()` of a `dyn Iterator[Item = &u8]` over a list that ends, kept past it. Accepted: kept while the list lives and the iterator is gone.
- [ ] `docs/DESIGN.md:771`: Target: the sentence of batch 18. Test: none, a document.

#### soundness-19. A bound states an associated type
Files: `program/{trait_ref,stated_type,solve}.hype`, `program.hype`, `resolve/{traits,types}.hype`, `check/traits.hype`, `program/error/trait_error.hype`, `compiler/c/src/sema/{traits,associated,conformance}.c`, `docs/DESIGN.md`, `tests/check/err_type_bounds.hype`, `tests/run/type_bounds.hype`
Needs: soundness-18      Waits for the owner: nothing
- [ ] `program/trait_ref.hype:17`, `resolve/traits.hype:390`: Target: a `Bound` has the run `stated`, read wherever a bound is written: of a parameter, of a trait it builds on, of an associated type. `StatedOfItself` for `I: Iterator[Item = Option[I.Item]]` and for two bounds that state each other's, found by going from one to the next, at most as many steps as there are bounds. Two bounds of one parameter that state two types are `StatedTwice`.
      Test, in `err_type_bounds.hype`: each of those.
- [ ] `program/solve.hype:1194`, `associated.c`: Target: in the scope of the bound `normalize_in` gives the stated type for `I.Item`, and one that a supertrait's bound states for whoever has the trait. Test, in `tests/run/type_bounds.hype`: `fn total[I: Iterator[Item = i32]](it: &mut I) -> i32` adds what `next()` gives: 6 of 1, 2 and 3; of a `trait Numbers: Iterator[Item = i32]`, `fn all[N: Numbers](…)` adds alike, and a `dyn Numbers` is written with nothing stated.
- [ ] `check/traits.hype:348`, `conformance.c`: Target: a call holds `I.Item` to what is stated, after the trait itself, and infers from it: with `fn first[T, I: Iterator[Item = T]](it: &mut I) -> Option[T]`, `T` is what `I` gives. An impl's function states no more than the trait's, and what its trait states is known in it. Test: `total` given an iterator of `i64` is `StatedOther` at the argument; `first` of an iterator of `u8` is an `Option[u8]`; refused: an impl whose function adds `[Item = i32]` to the trait's bound.
- [ ] `program/solve.hype`: whether two impls overlap goes by the headers alone, so two that differ in what a bound states still do. Test: refused: `impl[I: Iterator[Item = i32]] Total for I` beside `impl[I: Iterator[Item = i64]] Total for I`, in the words of today.
- [ ] `docs/DESIGN.md:760`: Target: the sentence of batch 19. Test: none, a document.
