# Open issues

- **A function with no `uses` reaches the system through a reference it is given.** Under `with Fs = Fake()`, with a fake of its own,
  `file.read_text(heap)` of a `&File` reads the real file, and `fs.remove(path)` of a `&dyn Fs` takes one away, as each asks the `Fs` that made it.
  `DESIGN.md` says that a handle hides nothing from a signature.
- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes 51.8 seconds on 32 logical processors and
  [88.83 on 16](research/2026-12-24-self-hosting.md). [Four tests](research/2026-12-25-self-hosting-by-test.md) are most of its work:
  `a_changed_package_is_checked_as_the_one_in_rust_checks_it`, `a_program_gives_what_its_case_says`, `no_text_of_a_file_ends_the_server` and
  `programs_made_at_random_do_the_same`. Most of the others wait for the compiler in Hype to be built.
