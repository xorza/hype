# Hype language audit (2026-12-23)

Three accepted programs break promises a reader could reasonably rely on. A value read through a shared
reference changes while borrowed, a file closes through a different filesystem, and leaving an empty function
prints a line. **I would settle those three rules before optimizing code or building async on them.**

This is a review of [the design](../../DESIGN.md), including its open questions, against the library, both
compilers and other languages. All recommendations are proposals. The [previous audit](2026-12-22-language-audit.md) covered
much of the surface syntax.

I used the working tree during the `comptime match` change from `1e52b46` to `8392749`. The existing Rust bootstrap
built a fresh Hype compiler. Both checkers agreed on acceptance or rejection in 40 temporary packages, including
controls. The interpreter and native runs agreed on output and exit status in all 18 run cases.
[Examples and results](2026-12-23-language-cases.md) are grouped by question. Async and fetching are design
reviews only. The comparisons with other languages use their published documents.

## Where guarantees fail

### 1. Reflection can bypass a lock

[Reflection](../../DESIGN.md#reflection) lets another module read a private field through a shared reference.
[Mutex](../../library/std/src/sync.hype) promises access to a shared mutex's value only for the duration of `lock`.
[The probe](2026-12-23-language-cases.md#reflection-and-the-lock) took an ordinary `&i32` to the private value,
read `42`, ran `m.lock(|n| *n = 99)`, then read `99` through the same reference. A direct `m.value` failed.

**Give reflection the same access as a named field.** Check access at the use of a descriptor, even if another
module made it. Keep the [derive rule](../../DESIGN.md#attributes) that lets the defining module opt in through
an impl. A generic visitor outside that module should fail if it requires inaccessible fields. Silently skipping
them could make two different values compare equal. A debugger or printer can use the type's `Show`.

This costs unrestricted external inspection. It also keeps private representation changes out of generic client
code. [Rust's interior mutability contract](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html) makes the
critical distinction explicit. A shared reference to a lock can permit changes inside it while an ordinary
reference to its contents still requires those contents to stay stable. Hype also needs that distinction in
the optimizer's rules for `Mutex`, `Atomic` and allocator state.

### 2. Closing once can close the wrong file

[File](../../library/std/src/fs.hype) stores a number meaningful to the implementation of `Fs` that returned it.
Its methods use the implementation in force at the call. In [two fakes of the same type](2026-12-23-language-cases.md#file-ownership),
A opened file 7 and B got the close. This worked both with B nested inside A and after A had ended.
`@must_close` correctly counted one consumption. It could not tell whose resource it consumed.

**Tie a handle to the particular provider that created it.** I would have each `with` introduce a distinct
compile-time identity, inferred through calls like an existing loan. A handle can return to a caller using that
provider. Reject escape from a local provider and use under a different one. A type check alone misses two
instances of the same fake, and a lifetime alone misses nested replacement. [Generativity](https://docs.rs/generativity/latest/generativity/)
shows the distinction. It costs an identity to track through generic code and `dyn` calls.

Apply the same test to [Child](../../library/std/src/process.hype). Keep raw numbers inside the provider boundary
too. Today `Fs.open` and `Fs.close` are public operations on ordinary integers, so a caller can bypass the
handle entirely. [Rust's owned and borrowed handles](https://doc.rust-lang.org/std/os/fd/index.html) separate
owning a resource from knowing its number. If per-provider tracking is too much for the language, a narrower
alternative is a scoped API that performs operations through the original provider and closes the handle before
returning. That prevents returning an open handle to the caller.

### 3. A callback can perform I/O during destruction

[This destructor](2026-12-23-language-cases.md#implicit-cleanup) calls a field of type `&fn()`. Passing the
object to `fn quiet(e: Event) { }` prints `on drop`. The caller had `Out`, but neither the destructor nor
`quiet` declared it. Even [a callback spelling `uses dyn Clock`](2026-12-23-language-cases.md#a-callback-with-an-effect-list)
can carry `Out` as well. This follows the [closure rule](../../DESIGN.md#closures) and conflicts with
[effect-free destruction](../../DESIGN.md#destructors).

**Make two promises explicit.** Let `uses` say which implementations the caller must supply. Separately, track
what calling a value can do through captures. Forward those requirements through higher-order calls, including
generic helpers and trait dispatch. Require an empty set of outside effects for implicit destruction, rejecting
unknown callbacks there. A check only for a direct call in `destroy` misses a helper that invokes it.

Keep the convenient `each(|x| print(x))`. [Effekt](https://effekt-lang.org/docs/concepts/effect-polymorphism)
explains why passing a callback can supply its own effects. [Blood's language guide](https://raw.githubusercontent.com/anomalyco/blood/dev/docs/guide/language.md)
limits closures to inline arguments. That simpler restriction would cost Hype real uses such as
[Writer.sink](../../library/std/src/fmt.hype) and the [thread job](../../library/std/src/threads.hype).
Until the distinction is tracked, an empty `uses` list cannot prove determinism or justify reusing a call's result.

### 4. Safe library functions can skip an effect entirely

[The clock control](2026-12-23-language-cases.md#clock) rejects `Clock.now().ns` without `uses Clock` and accepts
`system.now_ns()` in the same function. [The platform API](../../library/std/src/platform/system.hype) also
exports safe file and process operations. The lower platform modules are public too. A fake cannot intercept
a direct call. This is a library boundary problem even if every closure rule stays as it is.

**Keep raw access behind the trusted implementation.** Existing `unsafe fn` can mark calls that require the
implementation to uphold the effect contract. Package visibility would also let the library share internals
without exporting them, as [Rust's `pub(crate)`](https://doc.rust-lang.org/reference/visibility-and-privacy.html#pubin-path-pubcrate-pubsuper-and-pubself)
does. Visibility alone still leaves safe callers inside the package.
[Blood limits host service wiring](https://raw.githubusercontent.com/anomalyco/blood/dev/docs/guide/effects.md)
and [Zig passes an I/O implementation](https://ziglang.org/download/0.16.0/release-notes.html#IO-as-an-Interface).
Hype already has the useful abstraction in `uses` and `with`. Enforce it at the bottom.

## Simplifications with evidence

### Let associated types declare constraints

- **Slicing.** Say yes to [`&vec[a..b]`](../../DESIGN.md#not-decided-yet). Permit `@unsized type Output` in
  [Index](../../library/std/src/ops.hype), with the existing restriction on by-value use. Implement range indexing
  with output `[T]` and use the slice bounds checks for shared and mutable ranges. Cover omitted endpoints and
  `..=` too. An unsized output alone leaves those expressions without a lowering. [Rust's Index](https://doc.rust-lang.org/std/ops/trait.Index.html)
  is a direct precedent.
- **Iteration.** Allow `type IntoIter: Iterator` on [IntoIterator](../../library/std/src/iter.hype). Today
  `type IntoIter = i32` passes until a loop uses it. Also, [one type with both traits](2026-12-23-language-cases.md#iteration)
  yielded `1, 0` directly and `0` via `.into_iter()`. Make `for` use a single conversion for user types.
  Every iterator converts to itself and a competing conversion is an error, as in
  [Rust](https://doc.rust-lang.org/std/iter/trait.IntoIterator.html). A deliberately different traversal gets
  a named method.

Both let the associated type say what its generic users may assume. The cost is checking those constraints at
the impl and carrying them through projections. Neither needs generic associated types.

### Expose the facts the compiler already has

**Give reflected variants a zero-based declaration index and reflected lists a length.** Replace
`v.has_one_field` with `v.fields.len() == 1`. The [resolver](../../compiler/hype/sema/src/resolve/reflection.hype)
already has the position and computes that boolean from the length. [Hash](../../library/std/src/hash.hype),
[VariantIndex](../../compiler/hype/collections/src/variant_index.hype) and [the syntax tree](../../compiler/hype/syntax/src/node.hype)
each search variants by name to reconstruct their position. `v.index` removes those searches. Specify source
order and keep it distinct from an ABI tag or a persistent ID. [Zig's type information](https://ziglang.org/documentation/0.17.1/#typeInfo)
similarly exposes indexed field metadata.

**Keep compile-time evaluation at the use site.** [Zig's compile-time expressions](https://ziglang.org/documentation/0.17.1/#Compile-Time-Expressions)
let one function run in either phase. Hype already has this. A separate function marker would earn its cost if
it gave a checked guarantee to generic clients independently of the arguments. Keep the explicit
`comptime match`. Coverage of all patterns and checking only the selected body are two useful,
distinct promises. Include every target in verification of the bodies.

### Cleanup on failure

[Transferring a file after validation](2026-12-23-language-cases.md#cleanup-on-failure) exposes a real gap between
`?` and `defer`. Propagation leaves the file open on failure. Unconditional cleanup conflicts with giving it
away on success. Both checkers caught both mistakes. A `catch` that closes and then propagates passed.

[Zig's `errdefer`](https://ziglang.org/documentation/0.17.1/#errdefer) and
[Blood's cleanup rules](https://raw.githubusercontent.com/anomalyco/blood/dev/docs/guide/effects.md) address
this case. **Keep the explicit catch for now.** For several fallible steps, put them in one helper borrowing
the file and catch once. If that pattern recurs, consider `errdefer` for `Result` exits. It must also cover a
forwarded error, even when no `?` or `fail` appears. A deferred action must still satisfy the ownership check.

### Everyday syntax

| Question | Recommendation and cost |
| --- | --- |
| Is a value present? | Prefer `x is Some(_)`, `x is None`, `r is Ok(_)`, `r is Err(_)`. The noncopyable string probe preserved the value. Retire the four predicate methods once call sites that take a method as a value are accounted for. A chain such as `.is_some().then(...)` needs parentheses. |
| What does `Some(LIMIT)` test? | [It captured 42](2026-12-23-language-cases.md#constant-in-a-pattern) with `comptime LIMIT = 1_i32` in scope. Reject a pattern binding that shadows a visible constant. Use `Some(n) if n == LIMIT` or `is Some(n) && n == LIMIT`. Ordinary shadowing can stay. [Rust gives paths priority](https://doc.rust-lang.org/reference/patterns.html#identifier-patterns), which would make a new import change the reading of an existing pattern. |
| How many times can a closure run? | Describe a callback taken as `fn()` by value as **at most once**. A second call failed and a callee that ignored it passed. Keep owned must-close captures out until there is a rule for the skipped call. |
| Where do `return`, `?` and `fail` go? | Let all three end the innermost function or closure. This gives named and inline tasks the same cleanup paths. The cost is a local return meaning inside closures. [Rust applies the same boundary to return and propagation in async blocks](https://doc.rust-lang.org/reference/expressions/block-expr.html#async-blocks). |
| Why is a tail `Err(e)` illegal? | A temporary binding makes the same return legal. Prefer ordinary `Result` expressions everywhere and `fail` for an immediate exit in a larger expression. This gives up the single spelling in tail position. Keep `else` for absence and `catch` for errors, which expose different information. |
| Should parameters have defaults? | I would keep parameters required for now. An eager message does work even on success. A lazy one needs a rule for evaluation, capture and effects. Keep `assert(condition)` and ordinary control flow for a custom failure. [Zig's guidance on defaults](https://ziglang.org/documentation/0.17.1/#Faulty-Default-Field-Values) is a useful criterion for options structs. Omitting a field must preserve its invariants. |

**How often this matters.** In 281 source files under `compiler/hype`, `library/std/src` and `examples`, 80 lines
matched `\.as_(?:mut_)?slice\(\)\[[^\]]*?\.\.` and 248 matched `\.(?:is_some|is_none|is_ok|is_err)\(\)`.
These are lines with a match, excluding comment-only lines. A line may contain several calls or a string.
The counts measure spelling. Each replacement needs a type check.

## Contracts to settle before publishing packages

**Lifetimes of mixed structs.** [Lifetimes](../../DESIGN.md#lifetimes) divides receivers into owners and views.
A [reader with both `text: &Str` and `cache: Vec[u8]`](2026-12-23-language-cases.md#a-view-with-owned-storage)
was treated as a view. Returning the cache required `from self`. Returning the input twice through `&mut self`
worked. The two results have different origins. Adding or removing a private reference can change the default
and even make a previously required annotation illegal.

I would keep the short `from` notation, make a borrowed receiver the default for methods and give the
stored input an explicit origin, such as `from inner(self)` for the struct's existing shared lifetime. This costs
an annotation on parsers. It avoids exposing private field names or deriving a public contract from a private
layout. [Mojo's origins](https://mojolang.org/docs/manual/values/lifetimes/) show the value of checking a call
from its signature alone.

**Adding a method can silently redirect a call.** [An unchanged client](2026-12-23-language-cases.md#method-lookup)
printed `1` from its trait, then `2` after the type acquired an inherent method of the same name.
[Lookup](../../DESIGN.md#traits) gives the latter priority. [Packages](../../DESIGN.md#packages) assumes an
addition is compatible. An ambiguity error is preferable to silent redirection. Require `Trait.method` or
`Type.method` on a collision and classify a new collision as breaking. The cost is that some additions require a
new package name. [Cargo also treats inherent additions as potentially breaking](https://doc.rust-lang.org/cargo/reference/semver.html#possibly-breaking-change-adding-any-inherent-items).

**A package name alone carries too much trust.** The [package proposal](../proposal-packages.md#decisions) says
two repositories claiming one name fail. Its [risks section](../proposal-packages.md#risks) says the higher
version silently wins. [Unsafe permission](../../DESIGN.md#unsafe-code) follows the name. A hash verifies the
selected content but cannot establish that a different source is entitled to that name. Reject conflicting
origins before comparing versions, with an explicit root pin for a move or fork. For unsafe packages, bind the
grant to the approved source, including its package directory, even if just one source is present. This costs
an explicit change on relocation. [Go's module identity](https://go.dev/ref/mod#module-paths) includes a path.
Hype can retain its short display names.

**A safety obligation can belong to the implementer.** [Alloc](../../library/std/src/alloc.hype) promises
usable storage to [Vec](../../library/std/src/vec.hype). Its `unsafe fn free` expresses the caller's obligations.
An allocator also owes the caller alignment, uniqueness and validity until release, including across moves.
Today defining `free` already requires a package that enables `unsafe`. The gap is which obligations a reviewer
must check. Generalize the existing `unsafe impl` mechanism to traits with an implementation contract, beginning
with `Alloc`, `Send` and `Sync`. [Rust explains both directions](https://doc.rust-lang.org/reference/unsafe-keyword.html)
and [states the allocator contract](https://doc.rust-lang.org/std/alloc/trait.Allocator.html). This adds one
kind of trait declaration and removes the two-name exception.

## Before async

The [planned model](../../DESIGN.md#threads-and-async) is worth keeping. Structured tasks can borrow from their
parent and finish cleanup before it returns. Four questions affect whether the model can deliver that promise.

- **What happens to the losing result?** Both children can finish with an open handle before cancellation is
  observed. `race` can return only one. Keep the ordinary generic restriction on every result that may be
  discarded, including a late success in `timeout` and an error carrying a handle. Let `join` permit must-close
  results only if it hands back both. [Blood also restricts failure types to discardable values](https://raw.githubusercontent.com/anomalyco/blood/dev/docs/guide/effects.md).
- **Can cleanup itself wait?** If every wait immediately reports `Stopped`, an async close that must finish
  cannot make progress. Require a synchronous way to release ownership, leaving a fallible flush separate.
  State that a deadline requests cancellation and that an uncooperative task can delay return indefinitely.
  [Swift's cancellation model](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0304-structured-concurrency.md#cancellation)
  and [Blood's scoped tasks](https://blood-lang.org/) make useful comparisons.
- **Where does a suspended borrow point?** A task can lend a local buffer to a pending read. Keep that frame at
  a stable address until the loan ends. Workers can pass a reference to it. `Send` alone does not preserve an
  address. This is the [self-reference problem behind Rust's pinning](https://doc.rust-lang.org/std/pin/index.html).
  Hype can solve it internally because a pending call cannot be taken as a value.
- **What is an operation?** A generic `Tasks.join` returning two different types cannot itself be a
  [nongeneric effect operation](../../DESIGN.md#side-effects). Follow [Threads](../../library/std/src/threads.hype)
  with a generic library function over a fixed operation. Define `async` as permission to suspend a task.
  Plain stdin and process calls can still block a worker. [Swift distinguishes potential suspension points](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0296-async-await.md#suspension-points)
  from ordinary long-running work.

## Smaller inconsistencies

| Where | Observation and recommendation |
| --- | --- |
| [Ownership](../../DESIGN.md#ownership) | The rule includes moving an element. [Array cases](../../tests/check/err_arrays.err) and the vector probe reject it. Keep indexed places initialized. Use `replace` or a container operation that closes the gap, as [Blood recommends](https://raw.githubusercontent.com/anomalyco/blood/dev/docs/guide/traps.md). |
| [Copy](../../DESIGN.md#ownership) | The text requires `@derive(Copy)` on a struct. `impl Copy for P { }` works, as it does for [Heap](../../library/std/src/alloc.hype). State the condition as implementing `Copy` and keep derive as the shorthand. |
| [Tuples](../../DESIGN.md#tuples) | Equal field sets in any order form one type. [Dropping `(z: …, a: …)`](2026-12-23-language-cases.md#tuple-cleanup) destroyed `a` before `z`. Specify name order for tuple destruction and reflection, source order for evaluation, and declaration order for nominal types. |
| [Function types](../../DESIGN.md#closures) | In `Handle[fn() uses dyn Out, dyn Named]`, the comma absorbs `dyn Named` as another effect. Parenthesizing the function type worked and the formatter kept the parentheses. Document the grouped form. If revisiting syntax, delimit multi-effect lists inside function types. |
| [Equality](../../DESIGN.md#traits) | Floats implement `Eq` while NaN differs from itself. State exactly what `Eq` guarantees. If it means operator support alone, require equivalence separately for [map keys](../../library/std/src/map.hype) and forbid generic reasoning that `x == x`. [Rust separates these laws](https://doc.rust-lang.org/std/cmp/trait.Eq.html). |
| [Numbers](../../DESIGN.md#numbers) | Scope overflow and zero-division panics to integers. The float parser accepts a fractional part and an exponent independently. Specify both as optional. Keep conversion failures separate from IEEE arithmetic. |
| [Examples](../../DESIGN.md#side-effects) | `load` returns a `Result` but its example uses `else`, which is reserved for `Option`. The `From` example uses `Error.Parse(cause: e.move())` where the one-field form would be `Error.Parse(e.move())`. The async crawler subtracts from unsigned depth without a base case. |
| [Attributes](../../DESIGN.md#attributes) | The exhaustive set of known markers omits [`@non_exhaustive`](../../library/std/src/io_error.hype). The text for `main` still mentions `impl` in its effect list. A string literal is shown as `&Str` and described as the unsized `Str`. |

**Keep examples executable.** The most useful tooling idea from [Blood's guide](https://raw.githubusercontent.com/anomalyco/blood/dev/docs/guide/README.md)
is checking the examples in CI. Use the existing [shared cases](../../tests/AGENTS.md) for complete positive and
negative examples. Keep deliberately schematic fragments separate. Start with the effect, resource and closure
examples. Those are where a misleading example hides the largest difference in behavior.
