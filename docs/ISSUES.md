# Open issues

- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [73 to 84 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_in_another_form_does_what_it_did`, `no_text_of_a_file_ends_the_server`,
  `a_program_gives_what_its_case_says` and `a_changed_package_is_checked_as_the_bootstrap_checks_it` are most of its work. Of the check of a
  program that uses `std`, three quarters are the bodies of `std`, which are checked anew each time, whether the program reaches them or not.
- **On Windows a window that is resized shows its last picture in the new size for a moment**, unstretched. Read off the screen of a remote session with AMD's
  driver, the right picture was there 30 to 95 ms after the size, at 32 pictures a second. A screen of the machine's own was not looked at.
- **Text on Windows was never typed by a method of input.** `hype.window` composes it by `imm32`. The machine it was tried on has Microsoft's methods for
  Japanese, Korean and Chinese turned off, a program cannot take one that is off, and to turn one on changes the settings of the account.
- **On a Mac nobody has looked at the pace of a window, or at what is seen as it is resized.** The Mac it was tried on had its screen locked, and those of CI have no
  Metal 4, so nothing is drawn there. On a lit screen the test's own loop stands in for the system's as an edge is held.
