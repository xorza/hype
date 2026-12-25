# Open issues

- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [73 to 84 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_in_another_form_does_what_it_did`, `no_text_of_a_file_ends_the_server`,
  `a_program_gives_what_its_case_says` and `a_changed_package_is_checked_as_the_bootstrap_checks_it` are most of its work. Of the check of a
  program that uses `std`, three quarters are the bodies of `std`, which are checked anew each time, whether the program reaches them or not.
- **A value read through a loan of the place it is written to is refused by both compilers.** With `mut x = 5_u64` and `let r = &x`, each of
  `x = *r`, `x = *r + 1`, `x = f(r)` and `x += *r` is an error that `x` is lent and the loan still used, though the loan's last use is the
  read, which is done before the write. So are `x = f(&x)` for an `x` that is a number, a tuple or an array of those, and `a[0] = r[1]` with
  `let r = &a`. The same with an `x` of a struct or an enum is taken, as that value is made in a local of its own first.
- **An error about a value that ends too early quotes the whole of its text**, however many lines it has. Of a `let cases = &[ … ]` of forty
  lines the compiler in Hype prints one line of some seven thousand characters, each line end in it as `\u{000A}`, and prints the error twice
  where a second error follows it.
- **`.move()` of a copyable value that a closure captures by reference is refused with a reason that is not its own.** With an `n: i32`
  and `|x| x + n.move()`, the error says that what is not copyable is not moved out of one, and `n` is copyable.
- **`tests/packages/own_core/build/x86_64-linux/app` is an executable that a build wrote**, and it is tracked by git.
