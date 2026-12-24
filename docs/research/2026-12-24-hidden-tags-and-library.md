# Hidden tags in linked nodes, and what the library lacks

2026-12-24, at `dcf5ae84`, on a high-end laptop CPU with x86-64 Linux.

## Layouts

- **A tree of 4 million nodes, each with two pointers and a number**, by `Option[*mut Node]` and by a pointer that is 0 where there is none, as a
  hidden tag would hold it. The least of 10 walks:

| Node | Bytes | Built | Walked | Memory |
| --- | --- | --- | --- | --- |
| Tag beside the pointer | 40 | 112 ms | 28.8 ms | 255 MB |
| 0 for none | 24 | 81 ms | 16.2 ms | 127 MB |

- To the compiler a hidden tag was [worth 0.9% of its time and 4% of its memory](2026-12-24-linking-layouts-two-compilers.md#layouts): it holds its
  nodes in tables, by `Id`.
- **`Box`, `Vec` and `String` hold a `*mut T`**, so whether an `Option` of one shrinks depends on whether a raw pointer may be 0. `DESIGN.md` does
  not say. `std` and the compiler name an `Option` of a raw pointer on 78 lines, and `std` makes or tests a pointer that is 0 on 11 outside its tests.
- **[Zig](https://ziglang.org/documentation/master/#Optional-Pointers)**: a pointer cannot be null, and an optional one has its size, null being address 0.
  **Rust**: `*mut T` may be null, and [`NonNull`](https://doc.rust-lang.org/std/ptr/struct.NonNull.html) beside it may not, by which `Option<Box<T>>` is 8 bytes.
- **Rust hides no tag [in an `UnsafeCell`](https://doc.rust-lang.org/std/cell/struct.UnsafeCell.html)**: `Option<UnsafeCell<NonNull<u8>>>` is 16 bytes.
- **Swift** hides [the variants with no data](https://github.com/swiftlang/swift/blob/main/docs/ABI/TypeLayout.rst) in values the others never have. Zig
  [promises no order of fields](https://ziglang.org/documentation/master/#struct), and [Rust neither](https://doc.rust-lang.org/reference/type-layout.html#the-rust-representation).
- `Mutex` and `Atomic` alone write behind a `&` now. The two other places of `std` found earlier go by a `*mut` since.
- The debug info has no types yet, so a layout changes nothing there.

## Loops

In the 503 files of the library, the compiler and the examples, 133 thousand lines, by a script that reads the lines:

| Loops | Count |
| --- | --- |
| All `for` | 2,174 |
| Over `0..xs.len()`, with `xs[at]` and `at` itself | 173 |
| Of these, with a second list by the same `at` | 61 |
| Whose body only pushes | 175 |
| Of these, that push the item as it is | 25 |
| Whose body is one `if` around a push | 59 |
| Backwards, by `count - 1 - nth` | 38 |
| That count by hand at their end | 21 |

`Map[_, ()]`, a set, stands on 27 lines.

Iterators written in Hype over 4 million `u64`, built by `hype`, the least of 20:

| Loop | By index or plain | By an iterator |
| --- | --- | --- |
| Each with its number | 1.31 ms | 1.95 ms |
| Two lists | 1.47 ms | 2.42 ms |
| Backwards | 2.94 ms | 3.01 ms |
| Mapped by a closure that captures | 1.32 ms | 1.31 ms |

As `core` has them since, of the same values: with `enumerate` 2.06 ms where the loop by index takes 1.35, with `zip` 2.84 for 2.21, with `map` 1.39 for
1.29, with `rev` 3.37 for 3.32, with `filter` 11.1 for 11.6, and a list by `collect` 12.2 for 18.7 by `push`. The rest is that an address made
before a tag is asked for is not joined to the load behind it.

- **An ordered map of 100,000 random `u64`** takes 6.8 ms to fill and 6.2 to ask for each, where a `Map` takes 2.1 and 0.5; a walk through all takes
  0.22 ms, and 0.04 of a `Map`.
- **A random number of 64 bits** takes 156 ns from the system, on Linux by a call for each, and 6 ns from a `SeededRandom`.
- **An iterator over another is a method of the trait today**, `fn numbered(self: Self) -> Numbered[Self]`, with nothing new in the compiler.
- **One that holds a closure lives as long as its statement**: `for x in xs.iter().map(|x| x + n)` works, and
  `mut it = xs.iter().map(|x| x + n)` is an error until the closure has a name.
- **Go** has [`slices.All` and `slices.Backward`](https://pkg.go.dev/slices), and the proposal of `Map`, `Filter` and the others was
  [declined as retracted](https://github.com/golang/go/issues/61898).

## Functions of floats

- **[CORE-MATH](https://core-math.gitlabpages.inria.fr/) gives the exact result rounded once**, under the MIT license. glibc
  [takes functions from it](https://lwn.net/Articles/1055819/), and LLVM's libc
  [has its own](https://libc.llvm.org/math/) that round so.
- Lines of C, tables and the license among them, from [a mirror](https://github.com/mockingbirdnest/core-math):

| Function | `f64` | `f32` |
| --- | --- | --- |
| `sin`, `cos`, `tan` | 2,057, 2,061, 2,252 | 207, 203, 175 |
| `exp`, `pow` | 313, 1,717 | 99, 349 |
| `ln`, `log2`, `log10` | 818, 297, 887 | 131, 138, 137 |
| `asin`, `acos`, `atan`, `atan2` | 552, 302, 272, 773 | 100, 104, 94, 205 |

- They multiply and add with one rounding, which each processor Hype builds for has.
- musl's, which are off by less than one place in the last digit, are 70 to 130 lines each and 340 for `pow`, and some 1,300 of tables and reduction between them.
- Rust calls the system's, and [says](https://doc.rust-lang.org/std/primitive.f64.html) that a result may differ by platform and by version.
- **The `f32` ones in Hype** take, on a high-end x86-64 laptop processor, 12 ns for `exp` and `ln`, 14 for `sin` and `cos`, 19 for `sin` past 10^20, 11 for `tan`, `asin` and `acos`,
  7 for `atan2` and 23 for `pow`, where a call that does nothing takes 1.5. All twelve are 45 KB of text in `core`.
- Against MPFR, each of the 2^32 results of the ten with one argument is right, and so are 192 million pairs each of `atan2` and `pow`, with CORE-MATH's lists of 400 and 129,187
  hard ones. `tan` needs none of the eight exceptions the C lists, `sin` one of four, `cos` three of five, and `asin` and `acos` no first step apart from the second.
- **The `f64` ones in Hype** take 21 ns for `exp`, 40 for `ln`, `log2` and `log10`, 35 for `sin` and `cos`, 290 for `sin` past 10^200, 44 for `tan`, 59 for `atan`, 67 for `asin` and `acos`,
  58 for `pow`, and where the first step does not tell, 7 µs for `ln` and 16 for `sin`. They are 45 KB of text, what both share included, with which `check` of an empty program takes 15.8 ms in place of 14.7.
- The first step is, over 3 million numbers for each function, at most this far from the exact result, as a part of it: 2^-72.3 for `sin`, `cos` and `tan` next to a multiple of `pi / 2`
  and 2^-80 elsewhere, 2^-77.5 for `exp`, 2^-77.1 for the logarithms, 2^-81 for the inverse functions, and 2^-77.2 for `pow`, by `1 + |y ln x|`.
- Against MPFR, 100 million random `f64` results are right, and so are the 3.4 million of CORE-MATH's lists of hard ones for all but `pow`, whose exact results and halves of a
  place were made for the check.

## Time and random numbers

- **Go's [`time.Time`](https://pkg.go.dev/time#hdr-Monotonic_Clocks) holds both clocks**, the one that is set and the one that measures. **Rust** has
  [`SystemTime`](https://doc.rust-lang.org/std/time/struct.SystemTime.html) beside `Instant`, and JavaScript's
  [Temporal](https://tc39.es/proposal-temporal/docs/) a type each for a moment, a date and one with its zone.
- **Go's [`math/rand/v2`](https://pkg.go.dev/math/rand/v2)** gives a program numbers from a source it may seed, ChaCha8 or PCG, and `crypto/rand` those for secrets.
- `getrandom` of 8 bytes takes some 0.1 µs more than the least of system calls.
