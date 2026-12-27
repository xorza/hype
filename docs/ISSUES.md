# Open issues

- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [73 to 84 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_in_another_form_does_what_it_did`, `no_text_of_a_file_ends_the_server`,
  `a_program_gives_what_its_case_says` and `a_changed_package_is_checked_as_the_bootstrap_checks_it` are most of its work. Of the check of a
  program that uses `std`, three quarters are the bodies of `std`, which are checked anew each time, whether the program reaches them or not.

- **Of some wrong programs the two compilers tell other errors, or word one differently.** Both refuse the same ones of 56,385 random
  changes of the cases. Of 94 of them they tell a different list, and of 12 the first error differs. Seen: where a result borrows from a
  parameter whose type has a wrong field, the bootstrap tells of the loan and `hype` does not; of `Crate(T: x)`, where `T` is a parameter of
  `Crate` and no field, the bootstrap also tells that nothing states `T`; where a field that is missing and one that is private stand at one
  position, the order differs.

## Decide

- **May `update` of a `SlotMap` take a closure that adds an item with an id or a reference from outside, where the items hold references?** With `struct Item { name: &Str }` and `items.update(orc, |item, others| ...)`, a closure that puts such a value or
  an `Id[Item]` of its own in `others` is refused: "a reference from `orc` is stored in what `others` reaches, which no `fn` type can show". `Id[T]` names its `T` and holds none, and a type parameter
  that no field uses is exact, by [`DESIGN.md`](DESIGN.md). Items that own their texts, a `String`, are not touched.
  - It stays, and the error says to hold a `String`. Cost: items with references are changed without `update`.
  - **A marker on such a parameter says that the type holds no `T`, so any lifetime fits (my pick), once a program meets the error.** Any package can use it for its own ids. Cost: a marker more, in both compilers. Not tried.
