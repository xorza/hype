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

## Decided by the language as it is

- **The optimizer takes nothing from a `&` yet.** It could once `Shared` is there. It was worth 2% to the compiler by LLVM, so it is measured in this
  compiler's own steps first.

## How

- **It comes before the debug info has types**, so that says a layout once.

## Decisions

- **`from_address` gives the `Option` as it is**, which costs nothing: the number's bytes are the `Option`'s. A pointer to no value is
  `ptr.dangling()`, as Rust's [`ptr::dangling`](https://doc.rust-lang.org/std/ptr/fn.dangling.html). Refused: a `from_address` for a number known not to be 0,
  a second way to the same end.
- **A switch tests the number that is stored**, not the variant's position made from it, so a match on a hidden tag is as short as on one of its own. The
  reference makes the position, as it need not be fast.
- **A closure and a `Shared` hide no tag.** A closure that waits writes over what it captured. Another thread may write what a `Shared` holds, as Rust's
  [`UnsafeCell`](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html#memory-layout) hides none for the same reason.
- **A tag of its own lies after the largest payload**, in what would be padding, and all payloads start where the enum does. Refused: the tag first and a
  variant's fields from the smallest alignment on, as
  [rustc](https://github.com/rust-lang/rust/blob/master/compiler/rustc_abi/src/layout.rs) has it, a second order of fields for the same size.

## Changed

- **The rule on pointers came after the tags**, as an external function can take an `Option[*T]` only once that is 8 bytes.
- **Tuples and what a closure captures are ordered too**, and the tag moved to the end: the plan named structs and variants alone.

## Batches

1. Both measured again, and the entry leaves the [release roadmap](release-roadmap.md).
