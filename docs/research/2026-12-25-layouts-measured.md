# Hidden tags and ordered fields, measured

2026-12-25, at `91e06138`, on a high-end laptop CPU with x86-64 Linux, under load from other programs, so of cycles and times the least is given.

## Sizes

By a compiler with the layout before and by the one after, in bytes:

| Type | Before | After |
| --- | --- | --- |
| `Option[&T]` | 16 | 8 |
| `Option[&Str]` | 24 | 16 |
| `Option[Box[T]]` | 16 | 8 |
| `Option[String]` | 32 | 24 |
| `Option[char]` | 8 | 4 |
| `Option[bool]` | 2 | 1 |
| `Option[u32]` | 8 | 8 |
| `struct { a: u8, b: u64, c: u8 }` | 24 | 16 |
| `enum { A(x: u64, y: u8), B }` | 24 | 16 |

## The compiler

The compiler in Hype, one source built with each layout, checking its own driver with all it depends on, on one core, the least of 12 interleaved runs. An `Option` of
a raw pointer is one word in all four, as the functions of C take it:

| Layout | Instructions | Cycles | Memory |
| --- | --- | --- | --- |
| Before | 13.310 G | 6.383 G | 267.5 MiB |
| Fields moved, the tag last | 13.223 G | 6.263 G | 233.4 MiB |
| Tags hidden | 13.260 G | 6.239 G | 233.7 MiB |
| Both | 13.182 G | 6.182 G | 226.5 MiB |

- **Both are worth 3.1% of its cycles and 15% of its memory**, more than the 0.7% and 5% of the
  [prototype](2026-12-24-linking-layouts-two-compilers.md#layouts), which hid a tag only in an enum of two variants, and left a tag that is not hidden before
  the payload.

## A tree

4 million nodes of two `Option[Box[Node]]` and a `u64`, the least of 3 builds and of 30 walks:

| Layout | Node | Built | Walked | Memory |
| --- | --- | --- | --- | --- |
| Before | 40 | 104 ms | 30.3 ms | 256 MiB |
| After | 24 | 76 ms | 19.8 ms | 127 MiB |
