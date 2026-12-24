# The forms the compiler does not check yet

29 forms parse and then end in "the compiler does not check this yet", the variants of
[`Unbuilt`](../compiler/hype/sema/src/program/unbuilt.hype). Each is given its answer here: it is built, or it is an error that
says what to write. `Unbuilt` is then deleted from both compilers.

What a form does today was seen by checking 82 small packages with the compiler built from `72949977`.

- **None of it can break a program later.** Each form is an error today, so one that is refused now may be built after the
  release. What the release needs is the answers and the texts; what is built is chosen by its worth.
- **What is built goes into both compilers**, as the one in Rust is the reference, and leaves out only
  [a file told by its tokens](../compiler/rust/AGENTS.md), which none of these is.

## Decided one by one

These eight are questions of the language that no rule of `DESIGN.md` answered.

### 1. A closure kept in a `let`

**Decided: built, by two rules the language has already.** `FnUnstated`. No form of it works today:
`let f: &fn(i32) -> i32 = |x| x + 1` "ends while a reference to it is still used".

```
let f = |x: i32| x + n                 // the closure is bound, as any value
apply(&f)
f(1)

mut g = |x: i32| total += x            // it changes what it captured
for_each(&mut g)

let h: &fn(i32) -> i32 = |x| x + 1     // it captures nothing: a constant in place
apply(if fast { add } else { slow_add })
```

- **A closure is a value of a type of its own, which a `let` holds and `&` lends.** The check has that type today, a struct of what the
  closure captures, and takes a `Box` of one as a `Box[fn]`. As `let r = &make()` is an error, by which "the value is bound first", so
  is a `&fn` made in a `let` of a closure that captures, and the error says to bind it. As in
  [Rust](https://doc.rust-lang.org/reference/types/closure.html). Refused: such a `let` that holds the closure to the end of
  the block, an exception to how long a value in no place lives.
- **What its body does with what it captures says how it is passed**: as `&fn` where it reads, as `&mut fn` where it changes, and by
  `.move()` alone, once, where it gives a capture away. A call by its name lends it, or gives it away, in the same way.
- **Its parameters state their types**, as nothing else does, and its result is what the body gives. One with a `?`, a `return` or a
  `fail` is an error, as a closure is today where no place states what it returns. A function's name states all of it:
  `let g = add`.
- **A closure that captures nothing, and a function's name, is a constant in place**, lent for good as `&[1, 2]` and
  `&P(x: 1)` are, one taken as a `&dyn Shape` too. One in a generic function is none, as its type names the parameters, and
  neither is one that uses an effect, which it holds as a capture. A `comptime` value still holds no `fn`.
- Cost: a closure with no captures is kept in either of two ways.
- An `async` closure in a `let` stays an error, until a program needs it.
- `DESIGN.md` loses "a closure literal is written directly in the argument".

### 2. A bound on a type's parameter

**Decided: built, and every signature and `impl` that names the type states the bound too.** `TypeBound`:

```
struct Peek[I: Iterator] { iter: I, held: Option[I.Item] }
fn first[I: Iterator](p: &Peek[I]) -> &Option[I.Item] { &p.held }
```

- Without it such a type cannot be written with its methods: `Peek[I, T]` finds a `T` where `iter.next()` gives an `I.Item`, and
  `impl[I: Iterator] Peek[I, I.Item]` is [another of these forms](#refused).
- **A type named with an argument that does not meet the bound is an error where it is named.** As in
  [Rust](https://doc.rust-lang.org/reference/items/generics.html), whose
  [`Peekable`](https://doc.rust-lang.org/std/iter/struct.Peekable.html) is this one. Refused: the bound implied wherever the type is
  named, as [Go](https://go.dev/ref/spec#Method_declarations) has it of a method's receiver, by which a signature does not say all it
  asks and a bound added to a type changes its functions. Cost: the bound is written again at each.
- A bound that only a method needs still belongs to its `impl`, as Rust's [guidelines][struct-bounds] advise.
- `@derive(Eq)` on such a type states the type's own bounds beside `I: Eq`.

[struct-bounds]: https://rust-lang.github.io/api-guidelines/future-proofing.html#data-structures-do-not-duplicate-derived-trait-bounds-c-struct-bounds

### 3. An `impl` for some arguments of a type

**Decided: built, with a name declared once for the type.** `Block`:

```
impl Grid[u8] { fn sum(self: &Self) -> u32 { ... } }
impl[T] Matrix[T, 3, 3] { fn det(self: &Self) -> T { ... } }
```

- **It is of a type of the module, and its header may name any arguments but [an associated type](#refused)**: a type, a number, a
  parameter twice, or parameters in another order. Each parameter of the block stands in the header, or nothing says what it is, as in
  [Rust](https://doc.rust-lang.org/error_codes/E0207.html).
- **A name is declared once for a type, whatever the headers**, as now: `sum` of `Grid[u8]` and of `Grid[u16]` is an error, and a trait
  does that. So a name still finds one function, and nothing is specialized. Refused: a name for each header, as in Rust, by which
  two headers that overlap have to be found.
- **The function is found by its name, and the value is then held to the header**, as an argument is to the type of a parameter:
  `Grid(cell: 1).sum()` makes the `1` a `u8`, and a `Grid[i32]` is an error that shows the header. My own choice.
- Refused: no such block, as in [Go](https://go.dev/ref/spec#Method_declarations), whose receiver names parameters alone. Cost: whether
  `g.sum()` is there depends on what `g` holds.
- The blocks of the language's own types, which `core` alone writes, stay as they are until `core` needs one.

### 4. A `dyn` of a type parameter, or of a reference

**Decided: built.** `DynArgs`:

```
struct Bus[T] { sink: &mut dyn Sink[T] }
impl[T] Bus[T] { fn send(self: &mut Self, x: T) { self.sink.put(x.move()) } }
```

- The type is written and stored today, and it is an error to make one or to call its methods, `&dyn Sink[&i64]` too, where
  `sink: &mut fn(T)` does all of it.
- **It holds what `DESIGN.md` says of [`dyn Put[T]`](DESIGN.md#lifetimes)**: such a `T` is exact. Refused: plain types alone, a rule
  that a `fn` does not have.
- Cost: likely the largest item here, as the borrow check has to carry the lifetimes in a `dyn`'s arguments. Its size is not
  known, so it is taken last.

### 5. A `dyn` of one trait taken as one of a trait it builds on

**Decided: built.** `DynOfOther`: a `&dyn Solid` is taken where a `&dyn Shape` is, with `trait Solid: Shape`.

- **It goes up, through any number of traits, and never down**: a `&mut dyn Solid` as a `&mut dyn Shape`, and a `Box[dyn Solid]` as a
  `Box[dyn Shape]` with the same allocator. The marks `+ Send` and `+ Sync` may be dropped on the way, as they may today. As in Rust
  since [1.86](https://blog.rust-lang.org/2025/04/03/Rust-1.86.0/).
- **A table names that of a trait it builds on, for the same type, only where the program takes one `dyn` as the other**, as the whole
  program is compiled at once. So a program with none pays nothing. My own choice. Refused: in every table.
- One of a trait that is not built on is a mismatch, and says so.

### 6. The word `Type`

**Decided: it goes, and a program may declare a `Type`.** `TypeName`. The language names it, no program may declare it, and it means
nothing, where reflection has done without it.

- What needs one later is an item of the library, by a `use` as `Vec` is, which breaks nobody. Refused: the word kept for that; a type
  as a value of comptime code, which `DESIGN.md` [refuses](DESIGN.md#names-for-types) where it says which binding is a type.
- `DESIGN.md` loses "functions over `Type`" and the name among those a file sees without `use`, and [`unbuilt.md`](unbuilt.md) its
  item. The grammars of `editors/` are looked through for it.

### 7. A constant in an `impl`

**Decided: built.** `Member`:

```
impl Player {
    pub comptime HP_MAX = 100_i32
    fn full(self: &Self) -> bool { self.hp == Self.HP_MAX }
}
```

- **It is a `comptime` binding, named after its type**: all that one of a module may be, but for the name of a type, which stays
  [a module's](DESIGN.md#names-for-types). `&Player.TABLE` refers to its data, and a `comptime` binding that a function computes with a
  heap may stand there. As in [Rust](https://doc.rust-lang.org/reference/items/associated-items.html#associated-constants) and
  [Swift](https://docs.swift.org/swift-book/documentation/the-swift-programming-language/properties/)'s `static let`.
- **Its name is that of no function and no variant of the type**, as each is named so.
- **In a block with parameters it is computed for each set of arguments that is used**, and one that depends on them is no argument of
  a type, `Array[T, Self.WIDE]`, until a program needs it.
- Refused, until a program needs it: one in a trait, for each impl to state. A trait's function with no `self` does it.
- Cost: a second way to say what `fn hp_max() -> i32 { 100 }` says.

An associated type outside of a trait and its impls is an error: `comptime Name = ...` of a module names a type.

### 8. An enum with no variant

**Decided: refused.** `EmptyEnum`: `enum Nothing { }`. The error names `Never`, the one type with no value, and `struct Tag { }`, for a
type that only tells two others apart. Refused: built, as in
[Rust](https://doc.rust-lang.org/reference/items/enumerations.html#zero-variant-enums) and
[Swift](https://github.com/swiftlang/swift-evolution/blob/main/proposals/0102-noreturn-bottom-type.md), whose `Never` is one: a second
type with no value, which is not taken where any type is.

## Built

`DESIGN.md` already has these, or does the same one step away.

- **A comptime value in the type of a field**, `ComputedArg`: `struct Sized { cells: Array[u8, WIDE] }`, in an enum's variant and a
  name for a type too. A comptime value "can be used in types", and a parameter's type takes it. It is refused as every struct is
  read before anything is computed. The value is computed when a field asks for it, and one that asks for the struct it is in is an
  error that shows both. Refused: only what names no function and no type, computed before, by which `WIDE` works and
  `size_of[Header]()` does not. My own choice.
- **An associated type stated through another**, `AssocThroughAssoc`: `type Item = Option[Self.Other]`, in any order, where two
  that lead to each other are an error. `Self.Other` in an impl "is the one it states".
- **A call of what an index or a call gives**, `Callee`: `handlers[i](event)` and `adder(heap, 1)(2)`, which
  `(handlers[i])(event)` and `(adder(heap, 1))(2)` do today. Of what is no `fn`, "expected a function".
- **A closure in a comptime value**, `ComptimeClosure`: `comptime A: i32 = takes(|x| x + 1)`. It works one call deeper, in a
  function that the value calls, and "one function runs as the program is compiled or as it runs".
- **A generic function as a `fn`**, `FnValue`: `apply(same)` where the `fn` type says what `T` is, as `apply(|x| same(x))` does today.
  One whose `T` the type does not say is the error of any argument that nothing states. An external function gets the text that an
  `unsafe fn` has.
- **A pattern as a closure's parameter**, the half of `PatternForm` with a use: `pairs.each(|(key:, value:)| …)` and `|mut n|`.
  It matches every value, as a `let`'s. As [Rust](https://doc.rust-lang.org/reference/expressions/closure-expr.html) and
  [Kotlin](https://kotlinlang.org/docs/destructuring-declarations.html#destructuring-declarations-in-lambdas); Swift took it away and
  [gave it back](https://forums.swift.org/t/core-team-addressing-the-se-0110-usability-regression-in-swift-4/6147). A function's
  parameter stays a name, with its type beside it.

## Refused

Each gets an error that says what is wrong or what to write. The first six are rules `DESIGN.md` does not state, and gains; the
others are only texts.

| Form | Written | Says |
| --- | --- | --- |
| `AssocInHeader` | `impl[I: Iterator] Holds[I.Item] for Held[I]` | A header names types and parameters. The bounds are read after it, and which impls overlap could not be told |
| `AssocOfType` | `fn item(self: &Self) -> Self.Item`, in an `impl` of no trait; `Counter.Item` | The type is known: it is written itself. A form that names the trait is refused already, until a program needs it |
| `DefaultHoldsFn` | `d: Deferred[i32]`, of `struct Deferred[T, F = &fn() -> T]`, as a field | The argument is written: `Deferred[i32, &fn() -> i32]` |
| `FnLent` | `each(&f)`, of an `f: fn()` | An `fn` held by value is called at most once, and a `&fn` any number of times |
| `ItemArgs` | `apply(same[i32])` | `apply(same)`, or a closure that calls it |
| `NamedType` | `Pair(x: 1, y: 2)`, of `comptime Pair = (x: i32, y: i32)` | A tuple is written as one: `(x: 1, y: 2)` |
| `HeldFn` | `comptime DYN: &dyn Named = &5_i32` | A comptime value holds no `fn` and no `dyn`, as `DESIGN.md` has it, or refers into itself |
| `Marker` | `@Skip type Item`, `@Range(1) comptime H` | A marker is of a field, a type, a function or a variant |
| `PointerOf` | `*mut x` | `&mut x` is taken where a `*mut T` is |
| `UnsizedPlace` | `*"text"` | A `Str` is reached through a reference alone, as a slice's error says |
| `MoveUncalled` | `known(held.move)` | `.move()` is called |
| `PatternForm` | `comptime for (a:, b:) in T.fields` | One name is expected |
| `FieldName` | `struct Odd { Held.value: i32 }` | A name is expected |
| `BeforeDot` | `Self.abs(self)` for `i32`, a function's or a module's name before a dot | What stands there, and that a type, a trait or a module's item was expected |
| `Expr`, `TypeForm` | `dyn a` as a value, `1` as a type | A value is expected; a type is |

And of `Block`: `impl[T] Player` has a parameter that its header does not name, and `impl dyn Shape` and `impl[T] T` are of no type of
the module.

## The order

1. **The texts, and each refusal with its line in `DESIGN.md`.** 56 lines in 22 `.err` files change.
2. **The small ones**: a call of what an index or a call gives, a closure's pattern, a closure in a comptime value, a generic
   function as a `fn`, an associated type through another.
3. **The comptime value in a field, with the bound on a type's parameter**, as both change the order in which types are read.
   [An open issue](ISSUES.md), a crash where a comptime value asks the size of a struct with an error in it, lies on the way.
4. **The `impl` for some arguments of a type, and the constant in an `impl`.**
5. **The closure in a `let`**, first as a constant, then as a value.
6. **The `dyn` of a trait taken as one it builds on.**
7. **The `dyn` of a type parameter.**
8. **`Unbuilt` goes**, and [`unbuilt.md`](unbuilt.md) loses what it says of `Type`.

The release waits for the first alone.
