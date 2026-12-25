# sema-tables: `Program`, reading of declarations, solver, layouts, instances

Paths with no folder in front are under `compiler/hype/sema/src/`. Line numbers are those of commit b7d0f43e.

## 1. Root causes

- **A bound is held on one way of growing and not on the others.** `fill` bounds the depth of a type's walk and not its breadth. The bound on a type's size is asked of an expression, a call and a goal, and not of a written type, a field or a constant. Depth past 128 is answered as "no" where it means "not known". A dozen lines then hang both compilers, or two impls that overlap pass.
- **The context of what is read is loose fields that each pass sets by hand.** `Resolver` has 26 fields, 12 of them are the scope, `enter` clears some and `away` saves others by name. A pass that forgets one reads a header with no parameters, no bounds or the condition of another item.
- **"Not read yet" looks like "nothing there".** `bounds[def]` is an empty run before it is read, and two `bool`s and an enum say together how far reading is. So an answer depends on the order of the items in a file. An instance that failed and one that nobody asked for are the same absent key.
- **`Program` is one struct of 114 public fields.** Every pass can write each of them. Nothing says which fields belong together, who fills them and when they are complete, and rows of one definition are pushed from seven places.
- **A question that is asked often has no table.** The items of a trait, the items of an impl, the impls of a type and the kind of a marker are each found by a scan or a chain of comparisons, written again at each place. The copies differ, and that is where a derive lost its trait's arguments and a second marker is silent.
- **The order of the modules is written nowhere.** `compiler/hype/sema/AGENTS.md` says why `sema` is one package, and `compiler/hype/AGENTS.md` that its modules use each other in a ring. Which module may use which is not said, and nothing checks it. So 149 of 168 files hang together, though five calls on demand are the whole recursion.

## 2. Target

### `Program`

One struct of 30 fields in place of 114. Fields are together where one module owns them, the same passes write them, and they are complete at the same moment. What is a type of its own today (`Types`, `Tables`, `Conditions`, `Options`, `LangItems`) stays a direct field: a second level would only make its path longer.

```
// program.hype
/// Everything known about the packages being compiled, and the one owner of it.
export struct Program {
    export heap: Heap,
    export target: Target,
    pub limits: Limits,
    export builds: Option[TestKind],
    pub options: Options,
    pub progress: Progress,
    export symbols: StrInterner,
    export paths: SliceInterner[Symbol],
    export sources: Sources,
    export types: Types,
    pub lang: LangItems,
    pub lang_shapes: LangShapes,
    pub conditions: Conditions,
    export defs: Defs,
    pub members: Members,
    pub adts: Adts,
    pub traits: Traits,
    pub solver: Solver,
    pub named: NamedValues,
    pub markers: Markers,
    pub intrinsics: Intrinsics,
    pub closures: Closures,
    pub layouts: Layouts,
    pub comptimes: Comptimes,
    pub data: Data,
    export instances: Instances,
    export tables: Tables,
    pub frames: Frames,
    pub told: Told,
    export editor: Option[Editor],
}
```

- Responsibility: owns the parts, and has the few functions that need more than one part (`declare`, `add_module`, `diagnostics`, `signature`, `location`).
- Invariant: a part is only made by `Program.new`. Enforced by each part having a private field.

What other packages and areas call, beside what is there today:

```
export fn add_module(self: &mut Self, package: PackageId, path: &[&Str], file: SourceFile, ast: Ast) -> ModuleId   // `front` parses it before
export fn known_tree(self: &mut Self, file: &SourceFile) -> Option[Ast]
export fn unreadable(self: &Self) -> Unreadable                    // of `syntax/src/ast.hype`: how the caller has to parse
// types/layouts.hype
export fn known_layout(program: &Program, ty: TyId) -> Layout      // of a type a body that runs holds: panics where it has none, as today, and is exported
```

The parts:

```
// program/sources.hype
export struct Sources {
    export files: Table[SourceFile],
    pub asts: SideTable[SourceFile, Ast],
    export file_modules: SideTable[SourceFile, Option[ModuleId]],
    export packages: Table[Package],
    export core: Option[PackageId],
    workspaces: Map[FileId, Result[Workspace, Reported]],
    pub modules: Table[Module],
    trees: Trees,
    has_syntax_error: bool,
}
impl Sources {
    pub(parent) fn add_file(self: &mut Self, file: SourceFile, ast: Ast, module: Option[ModuleId]) -> FileId
    pub fn has_syntax_error(self: &Self) -> bool
}
```
- Responsibility: the text, the trees and the packages as they were handed over.
- `files`, `asts` and `file_modules` have a row for each file: `add_file` is the only way to push. `has_syntax_error` is set there, so `has_error` walks no tree.

```
// program/defs.hype
/// Every definition and `impl` block, what each declares, and what each states.
export struct Defs {
    rows: Table[Def],
    pub generics: SideTable[Def, Run],
    pub bounds: SideTable[Def, Lazy[Run]],
    pub signatures: SideTable[Def, Lazy[Signature]],
    pub struct_fields: SideTable[Def, Lazy[Run]],
    pub enum_variants: SideTable[Def, Lazy[Run]],
    pub bodies: SideTable[Def, Lazy[BodyState]],     // of a function, and of what an impl gives for an associated type
    pub comptimes: SideTable[Def, Lazy[Comptime]],
    pub type_names: SideTable[Def, Lazy[TyId]],
    pub generic_params: Vec[GenericParam],
    pub predicates: Vec[Bound],
    export impls: Table[ImplBlock],
    pub impl_generics: SideTable[ImplBlock, Run],
    pub impl_bounds: SideTable[ImplBlock, Run],
    pub specialized: Map[DefId, InstanceId],
    pub trait_fns: Map[DefId, Instance],
}
/// What came of the check of a body with nothing wrong in it. One with an error is `Err(Reported)`.
@derive(Copy, Eq)
pub enum BodyState {
    /// Its `Mir` is kept.
    Kept,
    /// It reflects on a parameter, so each instance is checked by itself.
    OfEachInstance,
}
/// What a definition is that no item of a file declares, which says what it takes over.
pub enum Made {
    /// The body of one instance: its original's function of the trait, with the arguments put in.
    Copy(of: InstanceId, trait_fn: Option[Instance]),
    /// The fields of a derived struct for one list of arguments.
    Shape(of: InstanceId),
    /// A `comptime` binding or condition in the body or the members of `owner`.
    Computed(owner: Option[DefId]),
    Closure(owner: DefId),
    /// What starts an executable or runs its tests.
    Start,
}
impl Defs {
    /// Adds a definition with a row in every table: nothing read yet.
    pub(parent) fn declare(self: &mut Self, def: Def) -> DefId
    /// As `declare`, of one with no generic parameters and no bounds, which are done.
    pub(parent) fn make(self: &mut Self, def: Def, of: Made) -> DefId
    pub(parent) fn declare_impl(self: &mut Self, block: ImplBlock) -> ImplId
    pub fn keep_bounds(self: &mut Self, bounds: &[Bound]) -> Run
    /// The bounds of `def`, which are read.
    pub fn bounds_of(self: &Self, def: DefId) -> &[Bound]
}
impl Index[DefId] for Defs { type Output = Def }     // `program.defs[def]` reads as today
impl IndexMut[DefId] for Defs { }
```
- Responsibility: one row a definition, whoever makes it.
- Every column has as many rows as `rows`: only `declare` pushes, and it pushes them all. A pass assigns and never pushes.
- A body that was left out as something else failed is `Err`, never `OfEachInstance`: the two are different cases of one value.
- A made definition has every fact its kind takes over: `make` matches `Made` with no wildcard.
- `keep_bounds(&[])` gives `NO_RUN`, so "no bounds" is one key.
- `bounds_of` panics on `Pending`: "not read yet" is never "none".

```
// program/members.hype
/// What is found by a name, in a type, a trait or an impl.
pub struct Members {
    methods: Map[OwnedName, DefId],
    constants: Map[OwnedName, DefId],
    pub field_defaults: Map[MemberKey, DefId],
    trait_items: Map[MemberKey, DefId],
    impl_items: Map[ImplItemKey, DefId],
    trait_functions: Vec[TraitFunction],
    /// The items of each trait, effect and impl of a trait, in the order written.
    items: Vec[DefId],
    trait_runs: Map[DefId, Run],
    impl_runs: Map[ImplId, Run],
    shared_effects: BitSet[Def],
}
pub struct TraitFunction { pub name: Symbol, pub of: DefId }
impl Members {
    pub fn item(self: &Self, of: DefId, name: Symbol) -> Option[DefId]
    pub fn impl_item(self: &Self, block: ImplId, name: Symbol) -> Option[DefId]
    pub fn items_of(self: &Self, of: DefId) -> &[DefId]
    pub fn items_of_impl(self: &Self, block: ImplId) -> &[DefId]
    pub fn method(self: &Self, owner: Owner, name: Symbol) -> Option[DefId]
    pub fn constant(self: &Self, owner: Owner, name: Symbol) -> Option[DefId]
    pub fn traits_with(self: &Self, name: Symbol) -> &[TraitFunction]
    pub fn is_shared_effect(self: &Self, effect: DefId) -> bool
    pub(parent) fn add_items(self: &mut Self, of: ItemsOf, items: &[(name: Symbol, def: DefId)])
}
```
- Responsibility: which items a trait or an impl has, and which one has a name.
- `items` and the maps hold the same items: `add_items` is the only writer of both. Order is the order written, on which the slots of a table rest.

```
// program/adts.hype
/// What structs and enums are made of.
pub struct Adts {
    pub fields: Vec[Field],
    pub variants: Vec[Variant],
    pub field_indices: Map[MemberKey, usize],
    pub variant_indices: Map[MemberKey, usize],
    pub must_close: Map[DefId, MustClose],
    pub non_exhaustive: BitSet[Def],
    pub destroys: Map[DefId, Destroys],
    pub regions: Map[DefId, AdtRegion],
    pub derived: BitSet[Def],
    pub shapes: Map[TyId, Shape],
}
// program/traits.hype
/// What declarations of traits, impls and effects state beside their bounds.
pub struct Traits {
    pub assoc_values: Map[DefId, Lazy[TyId]],
    pub bounded_assocs: Vec[BoundedAssoc],
    pub lacked_assocs: Set[ImplItemKey],
    pub unsized_assocs: Set[DefId],
    pub misfits: Set[DefId],
    pub unread_bounds: Vec[UnreadBound],
    pub used_effects: Map[DefId, Result[EffectsId, Reported]],
    pub effect_bounds: Map[DefId, usize],
    pub effect_defaults: Map[DefId, ImplId],
    pub dyn_refusals: Map[DefId, Option[DynRefusal]],   // `DynRefusal` is declared in `soundness`
}
// program/solver.hype
pub struct Solver {
    pub impls: ImplIndex,
    solutions: Map[Goal, Result[Source, Unmet]],
    assoc_walk: AssocWalk,
    /// What the parameters of the impl being tried stand for.
    bindings: Vec[Option[Arg]],
}
```
- `Adts` and `Traits` are complete at the end of reading, but for `shapes`, a shape's `fields` and `field_indices`, and `dyn_refusals`, which are found on demand.
- `Solver.solutions` holds answers found after `impls` is whole: `Solver.set_impls(ImplIndex)` clears it, so no caller has to.

```
// program/impl_index.hype
/// The impls of every trait, found by the head of their `Self`.
pub struct ImplIndex { rows: Vec[ImplRow], refused: BitSet[ImplBlock] }
@derive(Copy)
pub struct ImplRow { pub trait_def: DefId, pub head: TyHead, pub block: ImplId }
/// The outermost constructor of a type.
@derive(Copy, Eq, Ord)
pub enum TyHead {
    /// A parameter, or an associated type that is not known: any type may stand there.
    Any,
    Adt(def: DefId),
    Dyn(def: DefId),
    Closure(def: DefId),
    /// A type with no parts, as `u8` or `Str`: interned, so its id is its head.
    Leaf(ty: TyId),
    Ref(mutability: Mutability),
    Ptr(mutability: Mutability),
    Tuple(count: usize),
    Slice,
    ArrayTy,
    Fn,
    ExternFn,
}
impl ImplIndex {
    pub fn new(rows: Vec[ImplRow], refused: BitSet[ImplBlock]) -> ImplIndex
    /// Those that may be of a type with the head `head`: its own, then those of any type.
    pub fn of_head(self: &Self, trait_def: DefId, head: TyHead) -> ImplsOf
    /// Every one of a trait, for a type that is being inferred.
    pub fn of_trait(self: &Self, trait_def: DefId) -> &[ImplRow]
    pub fn is_refused(self: &Self, block: ImplId) -> bool
}
pub fn head(types: &Types, ty: TyId) -> TyHead
```
- `rows` is sorted by trait, head and block: `new` sorts, the field is private.
- `head` matches `TyKind` with no wildcard, so a new kind of type is a compile error here.

```
// program/layouts.hype
/// The fields' types and the layout of each type that a body holds.
pub struct Layouts {
    /// By `TyId`: as long as the last type that was asked for.
    filled: Vec[Filled],
    field_tys: Vec[TyId],
    laid: Table[Laid],
    field_offsets: Vec[u64],
}
@derive(Copy)
pub enum Filled {
    /// Nobody asked yet.
    Not,
    /// It holds an error, or itself, by value: reported.
    Broken,
    /// Its fields are a run of `field_tys`. `laid` is `None` while a parameter is in it.
    Held(fields: Run, laid: Option[Id[Laid]]),
}
// types/subst.hype
/// The types whose fields are being filled in, each held by value by the one before it.
struct FillWalk { open: Vec[TyId] }
@derive(Copy, Eq)
enum FillEnd { Whole, Broken, /** One has no end: nothing more is filled in this walk. */ Endless }
pub fn fill(program: &mut Program, ty: TyId)
fn fill_in(program: &mut Program, walk: &mut FillWalk, ty: TyId) -> FillEnd
```
- One state a type, and `fill` is its one writer, but for the layouts that wait for the rooms of `async` closures, which `Layouts.lay_out_again(ty, Laid)` replaces.
- A walk opens at most `FILL_DEPTH_MAX` types inside one another and, once one is endless, no more at all: `fill_in` returns `Endless` through every level.
- A type past `NODES_MAX` is never walked: `fill_in` asks its facts, which cost no walk, before it goes in.

```
// program/instances.hype
export struct Instances {
    named: Interner[Instance],
    rows: SideTable[Instance, InstanceRow],
    /// In the order they were made, which a backend and the dumps go by.
    made: Table[MadeInstance],
    generic: Map[DefId, Mir],
    pub defaults_taken: Vec[DefaultTaken],
}
struct InstanceRow { caller: Option[Caller], body: InstanceBody }
@derive(Copy)
pub enum InstanceBody {
    /// Named by a call, a type or a constant, and nothing more.
    Named,
    /// Its body is being checked or written, as the definition `own` where the function reflects.
    Making(signature: Signature, own: Option[DefId]),
    Made(Id[MadeInstance]),
    /// It has an error, which is reported.
    Failed(Reported),
}
export struct MadeInstance { export instance: InstanceId, export mir: Mir, pub signature: Signature }
impl Instances {
    pub fn name(self: &mut Self, instance: Instance) -> (id: InstanceId, is_new: bool)
    pub fn body(self: &Self, id: InstanceId) -> InstanceBody
    pub fn begin(self: &mut Self, id: InstanceId, signature: Signature, own: Option[DefId])
    pub fn keep(self: &mut Self, id: InstanceId, mir: Mir, signature: Signature)
    pub fn fail_with(self: &mut Self, id: InstanceId, reported: Reported)
    pub fn set_caller(self: &mut Self, id: InstanceId, caller: Caller)
    export fn mir(self: &Self, id: InstanceId) -> &Mir
    export fn made(self: &Self) -> &Table[MadeInstance]
    pub(parent) fn mir_mut(self: &mut Self, id: InstanceId) -> &mut Mir
}
impl Index[InstanceId] for Instances { type Output = Instance }
```
- A row for each name: `name` is the one way in and pushes both.
- An instance is made once: `keep` asserts `Named` or `Making`. One that failed is not tried again.
- `MadeInstance` lies in its own table, so a row stays small as the rows grow.

```
// program/told.hype
/// What is wrong with the program, and what is told beside it.
pub struct Told {
    errors: Vec[SemaError],
    warnings: Vec[Warning],
    instance_errors: Vec[InstanceErrors],
    pub unmet_chains: Vec[Step],
    pub ring_steps: Vec[RingStep],
    pub effect_uses: Map[EffectUse, Location],
    pub hir_dump: Option[String],
}
/// Stands where a result is missing because of an error that is told.
@derive(Copy, Eq)
export struct Reported { evidence: () }
impl Told {
    pub fn report(self: &mut Self, error: SemaError) -> Reported
    pub fn warn(self: &mut Self, warning: Warning)
    pub fn errors(self: &Self) -> &[SemaError]
    /// Marks the errors told by `read` as those of one instance.
    pub fn in_instance(self: &mut Self, instance: InstanceId, start: usize)
}
impl Reported {
    /// The evidence of an error that another place told: asserts that there is one.
    pub(parent) fn known(has_error: bool) -> Reported
}
// program.hype
pub fn assert_reported(self: &Self) -> Reported
```
- `Reported` cannot be built elsewhere: its field is private to the file. `report` and `assert_reported` are the only two sources.

The small parts, each in a file of its own under `program/`:

```
pub struct NamedValues { named_at: Map[ValueId, Vec[NamedAt]], pub waiting: Vec[NamedType], pub value_fields: Set[DefId], pub unsure_fns: Vec[UnsureFn] }
pub struct Markers     { own: Vec[DefId], runs: Map[NodeKey, Run], export deprecated: Map[NodeKey, Symbol] }
pub struct Intrinsics  { of: Map[DefId, Result[Intrinsic, Reported]], bodied: Map[DefId, BodiedIntrinsic], pub drop_in_place: Option[DefId] }
pub struct Closures    { captures: Map[DefId, TyId], effects: Map[DefId, Vec[ClosureEffect]], tuples: Map[TyId, TyId] }
pub struct ClosureEffect { pub field: Symbol, pub effect_def: DefId }
pub struct Comptimes   { of_instance: Map[InstanceId, Lazy[Comptime]], chain: Vec[DefId] }
pub struct Data        { globals: Table[Global], bytes: Vec[u8], links: Vec[GlobalLink], of_value: Map[ValueId, GlobalId] }
pub struct Frames      { of: Map[InstanceId, Frame], rooms: Map[TyId, Layout] }
export struct Editor   { export record: Record, export cursor: Option[Cursor] }
```
- `Intrinsics.insert(def, found)` sets `drop_in_place` with the entry, so nothing searches for it.
- `Data.push`, `push_block` and `push_texts` are the methods `Program` has today. What needs a type filled stays with the caller.
- `Frames` is the one part written after the last instance. `Map` is right there, as few instances wait.
- `Editor` is `None` in a build. `Program.for_editor` is its one maker, and `complete_at` is only called on such a program.

`Types` takes over the three interned lists that `FnTy` and `Signature` name: `effects: SliceInterner[UsedEffect]`, `result_sources: SliceInterner[ResultSource]`, `positions: SliceInterner[usize]`. Its `new` interns the empty lists and the widths that `read_program` interns by hand today, so `NO_ARGS` and the like hold from the start.

How far reading is, in one value:

```
// program/progress.hype
pub enum Progress {
    Unread,
    /// Declarations are being read, and all of the steps up to `Read` are done.
    Reading(Read),
    /// A file has a syntax error, or the library is not what the compiler asks for.
    Stopped,
    Bodies(next: usize, end: usize),
    Defaults(next: usize),
    Instances(reach: Reach),
    Done,
}
@derive(Copy, Eq, Ord)
pub enum Read { Names, Generics, Headers, Bounds, Impls, Structs, All }
impl Program { pub fn has_read(self: &Self, step: Read) -> bool }
```
- `are_members_found` is `has_read(Read.Headers)` and `are_structs_read` is `has_read(Read.All)`.
- The steps go up only: `read_program` alone sets them, each after the one before.

### Where each field goes

"Written by" and "read by" name files of `sema/src` or of another package, tests left out. "On demand" is a memo: absent or `Pending` until it is asked for.

| Field of today | Goes to | Written by | Read by | Complete |
|---|---|---|---|---|
| `heap` | stays | none after `new` | `borrowck`, `borrowck/effects`, `borrowck/regions`, `borrowck/same_regions` and 108 more | at `new` |
| `target` | stays | none after `new` | `codegen/compile`, `driver/destination`, `driver/executable`, `ir/build` and 4 more | at `new` |
| `limits` | stays | `program` | `check/comptime_value`, `program/instances`, `resolve/reflection` | as reading starts |
| `builds` | stays | the driver | `check`, `program/entry` | before the check |
| `options` | stays | `program`, `program/options` | `check/comptime_value`, `program`, `program/options` | after `collect` |
| `symbols` | stays | interned by 25 files | `check/closure`, `check/overload`, `check/usefulness`, `hir` and 26 more | never, any stage interns |
| `paths` | stays | `program`, `program/entry`, `resolve/imports` | `ide/actions`, `ide/completion`, `ide/fixes`, `ide/used_lines` and 7 more | after `imports`, but for the start of an executable |
| `lang` | stays | `resolve/collect` | `check/comptime_value`, `check/fallible`, `check/fit`, `check/format` and 39 more | after `collect` |
| `lang_shapes` | stays | none after `new` | `check/format`, `mir/operators`, `program`, `program/adt` and 6 more | at `new` |
| `tables` | stays | `program/instances` | `codegen/symbols`, `ir/dump`, `ir/inline`, `ir/program` and 4 more | after the last instance |
| `conditions` | stays | `program`, `program/condition`, `resolve`, `resolve/conditions` | `program/condition`, `program/error/resolve_error`, `resolve`, `resolve/conditions` and 1 more | after `conditions`; bodies add shapes and closures |
| `progress` | stays | `program`, `program/progress` | `ide/trial`, `lsp/server`, `lsp/workspaces`, `program` and 1 more | at `Done` |
| `are_members_found` | `progress` | `resolve` | `resolve/impl_constant` | after the headers of the blocks |
| `are_structs_read` | `progress` | `program` | `program`, `program/named_values`, `program/shape`, `resolve` and 1 more | after `trait_impls` |
| `files` | `sources` | `program` | `code`, `codegen/symbols`, `codegen/writer`, `mir/lower` and 13 more | before reading |
| `asts` | `sources` | `program` | `borrowck`, `check`, `code`, `code/called` and 21 more | before reading |
| `file_modules` | `sources` | `program` | `code`, `ide/actions`, `ide/completion`, `ide/put_body` and 6 more | before reading |
| `packages` | `sources` | `program`, `program/entry` | `ide/rename`, `program`, `program/effect_packages`, `program/entry` and 7 more | before reading; `entry` and `tests` after `Defaults` |
| `core` | `sources` | `program` | `driver/main`, `driver/package_loader`, `ide/fixes`, `ide/used_lines` and 6 more | before reading |
| `workspaces` | `sources` | `program` | `program`, `program/options` | before reading |
| `modules` | `sources` | `program`, `resolve/collect`, `resolve/imports` | `check`, `check/pattern`, `check/traits`, `check/usefulness` and 23 more | items after `collect`, imports after `imports` |
| `trees` | `sources` | `program`, `program/trees` | `program`, `program/trees` | before reading |
| `types` | `types` | interned by 41 files | `borrowck`, `borrowck/instance`, `borrowck/regions`, `borrowck/same_regions` and 82 more | never, any stage interns |
| `effects` | `types` | `check/closure`, `program`, `resolve/effect_uses` | `borrowck/withs`, `check`, `check/closure`, `check/effects` and 6 more | never, any stage interns |
| `result_sources` | `types` | `check/closure`, `program`, `program/entry`, `resolve/borrowed_from` | `borrowck`, `check/closure`, `program/error/borrow_error`, `program/names` and 2 more | never, any stage interns |
| `positions` | `types` | `program`, `program/closure` | `borrowck`, `borrowck/withs`, `check/closure`, `check/fit` and 5 more | never, any stage interns |
| `defs` | `defs` | `program`, `resolve/type_names` | `borrowck`, `check`, `check/call`, `check/closure` and 74 more | declared ones after `collect`; made ones are added until the last instance |
| `generics` | `defs` | `check/closure`, `program`, `program/entry`, `program/shape`, `program/specialize`, `resolve/generics` | `borrowck`, `check`, `check/call`, `check/closure` and 25 more | declared ones after `generics` |
| `bounds` | `defs` | `check/closure`, `program`, `program/entry`, `program/shape`, `program/specialize`, `resolve/traits` | `borrowck/same_regions`, `check/closure`, `check/traits`, `program` and 5 more | on demand, all after `bounds` |
| `signatures` | `defs` | `check/closure`, `check/comptime_value`, `program`, `program/entry`, `program/named_values`, `program/specialize`, `resolve/impl_constant`, `resolve/signatures`, `resolve/traits` | `borrowck/instance`, `check/comptime_value`, `ide/names`, `program` and 9 more | on demand, all after `trait_impls`; a value named in one is put in by `settle_values` |
| `struct_fields` | `defs` | `program`, `program/shape`, `resolve/adts` | `program/adt`, `program/shape`, `resolve/adts` | on demand, all after `structs` |
| `enum_variants` | `defs` | `program`, `resolve/adts` | `ide/completion`, `program/adt`, `resolve/adts` | on demand, all after `structs` |
| `bodies` | `defs` | `check`, `check/closure`, `check/comptime_value`, `program`, `program/entry` | `check`, `program/impl_constant`, `program/instances` | on demand, all after `Bodies` |
| `comptimes` | `defs` | `program` | `program`, `program/subst` | on demand |
| `type_names` | `defs` | `program`, `resolve/type_names` | `resolve/type_names` | on demand, all after `type_names` |
| `generic_params` | `defs` | `program/regions`, `resolve/effect_uses`, `resolve/generics`, `resolve/types` | `borrowck`, `check`, `check/call`, `check/literal` and 17 more | after `generics`; defaults on demand; `held` after `structs` |
| `predicates` | `defs` | `program` | `borrowck/same_regions`, `check`, `check/traits`, `program` and 4 more | after `bounds`; closures add |
| `impls` | `defs` | `resolve`, `resolve/collect`, `resolve/traits` | `borrowck/same_regions`, `check`, `code/called`, `ide/references` and 19 more | after `collect`; headers after `resolver.impls` |
| `impl_generics` | `defs` | `resolve/generics` | `check/traits`, `program/solve`, `resolve`, `resolve/generics` and 1 more | after `generics` |
| `impl_bounds` | `defs` | `resolve/traits` | `borrowck/same_regions`, `program/solve`, `resolve/traits`, `resolve/types` | after `bounds` |
| `specialized` | `defs` | `program`, `program/shape`, `program/specialize` | `check`, `check/comptime_value`, `program`, `program/specialize` | with each made definition |
| `trait_fns` | `defs` | `program/specialize`, `resolve/traits` | `borrowck/instance`, `program/specialize` | after `trait_impls`; copies add |
| `methods` | `members` | `resolve` | `check/call`, `check/marker`, `check/offered`, `resolve` and 2 more | after the headers |
| `constants` | `members` | `resolve` | `check/call`, `check/offered`, `check/pattern`, `resolve` and 2 more | after the headers |
| `field_defaults` | `members` | `resolve/collect` | `check/construct`, `resolve/collect` | after `collect` |
| `trait_items` | `members` | `resolve/collect` | `check/effects`, `check/offered`, `check/overload`, `check/traits` and 11 more | after `collect` |
| `trait_functions` | `members` | `resolve/collect` | `check/traits` | after `collect` |
| `impl_items` | `members` | `resolve/collect` | `program/assoc_regions`, `program/solve`, `resolve/collect`, `resolve/traits` | after `collect` |
| `fields` | `adts` | `program/named_values`, `resolve/adts`, `resolve/derived` | `program/adt`, `program/named_values`, `program/names`, `program/regions` and 5 more | after `structs`; types final after `settle_values`; shapes add |
| `variants` | `adts` | `resolve/adts` | `program/adt`, `resolve/adts` | after `structs` |
| `field_indices` | `adts` | `resolve/adts`, `resolve/derived` | `check/construct`, `check/place`, `resolve/adts`, `resolve/derived` and 1 more | after `structs`; shapes add |
| `variant_indices` | `adts` | `resolve/adts` | `check/call`, `check/pattern`, `resolve`, `resolve/adts` | after `structs` |
| `must_close` | `adts` | `program/ownership`, `resolve/adts` | `mir/dataflow`, `program`, `program/ownership`, `resolve/adts` | after `structs` |
| `non_exhaustive` | `adts` | `resolve/adts` | `check/usefulness`, `code/tested` | after `structs` |
| `destroys` | `adts` | `program/ownership`, `resolve/traits` | `program`, `program/ownership`, `resolve/traits` | after `trait_impls` |
| `adt_regions` | `adts` | `program/regions` | `program/effect_holds`, `program/regions` | after `structs` |
| `derived` | `adts` | `resolve/adts` | `program/shape` | after `structs` |
| `shapes` | `adts` | `program/shape` | `program/adt`, `program/regions`, `program/shape` | on demand |
| `assoc_values` | `traits` | `program/named_values`, `resolve/traits` | `check`, `program/assoc_regions`, `program/solve`, `resolve/traits` | on demand, all after `assoc_values`; values after `settle_values` |
| `bounded_assocs` | `traits` | `resolve/traits` | `borrowck/same_regions`, `check` | after `type_bounds` |
| `lacked_assocs` | `traits` | `resolve/traits` | `program/solve` | after `trait_impls` |
| `unsized_assocs` | `traits` | `resolve/generics` | `program/ownership`, `resolve/traits` | after `generics` |
| `misfits` | `traits` | `program/named_values`, `resolve/traits` | `program/solve` | after `settle_values` |
| `unread_bounds` | `traits` | `resolve/traits` | `resolve/traits` | after `bounds` |
| `used_effects` | `traits` | `resolve/effect_uses` | `resolve/signatures` | after `bounds` |
| `effect_bounds` | `traits` | `resolve/effect_uses` | `check/effects` | after `bounds` |
| `effect_defaults` | `traits` | `resolve/effect_uses` | `program/entry`, `resolve/effect_uses` | after `trait_impls` |
| `dyn_refusals` | `traits` | `program/vtable` | `program/vtable`, `resolve/dyn_types` | on demand |
| `trait_impls` | `solver` | `resolve/traits` | `program/solve`, `resolve/traits` | after `coherence` |
| `solutions` | `solver` | `program/solve`, `resolve/traits` | `program/solve` | never, a memo from `coherence` on |
| `assoc_walk` | `solver` | `program/solve` | `program/solve` | state of one walk, empty between two |
| `named_at` | `named` | `program/named_values` | `program/named_values` | after `trait_impls`; bodies add |
| `named_types` | `named` | `program/named_type`, `resolve/types` | none but the writer | empty after `settle_values`; bodies add |
| `value_fields` | `named` | `resolve/adts` | `program/named_values` | after `structs` |
| `unsure_fns` | `named` | `program/named_values`, `resolve/traits` | `program/named_values` | after `trait_impls`, emptied by `settle_values` |
| `intrinsics` | `intrinsics` | `resolve/signatures` | `check`, `check/call`, `mir/lower`, `program` and 1 more | with the signatures |
| `bodied_intrinsics` | `intrinsics` | `resolve/signatures` | `program` | with the signatures |
| `closure_captures` | `closures` | `check/closure`, `program/entry` | `program/closure`, `program/effect_holds` | with the body |
| `closure_effects` | `closures` | `check/closure` | `program/solve` | with the body |
| `closure_tuples` | `closures` | `check/closure`, `program/closure` | `program/closure`, `program/frame`, `program/layouts` | on demand |
| `field_tys` | `layouts` | `program/subst` | `program/adt`, `program/subst` | on demand |
| `substituted` | `layouts` | `program/subst` | `program/adt`, `program/subst` | on demand |
| `broken_tys` | `layouts` | `program/subst` | `program/subst` | on demand |
| `filling` | `layouts` | `program/subst` | `program/subst` | state of one walk: becomes `FillWalk` |
| `laid` | `layouts` | `program/frame`, `program/layouts` | `program/frame`, `program/layouts` | on demand; types with an `async` closure again after the last instance |
| `field_offsets` | `layouts` | `program/layouts` | `program/layouts` | with `laid` |
| `frames` | `frames` | `program/frame` | `ir/build`, `program/frame` | after the last instance |
| `closure_rooms` | `frames` | `program/frame` | `program/frame` | after the last instance |
| `instances` | `instances` | `check`, `check/comptime_value`, `program/entry`, `program/impl_constant`, `program/instances`, `program/shape` | `check/comptime_value`, `codegen/emit`, `codegen/symbols`, `codegen/writer` and 17 more | after the last instance |
| `callers` | `instances` | `program/instances` | `program`, `program/error/instance_error`, `program/instances` | after the last instance |
| `mirs` | `instances` | `program`, `program/instances` | `program`, `program/entry`, `program/frame`, `program/instances` and 2 more | after the last instance |
| `generic_mirs` | `instances` | `check` | `program`, `program/entry`, `program/instances` | after `Bodies` |
| `instance_signatures` | `instances` | `program/instances` | `program` | after the last instance |
| `specializations` | `instances` | `program/specialize` | `program/instances` | after the last instance |
| `defaults_taken` | `instances` | `resolve/traits` | `program/instances` | after `trait_impls` |
| `instance_comptimes` | `comptimes` | `program` | `program` | on demand |
| `comptime_chain` | `comptimes` | `program` | `program`, `program/instances` | state of the values being computed, empty between two |
| `globals` | `data` | `program` | `hir`, `machine/kept`, `program`, `program/comptime_value` | on demand |
| `global_bytes` | `data` | `program` | `program` | on demand |
| `global_links` | `data` | `program` | `program` | on demand |
| `value_globals` | `data` | `program/impl_constant` | `program/impl_constant` | on demand |
| `markers` | `markers` | `resolve/markers` | `check/marker`, `resolve/markers` | after `structs` and the signatures |
| `marker_runs` | `markers` | `resolve/markers` | `check/marker` | after `structs` and the signatures |
| `deprecated` | `markers` | `program/deprecated` | `check/construct`, `ide/colors`, `program/deprecated`, `program/hint` and 6 more | after `collect`; fields after `structs` |
| `errors` | `told` | `check`, `check/comptime_value`, `check/marker`, `program`, `program/cases`, `program/deprecated`, `program/effect_packages`, `program/entry`, `program/frame`, `program/instances`, `program/layouts`, `program/options`, `program/regions`, `program/unsafe_packages`, `resolve`, `resolve/collect` | `check`, `check/comptime_value`, `program`, `program/impl_constant` and 5 more | at `Done` |
| `warnings` | `told` | `program/effect_packages`, `program/warning` | `program/warning` | at `Done` |
| `instance_errors` | `told` | `program/impl_constant`, `program/shape`, `program/specialize` | `program`, `program/missing` | at `Done` |
| `unmet_chains` | `told` | `resolve/traits` | `program/error/trait_error`, `resolve/traits` | at `Done` |
| `ring_steps` | `told` | `program/frame` | `program/error/instance_error`, `program/frame` | at `Done` |
| `effect_uses` | `told` | `program/effect_packages` | `program/effect_packages` | after the last instance |
| `hir_dump` | `told` | `check`, `program` | `check` | after `Bodies` |
| `record` | `editor` | `check`, `check/construct`, `check/traits`, `check/written_names`, `program`, `resolve` | `check`, `check/construct`, `check/traits`, `check/written_names` and 19 more | at `Done` |
| `cursor` | `editor` | `check/written_names`, `program` | `check/offered`, `check/pattern`, `check/written_names`, `ide/completion` and 3 more | after the body it is in |
| `dyns_written` | goes | `resolve/dyn_types`, `resolve/types` | `check`, `check/comptime_value` | after `Bodies` |

30 fields stay in all: 12 of today's and 18 parts. New are `Members.items` with its two maps of runs and `shared_effects`, `Intrinsics.drop_in_place`, `Solver.bindings`, `ImplIndex.refused` and `Sources.has_syntax_error`.

### The reading of declarations

```
// resolve/scope.hype
/// Where something is read: which names stand there, and what holds.
pub struct Scope {
    pub module: ModuleId,
    pub file: FileId,
    pub self_of: Option[Result[SelfOf, Reported]],
    pub reading: Option[BoundsOf],
    pub env: Run,
    pub generic_scope: Run,
    pub instance_args: Option[ArgsId],
    pub known: ConditionId,
    pub gathered: Option[ConditionId],
    pub given: Option[Vec[NodeId]],
    visible: Map[Symbol, Option[Local]],
    hidden: Vec[(name: Symbol, local: Option[Local])],
}
impl Scope {
    /// Outside every item of a module.
    pub fn of_module(program: &Program, module: ModuleId) -> Scope
    /// An item: its module, its block or trait, its parameters, and its bounds where they are read.
    pub fn of_def(program: &Program, def: DefId) -> Scope
    /// An `impl` block: its parameters and condition, and its bounds where they are read.
    pub fn of_impl(program: &Program, block: ImplId) -> Scope
}
// resolve.hype
pub struct Resolver {
    pub program: &mut Program,
    pub scope: Scope,
    /// What only the pass over declarations keeps: `None` for any later reader.
    pub declarations: Option[Declarations],
    pub reflected_ty_count: usize,
    pub has_offered: bool,
    pub fields: Vec[Field], pub variants: Vec[Variant], pub tuple_fields: Vec[TupleField], pub args: Vec[Arg],
}
/// What waits from one step of reading to a later one.
pub struct Declarations { pub marked_args: Vec[MarkedArg], pub exact_params: Vec[ExactParam] }
impl Resolver {
    pub fn away[T](self: &mut Self, scope: Scope, read: fn(&mut Self) -> T) -> T
    pub fn enter(self: &mut Self, scope: Scope)
    /// The bounds of `def`, read now where they are not yet. One that needs itself is reported.
    pub fn bounds_of(self: &mut Self, def: DefId) -> Run
    /// Reads the header of a block, and gives it the condition of all that the header names.
    pub fn gathering[T](self: &mut Self, block: ImplId, seed: ConditionId, read: fn(&mut Self) -> T) -> T
    /// That `goal` holds in the scope: what is unmet is told, but where an unread bound may be why.
    pub fn hold(self: &mut Self, goal: TraitRef, at: Location, bound_at: Location)
}
```
- `Scope` has no public way to be made half: its private fields leave `of_module`, `of_def` and `of_impl` alone.
- `away` is one `replace` in and one out, so a new field of the scope cannot be forgotten.
- `path`, `path_tokens`, `tys`, `defaults_open` and `unread_types` go: the first three are locals of their one user, the last two are `Lazy.Running`.

```
// program.hype
/// A trait and its arguments: asserts that there is one for each parameter.
pub fn trait_ref(self: &Program, def: DefId, args: ArgsId) -> TraitRef
// types/unify.hype
@derive(Copy, Eq)
pub enum Unified { Alike, Apart, /** Past `SOLVE_DEPTH_MAX`: not known. */ TooDeep }
pub fn overlaps(program: &Program, a: Header, b: Header) -> Unified
pub fn is_written_alike(program: &Program, a: TyId, b: TyId, count: usize) -> Unified
@derive(Copy)
pub struct Header { pub args: ArgsId, pub param_count: usize }
// syntax/src/ast.hype
/// A marker as it is written: `@name`, or `@name(args)`.
@derive(Copy)
export struct Marker { export name: Option[&Str], export value: NodeId, export args: Option[NodeList] }
export fn marker(self: &Self, text: &Str, attribute: NodeId) -> Marker
export fn declared_name(self: &Self, node: NodeId) -> TokenId
// program/marker.hype
/// The markers of the language, by their names. `DESIGN.md` lists them.
@derive(Copy, Eq)
pub enum MarkerKind { Derive, Lang, Layout, Deprecated, Cases, MustClose, NonExhaustive, Unsized, Exact, Intrinsic, Inline, Cold, Default, Own, Unknown }
pub fn kind(marker: Marker) -> MarkerKind
pub fn refused_marker(program: &Program, file: FileId, attribute: NodeId) -> SemaError
```
- `trait_ref` is the only constructor outside `types/unify.hype`: a list of the wrong length panics where it is made.
- Each place that takes markers is one `match` over `MarkerKind` with no wildcard, and what it does not take goes to `refused_marker`.

```
// program/intrinsic.hype
pub struct IntrinsicShape {
    pub name: &Str,
    pub on: IntrinsicOn,                 // Free, Pointer, MutPointer, Slice, Sequence, StrTy
    pub generic_count: usize,
    pub params: &[ShapeParam],
    pub ret: ShapeTy,
    pub safety: Safety,
    pub asyncness: Asyncness,
}
pub struct ShapeParam { pub name: &Str, pub ty: ShapeTy }
pub enum ShapeTy { Lang(LangTy), SelfTy, SelfRef(Mutability), Pointee, PointeePtr(Mutability), Own(nth: usize), OwnPtr(nth: usize, mutability: Mutability) }
pub fn shape(self: Intrinsic) -> &IntrinsicShape
// collections/src/interner.hype
export fn intern_new(self: &mut Self, value: T) -> (id: Id[T], is_new: bool)
// mir.hype
/// The body with `args` put in for its parameters, each list interned once.
pub fn instance_of(self: &Self, program: &mut Program, args: ArgsId) -> Mir
```
- One row an intrinsic, from which it is found, checked and printed. `shape` matches with no wildcard.

```
// hir.hype
pub struct Init { pub field: usize, pub value: ExprId }
pub struct Arm { pub pats: IdList[Pat], pub guard: Option[ExprId], pub value: ExprId, pub node: NodeId }
```
- `Struct` and `Variant` name a run of `Init`, `Match` a run of `Arm`. `Expr` loses both variants, so no walk of expressions meets one.

For the C bootstrap:

```
/* compiler/c/src/sema/instance.c */
typedef enum { FILL_WHOLE, FILL_BROKEN, FILL_ENDLESS } FillEnd;
static FillEnd fill(Arena *arena, Record *master, Record *record);
/* compiler/c/src/sema/inference.c */
typedef enum { HEADERS_ALIKE, HEADERS_APART, HEADERS_TOO_DEEP } Unified;
Unified overlapping_headers(Arena *arena, const Implementation *a, const Implementation *b);
```

Errors that are new, with one text in both compilers:

```
// program/error/trait_error.hype
/// The header of an impl, at `at`, that is nested deeper than headers are compared.
HeaderTooDeep(at: Location),          // "this type is nested deeper than the 128 levels to which impls are compared"
/// A trait, `of`, with more supertraits than are looked for.
SupertraitsTooMany(of: DefId),        // "`Wide` has more than 4096 supertraits"
// program/error/marker_error.hype
/// A marker, `name`, that stands where it says nothing.
Misplaced(name: Symbol, at: Location),     // "`@must_close` stands on a struct or an enum", as `@exact` is told today
WrittenTwice(name: Symbol, at: Location, first: Location),     // "`@must_close` is written twice", "the first is here"
```

### Ownership

```
Session (driver), Workspace (lsp)
└─ owns Program
   ├─ owns Sources
   │  ├─ owns SourceFile, Ast, Package, Module, Workspace     by their ids
   │  └─ owns Trees                                           trees of the program before, taken by `add_module`
   ├─ owns Types                  TyId, ArgsId, TysId, ValueId, EffectsId, PositionsId
   ├─ owns Defs                   DefId, ImplId, Run of generic_params and predicates
   │  └─ handle FileId, NodeId → Sources.asts;  InstanceId → Instances
   ├─ owns Members, Adts, Traits  handle DefId, ImplId → Defs;  TyId → Types
   ├─ owns Solver
   │  └─ owns ImplIndex           handle ImplId → Defs.impls
   ├─ owns Layouts, Closures      handle TyId → Types
   ├─ owns Data                   GlobalId;  handle Symbol → symbols
   ├─ owns Instances              InstanceId
   │  └─ owns MadeInstance
   │     └─ owns Mir              handle TyId, InstanceId, GlobalId, VTableId
   ├─ owns Tables, Frames         handle InstanceId → Instances, TyId → Types
   ├─ owns Told                   handle DefId, FileId, InstanceId
   ├─ owns Progress
   │  └─ owns Reach               the queue of a check that paused
   └─ owns Option[Editor]
      └─ owns Record
         └─ owns Hir              one a body, for an editor alone

Checker                           one a range of bodies, a body asked early, or a comptime value
├─ owns Resolver
│  ├─ borrows &mut Program        from the pass that made it, for the pass
│  └─ owns Scope, Declarations
└─ owns BodyTables                becomes the `Hir`

Reach.run                         borrows &mut Program for one step, holds none between two
Machine                           borrows &Program for one comptime value
-- threads --
ir, codegen                       borrow &Program after `Progress.Done`, shared by every thread, for the build
```

How the passes own and lend the parts:

- **A pass holds `&mut Program`, and one at a time does.** Reading, the check, substitution and instantiation need each other on demand, so none of them can hold a part for longer than a call.
- **A function that reads or writes one part takes that part.** `Tables.add_upcast(heap, &types, …)` is the pattern: the caller lends `&mut program.tables` and `&program.types` side by side. `head`, `ImplIndex.of_head`, `Members.items_of`, `Layouts.filled`, `Told.report` and all of `Data` are such.
- **A function that may fill a type, solve a goal or compute a value takes `&mut Program`.** Its signature says that anything may be found on the way. No `&` into a table lives across such a call: ids and runs do.
- **After `Done` nobody has `&mut Program`.** `ir` and `codegen` take `&Program`.

Shared ownership today: none in `program/`, `resolve/` or what they use. There is no `Shared`, no reference count and no lock; everything is named by an id. Kept so.

### Calls

```
drive.read_program(&mut Program, Limits)
├─ Collector.run(&mut self)                                    Members, Defs, LangItems, Told
├─ options.set_options(&mut Program)
├─ generics, imports, conditions, find_type_names              Defs, Sources.modules, Conditions
├─ type_bounds, Resolver.impls, bounds
│  ├─ Resolver.bounds_of(&mut self, DefId) -> Run              reads a type's or a trait's bounds on demand
│  └─ Program.trait_ref(&self, DefId, ArgsId) -> TraitRef
├─ assoc_values
├─ coherence(&mut Resolver)
│  ├─ head(&Types, TyId) -> TyHead
│  ├─ overlaps(&Program, Header, Header) -> Unified            within a head, and against `Any`
│  └─ Solver.set_impls(&mut self, ImplIndex)
├─ structs, lang_shapes                                        [fails: Reported, when `core` is not the compiler's]
├─ trait_impls(&mut Resolver)
│  ├─ Scope.of_impl(&Program, ImplId) -> Scope
│  └─ Resolver.hold(&mut self, TraitRef, Location, Location)
├─ fill(&mut Program, TyId)                                    each struct with no parameters
└─ settle_values(&mut Resolver)                                computes named values

trait_header(&mut Resolver, ImplId)
├─ seed: condition_of(&Program, DefId) for a derive, condition_of_impl(&Program, ImplId) else
└─ Resolver.gathering(&mut self, ImplId, seed, read) -> Result[TraitRef, Reported]
   ├─ derived: self_ty(&mut Resolver, DefId) -> TyId
   ├─ written: ty_behind(&mut Resolver, NodeId, Audience, Behind) -> TyId
   └─ trait_ref(&mut Resolver, NodeId, TyId, Audience, Wanted) -> Result[TraitRef, Reported]

fill(&mut Program, TyId)
└─ fill_in(&mut Program, &mut FillWalk, TyId) -> FillEnd
   ├─ held_fields(&mut Program, TyId) -> Option[Run]           may read a derived struct's members
   ├─ subst(&mut Program, TyId, ArgsId) -> TyId                [alloc: a new type is interned]
   │  └─ normalize -> computed_arg -> check.comptime_value     [fails: Reported]
   ├─ Types.facts(&self, TyId) -> TyFacts                      the size, before it goes in
   ├─ fill_in on each field, until one is `Endless`
   └─ lay_out(&mut Program, TyId)

solve(&mut Program, TraitRef, Run) -> Result[Source, Unmet]
├─ Solver.solutions                                            key: the goal, and `NO_RUN` where nothing in it is a parameter
└─ solve_at(&mut Program, TraitRef, usize, &mut Search) -> Result[Source, Unmet]
   ├─ env_holds
   ├─ ImplIndex.of_head(&self, DefId, TyHead) -> ImplsOf
   └─ match_impl(&Program, &mut Vec[Option[Arg]], TraitRef) -> Option[ImplId]     no allocation

Reach.run(&mut self, &mut Program, pause) -> Option[Result[(), Reported]]
├─ read_body(&mut self, &Program, InstanceId) -> Result[(), Reported]             fills the lists of the step
├─ for each call: rewrite_call(&mut Program, ..) -> Result[Option[InstanceId], Reported]
├─ for each table: make_table(&mut Program, ..) -> Result[(), Reported]
└─ for each reached: enqueue(&mut self, &mut Program, ..) -> Result[(), Stop]
   ├─ Checker.check_body(&mut Program, DefId)
   └─ instantiate(&mut Program, InstanceId) -> Result[(), Reported]
      ├─ Mir.instance_of(&self, &mut Program, ArgsId) -> Mir   [alloc: a body]
      └─ Instances.keep(&mut self, InstanceId, Mir, Signature)
```

An error of one item of `Reach.run` is recorded in one place and the next item goes on. Only the limit of instances (`Stop.TooMany`) ends the walk.

### Modules

`sema` stays one package, with three folders where `program/` is today:

| Folder | Holds |
|---|---|
| `value/` | values, layouts of scalars, `Symbol` |
| `program/` | `Program`, its parts, ids, errors, names, markers, conditions as data |
| `types/` | what is asked of a type: `subst`, `solve`, `unify`, `normalize`, `impls`, `ownership`, `layouts`, `closure`, `vtable`, `shape`, `named_values`, `named_type`, `regions`, `adt_region`, `assoc_regions`, `effect_holds` |
| `hir/`, `mir/` | bodies; `hir/dump.hype`; `mir/prepare.hype`, which is `prepare` of `layouts` |
| `borrowck/`, `machine/` | |
| `resolve/` | reading of declarations: `scope`, `traits/{bounds,coherence,conformance,assoc}`, `intrinsics`, the rest as today |
| `check/` | bodies; `comptime_value`, and `impl_constant` beside it |
| `drive/` | what runs the passes: `read_program`, `settle`, `progress`, `entry`, `instances` (`Reach`, `instantiate`), `specialize`, `cases`, `frame` (the layout of frames) |
| `code/` | for an editor, nothing here uses it |

```
value <- program <- types <- hir <- mir <- borrowck <- machine <- resolve <- check <- drive <- code
```

Each folder uses those to its left. `program/` names two data types of later folders, `mir.Mir` and `hir.Hir`, as it owns the tables of them, and calls nothing there.

Five edges go up, all on demand, and are the recursion that makes `sema` one package:

1. `types/named_values` calls `check.comptime_value`: a `comptime` name in the argument of a type.
2. `types/shape` calls `resolve.derived.shape`: the members of a derived struct.
3. `types/named_type` calls `resolve.types.hold_elsewhere`: the bounds of a type named before its values were known.
4. `resolve/reflection` calls `check.comptime_value`: a `comptime if` in a declaration.
5. `check/comptime_value` and `check/impl_constant` call `drive.instances`: what a value runs is checked and made first.

`compiler/hype/sema/AGENTS.md` lists them, and the check of the order takes the list, with the two data types, as its exceptions.

No type of the data above names one that is not declared here or kept: `Def`, `ImplBlock`, `Lazy`, `Signature`, `Goal`, `Source`, `Unmet`, `Laid`, `Shape`, `Conditions`, `Options`, `LangItems`, `LangShapes`, `Tables`, `Trees`, `Record`, `Reach` stay as they are.

### Decisions

- **`Program` is one owner with parts, and the passes borrow all of it.** Other compilers hold it alike. rustc has one [`GlobalCtxt`](https://github.com/rust-lang/rust/blob/master/compiler/rustc_middle/src/ty/context.rs) with parts (`interners`, `query_system`, `untracked`), and every pass takes [`tcx`, "the central data structure in the compiler"](https://rustc-dev-guide.rust-lang.org/ty.html). Zig has one [`Zcu`](https://github.com/ziglang/zig/blob/master/src/Zcu.zig) with an `intern_pool` and tables of failed and running analysis. Go's [`Checker`](https://github.com/golang/go/blob/master/src/cmd/compile/internal/types2/check.go) is one struct in groups by lifetime: of the package, of one run, and an embedded `environment` that is swapped for each object. What fits here is that: one owner, groups by lifetime, and the environment as one value (`Scope`). Refused: each pass owning its result and handing it on, as substitution reaches the check of a body, so no result is whole before the next pass starts.
- **Work stays driven by demand with no query system**, as `compiler/hype/ARCHITECTURE.md` decides. rust-analyzer keeps the same facts in [salsa](https://github.com/rust-lang/rust-analyzer/blob/master/docs/book/src/contributing/architecture.md), and rustc in queries, so that an edit computes little anew. The parts here change nothing of that: `Lazy` in a row is the state of one fact. What changes is that `bounds` becomes such a fact too.
- **Interior mutability is refused.** rustc's interners and queries write behind a shared `tcx`. Here `&mut Program` says that a call may add types, and `&Program` that a thread may read. Own reasoning.
- **Parts by owner, time and writers, not by who reads.** A fact with 40 readers stands with what writes it. Refused: one part `Items` for some forty tables, which moves the large struct and does not divide it; a part for each pass, as `assoc_values`, `named_at` and `unread_bounds` are read while bodies are checked, long after the pass.
- **`sema` stays one package**, as `compiler/hype/sema/AGENTS.md` decides, and gets an order inside. Two reasons join the one written there. Parts of it as packages need `export` on what is `pub` now, as no word of the language lets the members of a workspace alone see an item, and `ir`, `codegen`, `ide` and `lsp` would see all of it. And the whole program is checked at once, so no build gets faster. rust-analyzer keeps types, solving and inference in one crate, `hir-ty`. "Its modules use each other in a ring" in `compiler/hype/AGENTS.md` becomes "five calls on demand go round". Refused again: those calls turned round through a trait or a table of functions.
- **`bounds` is read on demand.** The fields of structs are not: `sema/AGENTS.md` refuses that, as the answers about them would wait on values. A bound waits on no value. Refused: a fixed order of traits before types before blocks, as a default in a trait's bound may need the bounds of a trait after it; an order sorted by what names what, which is the same walk made twice.
- **An unknown answer has a name.** `Unified.TooDeep` and `FillEnd.Endless` are cases, and the caller that can be wrong reports them. Refused: no bound at all, as headers with shared parameters can take exponential steps.
- **Impls are found by the head of `Self`.** rustc does it with [`SimplifiedType`](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/ty/fast_reject/index.html), and keeps blanket impls apart. Refused: `match_args` as the one-sided case of `unify`: the first compares the given regions of a `fn` and refuses an unsized type, the second does neither on purpose.
- **`Reported` is evidence, and the compiler holds it to that.** `ARCHITECTURE.md` decides the token; today 78 places make one by hand. As rustc's [`ErrorGuaranteed`](https://rustc-dev-guide.rust-lang.org/diagnostics/error-guaranteed.html), which nothing outside its crate can build. A third source is needed for a missing row, and it asserts.
- **Dense ids index vectors.** A type's state is one row by `TyId` in place of five maps. The row of a tuple or closure holds its layout too. Refused: a side table for `frames`, `comptimes` of instances and `closure_tuples`, which few ids have.
- **The items of a trait and of an impl are runs of one list.** The collector declares them one after another. Refused: a list a trait, which allocates for each; a table sorted by trait, which needs a search.
- **A program has 262,144 instances of generic functions at most**, eight times the compiler's own 30,142, and under 1 GB. Refused: 1,048,576, as today, where a program of three lines has 3.6 GB in use before the error is told and a small machine ends the compiler first; a limit in bytes, by which two versions of the compiler differ on one program. Cost: the number has to rise one day. My own reasoning.
- **`is` tells the target in a condition as `==` and `comptime match` do**: `comptime if target.os is Os.Linux`, and `is .Linux | .Macos`. It tells it in a body already. Refused: a sentence that it tells nothing there, a rule to remember with no reason. Own reasoning.
- **A marker written twice on one item is an error for every marker but `@derive`.** A second one says nothing and is left of an edit or a merge; rustc warns of [duplicate attributes](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#duplicate-macro-attributes). Refused: five of them silent, as today, which has no reason.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

Three things hold for all of them:

- **"Shared case" is a case of `tests/check/` that both compilers are held to**, text, place and order. Where one of them is wrong today, both are changed in the same batch. The bootstrap writes the file: `HYPE_BLESS=1 cargo gate-test <name>` in `tests/harness`.
- **`bootstrap-c` builds `compiler/hype` after each batch.** Nothing below needs a rule that C does not have.
- **Paths are those of today.** After batch 11 a file of `types/` or `drive/` is there under its name. "The suites as they are" are `cargo gate-test` and `cargo gate-self` with no expected file changed.

#### sema-tables-1. Every walk of a type ends
Files: `program/subst.hype`, `program/types.hype`, `program/instances.hype`, `program/impl_constant.hype`, `resolve/type_names.hype`, `resolve/types.hype`, `tests/check/err_type_bounds.hype`, `tests/check/err_large_types.hype`; `compiler/c/src/sema/instance.c`, `comptime.c`, `type.c`
Needs: nothing      Waits for the owner: nothing
- [ ] `program/subst.hype:200`: after one field proves endless the loop fills the next one, at each of 128 levels on the way out, so a type with two such fields has 2^128 of them and the compiler never ends. Target: `fill_in` with `FillWalk` and `FillEnd`; the first `Endless` ends the walk, every type of `walk.open` is `Broken`, and `Program.filling` goes. The report is made once, at the field found first.
      Test: `trait Next { type A  type B }`, `struct L[T] { t: T }`, `struct R[T] { t: T }`, `struct Node[T: Next] { a: T.A, b: T.B }`, for `L[T]` `A = Node[L[L[T]]]` and `B = Node[R[L[T]]]`, for `R[T]` `A = Node[L[R[T]]]` and `B = Node[R[R[T]]]`, `fn f(n: Node[L[u8]]) { }`. One error, at the field `a` of `Node`: "this field makes `Node[L[u8]]` hold itself, by what an `impl` gives for its associated type". Shared case, `err_type_bounds`.
- [ ] `compiler/c/src/sema/instance.c:438`: the same loop. `expanding >= 128` stops one member and not the next. Target: `fill` returns `FillEnd`, and `FILL_ENDLESS` leaves the member loop at each level.
      Test: the same case, with the same text.
- [ ] `resolve/type_names.hype:173` and the public `ty` of `resolve/types.hype`: a written type is not held to `NODES_MAX`, so `T0 = (x: u8, y: u8)`, `T1 = (x: T0, y: T0)` … `T40` is walked as a tree of 2^40 parts. Target: both ask `types.facts(ty).node_count` and report `ResolveError.TypeTooLarge(at)` with the error type as the answer, so the names built on it are silent.
      Test: `T0` … `T40` with `struct S { t: T40 }`, and once more with `fn g(t: T40) { }` in its place. `T14` has 65,535 nodes and `T15` 131,071, so each gives one error, at the value of `T15`. Shared case, `err_large_types`.
- [ ] `program/subst.hype:182`: the type of a field with its arguments put in is not held to it either. Target: `fill_in` asks the size of `field` after `subst`, reports `TypeTooLarge` at the field's declared type, and answers `Broken`.
      Test: `struct A0[T] { t: T }`, `struct A1[T] { t: A0[(x: T, y: T)] }` … `A40`, `fn f(a: A40[u8]) { }`. The field of `A40` has 4 nodes and each level down twice as many, so the field of `A26` has 65,536 and passes, and one error stands at the field of `A25`. `A8` in place of `A40` has none. Shared case.
- [ ] `program/impl_constant.hype:65`: a constant of a block is instantiated with no look at its arguments. Target: the test of `called_of` (`program/instances.hype:521`) becomes `held_to_size(program, args, at) -> Result[(), Reported]`, called by `constant` before `computed`, which reports `TypeTooLarge(at)`.
      Test: `struct Grid[T] { t: T }`, `impl[T] Grid[T] { comptime N: usize = Grid[(a: T, b: T)].N + 1 }`, `fn main() { let n = Grid[u8].N }`: one error at `Grid[(a: T, b: T)].N`. The sixteenth doubling has 131,071 nodes. Shared case.
- [ ] `compiler/c/src/sema/type.c:292`, `compiler/c/src/sema/comptime.c:448`: C does not end on the names and on the constant either, though it cuts a tuple at `TYPE_LIMIT` and looks at the size at `comptime.c:111`. Target: a written type past `TYPE_LIMIT` is reported at the type with the text of `check.c:2578`, and is unknown after it; the constant of a block asks `argument_types` before it is computed. Which walk does not end on the names was not found by reading: find it first, with a debugger on the case.
      Test: the same two cases, with the same text.
- [ ] `compiler/c/src/sema/instance.c:438`: an instance whose arguments pass `TYPE_LIMIT` gets a layout of `SIZE_MAX` and no error, so `fn f(a: A40[u8])` is taken by C. Target: `fill` asks the size of a member after `substitute`, reports it at the member's type and makes the member unknown.
      Test: the case of `A40`, one error at the field of `A25`.

#### sema-tables-2. The scope of a reader is one value
Files: `resolve.hype`, new `resolve/scope.hype`, every file of `resolve/` and `check/` that reads a field of the scope
Needs: nothing      Waits for the owner: nothing
No change in behaviour.
- [ ] `resolve.hype:61`: 26 fields, of which 12 are the scope. `away` (`resolve.hype:472`) saves ten by name, and `given` is not among them. Target: `Scope` with `of_module`, `of_def` and `of_impl`; `away` takes the scope to go to and swaps it whole; `enter`, `enter_item`, `enter_function` and `enter_adt` become `enter(Scope.…)`. The methods `module()` and `env()` go.
      Test: the suites `check/` and `mir/` as they are.
- [ ] `resolve/imports.hype`: `path` and `path_tokens` are fields for one pass. Target: locals of the pass over imports.
      Test: the suites as they are.

#### sema-tables-3. A header is read one way
Files: `resolve/traits.hype`, `resolve/conditions.hype`, `resolve/type_names.hype`, `resolve.hype`, `program/trait_ref.hype`, `tests/check/{err_kinds,when,type_names,err_type_bounds}`, new `tests/check/derive_args.hype`; `compiler/c/src/sema/traits.c`, `when.c`, `conformance.c`
Needs: sema-tables-2      Waits for the owner: nothing
- [ ] `resolve/traits.hype:345`: a derive bounds each type parameter by the trait with its own arguments dropped, `T: Has` for `Has[i32]`. No type meets the bound, and with a supertrait the compiler reads past the list and panics (`program/subst.hype:36`). Target: the header's arguments with the first replaced by the parameter, made by `Program.trait_ref`, which asserts the count.
      Test: `tests/check/derive_args.hype`, two programs' items in one file. `trait Has[T] { }`, `impl Has[i32] for u32 { }`, `@derive(Has[i32]) struct Holder[T] { value: T }`, `fn need[T: Has[i32]](value: T) { }`, `need(Holder(value: 5_u32))`: no error. `trait Other[T] { }`, `trait Sub[T]: Other[T] { }`, `impl[T] Other[i32] for Held[T] { }`, `@derive(Sub[i32]) struct Held[T] { value: T }`: no error. In `tests/check/err_kinds.err` the error at `need(Holder(value: 5_u32))` says `Has[i32]` for `Has`. Shared cases.
- [ ] `compiler/c/src/sema/traits.c:446`: `bound.args.count = 1` does the same on purpose. Target: the header's arguments, the first replaced by `g.args[i]`.
      Test: the same cases.
- [ ] `resolve/traits.hype:176`: the header of a derive is read outside `gathering`, so no bounds are in scope and its trait has to be known under the condition of the module. Target: one call of `gathering(block, seed, …)` for both kinds, with the condition of the type as the seed of a derive.
      Test: in `derive_args.hype`, `struct Set[T: Ord] { value: T }` and `@derive(Put[Set[T]]) struct S[T: Ord] { value: T }`: no error.
- [ ] `resolve/conditions.hype:47`: the condition of a derived impl is set from its type before the conditions of types are read, so it is the module's. Target: the branch goes; `gathering` sets it.
      Test: in `tests/check/when.hype`, `@when(test) trait Seen { fn seen(self: &Self) -> i32 { 1 } }` with `@when(test) @derive(Seen) struct A { }`, with `@derive(Seen) @when(test) struct B { }`, and with `@derive(Seen) struct C { }`: no error for any. Shared case.
- [ ] `compiler/c/src/sema/when.c:95`: the condition of a struct starts after its `@when`, so a derive before it is refused and one after it passes. Target: the traits of a derive are left out of the region, and the condition of a derived impl comes from `header` as that of a written one.
      Test: the same three, no error.
- [ ] `resolve/type_names.hype:75`: the value of a binding in a block is looked at outside the block, so `pub comptime CAPACITY = N` with `N` a value parameter of the block is taken for a type and refused. Target: `binding_head` enters `Scope.of_def(def)`.
      Test: `struct Ring[T, comptime N: usize] { items: Array[T, N] }` and `impl[T, comptime N: usize] Ring[T, N] { pub comptime CAPACITY = N }` in `tests/check/type_names.hype`, and a use `Ring[u8, 4].CAPACITY`: no error, a `usize` of 4. C is right. Shared case.
- [ ] `resolve/traits.hype:688` and `resolve/traits.hype:1144`: `trait_impls` and `impl_types` enter the module and not the block, so nobody asks whether a bound that could not be read is the reason. One mistake gives two errors. Target: both enter `Scope.of_impl(block)`, and the three matches on `solve` (lines 698, 1098, 1144) become `Resolver.hold`.
      Test: `trait Eq2 { }`, `trait Show2: Eq2 { }`, `struct Foo[T] { value: T }`, `impl[T: Eq2] Eq2 for Foo[T] { }`, `impl[T: Missing] Show2 for Foo[T] { }`: the one error "`Missing` is not declared". Shared case, `err_type_bounds`.
- [ ] `resolve/traits.hype:1214` and `compiler/c/src/sema/conformance.c:51`: an impl of `Copy` never asks it, in either compiler. Target: before `CopyField`, find the part of the field that is not copied, and ask of that part. Asked of the whole field, `Option[T]` would still give the second error.
      Test: `impl[T: Missing] Copy for Foo[T] { }`, and the same for `struct Bar[T] { value: Option[T] }`: one error each, at `Missing`. Shared case.

#### sema-tables-4. A condition on the target reads alike however it is written
Files: `resolve/conditions.hype`, `tests/check/when.hype`; `compiler/c/src/sema/condition.c`
Needs: nothing      Waits for the owner: nothing
- [ ] `resolve/conditions.hype:176`: `Os.Linux == target.os` is not read as the target, while C reads both orders. So the bootstrap takes code that the compiler refuses. Target: `variant_equal(lhs, rhs)`, then `variant_equal(rhs, lhs)`.
      Test: `@when(Os.Linux == target.os) fn a() { }` and `@when(target.os == Os.Linux) fn b() { a() }`: no error; the same with `!=` in both. Shared case.
- [ ] `resolve/conditions.hype:188` and `compiler/c/src/sema/condition.c:393`: `is` tells nothing. Target: an arm for `is` that calls `implied_by_pattern`, in C `pattern`.
      Test: `comptime if target.os is Os.Linux { a() }`, `is Os.Linux | Os.Macos` over an item under the same two, and the `else` branch, which knows the opposite: no error.

#### sema-tables-5. "Not read yet" is not "none"
Files: `program/progress.hype`, `program.hype`, `resolve/traits.hype`, `resolve/types.hype`, `resolve/signatures.hype`, `resolve/adts.hype`, `resolve/generics.hype`, `program/solve.hype`, `program/named_values.hype`, `program/shape.hype`; `compiler/c/src/sema/check.c`, `traits.c`, `generics.c`
Needs: sema-tables-2, and c-7 (`settle_supertraits`) for the item of C      Waits for the owner: nothing
- [ ] `resolve/traits.hype:264`: the bounds of a trait are read in the order of the file, and `own_assoc_bounds` (`program/solve.hype:731`) tells "not read" from "none" by the length of the table. With the trait that is used written first, a false second error is told. Target: `bounds: SideTable[Def, Lazy[Run]]`, read by `Resolver.bounds_of`; `Running` is a circle, which `trait_cycles` reports; `unread_types` goes.
      Test: `struct Keyed[I: Listed, T = I.Item] { names: I, item: T }`, `trait Listed: Iterator { }`, `trait Wide: Put[Keyed[Names]] { }`, and the same with the last two exchanged. Both give the one error at `Put[Keyed[Names]]`, that an argument left out is an associated type by its default. Shared case, `err_type_bounds`.
- [ ] `compiler/c/src/sema/check.c:2835`: C reads the bounds of all traits, and so the default of `T`, before those of the structs, so `I` has none yet and the false error is told in both orders, alone. Target: the bounds of a struct and of a trait are read when they are asked for, with a mark while they are.
      Test: the same case, the same error in both orders.
- [ ] `program.hype:129`, `program.hype:303`: two `bool`s and `Progress.Unread` say together how far reading is. Target: `Progress.Reading(Read)` and `Program.has_read`; `Progress.Stopped` where `read_program` returns early, so `Done` means that everything was checked.
      Test: in `progress.hype`, `check_more` of a program with a syntax error returns `true` at once, and its progress is `Stopped`.
- [ ] `resolve.hype:109`, `resolve.hype:114`: `marked_args` and `exact_params` are lists of one step in every resolver. Target: `Resolver.declarations: Option[Declarations]`, made by `read_program` alone.
      Test: the suites as they are.
- [ ] `resolve/types.hype:764`: a default finds its circle in a list of its own, though it is a `Lazy`; `signature`, `struct_fields` and `enum_variants` fall through on `Running`. Target: all four set `Running` before they read. A default reports `DefaultCycle` on it; the others panic with the name of the definition. `struct_fields` of a shape is `Running` on purpose (`program/shape.hype:92`) and is asked through `shape` alone, which reports `ShapeCycle`. `defaults_open` goes.
      Test: the case of `DefaultCycle` in the suite as it is.

#### sema-tables-6. A depth that is passed is told
Files: `program/solve.hype`, `resolve/traits.hype`, `check/traits.hype`, `borrowck/same_regions.hype`, `program/error/trait_error.hype`, new `tests/check/err_deep_headers.hype`, new `tests/check/supertraits.hype`, `tests/check/err_traits.hype`; `compiler/c/src/sema/inference.c`, `conformance.c`, `traits.c`
Needs: sema-tables-5; c-7 for the last item      Waits for the owner: nothing
- [ ] `program/solve.hype:1007`, `program/solve.hype:1165`: two headers nested past 128 levels are said not to overlap, and the first impl is taken. Target: `Unified`; coherence reports `TraitError.HeaderTooDeep(at)` at the later impl for `TooDeep`. `is_written_alike` gives it on, and the signature is reported in the same way.
      Test: `impl[T] Deep for W[…W[T]…]` and `impl Deep for W[…W[i32]…]` with 100 levels are told to overlap, and the like for `Deeper` with 130 levels gives `HeaderTooDeep` at the second. Shared case, `err_deep_headers`.
- [ ] `compiler/c/src/sema/inference.c:195`, `compiler/c/src/sema/conformance.c:122`: the same. Target: `Unified`, and the same error in the same places.
      Test: the same case.
- [ ] `program/solve.hype:705`: the list of supertraits is cut at 128 without a word, so a type that has a trait is told to lack it. Target: `with_supertraits` keeps for each bound the one that led to it, and passes over a trait that is among those before it: that is a circle, which `trait_cycles` reports. With none, each chain is as long as there are traits. As two arguments a step still double, `trait_cycles` also reports a trait with more than `SUPERTRAITS_MAX = 4096` in all, by `SupertraitsTooMany`, and the walk stops there. The two other loops over the constant (`check/traits.hype:381`, `borrowck/same_regions.hype:519`) go by associated types, which `trait_cycles` does not see: they keep 128 under a name of their own.
      Test: `trait T0: T1 { }` … `trait T139 { }`, `fn needs[T: T139](x: &T) { }`, `fn has[T: T0](x: &T) { needs(x) }`: no error. Shared case, `supertraits`. `trait Grow[T]: Grow[Option[T]] { }` with `fn f[T: Grow[u8]]() { }`: the one error of the circle. `trait D0[A]: D1[(x: A, y: u8)] + D1[(x: u8, y: A)] { }` … `trait D12[A] { }`: `D1` has 4,094 and passes, `D0` has 8,190 and is refused. Shared case, `err_traits`.
- [ ] `compiler/c/src/sema/traits.c:195`: C takes the chain and has no end on `Grow`, which c-7 repairs. Target: `settle_supertraits` passes over the same traits and refuses past the same 4,096.
      Test: the same cases.

#### sema-tables-7. What ends with a value of a generic struct
Files: `program/ownership.hype`, `compiler/hype/ide/src/refactoring_tests.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `program/ownership.hype:242`: the argument of a struct that holds a `Vec` of it is not asked, as only a struct with a destructor of its own is taken to end it. An editor then offers to move a value whose end prints. Target: `is_held` is `program.destroys.contains(&def) || …held.by_value`.
      Test: with `pub struct Many[T] { pub list: Vec[T] }` in `SHAPES`, taking the one read of a binding of `Many[Ends]` in is not offered; for `Many[u8]` it is not either, as today for any struct that may run something. `Few[u16]` stays offered.

#### sema-tables-8. The bootstrap takes a `dyn` with an operation by value
Files: `compiler/c/src/sema/dynamic.c`, `tests/check/err_dyn.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `compiler/c/src/sema/dynamic.c:69`: an operation that takes `self` by value and names `Self` again makes the trait one with no `dyn`, against `DESIGN.md`, "one that takes `self` by value is no obstacle". Target: after the test for parameters of its own, `return NULL` where `self` is no reference: the test of `in_table`, in one helper for both.
      Test: `fn joined(self: Self, other: Self) -> Self` in `trait Shape` of `err_dyn.hype` and in its impls. `err_dyn.err` changes in its line numbers alone. Shared case.

#### sema-tables-9. One reader of markers
Files: `compiler/hype/syntax/src/ast.hype`, new `program/marker.hype`, `program/{hint,lang,layout_marker,deprecated,cases}.hype`, `resolve/{collect,markers,adts,signatures,generics,traits,lang}.hype`, `tests/check/err_markers.hype`; `compiler/c/src/sema/{lang,record,methods}.c`
Needs: nothing      Waits for the owner: nothing
- [ ] `program/hint.hype:50`, `program/lang.hype:290`: nine places open the node of a marker, each with its own match and panic. Target: `Ast.marker`. `derive_list`, `bare_marker`, `marker_name` and `is_default` go. The sentence over `lang_mark` (`resolve/collect.hype:617`) that is `is_default`'s goes with it.
      Test: in `ast.hype`, `@inline` has the name `inline` and no args, `@derive(Eq, Copy)` two args, `@Own(x: 1)` the name `Own`, `@a.b` no name.
- [ ] `resolve/adts.hype:134`, `resolve/signatures.hype:149`, `resolve/generics.hype:237`, `resolve/collect.hype:160`: each asks a chain of comparisons of its own, so `@inline` on a struct is told where it belongs and `@must_close` on a function only that there is no such marker. Target: a `match` on `MarkerKind` at each, and `refused_marker` for the rest, which says where each known marker stands, as it does for `@exact`. In C `refuse_marker` and `unknown_marker` (`compiler/c/src/sema/lang.c:119`) become one function over a table of name and place, with the same texts.
      Test: `@must_close`, `@unsized`, `@exact`, `@layout(c)` and `@non_exhaustive` before `fn f() { }`: one error each, `Misplaced`. Shared case.
- [ ] `resolve/collect.hype:158`, `resolve/markers.hype:19`: `refuse_marker` twice. Target: `refused_marker` in `program/marker.hype`.
      Test: the item before.
- [ ] `resolve/adts.hype:145`, `resolve/generics.hype:237`: a second marker is silent. Target: one `Seen` for an item, and `MarkerError.WrittenTwice` for each but `@derive`, in both compilers.
      Test: each of the five markers twice: one error at the second, with the first as a note. Shared case.

#### sema-tables-10. The modules stand in an order
Files: `value.hype`, new `value/symbol.hype`, `resolve/types.hype`, `compiler/hype/sema/AGENTS.md`, `compiler/hype/AGENTS.md`, what is moved down
Needs: nothing      Waits for the owner: nothing
No change in behaviour.
- [ ] `compiler/hype/AGENTS.md:33`: "its modules use each other in a ring" says less than is so, and no document says what may use what. Target: a decision "The modules stand in an order" under "The package" in `compiler/hype/sema/AGENTS.md`, with the line and the five edges of section 2. A test in `tests/harness/tests/hype/layers.rs` reads the `use` lines of `sema/src`, files of tests left out, and compares them with the order and the list. It starts no compiler, so it is in `gate-test`.
      Test: over texts given to it, an edge `borrowck -> check` fails, and so does an edge of the list that no file has.
- [ ] `resolve/types.hype:3`: `use check.literal.marks` is unused, and the one edge from `resolve` to `check`. Target: delete.
      Test: the check above.
- [ ] `value.hype:16`, `value.hype:42`: `value` uses `program.package.Symbol`, and holds a definition as a bare `usize`. Target: `Symbol` in `value/symbol.hype`; `NamedId { index: usize }` in `value.hype`, with `NamedId.of(def)` and `def()` in `program/named_values.hype`, the two places that turn it.
      Test: the suites as they are.
- [ ] `program.hype:34`, `resolve.hype:120`, `program/error/comptime_error.hype:5`, `program/specialize.hype:39`, `program/instances.hype:548`, `program/impl_constant.hype:31`, `program/frame.hype:36`: small items that the tables or lower layers name stand in files that run passes. Target: `Local` to `program/local.hype`; `STACK_BYTES_MAX` to `program/limits.hype` with `Limits`; `reflects`, `specialized` and `sees_as_impl` to `types/reflects.hype`; `virtual_callee` to `mir.hype`; `signature_of_constant` to `program/signature.hype`; `Frame`, `Spot`, `Wait`, `WaitOf`, `wait_of`, `is_lent` and `room` to `types/frame.hype`; `prepare` of `program/layouts.hype:260` to `mir/prepare.hype`. `DynWritten` goes with `soundness`. What a table or an error holds stays in `program/`, in a file of its own: `Tests`, `Entry` and `StartError` of `program/entry.hype`, `InstanceErrors`, `AdtRegion`, `Laid`, `Shape`, `Tables`, `Source`, `Unmet`, `Step`, `NamedAt`, `NamedType`, `UnsureFn`.
      Test: the suites as they are.

#### sema-tables-11. Three folders for `program/`
Files: the files of `types/` and `drive/` as section 2 lists them, and the `use` lines that name them
Needs: sema-tables-10      Waits for the owner: nothing
Moves alone.
- [ ] `program.hype:770`: tables, questions about types and the drivers of the passes are one folder, so 149 of 168 files hang together. Target: `types/` and `drive/`. `read_program`, `check`, `check_with_hir`, `check_into` and `keep_mir` become functions of `drive/`, and `comptime_value` one of `check/comptime_value.hype`, as a method stands in the module of its type. `settle_values` and `hold_unsure_fns` go to `drive/settle.hype`. `driver`, `ide` and `lsp` call `check(&mut program)`, and the two documents that name `Program.check` follow.
      Test: the suites as they are; `layers.rs` with the folders as they are now.

#### sema-tables-12. One way to tell an error
Files: new `program/told.hype`, `program/reported.hype`, the 22 files that push to `errors`
Needs: sema-tables-11      Waits for the owner: nothing
- [ ] `program.hype:308`: 82 places push to `errors` and 7 call `report`; 78 write `Reported()` by hand, which proves nothing. Target: `Told` with private lists, `report` and `warn`; `Reported` with a private field.
      Test: the suites as they are. A `Reported()` outside the file does not compile.
- [ ] `program.hype:921`: `assert_reported` walks every tree and gives nothing back. Target: it returns `Reported`, for the places that meet a missing row; `Sources.has_syntax_error` replaces the walk.
      Test: in `program/tests.hype`, a program with a syntax error alone and one with a type error alone both pass `assert_reported`.

#### sema-tables-13. The small parts of `Program`
Files: `program.hype`, new `program/{named_values,markers,intrinsics,closures,comptimes,data,frames,editor}.hype`, their one to four writers each
Needs: sema-tables-12      Waits for the owner: nothing
No change in behaviour but the first item's speed.
- [ ] `program/vtable.hype:157`: `drop_in_place` searches the map of intrinsics at each instance and each table, and finds it first only as another pass reads it before all others. Target: `Intrinsics.drop_in_place`, set by `insert`; the function goes.
      Test: the suites as they are.
- [ ] `program.hype:102`: 23 fields that one to four files write are open to all. Target: `NamedValues`, `Markers`, `Intrinsics`, `Closures`, `Comptimes`, `Data`, `Frames` and `Editor`, private where the table of section 2 names one writer. `push_global`, `push_block`, `push_list`, `push_texts` and `global` become methods of `Data`.
      Test: the suites as they are.
- [ ] `program.hype:1495`, `program.hype:1513`, `program.hype:1412`: two calls of `fill` on types with nothing to fill, and `ty_list`, which nobody calls. Target: delete the three.
      Test: the suites as they are.

#### sema-tables-14. Sources, types, and what declarations state
Files: `program.hype`, new `program/{sources,adts,traits,solver}.hype`, `program/types.hype`, their readers
Needs: sema-tables-13      Waits for the owner: nothing
No change in behaviour. Two commits: `Sources` and `Types` first, the readers of `asts` and `files` are many and mechanical.
- [ ] `program.hype:102`, `program.hype:666`: target `Sources`, whose `add_module` takes a tree that the loader has parsed, with `known_tree` for one of the program before and `unreadable` for how to parse, and `effects`, `result_sources` and `positions` in `Types`, whose `new` interns the empty lists that `program.hype:783` interns by hand.
      Test: the suites as they are.
- [ ] `program.hype:102`: target `Adts`, `Traits` and `Solver`. `Solver.set_impls` clears the solutions, in place of `resolve/traits.hype:597`.
      Test: the suites as they are.

#### sema-tables-15. The items of a trait and of an impl
Files: new `program/members.hype`, `resolve/{collect,traits,lang,dyn_types}.hype`, `program/{vtable,effect_holds,used_effect}.hype`, `check/{traits,offered,effects}.hype`
Needs: sema-tables-14; soundness-8, which mends two of the loops      Waits for the owner: nothing
- [ ] `check/traits.hype:388`, `check/offered.hype:192`, `program/used_effect.hype:52`, `program/vtable.hype:199`, `program/vtable.hype:233`, `program/effect_holds.hype:180`, `resolve/dyn_types.hype:30`, `resolve/collect.hype:64`, `resolve/lang.hype:217`, `resolve/lang.hype:258`, `resolve/traits.hype:818`, `resolve/traits.hype:851`, `resolve/traits.hype:1158`: thirteen loops go through the items of every trait or impl for those of one, and rest on the order of a map. Target: `Members.items_of` and `items_of_impl`, filled by the collector as it declares the items of a trait or a block, one after another.
      Test: in `members.hype`, two traits with the items `a, b` and `c`, an impl of the first with `b, a`: `items_of` gives `[a, b]` and `[c]`, `items_of_impl` `[b, a]`, a trait with none `[]`. The files of `tests/ir/` with a table stay as they are, which holds the order of slots.
- [ ] `program/used_effect.hype:52`: `is_shared_effect` reads the operations' trees at each of nine callers. Target: `Members.shared_effects`, set by the collector from the first parameter of each operation.
      Test: the suites as they are.
- [ ] `check/traits.hype:381`: `traits_of` asks `bounds_on` three times for one method. Target: once, and `has_bound_method` takes the list.
      Test: the suites as they are.

#### sema-tables-16. A definition has all its rows
Files: new `program/defs.hype`, `program.hype`, `program/{specialize,shape,entry,signature}.hype`, `check/closure.hype`, `resolve/{generics,traits,type_names}.hype`
Needs: sema-tables-5, sema-tables-15      Waits for the owner: nothing
- [ ] `program.hype:994`, `program.hype:909`, `program/specialize.hype:231`, `program/shape.hype:85`, `program/entry.hype:569`, `check/closure.hype:776`: `push_def` pushes six rows and its callers two more, with the same four lines, or a later pass does. Target: `Defs.declare` and `Defs.make`; the passes over generics and bounds assign. What a copy takes over (`specialized`, `trait_fns`) is in `make`.
      Test: in `defs.hype`, after one `declare` and one `make` of each `Made`, every column has as many rows as `defs`, and `generics` and `bounds` of the made ones are empty and `Done`. "Who owns what" in `compiler/hype/ARCHITECTURE.md` then names the parts of `Program`.
- [ ] `program/specialize.hype:209`: `signature_with` spells out `Signature.of_types`. Target: call it.
      Test: the suites as they are.

#### sema-tables-17. An instance has one state
Files: `program/instances.hype`, `program/specialize.hype`, `program/impl_constant.hype`, `program.hype`, `check.hype`, `drive/instances.hype`, `compiler/hype/collections/src/interner.hype`, `compiler/hype/ir/src/{leaves,c_rules}.hype`
Needs: sema-tables-16; driver-19, which writes `interner.hype` anew      Waits for the owner: nothing
- [ ] `program/instances.hype:348`: whether an instance is named, being made, made or failed is read from which of six maps lacks it, and one that failed is tried again by each root. Target: `Instances` with `InstanceBody` and `MadeInstance`; `Interner.intern_new` for the new one. The parameters as a call passes them are found before the body is checked, so `Making` has the whole signature.
      Test: in `instances.hype`, a name asked twice gives one id and `is_new` once. A program whose two functions call one instance that fails tells its error once, and its row is `Failed`. The order of functions in `tests/ir/` stays.
- [ ] `program/instances.hype:435`: that a function reflects is concluded from three tables. Target: `bodies: SideTable[Def, Lazy[BodyState]]`; the check of a body says `OfEachInstance`, and a body that names a value which failed is `Err(Reported)`. Today such a body records `Done(Ok(()))` (`check.hype:398`), which others read as "each instance checks its own".
      Test: `tests/check/err_comptime_chain.hype`: a generic function that names a constant with an error, called twice: the constant's error once and nothing else, as both compilers print today. Shared case.
- [ ] `program/instances.hype:111`: `Reach.run` is one function of 282 lines and sets `self.reached` by hand in ten places. Target: `read_body`, `rewrite_call`, `make_table` and `enqueue`, each for one item with a `Result`; the loop over them records an error once and goes on.
      Test: a body with two calls that fail in two ways tells both errors.

#### sema-tables-18. The solver and the traits in files by what they do
Files: `types/solve.hype`, new `types/{impls,unify,normalize}.hype`; `resolve/traits.hype`, new `resolve/traits/{bounds,coherence,conformance,assoc}.hype`
Needs: sema-tables-14      Waits for the owner: nothing
Moves alone.
- [ ] `program/solve.hype:827`: search, table of impls, unification and normalizing in 1,302 lines, which share only `TraitRef`. Target: four files. `match_args` stays apart from `unify`.
      Test: the suites as they are.
- [ ] `resolve/traits.hype:52`: headers and bounds, coherence, the check of an impl against its trait, and associated types in 1,378 lines. Target: the four files.
      Test: the suites as they are.

#### sema-tables-19. Impls by the head of their type
Files: new `program/impl_index.hype`, `types/{impls,solve}.hype`, `resolve/traits/{coherence,conformance}.hype`, `check/overload.hype`, `borrowck/same_regions.hype`
Needs: sema-tables-18      Waits for the owner: nothing
- [ ] `program/solve.hype:513`: a goal tries every impl of its trait, up to 881 for `Copy`, with a list for the parameters of each generic one: 3 % of a check. Target: `ImplIndex.of_head`; the list is `Solver.bindings`, cleared for each. A type being inferred takes `of_trait`.
      Test: in `impl_index.hype`, impls for `u8`, `A`, `A[T]`, `&T` and `T`: `of_head` of `u8` gives the first and the last, of `A` the second, the third and the last, of `B` the last; `head` of a parameter is `Any`.
- [ ] `resolve/traits.hype:565`: coherence compares each pair of a trait's impls, 385,000 for `Copy`: 0.4 % of a check here, half a second at 8,000 impls. Target: within a head, and each with those of `Any`. Errors keep the order of the blocks: each later impl names the first one it overlaps.
      Test: the cases of `ImplOverlap` as they are, and two that overlap only through `Any`, in both orders.
- [ ] `resolve/traits.hype:685`: each impl is looked for among its trait's to know whether it was refused. Target: `ImplIndex.is_refused`.
      Test: the suites as they are.

#### sema-tables-20. The state of a type is one row
Files: `program/layouts.hype`, `types/{subst,layouts}.hype`, `program/adt.hype`, `drive/frame.hype`
Needs: sema-tables-1, sema-tables-14      Waits for the owner: nothing
- [ ] `program/subst.hype:172`: what `fill` finds of a type is in five maps and lists by `TyId`, a dense number. Target: `Layouts` with `Filled`; `is_broken` reads the row and does not walk.
      Test: in `layouts.hype`, a table over types and their `Filled`: a struct before it is asked for is `Not`, `Option[u8]` is `Held` with a layout of 2 bytes, a struct with a parameter in it `Held` with none, one with an unknown field `Broken`.
- [ ] `program/layouts.hype:174`, `program/layouts.hype:88`: the layout of a tuple or a closure is worked out again at each question, and at each of its fields. Target: `fill` keeps it in the same row, with its offsets; `layout` still works out one that no body holds.
      Test: the same table with `(x: u8, y: u32)`: 8 bytes, offsets 4 and 0. The interpreter's side is `sema-bodies`.

#### sema-tables-21. The shape of an intrinsic and the list of lang items stand once
Files: `program/{intrinsic,lang,lang_shapes}.hype`, `resolve/signatures.hype`, new `resolve/intrinsics.hype`, `resolve/markers.hype`
Needs: sema-tables-9      Waits for the owner: nothing
- [ ] `resolve/signatures.hype:281`, `program/intrinsic.hype:236`: the signature of each of 55 intrinsics is written four times, in a doc comment, by name, as text and as 300 lines of checks. Target: `IntrinsicShape`, one row each, as `compiler/c/src/sema/intrinsic.c:66` has it; the check in `resolve/intrinsics.hype`, the text by `LangShapes.write_ty`. What a type cannot say stays code: `Filled` of a `Copy` type, `Panic` and `Assert`. The functions of the language (`resolve/lang.hype:112`) become rows of the same type; both effects of a call, `unsafe` and `async`, are then compared for each, which `soundness` asks for.
      Test: for every variant the text of its row equals the text of today, in a table that goes once it has passed; a `core` whose `size_of` returns `i32` gives the error of today.
- [ ] `resolve/signatures.hype:686`: `is_marker` is there for `generics` and `adts`. Target: gone with batch 9, or in `resolve/markers.hype`.
      Test: the suites as they are.
- [ ] `program/lang.hype:256`: which lang item a trait is takes up to 82 comparisons, twice a goal. Target: `LangItems.of: Map[DefId, LangItem]`, filled by `set`; `has_builtin` takes the item that its caller has.
      Test: `item_of` of a set item and of another definition.
- [ ] `program/lang.hype:109`: 82 variants are written again beside their count. Target: `impl LangItem { comptime COUNT: usize = Self.variants.len() }` as the length of the array, so one left out does not check.
      Test: the test of `program/lang.hype:328`, over `COUNT`.

#### sema-tables-22. `Hir` without its printer, `Init` and `Arm` as rows
Files: `hir.hype`, new `hir/dump.hype`, `check.hype`, `check/{statement,construct,pattern,usefulness}.hype`, `mir/{lower,constant_writer}.hype`, `code.hype`, `code/tested.hype`
Needs: sema-bodies-17, for `HirTables`      Waits for the owner: nothing
- [ ] `hir.hype:359`: 411 of 769 lines print. Target: `hir/dump.hype`; `.Implementation(value)` for `.Implementation(effect_def)` at 547, which binds a value.
      Test: the `.hir` files as they are.
- [ ] `hir.hype:202`: `Expr.Init` and `Expr.Arm` are no expressions, and nine places panic on them. Target: `Init` and `Arm` in tables of their own. `code/` finds the arm of a node through its `Match`.
      Test: the `.hir` files as they are, and the tests of `ide`.

#### sema-tables-23. One key for no bounds
Files: `program/defs.hype`, `types/solve.hype`
Needs: sema-tables-16      Waits for the owner: nothing
- [ ] `program.hype:853`: a goal is kept with the run of the bounds in scope, and no bounds are another run for each definition. So 17,904 answers are kept for 7,087 goals. Target: `keep_bounds(&[])` gives `NO_RUN`, and `solve` takes `NO_RUN` where nothing in the goal's arguments is a parameter or an associated type.
      Test: in `types/solve.hype`, `u32: Copy` asked in two functions, one with bounds, gives one row of `solutions`; `T: Copy` in the two gives two.

#### sema-tables-24. The body of an instance is written once
Files: `mir.hype`, `program/instances.hype`, `program.hype`
Needs: sema-tables-17, driver-19      Waits for the owner: nothing
- [ ] `mir.hype:558`: a generic body is copied by interning each of its lists, and `substitute` interns each list again. Target: `Mir.instance_of`: tables reserved for the generic's length, projections and cases copied as they are, each list of operands interned once with the arguments in. What `copied` of the interner itself costs is driver-19.
      Test: the `.mir` files as they are. The time of a check of `compiler/hype/driver` before and after is noted in `docs/research/`: instances are 12 % of it.
- [ ] `program.hype:1605`: the index of each list stays with a finished body, though nothing is added to it. Target: `keep` turns it into its rows, and gives back what its lists hold too much.
      Test: the peak of a check of `compiler/hype/driver`, 316 MiB before. The indexes held 3 MiB and the slack 54.

#### sema-tables-25. The limit of instances is one of memory
Files: `program.hype`, `program/tests.hype`
Needs: sema-tables-24      Waits for the owner: nothing
- [ ] `program.hype:369`: 3.6 GB are in use before `TooManyInstances` is told. Target: the number that is picked, with the bytes it was measured at in its comment.
      Test: the test of the limit as it is; the peak of `fn g[T](x: T) { g(L(t: x))  g(R(t: x)) }` when the error is told, under 1 GB. C has no count at all: c-8 gives it the same number first, and no shared case has it, as each compiler works for seconds until it is told.

#### sema-tables-26. Small things in `resolve/`
Files: `resolve.hype`, `resolve/{types,signatures,imports,type_names,conditions}.hype`
Needs: sema-tables-2      Waits for the owner: nothing
- [ ] `resolve/types.hype:617`: an arm that ends as `ty_behind` does. `resolve/types.hype:815`: `!(… != …)`. `resolve/signatures.hype:194`: a list copied from a scratch list that nobody else uses. `resolve/imports.hype:64`: the parent's path is built and interned to find what `Module.parent` holds. `resolve/type_names.hype:36`: a `SideTable[Def, bool]` for a `BitSet[Def]`. Target: each as it says.
      Test: the suites as they are.
- [ ] `resolve/conditions.hype:427`: how a name is found in a module, written again. Target: `resolver.item_known(symbol)`.
      Test: the suites as they are.

#### sema-tables-27. Small things in `program/` and `check/`
Files: `program/{regions,closure,ownership}.hype`, `check/{fit,number,call,closure,effects,traits,overload,usefulness}.hype`, `value/int.hype`, the 31 files with `Self::`
Needs: sema-tables-11      Waits for the owner: nothing
- [ ] `program/regions.hype:556`, `program/closure.hype:118`: which regions of a type are given, walked twice. Target: `regions.each_given(program, declared, ty, before, next, each)`.
      Test: the suites as they are.
- [ ] `program/ownership.hype:24`: `is_copy` walks the parts that `builtin_copy` walks. Target: it answers `.Copied` and `.Moved` and leaves the rest to `solve`.
      Test: the suites as they are.
- [ ] `check/fit.hype:383`, `check/fit.hype:456`: two boxes are taken apart twice. Target: `boxes_of_one_alloc`. `check/number.hype:283`, `check/call.hype:1140`, `check/closure.hype:1202`: a labeled argument is refused three times. Target: `unlabeled_arg`.
      Test: the suites as they are.
- [ ] `check/effects.hype:238`: an arm that nothing reaches. `check/traits.hype:532`: a question that is never true. `check/traits.hype:646`: a second `has_function`; the one of `program/solve.hype:539` becomes `may_have_function`. Target: each as it says.
      Test: the suites as they are.
- [ ] `check/usefulness.hype:154`: `Cases.arms` is written and never read. `value/int.hype:202`, `program.hype:1286`: `named` and `Program.bodies` serve tests alone. Target: delete the first, `@when(test)` on the others.
      Test: `hype check` of the packages.
- [ ] `program/shape.hype:117`, `program/closure.hype:74`: the doc of `held_fields` tells of arguments that it does not give, and 104 links in 31 files name `Self::` on a function that has none. Target: "The run of the fields of `ty` itself: a derived struct's by its arguments", and one sweep that links by name.
      Test: a search for `Self::` in `compiler/hype` and `library` finds none.

#### sema-tables-28. Imports that nothing reads
Files: 48 files of `sema/src`; for the warning `program/error/warning.hype`, `drive/`, `compiler/c/src/sema/`, `docs/DESIGN.md`, new `tests/check/unread_imports.hype`
Needs: sema-tables-11; for the warning also backend-37, core-std-18, driver-24, front-25 and net-libs-22, which take out what it would tell of      Waits for the owner: nothing
- [ ] `program/missing.hype:3`, `resolve/traits.hype:27`, `check/construct.hype:35`: 52 dead `use` lines or names in `sema`. Target: they go, by the list of a search. A name that stands only in a string counts as unread.
      Test: the search finds none.
- [ ] No compiler tells of a `use` that nothing reads, so such lines come back. Target, with a yes: a warning at the name, in both compilers, for a name of a `use` that no other node of the file's tree names. What a condition leaves out and a `test` count as readers, as another target or `hype test` reads them; an `export use` is read by others. The rule goes into `docs/DESIGN.md`. Own reasoning.
      Test: shared case `unread_imports`: one of two names in braces is unread and told; a name read only under `@when(target.os == Os.Windows)`, one read only in a `test` and one read only in a `use` in a function are not. The packages of the repository give no such warning.

#### sema-tables-29. The slots of a table have a test of their own
Files: `types/vtable.hype`
Needs: sema-tables-11, soundness-8, soundness-11      Waits for the owner: nothing
- [ ] `program/vtable.hype:195`: nothing holds that a table's slots are those that a call counts. Target: a test.
      Test: a trait with `a`, `b[T]`, `c(self: Self)` and `d` over a supertrait with `s`: for each function in the table, the instance at `dyn_slot` of it is its own.

