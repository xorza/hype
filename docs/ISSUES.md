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
- **`editors/tree-sitter-hype/src/` is of an older `grammar.js`**, in which an `impl` has no `uses`, so an editor marks `impl Log for FileLog uses Fs` as an error.
- **`run.input` of the C tests reads the input that `ctest` was started with**, so where that is open and nothing is written to it, the case waits its 30 seconds and fails.
- **The compiler takes the error type of a closure from its first `?`**, also where the place of the call states another: in a function that gives
  `Result[(), B]`, `run(|| { a()?` and then `b() })` with `fn run[E](f: fn() -> Result[(), E]) -> Result[(), E]` is "expected `Result[(), B]`, found `Result[(), A]`". The bootstrap
  takes it. `DESIGN.md` says of the type of the first exit that it is refused.
- **Two impls overlap where no type fits both**: beside `impl[T: Told] Told for &T`, an `impl Told for &Str` is "some type fits both", though a `T` that is not marked `@unsized` is
  never a `Str`.
- **The bootstrap lays out a tuple too small that holds the struct it stands in**: with `struct Shape { n: i32, all: Vec[(name: &Str, shape: Shape)] }` the interpreter stops at
  `shapes.all[0].shape.n` with "a byte that was never written is read". With a named struct in the tuple's place it does not.
- **The dumps of the two compilers name the marker of a method differently**: that of `impl Own { @Arg(help: 1) fn of() { } }` is `main.Own.Arg` in the compiler's
  `--dump mir` and `main.Arg` in the bootstrap's.
- **On Windows in CI the program of `tests/window/desktop.py` does not end** where its window is closed before a dialog for files: `CloseAsked` is told, and 10 seconds later it still
  runs. Seen in the first run that came so far. `FileChooser.cancel` drops what `IFileDialog::Close` answers.
- **On a Mac in CI `tests/window/mac_desktop.py` loses a press of F2** in some runs, two of the last six that ended or failed there: the key is sent and `events` says nothing of it. The log does not say in
  which part. The first F2 of `play_dialogs` comes right after a sheet has gone.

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
