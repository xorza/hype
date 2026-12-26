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
- **A file whose name is not UTF-8 is told of at its folder, in the words for a text**: `src: error: not UTF-8` of `hype check`, where the bootstrap says `src/a\u{FFFD}.hype: error: the name is not UTF-8`.
  The bootstrap passes over one that is no `.hype`, and `hype` does not.

## Decide

- **Is a raw pointer to a copy that ends with its statement an error?** `&NAME` of a `comptime` value whose type is not `Copy` is of a copy, as `DESIGN.md` has it, so
  `descriptor: &NAME` of a `*T` field points into a stack that is gone, with no word of the compiler. It ended a program on a Mac twice in CI, as AppKit read the
  copy a second later, and one `@derive(Copy)` was the fix. A search of the MIR of the library finds no other.
  - As it is: `unsafe` code sees to it. Rust is so, but has the pointer to a constant without a destructor [last](https://doc.rust-lang.org/reference/destructors.html#constant-promotion).
  - **An error where a `*T` made of a `&` to a value with no name is kept past its statement (my pick)**, as rustc [warns](https://doc.rust-lang.org/rustc/lints/listing/warn-by-default.html#dangling-pointers-from-temporaries)
    of what some methods give. Cost: a rule in both compilers; a call that is given such a pointer and lets go of it before it returns stays valid.
  - `&NAME` lasts wherever the type has no destructor and no `Atomic` in it, as in Rust. Cost: whether it lasts changes with a field that is added deep in a type, for which the rule of `Copy` was taken.
