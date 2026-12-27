# Open issues

- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [73 to 84 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_in_another_form_does_what_it_did`, `no_text_of_a_file_ends_the_server`,
  `a_program_gives_what_its_case_says` and `a_changed_package_is_checked_as_the_bootstrap_checks_it` are most of its work. Of the check of a
  program that uses `std`, three quarters are the bodies of `std`, which are checked anew each time, whether the program reaches them or not.

- **A function's name is refused where a closure that calls it is taken.** Of `struct Item { name: &Str }` and `fn name_of(item: &Item) -> &Str { item.name }`, `items.first().map(name_of)` is refused, as "what a
  `fn` gives for a type parameter holds none of its own arguments", and `items.first().map(|item| name_of(item))` is not.

- **Of some wrong programs the two compilers tell other errors, or word one differently.** Of 13,100 random changes of the cases that both take, they tell a different list of 106, and refuse the same ones. Seen: where a type inside an
  `Option` is given up on, one tells what stands in its place and the other does not; an associated value named after what has none, in a header or a length, as `Array[4, true.WIDE]`; an effect
  held by a closure whose parameter nothing states; a value of an `unsafe fn` given for a number.
