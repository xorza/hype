# Defaults for a struct's fields

A field may state a value, and a struct's value may then leave it out, in both compilers, the formatter and the grammar. That there are
defaults, and none for a function's parameter, is [decided](DESIGN.md#structs-and-methods).

```
export struct Command {
    export program: &Str,
    export args: &[&Str] = &[],
    export vars: &[Variable] = &[],
    export folder: Option[&Str] = None,
    export streams: Streams = Streams.Shared,
}

Command(program: "/usr/bin/git", args: &["status"])
```

A prototype in the compiler in Rust, 40 lines, computed and left out defaults in plain and generic structs, and that compiler's tests of the
parser and of the check passed with it. It had no `Self` in a default, none of the refusals below and nothing of the `..`.

## Decided one by one

- **A pattern for any struct of another package ends in `..`**, so each may gain a field with a default, and nothing has to be thought of before.
  Refused: only those with a default, where a struct's first one breaks the patterns written before it; a mark, as
  [`#[non_exhaustive]`](https://doc.rust-lang.org/reference/attributes/type_system.html#the-non_exhaustive-attribute) of a struct in Rust, which an author
  has to think of before the first release. Cost: a `..` in each, and nobody is told of a field added. Of the 294 struct patterns in the packages of
  the workspace 8 change, and none is of a struct of `std`.
- **`streams` of `Command` is `Shared` where it is left out**, as in Rust's
  [`Command::status`](https://doc.rust-lang.org/std/process/struct.Command.html#method.stdin) and Python's
  [`subprocess.run`](https://docs.python.org/3/library/subprocess.html#subprocess.run): what a child prints is seen. Refused: no default, by
  which `Command(program:, args:)` is not enough.

## Decided by the language as it is

- **A default is a `comptime` value of the field's type**, with all that follows: it may call a function, and what it refers to is the program's data. It sees the names of the struct's module, `Self` and the struct's parameters, and no other field.
  Refused: an expression computed at each value, as [Kotlin's](https://kotlinlang.org/docs/functions.html), by which a value runs code that nobody sees in it.
- **Each value has its own**: two that leave out a `Mutex[i32] = Mutex.new(4)` share nothing.
- **It is computed where it is declared, used or not**, as any `comptime` binding of a module, so a wrong one is told to its author.
  Refused: [only where it is left out](https://github.com/rust-lang/rfcs/blob/master/text/3681-default-field-values.md), as Rust plans.
  In a struct with parameters it is checked there, and computed for each list of arguments that a value leaves it out with.
- **A private field with a default is no way around it**: a struct is still built only where each of its fields is seen, and the error is the one
  of today. Rust [leaves this open](https://github.com/rust-lang/rfcs/blob/master/text/3681-default-field-values.md#privacy-building-structs-with-private-defaulted-fields).
- **A default is no hint of a type**: `G(n: 1)` of `struct G[T] { first: Option[T] = None, n: i32 }` states its `T` as any call does.
- **`C()` is a value that leaves all out**, as that of a struct with no fields is written today.
- **An error, until a program needs it**: a default in a variant, and in a struct whose fields a `comptime` block writes, where it would be read once
  for each turn. Reflection gives a field's `name` and `type`, and not whether it has a default.
- **Fields that hold to each other should have none**, as `minimum` and `maximum`, where one is set and the other is not:
  Zig [warns of it](https://ziglang.org/documentation/0.17.1/#Faulty-Default-Field-Values). No check finds it.

## How

- **A default is a constant with no name of its own**, as one of an `impl` block, with the struct's parameters and bounds. What computes it for each list of
  arguments, finds that it needs itself and keeps its data is there. The error of one that panics names the field.
- **The check puts it in where a value leaves the field out**, as if it was written, so nothing after the check knows of defaults: not the borrow
  check, the `Mir`, the interpreter or a backend. A run costs what the written value costs.
- **A new way to be declared in, a struct**, beside a module and an `impl` block, is what gives a default its `Self`. The prototype had none.

## Batches

1. **A `comptime` value whose type has a `fn` or a `dyn`, and that holds none**, in both compilers. `Option[&fn(i32) -> i32] = None` is an error today,
   where `DESIGN.md` refuses only a value that holds one, and a callback nobody gives is what an option is for. The walk over the value
   finds a real one already, so `holds_table`, which asks the type, is deleted.
2. **Defaults**: the parser, the formatter, the tree-sitter grammar and the check, in both compilers where both have it, in one commit, as
   a parser alone would take a default and drop it. The cases: a value of each kind in `tests/run/`, among them a generic struct, a `Mutex`
   and a text; in `tests/check/` a default of the wrong type, one that panics, one that needs itself, one that names another field, one in a
   variant and in a derived struct, and a private one left out in another module; `tests/syntax/` and `tests/fmt/`.
3. **The pattern of another package's struct**, with an error that asks for the `..`, and the 8 that change.
4. **`Command`**, and each place that builds one. Then `DESIGN.md`: what is decided here and is not there yet.
5. **The language server** shows a default where it lists a struct's fields, as the call is typed. The pin of the Zed extension moves once
   the grammar is pushed.
