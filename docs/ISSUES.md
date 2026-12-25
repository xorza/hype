# Open issues

- **A function with no `uses` reaches the system through a reference it is given.** Under `with Fs = Fake()`, with a fake of its own,
  `file.read_text(heap)` of a `&File` reads the real file, and `fs.remove(path)` of a `&dyn Fs` takes one away, as each asks the `Fs` that made it.
  `DESIGN.md` says that a handle hides nothing from a signature.
- **The self-hosting tests take longer than the 30 seconds a suite may.** `cargo gate-self` takes
  [33.8 seconds on 32 logical processors](research/2026-12-25-self-hosting-by-test.md#with-a-kept-compiler-and-batches), and more where no
  compiler of an earlier run is kept, as in CI. `a_program_gives_what_its_case_says`, `no_text_of_a_file_ends_the_server` and
  `a_changed_package_is_checked_as_the_one_in_rust_checks_it` are most of its work.
- **Under QEMU's user mode no file opens for reading.** `std` tells a file from a folder on Linux by a `getdents64` with room for 0 bytes, to which
  `qemu-aarch64` answers `ENOMEM` for a file too, where the kernel answers `ENOTDIR`. So each file is `IsAFolder`: `tests/run/files.hype` prints
  nothing, and the compiler built for `aarch64-linux` says `package.hype: error: is a folder`.
- **A function of a trait is not found through a type whose defaulted parameter is left out.** With `trait Made { fn made(heap: Heap) -> Self }`
  implemented for `Vec[T]`, `Vec[u8].made(heap)` is "`Vec` has no method `made`", where `Vec[u8, Heap].made(heap)` and `let list: Vec[u8] =
  Made.made(heap)` are taken. `DESIGN.md` says that an argument left out in an expression is inferred.
- **A `return` of a loop's variant is refused where the enum is a `Result`.** In a trait's default body, `return v(comptime for f in v.fields { … })`
  within `comptime for v in Self.variants` is "an error is returned by `fail`, as `fail e` in place of `Err(e)`" in the impl for `Result[T, E]`.
- **On Windows all the connections a program makes share the ports the system gives by itself.** The socket is bound to a port of its own before
  it is connected, so after some 16000 connections in two minutes, to however many addresses, `Net.connect_to` is "the address is in use".
- **A `fn` type with effects is named without its parentheses among a type's arguments.** An error and a hover write `Handle[fn() uses dyn Out,
  dyn Show]` of a `Handle[(fn() uses dyn Out), dyn Show]`, which as it is written has `dyn Show` for one more effect of the `fn`.
