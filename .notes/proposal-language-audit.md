# Hype after the language audit

Protect what a signature promises about borrowing, effects and ownership. Then simplify the forms that make
callers work around the type system. The [audit](research/2026-12-23-language-audit.md) gives the evidence
and comparisons. The [small programs](research/2026-12-23-language-cases.md) give the cases to keep.

**Not built.** [DESIGN.md](../DESIGN.md) stays authoritative until a batch lands. Decided are where privacy applies in
reflection, destructors, handles, constants in patterns, the presence tests, slices of a list, exits of a closure, `fail`,
what a method's result borrows from, methods of one name, unsafe traits and the folders of the root. The rest is proposed.

The first two [batches](#plan) close three of the four gaps demonstrated by the probes, and the text states the fourth.
An optimization that relies on a guarantee must wait for its proof.

## What a caller should be able to rely on

| Program | Proposed answer |
| --- | --- |
| Read `m.value` through reflection while another module owns the field | The same privacy error as a direct read |
| Derive `Show` beside the type that owns the field | The default can read its own type's fields |
| Open a file under A, then close it under B of the same type | The close reaches A |
| Return an open file to a caller that supplied A | Allowed, `from Fs` in the signature |
| Keep an open file past the `with` that supplied A | An error, as for any reference to what has ended |
| Pass `|x| print(x)` to `each` | Allowed where the closure has `Out` |
| Have `destroy` call a stored `&fn()` | Allowed. Its effects are those of the function that wrote the closure |
| Call the system clock from a safe function with no `uses Clock` | An error at the raw call |

## Privacy and access to the system

- **Field access has one visibility check.** Apply it to named access, `field` and `get` where the field is
  used. A descriptor confers no access. The [mutex case](research/2026-12-23-language-cases.md#reflection-and-the-lock)
  rules out even a shared loan through a private field: of a `Mutex[Vec[i64]]` such a loan of an element is read
  after `lock` has grown the list and freed it, in code with no `unsafe`.
- **Names and types stay visible.** `T.fields` gives every field with its `name` and `type` in any module, a private one
  among them, and only its value is kept: `x.get(f)` is there the error that `x.hp` is. As a paper for C++26
  [parts private metadata from private data](https://isocpp.org/files/papers/P3587R0.html). This replaces the rule that
  a private field is read and no more. Refused: an error at `T.fields`, by which a library's `Columns[Player]` takes only
  a type whose fields are all `pub`; private fields left out, which changes an equality without a word; only what a lock
  guards kept, where a private field changed breaks another package. Cost: a generic function shows no private field
  of another module, whose type implements `Show` itself.
- **A default gets the access of its impl for `Self` alone.** A derive next to its type still works. A helper
  keeps its own module's access, and the default gets no extra access to a field's type. That preserves the
  [existing derive rule](../DESIGN.md#attributes) without exporting private representation.
- **Raw system access takes an `unsafe fn`.** Cover the lower platform modules as well as their common
  interface, including access to mutable runtime words. Keep pure conversions safe. Package visibility alone
  would leave [the same bypass](research/2026-12-23-language-cases.md#clock) within the library. This enforces what
  [DESIGN.md](../DESIGN.md#side-effects) already says, that an implementation touches the world in its `unsafe` code.
- **The safe entry to an outside operation goes through its effect.** A trusted implementation can call raw
  functions under `unsafe`. Audit wrappers up to that boundary, including runtime entry points. Keep the
  existing contracts for allocation, synchronization and panic. [Blood](https://raw.githubusercontent.com/anomalyco/blood/dev/docs/guide/effects.md)
  also restricts who can supply host services. Hype already has `uses` and `with` for the caller.
- **Allow mutation behind a shared reference only where the type permits it.** A shared loan of a mutex
  leaves its protected storage mutable. A shared loan of an ordinary field requires it to stay stable. Apply
  the same distinction to atomic and allocator state before optimizing repeated loads, as in
  [Rust's interior mutability rules](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html). Nothing tells the
  compiler of such storage today: `Mutex` casts a pointer to an ordinary field. A type of the library that the compiler
  knows comes with the optimizing backend, the first to need it, and no batch here builds it.

## What a destructor may call

- **A destructor may call a closure its value holds**, directly, through a trait's method or through a `dyn`, as
  [the callback case](research/2026-12-23-language-cases.md#implicit-cleanup) does. The text says so where it says that
  a destructor has no effects: it asks for none of its caller. The effects of a closure with no `uses` belong to the
  function that wrote it, which declares them, and such a closure does not leave that function.
- **Refused: `uses ()`**, a promise of no outside effects on `destroy`, `Alloc.free` and the types of callbacks, which
  takes effects inferred through every call.
- **Refused: an error for any call of a closure or through a `dyn` that a destructor reaches**, which refuses a
  harmless one too and is found only for each type a generic one is used with.
- **Cost.** Output may happen where a value ends and no line shows it, by a function with no `uses`. So no optimization
  may take the end of such a value for one that does nothing.

## Which implementation owns a resource

**A handle keeps a reference to the implementation that made it.** In the
[two filesystem cases](research/2026-12-23-language-cases.md#file-ownership) a file is closed by whichever `Fs` is in
force. With its own at hand there is no other to reach, and the borrow check holds the file to the implementation's life.

```hype
@must_close
pub struct File { number: i32, fs: &dyn Fs }

impl File {
    pub fn open(path: &Str, mode: OpenMode) -> Result[File, IoError] from Fs
            uses Fs {
        File(number: Fs.open(path, mode)?, fs: Fs)
    }

    pub fn close(self: Self)
            uses Fs {
        let File(number:, fs:) = self.move()
        fs.close(number)
    }
}
```

- **`&dyn E` is a type where `E` is made for sharing**, all its operations over `&Self`, as `Fs` and `Processes` are. It
  goes where any reference goes, and is `Send` and `Sync`, as what a closure holds for such an effect is. This replaces
  the rule that no field stores an effect. For any other effect the rule stays: a second way to its implementation
  would let one operation run inside another.
- **The effect's name alone is that reference**, `fs: Fs`, to the implementation in force, in a function that `uses Fs`
  or `uses dyn Fs`. Refused: a method for it, a name every effect would have to leave free.
- **A call through it still needs the effect.** `fs.close(number)` is an error in a function with no `uses Fs`, so a
  handle hides nothing from a signature, and a destructor, which has no effects, cannot use one. That was the reason to
  refuse an effect that is stored. What `uses Fs` then says is that files are used, and the handle says whose.
- **`from Fs` names the implementation the caller passes**, beside the parameters `from` may name. A function that
  returns a handle writes it, and a `fn` type that gives one does too. Refused: an effect counted among the reference
  parameters without a word, by which a `&Str` returned by a function that prints is held to its `Out`.
- **An implementation still holds no effect**, a `&dyn E` among them, as the rule on closures has it.
- **The raw operations are called in the effect's module alone.** In a public effect, those callable elsewhere are marked
  `pub fn`. Every implementation supplies the full interface. `Fs.open`, `read`, `write` and `close`, which pass file
  numbers, and the operations of `Processes` stay private, and `Fs.list` and its like are public. The fields of a handle
  are private to its module, so no other code makes one or takes one apart. A fake elsewhere implements the operations
  with numbers of its own, as the [driver's process tests](../compiler/hype/driver/src/test_run.hype) do.

**Precedents.** Java's [`Path`](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/nio/file/Path.html)
gives the file system that created it. In Go, [`FS.Open`](https://pkg.go.dev/io/fs) returns a file with a `Close` of its own.

**Refused.**

- `@must_close(Fs)`, a [static identity](https://docs.rs/generativity/latest/generativity/) for each `with`: a second
  relation in the borrow check, blind to a handle behind a type parameter or in a trait's method. A program that makes a
  handle under one implementation, and uses it in a generic function under another, shows it to no signature.
- The implementation in force at each call, stated in the text. In
  [Zig](https://ziglang.org/download/0.16.0/release-notes.html#IO-as-an-Interface) the caller passes it, `file.close(io)`,
  and a wrong one goes unseen.

**Cost.** Two words in each handle, a call through a table for each operation on it, and `from Fs` on what returns one.

## Smaller rules for common code

### Reflection and patterns

- **Expose `v.index` and `.len()` on reflected lists as `usize`.** Count variants from zero in declaration
  order. Replace `v.has_one_field` by `v.fields.len() == 1`. This removes the searches by name in
  [three implementations](research/2026-12-23-language-audit.md#expose-the-facts-the-compiler-already-has).
  Reordering variants can change an index, so persistence needs a separately chosen tag.
- **A pattern cannot bind the name of a visible value constant.** Reject
  [`Some(LIMIT)`](research/2026-12-23-language-cases.md#constant-in-a-pattern) and point at the constant.
  Write `Some(n) if n == LIMIT` in an arm, or `x is Some(n) && n == LIMIT` in a condition. Ordinary local shadowing
  stays. Refused: the name as a test, as in [Rust](https://doc.rust-lang.org/reference/patterns.html#identifier-patterns),
  where an import added changes what a pattern means. Cost: an arm that tests a constant has a guard, and counts toward
  covering no case.
- **Use the same tag test for every enum.** Remove `.is_some()`, `.is_none()`, `.is_ok()` and `.is_err()` for
  `is Some(_)`, `is None`, `is Ok(_)` and `is Err(_)`. A method used as a value becomes a closure. A payload that is not
  copied stays usable after the test. Refused: both, two spellings of one test for two enums alone, as Rust has. Cost: a
  negation or a following call takes parentheses, `(found is Some(_)).then(...)`.

### Associated types and iteration

- **Allow the same size and trait constraints on associated types that parameters carry.** Keep the sized
  default, allow `@unsized type Output` and `type IntoIter: Iterator`, and check each impl at its declaration.
  Carry the constraints through generic uses. The existing rule against must-close associated types stays.
- **Let `&vec[a..b]` and `&mut vec[a..b]` use `Index` and `IndexMut`.** Set the range output to `[T]` and
  delegate to slice indexing. An unsized result always needs a loan. [Rust's Index](https://doc.rust-lang.org/std/ops/trait.Index.html)
  supports the same distinction between an element and a slice. It settles what `DESIGN.md` has
  [not decided yet](../DESIGN.md#not-decided-yet). Refused: a compiler exception for `Vec`, which leaves every other
  container with the same problem; `&vec.as_slice()[a..b]` kept, as 80 lines of the library, the compiler and the
  examples write.
- **Give open endpoints a precise translation.** For a zero-based `usize` index use zero for an omitted start.
  For `a..` pass the start alone in a library `RangeFrom[usize]` and let the receiver supply its length.
  Preserve inclusive ends through the bounds check so `usize`'s largest value cannot overflow during translation.
  Evaluate the receiver and each written bound once, in order. Keep `[..]` and open ranges outside an index
  out of the language.
- **One conversion into a loop.** For user types, `for` calls `into_iter` once, then `next`. The compiler gives
  every iterator the identity conversion, as it gives a number the trait of each operator, so a competing impl is the
  error [such an impl](../DESIGN.md#traits) already is. Refused: `impl[I: Iterator] IntoIterator for I` in the library,
  as [Rust has](https://doc.rust-lang.org/std/iter/trait.IntoIterator.html), which both compilers refuse as an overlap
  with the impl for `&Map`: no rule says that a `&Map` is no iterator. A different traversal needs a named method.
  Keep the existing built-in loops over integer ranges and borrowed arrays and slices.

### Results and closures

- **`return`, `?` and `fail` leave the innermost function or closure**, as in
  [Rust](https://doc.rust-lang.org/reference/expressions/block-expr.html#control-flow-operators). Type each against that
  result, and check deferred calls and open resources on every exit. Keep the ban on jumps out of deferred calls, and on
  jumps to loops outside the closure. A closure whose result stays ambiguous needs an expected function type. This
  replaces the rule that a closure runs to its last expression, whose reason, that `?` and `return` would leave two
  things, does not hold where all three leave one. Refused: that rule, by which the closure of a task or a thread calls
  a function for each `?`; `return` that leaves the function around it, as in [Kotlin's inline
  functions](https://kotlinlang.org/docs/inline-functions.html), which a stored closure cannot do. Cost: a `return` in
  `players.each(|p| ...)` ends one call, not the function a reader sees around it.
- **`fail e` alone returns an error, in a closure too**, which has it from the rule above: an `Err(e)` written as what
  a closure returns becomes the error it is in a function. A `Result` held in a binding is handed on as it is. Refused:
  `Err(e)` accepted as what a body returns, as in Rust, two ways to leave with an error. Cost: a binding still decides
  whether `Err(e)` may be written, and a closure that ends in one is changed.
- **Success is wrapped once, as now**, in a closure as in a function. In a nested `Result`, `Ok(Err(e))` succeeds with an
  error inside. `else` stays for absence and `catch` for errors.
- **A by-value callback can be called at most once.** A callee can ignore it. Reject taking ownership of a
  must-close capture while that remains true. A closure can borrow the resource, or take it as an explicit
  argument at the call, when the transfer really happens.

```hype
fn apply(f: fn() -> Result[i32, Error]) -> Result[i32, Error] {
    f()
}

let n = apply(|| {
    let x = parse(text)?
    if x < 0 { fail Error.Negative }
    x
}) catch _ { 0 }
```

The catch runs in the caller for either failure. The caller itself can return an ordinary integer.

## Contracts that survive a library change

- **A method's result borrows from `self`**, a type's own method as a trait's does already, whatever the struct holds,
  as in [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html). `from inner(self)` borrows instead what
  `self` refers to by its `&`s, whose one shared lifetime it names, never an owned field or a path through a `&mut`.
  `inner` is a word there alone. A method that takes `self` by value gives what it refers to, as now. The lifetimes of
  type arguments and associated types stay independent. This replaces the rule of view structs. Refused: that rule kept
  as both compilers have it, where a struct with a `&` lends what it refers to and `from self` says otherwise: a
  signature is read only with the struct's private fields, and a method moved into a trait changes what it borrows.
  Cost: a word on a parser's methods. Of the library, the compiler in Hype and the examples a text search finds one,
  `Chars.as_str`.
- **Make the two origins visible in [the mixed reader](research/2026-12-23-language-cases.md#a-view-with-owned-storage).**
  `fn cached(self: &Self) -> &[u8]` borrows the reader.
  `fn word(self: &mut Self) -> &Str from inner(self)` permits a second call with the first word alive.
  Accept this origin only where the shared input exists and the body proves it. An impl follows its trait's
  declared contract. Recheck existing views and remove every newly redundant `from self`.
- **A call that a type's own method and a visible trait's both fit is an error**, and `Point.score(&p)` names the first,
  `Count.score(&p)` the second. A call on a type parameter goes by its bounds, as now. Refused: the type's own method
  first, as now and as in Rust, [Kotlin](https://kotlinlang.org/docs/extensions.html) and
  [C#](https://learn.microsoft.com/en-us/dotnet/csharp/programming-guide/classes-and-structs/extension-methods), by
  which a method added to a dependency [redirects a call](research/2026-12-23-language-cases.md#method-lookup) without a
  word. Cost: such an addition may stop a program that uses the package until its call is qualified.
- **A method added takes no new package name for that**, as its author cannot know the traits of other packages.
  [Cargo](https://doc.rust-lang.org/cargo/reference/semver.html#possibly-breaking-change-adding-any-inherent-items)
  calls it possibly breaking, which some projects deem acceptable. Refused: a new name, by which no package could gain
  a method.
- **Give obligations on implementers their own declaration.** Permit `unsafe trait` and require `unsafe impl`
  for manual implementations. Use it for `Alloc`, `Send` and `Sync`. Keep automatic thread checks and leave
  caller obligations on `unsafe fn`. A safe allocation call relies on the implementer for alignment, disjoint
  live storage and validity across moves until release. An unsafe `free` alone cannot state this
  [allocator contract](https://doc.rust-lang.org/std/alloc/trait.Allocator.html).

## What stays and what the text must say

- **Keep compile-time evaluation at the use site.** As in [Zig](https://ziglang.org/documentation/0.17.1/#Compile-Time-Expressions),
  one function can run in either phase. An extra marker would duplicate what a `comptime` call already asks.
  Preserve exhaustive `comptime match` and check the selected bodies across targets.
- **Keep required arguments and explicit failure cleanup.** Default arguments complicate the timing of a
  diagnostic message. For a resource transferred on success, [catching a failure](research/2026-12-23-language-cases.md#cleanup-on-failure)
  already gives a place to close it. Defer adding [Zig's `errdefer`](https://ziglang.org/documentation/0.17.1/#errdefer)
  until that pattern warrants another exit rule.
- **State the ownership rules the compilers enforce.** Indexed elements stay initialized. Use `replace` or a
  container operation to extract one. Implementing `Copy` suffices, with `@derive(Copy)` as shorthand. Evaluate
  fields in source order, destroy and reflect tuple fields by name order, and nominal fields in declaration order.
- **State what a missing effect proves.** The text calls a function with no effects and no `&mut`, `Mutex` or
  `Atomic` deterministic. One given a closure or a `dyn` is not, as either may read the clock through what it captured.
- **State the numeric laws.** Checked integer arithmetic can panic. Float arithmetic follows IEEE 754, conversions
  retain their own checks and parsing permits the fraction and exponent independently. `Eq` provides comparison.
  Map keys additionally owe reflexive, symmetric and transitive equality and equal hashes for equal keys.
- **Correct the [examples and marker list](research/2026-12-23-language-audit.md#smaller-inconsistencies).**
  Use `catch` for the fallible load, the positional one-field variant, a base case before decrementing depth,
  `&Str` for a plain literal and the current effect spelling for `main`. Include `@non_exhaustive`. Show the
  parentheses in `Handle[(fn() uses dyn Out), dyn Named]` that keep the second argument separate.

## With packages and async

These decisions belong with their existing work. They need no support for fetching or async in the bootstrap.

- **One name, one source, settled before versions are compared.** Replace the conflicting rules in the
  [package proposal](proposal-packages.md#risks). A source is a repository's address as written with the resolved folder
  of the package in it, or a local folder. A `path` within a fetched repository keeps that origin. Two sources of one
  name are an error, even if one version is higher, unless the root pins one.
- **A folder the root names is a choice of the root**, in its own manifest or its workspace's, or by a `path` from
  one of these, and takes the place of a
  fetched package of that name with no pin, as the package proposal has it and as
  [Go's main modules](https://go.dev/ref/mod#workspaces) do. Its version below one asked for is an error. Refused: a pin
  for that too, by which work on a library beside a program that fetches it starts with one. Cost: a fetched package is
  built with the local copy without a word.
- **Tie unsafe permission to a source the root chose.** Keep the short name in `allow_unsafe` when a direct
  root or workspace dependency identifies its source. For a purely transitive dependency require a root pin.
  A root pin explicitly selects the source for that name's grant. Check the effective source after pins and
  keep the existing workspace member rule. A move costs a root edit, while a version change keeps the grant.
- **A task can resume on another worker while its frame stays put.** Keep a suspended local at a stable
  address while a loan refers to it. Pass a reference to the frame between workers. `Send` checks who may
  use it. [The async design](unbuilt.md#async) needs this guarantee even without a public pinning type.
- **Separate suspension from blocking.** `async` permits suspension. Keep generic `join`, `race` and
  `timeout` as library functions over fixed effect operations, like [thread jobs](../library/std/src/threads.hype).
  Generic operations could never use the effect's dispatch table.
- **A discarded result must be droppable.** Exclude must-close values on either side of a result that
  `race` or `timeout` can discard. Allow them in `join` when it delivers both results. Cancellation requests a
  stop and waits for cleanup. Provide synchronous release even when flushing can suspend and fail. A task
  that never cooperates can delay return past the deadline. See [the cancellation cases](research/2026-12-23-language-audit.md#before-async).

## Plan

Each batch includes its callers, diagnostics and [shared cases](../tests/AGENTS.md). Keep the two compilers
in agreement for the language used to build Hype and its library. Update the formatter and editor grammars
with each syntax change. Run the [repository gate](../compiler/rust/AGENTS.md#verification) once at the end
of each implementation batch.

- [ ] **1. Privacy and raw access.** Reject the reflected mutex loan and the safe raw clock read. Keep a same-module
  derive, an external public field read, a derived struct over private fields and a fake clock working. Nine cases of
  `tests/run/` print by `system.write`. `effects.hype` does so in an implementation, whose call becomes `unsafe`. In the
  other eight, whose [destructors](../tests/run/destroy.hype) and allocators print, the value holds a closure that
  prints, given to the function that makes it, and the output stays as it is. Test destruction of a returned error
  separately from the process's status and diagnostic. Close [temporary inherited
  handles](../library/std/src/platform/windows_child.hype) explicitly on every exit, including partial creation.
- [ ] **2. Handles.** `&dyn E` of a shared effect, its name as a value, `from E` and the visibility of operations.
  Migrate the file and child APIs, fakes and the [child inheritance test](../tests/packages/children/src/kid.hype),
  whose raw descriptor check goes to the test's `unsafe` code. The case that closes under a second provider, nested in
  the first, records `7 0`, as the one with a single provider does. The one whose first provider has ended is an error.
  Reject a stored reference to an effect that is not shared, a call through one with no `uses`, a result with no `from
  Fs`, and raw operations from clients. Repeat for `dyn`, a generic function, a trait's method, a captured handle, a
  deferred close, `wait` and `stop`.
- [ ] **3. Unsafe contracts.** Check `unsafe trait`, for `Alloc`, `Send` and `Sync`. Require the allocator's
  implementation promise, reject an impl of one without `unsafe`, and retain the caller check on `free`.
- [ ] **4. Reflection and patterns.** Migrate the variant searches, formatting and predicate calls in one
  change with their replacements. Check empty, single and multiple fields, the first and last variant,
  constant shadowing in nested patterns, and borrowing through `is`. Preserve node round trips and displayed text.
- [ ] **5. Slices and loops.** Check associated type constraints before use. Test shared and mutable ranges,
  empty and inclusive bounds, omitted ends, out-of-bounds panics and single evaluation. Reject the invalid
  iterator and the competing conversion. Compare the sequence from a loop with that of an explicit conversion.
- [ ] **6. Closure exits and results.** Check local returns, both forms of propagation, conversion of an error,
  nested results and deferred cleanup on success and failure. The caller's next statement must run after a
  handled closure failure. Reject an unclosed resource on any new exit, and an `Err(e)` written as what a closure
  returns, whose uses become `fail e`.
- [ ] **7. Method contracts.** Migrate view signatures and qualify ambiguous calls. Hold the reader's two
  borrows to their distinct origins after a private storage change. Check both versions of the method example,
  including the exact results of the qualified calls.
- [ ] **8. Examples and remaining text.** Fold each accepted rule into the relevant section of
  [DESIGN.md](../DESIGN.md) as it lands. Match complete examples to executable cases, keeping schematic
  fragments separate. Check numeric boundaries, tuple ordering, grouped function types and the corrected examples. A
  case holds a destructor that prints through the closure its value holds.
- [ ] **9. Grammars of the dumps.** Read a dependency's function, `corpus.lib/main.f`, and the full names within
  `main.<main.Loud as main.Destroy>.destroy` and `dyn main.Out`, in the rules that
  [both grammars share](../editors/dump_rules.js). Done when `check_grammars.py` passes every file. It waits for no
  other batch.

Before this proposal is retired, transfer the agreed package and async decisions to their own plans. Test a
second repository, a changed package directory and an explicit pin in the resolver. For async test a losing
task that has already returned, cancellation during a wait, and a live buffer loan across a worker change.
Remove each fixed issue when its case passes and delete this proposal with its last batch.
