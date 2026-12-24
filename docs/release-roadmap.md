# To the first release

What the first release of Hype waits for, the release itself, and what who takes it needs, in the order it is recommended to be taken in. What comes
after is in the [roadmap](roadmap.md), whose rules hold here too: an item leaves when it lands.

## Before it

Each stops a program or a command that is taken today, or changes what unsafe code may rely on, so after a release it would break someone.

1. **A `with` answers only for what is made under it**, so a function that uses its caller's file says so, by its [proposal](proposal-handles.md).
   First, as it mends what a signature hides, and some functions gain a `uses`, which the next item lists.
2. **What a dependency may use**, `Fs` or `Net`, stated in the manifest beside `allow_unsafe`, by its [proposal](proposal-dependency-effects.md). It
   stops a program from compiling until its list is written.
3. **The least processor on aarch64 computes on `f16`**, the check at a program's start alone, of the proposal for [`f16`](proposal-f16.md). The type
   can come later. A program built after it does not start on three chips for servers, where one built before it did.
4. **Debug info in a file beside the executable**, the first batch of its [proposal](proposal-debug-info.md). `--strip` goes with it, an option that a
   release would otherwise ship and then take away, and the executables to download are half as large.

## The release

5. **A rule for a version before `1.0.0` that breaks**.
6. **Executables of `hype` to download**, which CI builds on each system.
7. **A command that makes a new package**, whose manifest a person writes by hand now, the line that allows `std` its `unsafe` code among it.
8. **Documentation made from a package**, in Markdown, of what it exports. Whoever takes the library from elsewhere reads its source until then.
9. **A guide for who starts**: how to install it, a first program, and what is unlike other languages, as effects, a `defer` and a value that must be
   closed. There are `DESIGN.md`, which gives reasons, and two examples.
10. **The tag `v0.1.0`**, by which a program elsewhere takes the library.

## Right after it

11. **VS Code starts `hype lsp`**, as Zed does, by the `hype` that a release has.
