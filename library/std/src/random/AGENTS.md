# Random numbers, and values made by chance

- **Random numbers are one effect, `Random`, with one operation, 64 bits**, and `below`, `fraction`, `pick`, `shuffle` and `fill` are written over it once. A program starts with the system's, which nobody can guess, and a test or a game puts a `SeededRandom` in the place, or a `HandedRandom`, which gives the words it was handed and then zeros.
  - Refused: an effect for secrets and a generator passed by hand, as [Go](https://go.dev/blog/randv2) and [Rust](https://docs.rs/rand/latest/rand/) part them, two ways to ask for a number.
  - Cost: a caller can hand a library that makes a key numbers that can be guessed, and each of the system's is a call to it.
- **A `SeededRandom` is [SplitMix64](https://doi.org/10.1145/2660193.2660195).** Its state is one count, so threads share it with no lock.
  - Refused: PCG and xoshiro, as [NumPy](https://numpy.org/doc/stable/reference/random/bit_generators/index.html) and Rust have, whose state of 128 bits and more asks for one.
  - Cost: no number comes twice in 2^64, which a simulation of some 2^32 draws could tell from chance.
- **`Made` makes a value of any type by chance, for the tests that take one, and zeros make the simplest**: `@derive(Made)` is enough where every part has it. So a failure is made smaller by lowering the numbers a value was made of, as [Hypothesis](https://hypothesis.works/articles/compositional-shrinking/) does, and a type states nothing for it.
  - Refused: a `shrink` for each type, as QuickCheck's, which gives values that break the type's own rule.
- **A made number has first a count of bits and then those, and is an end of its type one time in ten**, so 3 comes as often as what is past 2^62.
  - Refused: every number as likely, by which none is ever small.
- **The numbers of a test follow from its name, and a case has two rows of them**, one for its values and one for what it asks `Random` for itself, so one more of either moves none of the other. `CaseNumbers` is exported for the compiler, which makes the same ones to look for a smaller case.
- **What runs the cases is three `@lang` functions of `std.random`**, which the compiler's own start of a test calls, so a test that takes nothing by chance has none of it. What an executable of tests is asked for by its arguments is theirs to read.
