# What a result refers to, where a signature does not say

A signature with no `from` holds the result to a parameter only where one alone can be meant. Where several can, it is an
error, and `from` names them. A result that refers to nothing lent says so by `from static`, and `inner` names what any
parameter refers to, as it does of `self`. What a result depends on is settled where its function is declared, which closes a
hole in both compilers. The [counts](research/2026-12-23-result-sources.md) are of the library, the compiler in Hype and the
examples.

```hype
fn name(path: &Str) -> Option[&Str]                               // one can: `path`
fn binding_name(hir: &Hir, program: &Program, id: BindingId) -> BindingName from program // two can
fn skip_word(p: &mut Parser) -> &Str from inner(p)                // the parser's text: `p` is free again

trait Shape {
    fn name(self: &Self) -> &Str from static        // `shape` is free while the name is used
}
```

Both compilers take this now, and print 99. `T` counts for nothing in `apply`, whose result is held to `a`. The rule is
applied again once `T` is `&i64`, and counts it, so the closure may give back `t`. With a `String` in place of `other`, safe
code reads freed memory. A trait's `fn make(a: &i64, t: T) -> &i64` lets its impl for `&i64` do the same.

```hype
fn apply[T](f: &fn(&i64, T) -> &i64, a: &i64, t: T) -> &i64 from a { f(a, t.move()) }

let got = apply(|a, t| t, &kept, &other)
other = 99
print(got)
```

What a method's result borrows with no `from`, and what `from inner(self)` means, are of
[`DESIGN.md`](../DESIGN.md#lifetimes). Nothing here changes either.

## Decisions

- **What a result depends on is settled where the function, the `fn` type or the operation is declared**, by the types
  written there, and stays as it is when type arguments are put in. `&fn(&A, T) -> &B` depends on its first parameter for
  every `T`, and prints with a `from` where a `T` that is a reference makes it read otherwise. As Rust, which
  [expands](https://doc.rust-lang.org/reference/lifetime-elision.html) the type that is written. Refused: the rule applied to
  the type a call ends up with, as now, by which the generic body and its caller read two contracts.
- **An impl is held to what its trait's function depends on, and not to the word it wrote.** Where the arguments make a
  parameter a reference, the impl says by `from a` what the trait has by the rule. The two are the same set. Refused: an impl
  that promises more, `from static` where the trait has `self`, as
  [Rust's refined impls](https://rust-lang.github.io/rfcs/3245-refined-impls.html), which only a caller that knows the impl
  could use: a second contract for one method.
- **A function's result depends on the one parameter that holds a reference, and is an error where several do**, which
  shows each of them. This replaces "all reference parameters". As in
  [Rust](https://doc.rust-lang.org/reference/lifetime-elision.html). Refused: all of them, as now, which in two of the four
  functions that have several holds the caller to what the body never gives back, with nothing in the text to show it; what
  the body gives back, as Blood infers it, by which an edit of a body fails a caller; no default at all, a `from` on some 200
  signatures that could name one thing.
- **A parameter by value that holds a reference counts as a `&` does.** `fn text(view: View) -> &Str` depends on `view`, and
  beside a `&Str` it makes two. Refused: references alone, as now, where the view is passed over without a word and
  `from view` is written though nothing else can be meant. An effect does not count, and `from Fs` is always written: a
  `&Str` returned by a function that prints would be held to its `Out`.
- **An operation of an effect goes by the same rule over its parameters but `self`**, and so does a `fn` type:
  `&fn(a: &A, b: &B) -> &C from (a, b)`. A method's result is still `self`'s whatever else it takes. A closure has the
  sources of the `fn` type it is given as.
- **What may refer to something by its written type counts, and a bare `T` does not.** A `&fn` and a `Box[dyn Shape]` count,
  as each lends what it hides: `fn best(xs: &[Item], by: &fn(&Item, &Item) -> bool) -> &Item` says `from xs`. A `T` may be a
  reference, but no body can tell, and one that gives back what it holds is an error that names it, as now. Refused: `T`
  counted, a word on each generic function that takes a value beside a reference.
- **`inner(p)` names what any parameter given as a reference refers to**, in a function, a method, an operation and a `fn`
  type, `&fn(p: &mut Parser) -> &Str from inner(p)`. A free function over a library's parser has no other way: a method is
  written in the type's own module, so it takes a trait with one impl to say it by `self`. As Rust's
  `fn skip_word<'a>(p: &mut Parser<'a>) -> &'a str`. What `DESIGN.md` says of `inner(self)` holds of it, and the errors with
  it: of a parameter by value, of one that holds no reference, and beside its own name. An effect is no parameter, so
  `inner(Fs)` is an error. Refused: `self` alone, as now, a special case with an error of its own. Cost: nothing in Hype
  needs it yet.
- **`from static` says that the result refers to nothing the caller lent**, and lives as long as the program: a literal, a
  `comptime` text, a text of the environment. It is written on a function, a method, a trait's method with its impls, an
  operation and a `fn` type. A body that gives back what it was lent is an error, so a type that keeps its name in a field
  cannot implement `Shape` above: the trait's author chooses. Refused: a trait's `fn name() -> &Str` with no `self` as the
  only way, which a `dyn Shape` cannot be asked and which gives one name for every variant.
- **It is `from`'s, and no part of a type**, so `&Str` stays one type. A field that is always a literal shares the one
  lifetime of its struct: `token(text).kind` is held to `text`. Refused: `&static Str`, as Rust's `&'static str`, which a
  field, a parameter and a type argument could state too: a second type of reference, and a conversion between the two in
  every generic call.
- **No warning says that a signature holds more than its body gives back.** One that is wider on purpose leaves the body
  free to change. Clippy has
  [such a lint](https://github.com/rust-lang/rust-clippy/blob/master/clippy_lints/src/unnecessary_literal_bound.rs) among its
  pedantic ones, which are off.
- **A type that hides a reference needs no word either**: `fn new(text: &Str) -> Parser` is held to `text`. Refused: a mark
  there, as the `<'_>` that
  [rustc asks for](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#mismatched-lifetime-syntaxes) where
  another lifetime beside it shows, since Hype writes none that it could differ from.
- **It stands alone, and only where it says something.** `from (static, a)` is an error, as `from a` lets a constant back
  already, and so is `from static` where no parameter could be meant or the result holds no reference. This is the rule
  `from` has now: no second way to write one thing.
- **A function is taken where the `fn` type says more than it does**, as now: one `from static` where the type names a
  parameter, and one `from inner(p)` where it names `p`, as what `p` refers to outlives `p`. Never the other way.
- **The word is `static`**, a keyword, as a parameter of that name could not be told from it. As Rust's `'static` and
  [Mojo's `ImmStaticOrigin`](https://mojolang.org/docs/manual/values/lifetimes). Refused: `from comptime`, false of
  `Env.var`, whose text comes with the environment, and read as a function that runs then; `from ()`, near Blood's `from {}`,
  which leaves the reader to work out what the result does refer to.
- **`from static` gives texts alone until a table can be lent for good.** `&PRIMES` of a `comptime` array is a copy that ends
  with the call, which [a later item](unbuilt.md#tables-known-at-compile-time) changes. Nothing here waits for it.

## In the compilers

One list says it all, in both, and nothing says "by the rule":

```rust
struct Signature { result_from: Id<[ResultSource]>, .. }   // `from` and `is_from_inner` go
struct FnTy { result_from: Id<[ResultSource]>, .. }        // in place of `from`, counted from its first parameter
enum ResultSource { Borrow(u32), Inner(u32), Whole(u32) }  // as it is: `Inner` is of any position now
```

- **An empty list is `from static`**, and a result that refers to nothing by the rule: the two are one contract.
- **`rule_sources` gives the rule's list, or the parameters that several could mean**, for a function, an operation and a `fn`
  type alike. It is called where one is declared, and where one is printed. A `from` was written where the list is not the
  rule's, as one that says the same is an error, so no flag is kept.
- **A signature that several could mean is reported once, at the type of its result**, with a note at each parameter:
  ``the result may borrow from `hir` or `program`: `from` after its type says which``. Its body is checked as if it named all
  of them, so no second error follows.
- **A body that breaks `from static` has a text of its own**: ``the result refers to `self`, and `from static` says that it
  refers to nothing lent``.

## Plan

Both compilers change together, with their diagnostics and the [shared cases](../tests/AGENTS.md).

- [ ] **1. Settled at the declaration.** `Signature` and `FnTy` as above, in both compilers, with the rule as it is now. Cases:
  `apply` with a closure, with a function and with a struct that holds the `fn`; the impl of `Make` for `&i64`, with no word
  and by `from a`; `T` by itself, in an `Option` and in a tuple; the printed type of each. Done when each that gives back `t` is an
  error, and the hole leaves the issue log.
- [ ] **2. `inner` of any parameter.** The error that `inner` names `self` alone goes, for one that it names a parameter where
  an effect is named. Cases: two words held from `skip_word`; one that gives back what the parser owns; a parameter by value,
  one with no reference, `(p, inner(p))`; a `&T`; an operation; a `fn` type, given a function of `inner(p)`, of `p` and a
  closure.
- [ ] **3. `from static`.** The keyword in both lexers, `hype fmt` and the grammars of `editors/`, those of the dumps too,
  whose types print it. `Env.var`, `difference`, `trait_word`, `sections`, `Node.name` and the trait's `Field.shown` take it,
  the six whose bodies give back constants alone. Cases: each place it may stand; `shape.grow()` with the name in use; a body
  that gives back `self`'s field, a parameter and an effect's implementation; an impl that leaves it out, and one that adds
  it; `static` beside a name, twice, where nothing could be meant and with no reference in the result; a constant function
  given for a `fn` type with `from a`, and the reverse refused.
- [ ] **4. One source or a word.** `text_of` gets `from (inner(wanted), room)`, `Parser.new` `from (ast, text)` and
  `binding_name` `from program`. Cases: none, one and several parameters that hold a reference; one by value alone and beside
  a `&`; a `&fn` and a `Box[dyn Shape]` beside a `&`; an operation and a `fn` type with two; a method with another reference
  parameter, still `self`'s; a generic parameter, which counts for nothing; an effect beside one reference. The cases of
  `from.hype`, `err_from.hype` and of the other suites that rest on "all" change.
- [ ] **5. The text.** In `DESIGN.md`: the rules of [Lifetimes](../DESIGN.md#lifetimes), in place of "Function: the result
  depends on all reference parameters", with `pick` of its example; `inner`, which "names `self` alone"; the operation's
  rule under [Side effects](../DESIGN.md#side-effects); what `from Fs` is refused as. The errors that say "its reference
  parameters alone". Then this proposal is deleted.
