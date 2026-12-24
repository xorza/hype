# What an ordinary program asks of the library

Numbers, lists, loops, containers, files, time and random numbers, the first item of the [roadmap](roadmap.md). What real code writes by hand, and what the
candidates cost, is [measured](research/2026-12-24-hidden-tags-and-library.md#loops).

## Decided one by one

- **`sin`, `exp`, `ln`, `pow` and the others give the exact result, rounded once**, the rule `sqrt` has, ported from [CORE-MATH](https://core-math.gitlabpages.inria.fr/) under its MIT
  license. So every system and the compiler give one number, and no later version changes it. Refused: musl's, off by less than one place in the last digit, where a better
  version changes what programs compute; the system's, which differ. Cost: some 14 thousand lines of C to port, tables most of them, of which a program holds what it calls.
- **Random numbers are one effect, `Random`, and `SeededRandom` is an implementation of it**: a test or a game writes `with Random = SeededRandom.new(7)`, and `below(n)`, `shuffle` and the
  rest are written once. The system's is what `main` starts with. Refused: an effect for secrets and a generator passed by hand, as Go and Rust part them, two ways to ask for a
  number. Cost: a caller can hand a library that makes a key numbers that can be guessed.

## Decided by the language and the library as they are

- **What `std` asks the system is implemented for Linux, macOS and Windows at once**, with one answer: a `modified` in nanoseconds, of the precision the system keeps.

## Decisions

- **What every integer has is one block of `core`, `@lang(integer) impl[T: …] T`**, and a float's a block of its type, so a function of a number is written
  in Hype and needs no change of a compiler. Refused: each as an operation of both compilers, as `count_ones`, whose bodies would be written twice; a block for each
  of the 130 types; a trait for integers, which each file would bring in by `use`, as [`num`](https://docs.rs/num-traits) has it in Rust.

## Changed

- **A list is made of an iterator by `iter.collect(heap)`, not `Vec.from_iter(heap, iter)`**, as no bound says that a list's `T` is the iterator's `Item`.
- **The compiler's loops by index that need the item and its number stay**: `enumerate` is no shorter there. Those that walk backwards or only gather a list are
  `rev` and `collect`.

## Batches

5. `Random`.
6. The functions of floats, `f32` first, each held to known results and to the cases that are hardest to round.
