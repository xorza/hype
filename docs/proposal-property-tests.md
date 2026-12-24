# Tests by properties

A test that takes a value holds its rule to many made ones, and a value that breaks it is made smaller before it is printed. How others do it, and a
trial in Hype as it is, are [here](research/2026-12-25-addresses-tests-editor-debug.md#tests-by-properties).

```
@derive(Eq, Made, Show)
struct Order { id: u32, tags: Vec[String], price: i64 }

test "an order that is written reads back" fn(heap: Heap, order: Order) {
    let text = String.from(heap, write(&order))
    assert(read(heap, text.as_str()) == Ok(order))
}
```

```
orders: an order that is written reads back ... failed at case 4 of 100
    order: Order(id: 0, tags: ["], price: -1)
    main.hype:9:5: panic: assertion failed
```

## Decided one by one

- **The values are parameters of the test.** One that takes any beside its `heap: Heap` runs for many cases, and a failure prints each by its name.
  Nothing else is learned. As Go's `f.Fuzz(func(t, x))`. Refused: a function of `std` over a closure, which could make nothing smaller, as a panic
  ends the process.
- **The cases are the same in each run**: the seed is a hash of the test's name, the same on every system. `hype test --seed <n>` takes another and
  `--cases <n>` more than 100, by hand or at night. Refused: new ones each run, by which a test fails for whom did not cause it. Cost: a test that
  passes finds nothing new by itself.

## Mine, to be refused

- **`Made` is a trait of `std.random`**, `fn made(heap: Heap) -> Self uses Random`, with a default by reflection, so `@derive(Made)` is enough for a
  struct or an enum whose parts have it. Numbers, `bool`, `char`, `String`, `Vec`, `Box`, `Option`, arrays and tuples have it.
- **A value that must hold to a rule is a type that is made to**: `struct Sorted { list: Vec[i64] }` with an `impl Made` that sorts. Refused: a
  filter, as `assume`, which throws cases away until few are left and is one more thing to know. A test that has nothing to hold a value to returns.
- **`Random` in such a test is the case's**, so what is picked by hand is made smaller with the rest: a place in the list that was made. It is printed
  by the test itself.
- **Made smaller by the numbers that were drawn, not by the type**: a run of them is left out, or one is lowered, and the value is made again, until
  nothing smaller fails. So it is always one that `made` can give, and a type states nothing for it. As Hypothesis. Refused: a `shrink` for each type,
  as QuickCheck's, which gives values that break the type's own rule.
- **`made` gives the simplest value for zeros**, which is what "smaller" rests on: a first variant that holds none of its own type, an empty list. It
  is a rule of the trait's documentation. A case that draws more than 65,536 numbers fails and says so, so what breaks the rule ends too.
- **A small number is as likely as a large one**: first how many bits, then the bits. Refused: all alike, by which half of all `i64` are past 2^62 and
  none is ever 3. A float is now and then 0, below 0, infinite or `NaN`.
- **`hype test` makes it smaller, not the test**: each case runs in the test's process, which tells by a pipe which case begins, and each smaller try
  is a process of its own, handed its numbers by the pipe. So a crash or a full stack is made smaller too. The same failure is one at the same place.
- **It stops after 10 seconds of tries**, on all processors, and says so. The trial took 0.6 to 37 s, one at a time and from 4,000 numbers, most of
  them never read.
- **Nothing is kept in a file.** The seed is the same, so a run repeats the failure, and what is worth keeping is written as a test with the value in
  it. Refused: a folder of failures to commit, as Proptest's and Go's.
- **A type with no `Made` or no `Show` is an error at the parameter.** `Heap` is the heap, as in every test.

Not in it: a value picked for the code it reaches, as a fuzzer does, which needs the code to count its branches. The numbers drawn are what one would
change, so it fits later with no test written again.

## How

- **`sema`** lets a test's `fn` take parameters that are `Made` and `Show`, and makes the function that runs the cases. `DESIGN.md` says today that a
  test takes what `main` may.
- **`std`** has `Made`, and a `Random` that gives handed numbers and then zeros. `test.hype` reads which case to run.
- **`driver`** has the seed, the options and the search.

The compiler in Rust has none of it, as long as no test of `core`, `std` or the compiler takes a value.

## Batches

1. `Made` in `std`, with its implementations, and the exact values of a seed.
2. The parameters in `sema`, 100 cases, and a failure printed as it was found.
3. The search in `driver`, held to the five wrong rules of the research, each with the value it ends at. `--seed` and `--cases`.
4. `DESIGN.md` takes the rules over.
