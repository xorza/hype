# Open issues

- **A function with no `uses` reaches the system through a reference it is given.** Under `with Fs = Fake()`, with a fake of its own,
  `file.read_text(heap)` of a `&File` reads the real file, and `fs.remove(path)` of a `&dyn Fs` takes one away, as each asks the `Fs` that made it.
  `DESIGN.md` says that a handle hides nothing from a signature.
- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [73 to 84 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_in_another_form_does_what_it_did`, `no_text_of_a_file_ends_the_server`,
  `a_program_gives_what_its_case_says` and `a_changed_package_is_checked_as_the_one_in_rust_checks_it` are most of its work. Of the check of a
  program that uses `std`, three quarters are the bodies of `std`, which are checked anew each time, whether the program reaches them or not.
- **The server of an editor hashes the whole text of `core` at each read of a program**, to find the folder where its files are: 5% of what it
  does in `no_text_of_a_file_ends_the_server`.
