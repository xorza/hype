# Roadmap

What is not built, in the order it is recommended to be taken in. The first release comes before all of it and has a [list of its
own](release-roadmap.md). What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## In order

1. **What a dependency may use**, `Fs` or `Net`, stated in the manifest beside `allow_unsafe`, by its [proposal](proposal-dependency-effects.md). It
   stops a program from compiling until its list is written, so the sooner it lands the fewer programs that is.
2. **`hype.crypto` and `hype.tls`**, by their [proposal](proposal-crypto-and-tls.md), in one repository of their own, which has to be made first. After the
   item above, so a program that takes them has its list from the start and does not stop compiling later. What they need of the language and of `std`
   is there.
3. **`hype.http`**, by its [proposal](proposal-http.md), in another repository. After TLS, which its third batch puts under the client and the server.
4. **The compiler keeps what it made of a package, and takes it again where nothing it was made of has changed.** Every body of every dependency is
   checked, as now, and each once: of the 171 ms that a check of a small program with `std` takes, some 120 are the bodies of `std` that it does
   not reach, [anew each time](research/2026-12-25-self-hosting-by-test.md#after-the-refactorings). As much is kept as can be. Go keeps the output of
   each step by a [hash of all that goes into it](https://pkg.go.dev/cmd/go/internal/cache), and rustc the
   [results of its queries](https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html) and what each was made of.
   Refused: the bodies of a dependency checked as they are reached, as those of `core` are, by which an error in a function that no program calls yet
   is [found by the first that does](https://ziggit.dev/t/lazy-compilation-causing-no-compile-errors-within-unused-functions-is-a-headache/11821).
   Until then each check reads and checks everything. Its proposal answers:
   - what is kept: that a package was found right, its trees, its checked bodies, its machine code;
   - by what it is known: the texts, the compiler, the target and the options, and what of a dependency a package is made of;
   - how much room it may take and what leaves first, as nothing leaves the cache of fetched packages today;
   - what an editor keeps in memory in place of it;
   - how the tests show that a program built from what was kept is the one built from nothing.
