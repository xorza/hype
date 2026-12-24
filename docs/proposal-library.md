# What an ordinary program asks of the library

Numbers, lists, loops, containers, files, time and random numbers, the first item of the [roadmap](roadmap.md). What real code writes by hand, and what the
candidates cost, is [measured](research/2026-12-24-hidden-tags-and-library.md#loops).

## Decided one by one

- **`Set`, `Deque` and `OrderedMap`.** `Set[T]` is a `Map` with no values, in the order they came, with `union` and the like; `Deque[T]` a ring that takes and gives at both ends;
  `OrderedMap[K, V]` a B-tree, whose keys stand in order as it changes, and which walks from a key on. Refused: no map in order, where the keys of a `Map` are
  sorted at each change.
- **`sin`, `exp`, `ln`, `pow` and the others give the exact result, rounded once**, the rule `sqrt` has, ported from [CORE-MATH](https://core-math.gitlabpages.inria.fr/) under its MIT
  license. So every system and the compiler give one number, and no later version changes it. Refused: musl's, off by less than one place in the last digit, where a better
  version changes what programs compute; the system's, which differ. Cost: some 14 thousand lines of C to port, tables most of them, of which a program holds what it calls.
- **`Clock.time()` gives a `Time`, and a `Date` in UTC is made of it**, with its text, `2026-12-24T18:30:00Z`, written and read. `Time` is a type beside `Instant`, as the one may
  be set back and the other measures. Refused: `Time` alone, by which each program computes the calendar; time zones, whose table changes some times a year and is another on Windows.
- **Random numbers are one effect, `Random`, and `SeededRandom` is an implementation of it**: a test or a game writes `with Random = SeededRandom.new(7)`, and `below(n)`, `shuffle` and the
  rest are written once. The system's is what `main` starts with. Refused: an effect for secrets and a generator passed by hand, as Go and Rust part them, two ways to ask for a
  number. Cost: a caller can hand a library that makes a key numbers that can be guessed.
- **`Fs.info(path)` gives a `FileInfo` with `kind`, `size` and `modified`, in place of `is_folder`**: one question to the system. Refused: a function for each, three questions
  between which the file may change. Cost: the 26 lines that name `is_folder` change.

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

3. `Set`, for the 27 lines of `Map[_, ()]`, `Deque`, then `OrderedMap`.
4. `Time` and `Date`, then `Fs.info`, which gives a `Time`.
5. `Random`.
6. The functions of floats, `f32` first, each held to known results and to the cases that are hardest to round.
