# Open issues

- **A function with no `uses` reaches the system through a reference it is given.** Under `with Fs = Fake()`, with a fake of its own,
  `file.read_text(heap)` of a `&File` reads the real file, and `fs.remove(path)` of a `&dyn Fs` takes one away, as each asks the `Fs` that made it.
  `DESIGN.md` says that a handle hides nothing from a signature.
- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [33.8 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#with-a-kept-compiler-and-batches), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_gives_what_its_case_says`, `no_text_of_a_file_ends_the_server` and
  `a_changed_package_is_checked_as_the_one_in_rust_checks_it` are most of its work.
