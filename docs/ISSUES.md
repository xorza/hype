# Open issues

- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [73 to 84 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_in_another_form_does_what_it_did`, `no_text_of_a_file_ends_the_server`,
  `a_program_gives_what_its_case_says` and `a_changed_package_is_checked_as_the_bootstrap_checks_it` are most of its work. Of the check of a
  program that uses `std`, three quarters are the bodies of `std`, which are checked anew each time, whether the program reaches them or not.
- **On Windows a window that is resized shows its last picture in the new size for a moment**, unstretched. Read off a remote session with AMD's driver at 32 pictures a second, the right
  picture was there 36 ms after the size, the median of 32, where one that Windows itself paints was there after 65. A screen of the machine's own was not looked at.
- **A program with a window ended with signal 11 in CI on a Mac, after its pace was measured**, in `mac_desktop.py` ([run](https://github.com/xorza/hype/actions/runs/51990816007)). A `BrokenPipeError` of an earlier run of the same job may be the same. 32 rounds on a Mac did not show it again. The hand
  of the test now prints the signal, the address and the stack.
- **`events` ended once in CI on a Mac as the test chose a file to save**, in `play_dialogs` of `mac_desktop.py` and with no word of its own
  ([run](https://github.com/xorza/hype/actions/runs/51980919608)). The same commit passed beside it, and 65 rounds of the dialogs on a Mac, six at a time, did not show it again.
- **A manifest's texts are taken with their escapes unread.** `name = "mona.\u{6d}"` is an error that shows the rule for names, and `dependencies = (std: (path: "..\u{2f}none"))` looks for a folder called `..\u{2f}none`. `Reader.string` of
  `compiler/hype/manifest/src/entries.hype` gives what stands between the quotes. Read off `hype check`; the bootstrap was not tried.
- **Two packages that each add a method of one name to a built-in type do not build together.** A block `@lang impl bool { export fn twice(self: Self) -> i32 { 1 } }` is taken in any package, and its method is seen in every
  package with no `use`. Where a second package has the same, a program with both among its dependencies is refused with "`twice` is already declared", at a place in a dependency. [`DESIGN.md`](DESIGN.md) says that a built-in type takes a method
  through a trait alone. Read off `hype check`; the bootstrap was not tried.
