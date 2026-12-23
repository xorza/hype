# What a result refers to, where a signature does not say

A signature with no `from` holds the result to a parameter only where one alone can be meant. Where several can, it is an
error, and `from` names them. A result that refers to nothing lent says so by `from static`. The
[counts](research/2026-12-23-result-sources.md) are of the library, the compiler in Hype and the examples.

```hype
fn name(path: &Str) -> Option[&Str]                                                  // one can: `path`
pub fn text_of(wanted: &Wanted, room: &mut Array[u8, 4]) -> &Str from (wanted, room) // two can, so it is written
fn binding_name(hir: &Hir, program: &Program, id: BindingId) -> BindingName from program

trait Shape {
    fn name(self: &Self) -> &Str from static        // `shape` is free while the name is used
}
```

What a method's result borrows with no `from`, and `from inner(self)`, are of
[another proposal](proposal-language-audit.md#contracts-that-survive-a-library-change). Nothing here changes them.

## Decisions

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
  `&fn(a: &A, b: &B) -> &C from (a, b)`. A method's result is still `self`'s whatever else it takes.
- **`from static` says that the result refers to nothing the caller lent**, and lives as long as the program: a literal, a
  `comptime` value, a text of the environment. It is written on a function, a method, a trait's method with its impls, an
  operation and a `fn` type. A body that gives back what it was lent is an error, so a type that keeps its name in a field
  cannot implement `Shape` above: the trait's author chooses. Refused: a trait's `fn name() -> &Str` with no `self` as the
  only way, which a `dyn Shape` cannot be asked and which gives one name for every variant.
- **It stands alone, and only where it says something.** `from (static, a)` is an error, as `from a` lets a constant back
  already, and so is `from static` where no parameter could be meant or the result holds no reference. This is the rule
  `from` has now: no second way to write one thing.
- **A function that gives static data is taken where the `fn` type names a parameter**, as one whose result depends on less
  is now.

## To settle

- **The word.** `static` is the pick. `comptime` was the first choice, for being a keyword already and for a language with no
  global state. The count shows data that lives as long as the program and is not known at compile time: `Env.var` gives a
  text of the environment, and `from comptime` would be false of it. An empty `from ()` leaves the reader to work out what the
  result does refer to. Cost of `static`: a new keyword, as a parameter of that name could not be told from it. No code in
  Hype uses the name.

## Plan

It comes after batch 7 of the audit's proposal, which changes the default of methods in the same code and the same
signatures. Both compilers change together, with their diagnostics and the [shared cases](../tests/AGENTS.md).

- [ ] **1. `from static`.** The keyword in both lexers, `hype fmt` and the grammars of `editors/`. `Env.var`, `difference`,
  `trait_word`, `sections` and `Node.name` take it. Cases: each place it may stand; `shape.grow()` with the name in use; a
  body that gives back `self`'s field, a parameter and an effect's implementation; an impl that leaves it out; `static`
  beside a name, twice, where nothing could be meant and with no reference in the result; a constant function given for a
  `fn` type with `from a`, and the reverse refused.
- [ ] **2. One source or a word.** `text_of`, `Parser.new` and `binding_name` get a `from`. Cases: none, one and several
  parameters that hold a reference; one by value alone and beside a `&`; an operation and a `fn` type with two; a method
  with another reference parameter, still `self`'s; a generic parameter, which counts for nothing; an effect beside one
  reference. The cases of `from.hype` and `err_from.hype` that rest on "all" change.
- [ ] **3. The text.** The rules go to [Lifetimes](../DESIGN.md#lifetimes) in place of "Function: the result depends on all
  reference parameters", and this proposal is deleted.
