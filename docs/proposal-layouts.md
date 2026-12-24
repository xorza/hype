# Hidden tags, and fields the compiler orders

A value takes less memory, in both compilers, by two changes to `layout`. That the layout of a type not marked `@layout(c)` is the compiler's is
[decided](DESIGN.md#unsafe-code). The numbers are [measured](research/2026-12-24-hidden-tags-and-library.md#layouts), those of the compiler
[earlier](research/2026-12-24-linking-layouts-two-compilers.md#layouts).

| Type | Today | After |
| --- | --- | --- |
| `Option[&T]` | 16 | 8 |
| `Option[&Str]` | 24 | 16 |
| `Option[Box[T]]` | 16 | 8 |
| `Option[String]` | 32 | 24 |
| `Option[char]` | 8 | 4 |
| `Option[bool]` | 2 | 1 |
| `struct { a: u8, b: u64, c: u8 }` | 24 | 16 |

It is worth what a program holds: a tree of nodes takes half the memory and is walked 1.8 times as fast, and the compiler, which has tables in
place of nodes, gains 0.9% of its time and 4% of its memory.

## Decided one by one

- **A raw pointer is never null, and one that may be missing is an `Option[*T]`**, 8 bytes with 0 for `None`, as
  [Zig](https://ziglang.org/documentation/master/#Optional-Pointers) has it and `std` writes on most lines already. `from_address` gives an `Option`, `None` of 0.
  An external function and a struct with `@layout(c)` take and give an `Option[*T]`. It lands before the first release, as unsafe code relies on it.
  Refused: a second type that may not be null, as Rust's [`NonNull`](https://doc.rust-lang.org/std/ptr/struct.NonNull.html), by which each container has to choose; null
  as today, by which an `Option[Box[T]]` stays 16 bytes. Cost: 11 places of `std` change, and a C function that may give null has to be declared so.
- **Both the tags and the order of fields are built now**, as one place computes both. Refused: the tags alone, by which a person orders fields by hand;
  the rule on pointers alone.

## Decided by the language as it is

- **Memory changed behind a `&` is a field of `Shared[T]`, a type of `core` that the compiler knows and no other package names.** `Mutex` and `Atomic`
  hold one in place of a plain field. No tag is hidden in it, as another thread may write there while the tag is read. That no package may use one of
  its own is [decided](DESIGN.md#unsafe-code).
- **The optimizer takes nothing from a `&` yet.** It could once `Shared` is there. It was worth 2% to the compiler by LLVM, so it is measured in this
  compiler's own steps first.

## How

- **A tag is hidden where every variant but one takes no bytes**, and the one that does has a value it never takes for each of them: 0 of a reference and
  of a raw pointer, what is past `true` in a `bool`, past the last variant in a tag, past the last character in a `char`, and past the largest of an integer narrower than its bytes, `u7`.
  Else the tag stands before the fields, as today. Refused, until measured: a tag hidden where two variants have fields.
- **A struct's fields, and a variant's, lie from the largest alignment to the smallest**, those of one alignment in the order written. `Show`, patterns and
  reflection go by the order written, as they do today.
- **A tag is read and written by two functions of `layouts`**, which the interpreter, the constants and the backend call, in place of the integer each reads itself.
- **It comes before the debug info has types**, so that says a layout once.

## Batches

1. The rule on null in `DESIGN.md`, `from_address`, and `std`.
2. `Shared[T]`, and `Mutex` and `Atomic` over it.
3. The hidden tags, in both compilers, with a case of sizes and one that has each kind of tag read, written, matched and kept at `comptime`.
4. The order of fields, in both.
5. Both measured again, and the entry leaves the [release roadmap](release-roadmap.md).
