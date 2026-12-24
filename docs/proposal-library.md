# What an ordinary program asks of the library

Numbers, lists, loops, containers, files, time and random numbers, the first item of the [roadmap](roadmap.md). What real code writes by hand, and what the
candidates cost, is [measured](research/2026-12-24-hidden-tags-and-library.md#loops).

## Decided one by one

- **An `Iterator` has `map`, `filter`, `take`, `skip`, `enumerate`, `zip` and `rev`, and a `Vec` is made of one**, `Vec.from_iter(heap, xs.iter().map(|x| x + n))`, under
  [Rust's](https://doc.rust-lang.org/std/iter/trait.Iterator.html) names, as `any`, `find` and `position` have them. Of 2,174 loops 173 go by a number to have it and the item, 38 walk
  backwards by `count - 1 - nth`, and 234 only gather a list. Refused: only what a `for` cannot say, as [Go](https://pkg.go.dev/slices), by which a list made of another takes
  three lines; none. Cost: two ways to write most loops, and one with a closure that captures is held in a name only once the closure has one.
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

- **`x.abs()` panics for the smallest integer of a type**, as `-x` does, and an unsigned type has none. **`x.pow(n)` of an integer takes a `u32` and panics where it
  does not fit.** A float has both, and its `pow` takes a float.
- **`x.round()` gives the nearest whole number, and of a half the one further from zero**, as C and [Rust](https://doc.rust-lang.org/std/primitive.f64.html#method.round).
  Refused: the even one, as [Python](https://docs.python.org/3/library/functions.html#round), by which `2.5` is 2.
- **`list.insert(at, value)` and `list.remove(at)` keep the order and panic past the end**, as `list[at]` does. Refused, until needed: one that puts the last value in the gap.
- **A sorted slice is searched by `count_before`**, which is there: it gives the place, and one comparison says whether the value stands at it. Refused: a second search beside it.
- **`text.replace(heap, wanted, with)` gives a `String`**, and takes a `char` or a text to look for, as `find` does.
- **`enumerate` gives a `(at:, item:)` and `zip` a `(first:, second:)`**, tuples with names as a `Map`'s `(key:, value:)`. `zip` ends with the shorter.
- **`rev` is of what has two ends**, a slice, a `Vec`, a `Deque`, a range of integers and an `OrderedMap`, by a trait beside `Iterator`, as Rust's
  [`DoubleEndedIterator`](https://doc.rust-lang.org/std/iter/trait.DoubleEndedIterator.html).
- **What `std` asks the system is implemented for Linux, macOS and Windows at once**, with one answer: a `modified` in nanoseconds, of the precision the system keeps.

## Batches

1. Numbers: `abs`, `pow` of integers, `round`; `Vec.insert`, `Vec.remove` and `Str.replace`.
2. The iterators, and the compiler's own loops that they shorten. A numbered and a paired walk cost 0.2 ns an item more than a loop by index today, which the backend is measured on.
3. `Set`, for the 27 lines of `Map[_, ()]`, `Deque`, then `OrderedMap`.
4. `Time` and `Date`, then `Fs.info`, which gives a `Time`.
5. `Random`.
6. The functions of floats, `f32` first, each held to known results and to the cases that are hardest to round.
