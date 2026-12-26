# Open issues

- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [73 to 84 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_in_another_form_does_what_it_did`, `no_text_of_a_file_ends_the_server`,
  `a_program_gives_what_its_case_says` and `a_changed_package_is_checked_as_the_bootstrap_checks_it` are most of its work. Of the check of a
  program that uses `std`, three quarters are the bodies of `std`, which are checked anew each time, whether the program reaches them or not.
- **On Windows a window that is resized shows its last picture in the new size for a moment**, unstretched. Read off the screen of a remote session with AMD's
  driver, the right picture was there 30 to 95 ms after the size, at 32 pictures a second. A screen of the machine's own was not looked at.
- **Text on Windows was never typed by a method of input.** `hype.window` composes it by `imm32`, and the machine it was tried on has no such method.
- **On a Mac nobody has looked at the pace of a window, or at what is seen as it is resized.** The Mac it was tried on had its screen locked, and those of CI have no
  Metal 4, so nothing is drawn there. On a lit screen the test's own loop stands in for the system's as an edge is held.

## Decide

- **Does CI run Mesa's software driver on Windows?** `tests/window/desktop.py` and `tests/gpu` ran on one machine with Windows and an AMD GPU. CI runs the first without
  the triangle, and the second not at all. The machines of CI for Windows have no GPU, and no `vulkan-1.dll` either.
  - Mesa's `lavapipe` from [`mesa-dist-win`](https://github.com/pal1000/mesa-dist-win/releases), builds by one person and not by Mesa, with Khronos' loader from
    [LunarG](https://vulkan.lunarg.com/doc/sdk/latest/windows/runtime_installer.html), each held to a hash. It takes some 70 MB a run and trust in who builds it, and covers all: the GPU's results,
    the triangle and the events. **My pick**, as the machine it runs on is thrown away after.
  - `events` alone, as now. It covers the window and none of Vulkan's half of Windows, of which a change is tried by hand.
- **Does CI try gamepads on Windows?** `library/window/src/win32/pad_devices.hype` was compiled and never run: it needs GameInput 4, which is no part of Windows, and no machine that the tests ran on is known to have it.
  - CI takes `GameInputRedist.dll` from Microsoft's [package](https://www.nuget.org/packages/Microsoft.GameInput), held to a hash, and a test makes a gamepad by `IGameInputAutomation`, which version 4.1 has for this. It takes 6 MB a run and Microsoft's terms for
    whoever runs it. **My pick**, as nothing else holds the declarations to the library.
  - By hand with a real gamepad, on a machine with GameInput 4 from Microsoft's installer. It costs nothing and holds one change, not the next.
- **What is the error of a closure whose call states its result in part, where no place states the rest?** With `fn run[E](f: fn() -> Result[(), E]) -> Result[(), E]`,
  `let r = run(|| { a()?` and then `Ok(()) })` takes `E` from `a()?`, in both compilers. `DESIGN.md` refuses the type of the first exit where the call states no type at all, and says nothing of a part.
  - An error, as where nothing is stated, so that the order of two lines never decides a type. It costs a written type on such a `let`. **My pick**, as it is the reason `DESIGN.md` gives.
  - The first exit, as now. A second `?` of another error is then told of by the type of the first.
