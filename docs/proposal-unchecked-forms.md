# The forms the compiler does not check yet

Some forms parse and then end in "the compiler does not check this yet", the variants of
[`Unbuilt`](../compiler/hype/sema/src/program/unbuilt.hype). Each is built here, and `Unbuilt` is then deleted from both compilers.
Those that were refused are errors that say what to write, and rules of [`DESIGN.md`](DESIGN.md).

What a form does today was seen by checking 82 small packages with the compiler built from `72949977`.

- **None of it can break a program later.** Each form is an error today, so one that is refused now may be built after the
  release. What is built is chosen by its worth.
- **What is built goes into both compilers**, as the one in Rust is the reference, and leaves out only
  [a file told by its tokens](../compiler/rust/AGENTS.md), which none of these is.

## Decided one by one

These are questions of the language that no rule of `DESIGN.md` answered.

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

## Decisions

Taken as the work was done.

- **The header of an `impl` and a bound name no comptime value**: `impl Show for Grid[u8, WIDE]` is an error that asks for the
  number. They say which impl a type has, which the value's own body may ask, and a header names no associated type for the like
  reason. [Rust](https://doc.rust-lang.org/reference/const_eval.html#const-context) takes one. My own choice, and one that can be built
  later.
- **A type that holds itself by what an `impl` gives is an error at the field that names the associated type.** Past 128 types that
  hold one another by value, one of which an `impl` gives, they have no end. [Rust](https://doc.rust-lang.org/reference/attributes/limits.html#the-recursion_limit-attribute)
  stops at the same count, with an error of its own at the use.
- **A bound closure is called as a `&fn` to it is**, through its table, so there is one way into a closure. My own choice.
- **One that reads or changes is given as a `fn` too**, held by another closure that calls it once, as every `fn` that is held owns
  what it calls. Refused: an error, by which `run(f.move())` would hang on what the body of `f` does.
- **A closure is not `Copy`**, and may be made so later. [Rust](https://doc.rust-lang.org/reference/types/closure.html#other-traits)
  copies one whose captures are all copied.
- **A `fn` type holds no closure's own type**, as which references a `fn` type gives is told before what a closure captures is known. It
  may be built later. My own choice.
- **What a `fn` held by value captured ends with it**, where nothing called it. It did not end at all, so `let f: fn() = …` of a closure
  that captures is an error now, which asks for a name.
- **What a `comptime for` gives a member is held to a bound in each type of the struct**, as the body of a function that reflects is.

## The order

6. **The `dyn` of a trait taken as one it builds on.**
7. **The `dyn` of a type parameter.**
8. **`Unbuilt` goes**.
