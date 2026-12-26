# Open issues

- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [73 to 84 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_in_another_form_does_what_it_did`, `no_text_of_a_file_ends_the_server`,
  `a_program_gives_what_its_case_says` and `a_changed_package_is_checked_as_the_bootstrap_checks_it` are most of its work. Of the check of a
  program that uses `std`, three quarters are the bodies of `std`, which are checked anew each time, whether the program reaches them or not.
- **The job `crypto` of CI fails when a server it fetches from is down.** `tests/crypto/vectors.py` downloads Wycheproof's vectors anew in each run, and an answer of
  503 to each of its tries fails the job, as it did on 2026-12-26 with nothing wrong in the code.

## Decide

- **Does CI run Mesa's software driver on Windows?** `tests/window/desktop.py` and `tests/gpu` ran on one machine with Windows and an AMD GPU, and nothing runs them again when the code
  changes. The machines of CI for Windows have no GPU, and no `vulkan-1.dll` either.
  - Mesa's `lavapipe` from [`mesa-dist-win`](https://github.com/pal1000/mesa-dist-win/releases), builds by one person and not by Mesa, with Khronos' loader from
    [LunarG](https://vulkan.lunarg.com/doc/sdk/latest/windows/runtime_installer.html), each held to a hash. It takes some 70 MB a run and trust in who builds it, and covers all: the GPU's results,
    the triangle and the events. **My pick**, as the machine it runs on is thrown away after.
  - `events` alone, which needs no GPU. It covers the window and none of Vulkan's half of Windows.
  - Neither, and each change to `library/window/src/win32` is tried by hand.
