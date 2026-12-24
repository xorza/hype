# Soundness and crash audit of the language (2026-12-24)

At `dcd1be2c`, on `x86_64-linux`, with both compilers built from that commit and the one in Hype built by itself. The programs that show
each bug, with the places in the compilers, are in [`ISSUES.md`](../ISSUES.md) under the same date.

## Findings

### Undefined behaviour with no `unsafe`

`comptime GONE = { return }` is accepted, and its type is `Never`, which goes where any type is wanted. `fn number() -> &i64 { GONE }` is
then a reference to nothing: both compilers build it, and the executable ends by SIGSEGV. As an `i32` it reads as 0. It is the one hole
in soundness that was found. With the type written, `comptime GONE: i32 = { return }`, it is an error already.

### Wrong programs that end both compilers

Each is a plain mistake, and each gives an internal panic in both, not the error. Found by editing single lines of the cases of `tests/`:
one taken away, repeated or swapped, a type changed, a `.move()` or a `return` put in.

| Mistake | Ends in |
| --- | --- |
| An impl with no `type Item`, and a `for` over it; the same for any associated type, by an operator or a bound | `mir/destroy` |
| `type Out = Missing`, a name that is not declared, used through a bound | `program` |
| `if x.move() is Some(p) { return }`, and `x` used after it | `mir/dataflow` |
| `name.len()` after `name.move()`, where `name` is a `&Str` | `mir/lower` |
| Any type error that has to write the type of a function with `from Fs` | `program/names` |
| A value of type `Never` matched, taken apart or given to `u32.from`, as in `let (a:, b:) = panic("later")` | `program`, `program/adt` |

`assert(two.move() == 2)` and `let f = lent`, a function with `from Fs`, end them too, and are right. The third, fourth and fifth end as
the error is being put in words.

A copy of the compiler in Rust with the causes mended gave the right error or none for all of them. 53,645 more edits then ended it in one
place, a name bound in a pattern of a `Never` value and read after. About a third of the cases were not gone through to the end. `hype lsp` was tried with the first, and ends with it.

### `DESIGN.md` against the compilers

- **A `-` before a number is not part of the literal** where a method follows, though [Numbers](../DESIGN.md#numbers) says it is:

  | Written | Gives | As a literal it would give |
  | --- | --- | --- |
  | `-2.5_f64.floor()` | `-2.0` | `-3.0` |
  | `-5_i32.wrapping_add(3)` | `-8` | `-2` |
  | `-128_i8.wrapping_sub(1)` | an error: the number does not fit | `127` |

  Rust does as the compilers do, and has a lint for it, off by default:
  [`ambiguous_negative_literals`](https://doc.rust-lang.org/rustc/lints/listing/allowed-by-default.html#ambiguous-negative-literals).
- **Running out of stack ends a program with no word.** `DESIGN.md` names a return from `main` and a panic, and no other end. It is
  safe: a large frame touches every page, so none steps over the guard.
- **The example of `timed` is an error**: it prints a `Duration`, which has no `Show`.
- **The parser stops at 256 levels**, and counts a chain of operators, of `|` patterns and of `else if` by its length. `DESIGN.md` does
  not say so.
- **The interpreter and an executable differ in the text of one panic**, that of a `reserve` past the address space.

### Limits of the language

- **A list of references is held to be read where it ends.** `mut v: Vec[&String]`, then a `String` made after it and lent to it, is an
  error, as `Vec` has a destructor. Rust takes it, by `#[may_dangle]`. Declaring what is lent first is the way around.
- **Nothing takes the value out of a `Box`.** `(*b).move()` is an error, and `core.box` exports `new` and `leak` alone. The value goes by
  `replace`, which needs another to put there, or by a node of type `Option[Box[T]]`. Rust has `*b`.

### Costs

- **One long function takes memory by its square** in the check: 8,000 formatted writes take 3 GB in either compiler. 32,000 plain `let` lines take 50 MB. Four tables hold a bit for
  each pair, in MB:

  | Lines, and the peak | Regions by points | Moves by blocks | Live locals by blocks | Loans by blocks |
  | --- | ---: | ---: | ---: | ---: |
  | 2,000 formatted writes, 201 | 141 | 30 | 15 | 7 |
  | 4,000 loans, 231 | 122 | 61 | 30 | 30 |
  | 4,000 closures, 255 | 228 | none | 9 | 7 |
  | 3,000 `for` loops, 197 | 0 | 118 | 59 | 0 |
- **Chosen keys make a `Map` as slow as a list.** FxHash of a `u64` is one multiplication, so keys `i * 2323857671730065597`, by the
  inverse of its constant, share the high half of their hash. Inserts of one run:

  | Keys | `0, 1, 2 …` | Chosen |
  | ---: | ---: | ---: |
  | 10,000 | 1.1 ms | 80 ms |
  | 20,000 | 1.3 ms | 332 ms |
  | 30,000 | 2.0 ms | 829 ms |

  `Map` keeps the order keys came in, so a seed would change no result.
- **Bulk loops are slower than those of Rust** 1.101.0 with `-O`, overflow checks on and `x86-64-v3`. One run each:

  | | Hype | Rust |
  | --- | ---: | ---: |
  | copy 100 MB, `copy_from` | 25 ms | 6 ms |
  | `find` in 100 MB | 88 ms | 6 ms |
  | push 100 M bytes | 145 ms | 94 ms |
  | sum of 20 M `u64`, checked | 12 ms | 9 ms |
  | matrices of 400 by 400 `f64` | 84 ms | 31 ms |

## What was tried and held

| Tried | Outcome |
| --- | --- |
| 25,673 mutants of 221 cases, by tokens, to both checkers | No crash, no difference. A planted difference and a planted crash were both found |
| About 120 hand-written programs that break a rule of loans, moves or lifetimes | All refused but by the hole above |
| 463 accepted mutants of 122 safe cases, interpreted and as executables of both compilers | No difference. One further mutant ended the check, above |
| 446 programs made at random: numbers of odd widths, floats, loops, `match`, calls | The same output from the interpreter and both executables |
| 1,134 accepted single-line edits of safe cases, interpreted | No memory error |
| 879 mutants of async programs, 154 accepted and run | None ends by a signal |
| 48,318 mutants to `hype fmt`, 20,195 of them formatted | No crash; each result formats to itself |
| 6,404 mutants by bytes of sources, manifests and workspaces | No crash; the texts of errors differ between the compilers in some |
| 3,122 edits and 34,309 requests to `hype lsp` | No end, no missing answer |
| Left-to-right order of operands, arguments, fields and assignment | As `DESIGN.md` says |
| Endless comptime loops, recursion and generics | An error with a bound each |

Not tried: macOS, Windows and arm64, the network and file parts of `std`, `map.hype` and `sort.hype` by reading, and single-line edits
of all the cases that use `std`, which were only sampled.

## Beside other languages

What Blood states was read in its repository at v0.0.19 and is its authors' word.

| | Hype | Elsewhere |
| --- | --- | --- |
| Memory safety with no lifetime names | The hole above is known | Blood: open reports of use after free in safe code, [#4176](https://github.com/anomalyco/blood/issues/4176) and [#4177](https://github.com/anomalyco/blood/issues/4177). Their programs, written in Hype, are refused |
| A value that must be closed | `@must_close` | Blood `linear`; [Mojo 1.0](https://mojolang.org/releases/v1.0.0/) explicitly destroyed types; Rust has none |
| Effects | `uses`, `with` | Blood `needs`, `provide`; [Zig 0.16](https://ziglang.org/download/0.16.0/release-notes.html) passes `Io` as a value |
| What a dependency may do | One grant, `allow_unsafe` | Blood: grants for files, network and more, a dependency each |
| Tests | Examples | Blood: properties with shrinking, a scheduler replayed by seed, a virtual clock; Zig: a fuzzer in the build |
| Errors for tools | Text | Blood: `--json` with fixes |
| Limits in types | None | Blood: `type Month = u8 where …`, checked as it is made |
| Limits on the heap | None | Blood: `@budget(max_heap_allocs: 0)` |
| Keys an attacker picks | `Map` alone | Blood: `SecureMap`; Rust: seeded by default |
