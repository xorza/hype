# Tests and text: what other languages do (2026-12-22)

Facts the proposals for [`hype test`](../proposal-hype-test.md) and for
[text and numbers](../proposal-text-and-numbers.md) rest on. Each names its source; nothing here is a
decision.

## Running tests

- **A start of a small Hype program takes about 0.1 ms on a high-end x86-64 Linux laptop and 3 ms on an x86-64
  Windows machine.** Measured: the mean of 500 and of 200 starts one after another, each waited for, the
  same program built for both. macOS is not measured.
- **nextest runs each test in a process of its own**: a crash takes no other test down, each is timed and killed
  by the system's own means, and there is no protocol. It says that starting a process is slow on Windows
  and can be on macOS ([why](https://nexte.st/docs/design/why-process-per-test/)).
- **Rust's own runner has one process for all**, hides what a passing test prints, runs as many at once as
  the machine has processors, picks by any part of a test's path, and starts in the package's folder
  ([rustc](https://doc.rust-lang.org/rustc/tests/index.html),
  [cargo](https://doc.rust-lang.org/cargo/commands/cargo-test.html)).
- **Go runs a test in the folder of its package**, prints a passing test's log only under `-v`, and stops the
  whole run after ten minutes ([go](https://pkg.go.dev/cmd/go#hdr-Testing_flags)).
- **Zig's runner is told over its input which test to run and answers over its output**, where the build
  drives it ([source](https://github.com/ziglang/zig/blob/master/lib/compiler/test_runner.zig)).

## Text

- **Rust splits `""` by `,` into one empty text**, and by an empty text at every character and at both ends;
  its `trim` takes Unicode's white space and `trim_ascii` ASCII's; a place inside a character is a panic
  in `split_at` ([`str`](https://doc.rust-lang.org/std/primitive.str.html)).
- **Go's `Split` by an empty text gives the characters; `Cut` gives what stands before and after the first**
  ([`strings`](https://pkg.go.dev/strings)). Zig's `splitSequence` takes no empty text
  ([`mem`](https://github.com/ziglang/zig/blob/master/lib/std/mem.zig)).
- **Rust's search for a text is Crochemore and Perrin's Two-Way**, with a scan for a single byte apart
  ([`pattern.rs`](https://github.com/rust-lang/rust/blob/master/library/core/src/str/pattern.rs)).

## Numbers

- **Rust reads an integer as a sign, `+` too, and digits alone**: no `_` and no white space. The errors are an
  empty text, a wrong digit, too large and too small
  ([`IntErrorKind`](https://doc.rust-lang.org/std/num/enum.IntErrorKind.html)).
- **It reads a float as the nearest there is**, with `inf`, `infinity` and `nan` in any case, `5.` and `.5`
  ([`f64`](https://doc.rust-lang.org/std/primitive.f64.html#impl-FromStr-for-f64)).
- **The fast way reads one by a table of powers of five, over 600 entries of 128 bits**, about 10 KB, and
  needs a second way for the few it cannot decide
  ([Lemire](https://arxiv.org/abs/2101.11408), [Tao](https://nigeltao.github.io/blog/2020/eisel-lemire.html)).
- **That second way in Go keeps 800 digits**
  ([Tao](https://nigeltao.github.io/blog/2020/parse-number-f64-simple.html)).

## What the compiler takes today

Tried with the compiler of this date:

- A trait implemented for `char` and `&Str`, taken as `find[P: Pattern](p: P)`, works. A closure where a
  type parameter bound by a trait stands is "not checked yet".
- A trait with an associated `Error` and a function that gives `Result[Self, Self.Error]` works in generic code.
- `&text[a..b]` of a `Str` is "not checked yet", and the library cannot give it: `Index.Output` takes no type
  without a size, and an impl for `Str` stands in the trait's module alone.
- `T.checked_from` does not exist for a type parameter, so no generic code of the library makes a number of
  every width.
