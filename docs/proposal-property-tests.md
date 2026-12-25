# Tests by properties

A test marked `@cases(100)` runs a hundred times, each with other values, and one that breaks its rule is made smaller before it is printed. How
others do it, and a trial in Hype as it is, are [here](research/2026-12-25-addresses-tests-editor-debug.md#tests-by-properties).

```
@derive(Eq, Made, Show)
struct Order { id: u32, tags: Vec[String], price: i64 }

@cases(100)
test "an order that is written reads back" fn(heap: Heap, order: Order) {
    let text = String.from(heap, write(&order))
    assert(read(heap, text.as_str()) == Ok(order))
}
```

```
test main: an order that is written reads back ... failed at case 4 of 100
    order: Order(id: 0, tags: ["\""], price: -1)
    main.hype:9:5: panic: assertion failed
```

## Decided one by one

- **The values are parameters of the test.** One may take any beside its `heap: Heap`, and a failure prints each by its name. Nothing else is learned.
  As Go's `f.Fuzz(func(t, x))`. Refused: a function of `std` over a closure, which could make nothing smaller, as a panic ends the process.
- **A test runs once, unless `@cases(n)` stands above it.** Neither a parameter nor `uses Random` changes that, and there is no count to know. As
  jqwik's [`@Property(tries = n)`](https://jqwik.net/docs/current/user-guide.html), which has a default. One that takes a made value has to have it,
  and it is an error on a test that takes none and has no `uses Random`, as each run would be alike. It is the first marker that a test takes.
  Refused: many runs for each test that takes a value or uses `Random`, which nobody expects of an effect. Cost: a line and a number for each.
- **`Random` in a test repeats, marked or not**, as its numbers follow from the test's name. A failure always comes again. Refused: the system's, by
  which one fails now and then with nothing to repeat it by. Cost: a test with no mark tries the same numbers in every run.
- **The cases are the same in each run**: the seed is a hash of the test's name, the same on every system. `hype test --seed <n>` takes another and
  `--times <n>` that many times the cases each test states, by hand or at night. Refused: new ones each run, by which a test fails for whom did not
  cause it. Cost: a test that passes finds nothing new by itself. A run with `--seed` names the seed in the line of a failure, so one at night can be
  repeated. `--times` takes a number from 1 on. Refused: `--cases <n>`, one number in the place of those that were chosen.
- **A text inside another value shows in quotes, everywhere**: `${tags}` is `["a, b"]`, with escapes as in code, and `Some("a")` and a struct's fields
  too, as [Swift's lists](https://developer.apple.com/documentation/swift/array/description) have it. A `char` does as it is written in code. A text
  alone stays as it is, in `${name}`. So a failure's values are read for sure, each of them shown as a field is. It changes what `${}` prints today,
  so it is done before the first release. Refused: quotes in a failure alone, two spellings of a value; none, by which `[a, b]` is one text or two.
  Cost: a program that printed a list of texts for people has to join them.

## Mine, to be refused

- **`Made` is a trait of `std.random`**, `fn made(heap: Heap) -> Self uses Random`, with a default by reflection, so `@derive(Made)` is enough for a
  struct or an enum whose parts have it. Numbers, `bool`, `char`, `String`, `Vec`, `Deque`, `Box`, `Option`, `Result`, `()` and arrays have it. A
  tuple has no traits, and a `Map`, a `Set` and an `OrderedMap` no `Show`, so none of them is a parameter.
- **A value that must hold to a rule is a type that is made to**: `struct Sorted { list: Vec[i64] }` with an `impl Made` that sorts. Refused: a
  filter, as `assume`, which throws cases away until few are left and is one more thing to know. A test that has nothing to hold a value to returns.
- **What a test draws from `Random` itself is the case's too**, so what is picked by hand is made smaller with the rest: a place in the list that was
  made. It is printed by the test itself.
- **Made smaller by the numbers that were drawn, not by the type**: a run of them is left out, or one is lowered, and the value is made again, until
  nothing smaller fails. So it is always one that `made` can give, and a type states nothing for it. As Hypothesis. Refused: a `shrink` for each type,
  as QuickCheck's, which gives values that break the type's own rule.
- **`Random.below` passes over the last words, not the first**, so a word 0 gives 0. Today it asks again for each `end` that is no power of two, and
  zeros never end. A `SeededRandom` then gives other numbers about once in 2^64 / `end` draws, so it is changed before the first release.
- **`made` gives the simplest value for zeros**, which is what "smaller" rests on: a first variant that holds none of its own type, an empty list. It
  is a rule of the trait's documentation. A case has 4,096 numbers by chance and zeros after them, so a value that holds its own type ends. One that
  draws more than 65,536 fails and says so.
- **A small number is as likely as a large one**: first how many bits, then the bits. Refused: all alike, by which half of all `i64` are past 2^62 and
  none is ever 3. A float is now and then 0, below 0, infinite or `NaN`. One in ten is an end of its type or 0, as in
  [QuickCheck](https://github.com/BurntSushi/quickcheck/blob/master/src/arbitrary.rs) for Rust. Before each value of a list a number says whether one
  more comes, 7 times in 8, and a zero says no, so a run left out is a value left out. A zero `char` is `a`.
- **`hype test` makes it smaller, not the test.** The cases run in one process. Which one failed is found by halving them, and each smaller try is a
  process of its own, so a crash or a full stack is made smaller too. A try reads its numbers from its standard input before the test starts, which
  then finds it empty as ever: `Command` gets an `input: &[u8]`. The values are printed before the test starts, as it may move them. Given its name
  alone, the executable runs all its cases, so a debugger is given the same. Refused: a third output that tells the case, a new kind of file for a
  child on each system.
- **Two failures are the same where the process ends alike**: by one status or signal, and for a panic at the place it prints. One that does not come
  again from its numbers, as threads may cause, is printed as found, with "it does not fail each time". A try that still runs when the time is up is
  killed, and is no failure.
- **Tries count toward `--jobs`, and a test that uses an effect beside `Random` has one at a time**, as two would share a file or a port. Of several
  at once the first in order is taken, not the first to end, so a search that ends by itself gives one value on every machine.
- **It stops after 10 seconds of tries in a run, shared by the tests that failed**, and says so. Refused: 10 s for each, five minutes where one broken
  function fails 30 tests; a number of tries, by which a slow test takes far longer. Cost: with many failures each is less small. The trial took 0.6
  to 37 s, one at a time and from 4,000 numbers, most of them never read.
- **Nothing is kept in a file.** The seed is the same, so a run repeats the failure, and what is worth keeping is written as a test with the value in
  it. Refused: a folder of failures to commit, as Proptest's and Go's.
- **A test of the system's own numbers calls `runtime_random`**, by which the system's `Random` gives them. `std` has one such test, and no other
  package needs it.
- **A type with no `Made` or no `Show` is an error at the parameter.** `Heap` is the heap, as in every test.

Not in it: a value picked for the code it reaches, as a fuzzer does, which needs the code to count its branches. The numbers drawn are what one would
change, so it fits later with no test written again.

## How

- **`sema`** takes `@cases` with a `comptime` number from 1 on, lets a test's `fn` take parameters that are `Made` and `Show`, and makes one closure,
  which makes the values, prints them and calls the test. `DESIGN.md` says today that a test takes what `main` may.
- **`core`**'s `Writer` has a way to show a value inside another, by which a text and a `char` write their quotes. Lists, `Option` and the default
  `Show` of a struct and an enum go by it. One who writes a `Show` picks. `library/AGENTS.md` refuses the quotes today, and is changed.
- **`std`** has `Made`, a `Random` that gives handed numbers and then zeros, and the loop over the cases, which runs an `async` one by `runtime_run`.
  They are `@lang` items of `std.random`, found by their marker whatever `std` is called. Without them such a test is an error, as any test is without
  `is_test`.
- **`driver`** has the seed, the options and the search.

The one in Rust leaves out a file with a `test` that takes a value or has `@cases`, told from its tokens as `async` is. So such a test of `core`
stands in a file of its own.

## Batches

1. `Random.below` and the quotes, before the first release. Then `Made` in `std`, with its implementations, and the exact values of a seed.
2. The parameters and `@cases` in `sema`, and a failure printed as it was found.
3. The search in `driver`, held to the five wrong rules of the research, each with the value it ends at. `--seed` and `--times`.
4. `DESIGN.md` takes the rules over.
