# Roadmap

What is not built, in the order it is recommended to be taken in. The first release comes before all of it and has a [list of its
own](release-roadmap.md). What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## In order

What a program of today misses comes first, the small before the large, then what the large items are tested and measured with, then those, and last
what an editor and a debugger lack.

1. **[A request to stop, as Ctrl-C, and a connection whose other end is gone](proposal-stop-requests-and-keep-alive.md)**, in `std`. On Windows it is
   a function that C calls back.
2. **[Tests by properties](proposal-property-tests.md)**: a rule held to many made values, and a failing one made smaller. `Simd`, `f16` and each
   reader of a message from the network are held by such rules.
3. **[Tasks in an order made by chance](proposal-simulated-tasks.md)**, which a test repeats exactly, with a clock and a network that are not real.
   After tests by properties, and before TLS and HTTP/2, whose tasks share a connection.
4. **[`hype bench`](proposal-bench.md)**, benches written as tests are and compared with an older build. The next ones are measured by it.
5. **[`Simd[T, N]`](proposal-simd.md)**, several numbers in one value on every target.
6. **[`f16`](proposal-f16.md)**, a float of 16 bits. Its vectors take `Simd`.
7. **[`hype.crypto` and `hype.tls`](proposal-crypto-and-tls.md)**, cryptography translated from Go and TLS from rustls, in a repository of their own.
    AES takes `Simd`.
8. **[`hype.http`](proposal-http.md)**, a client and a server of HTTP/1.1 and 2. After TLS.
9. **[The language server offers to write what is missing, and refactorings](proposal-language-server-actions.md)**, and finds a name in the whole
    workspace.
10. **[Parameters, locals and their types in the debug info](proposal-debug-info.md)**. The file of its own that they go to comes [before the first
    release](release-roadmap.md#before-it).

## Decisions

Taken as the items were built, where their proposals left them open.

- **The data that a program for Linux moves is read-only in its file**, and its start code makes it writable for that time. Refused: writable in the
  file, as the proposal had it, as musl gives [what is left of such pages](https://github.com/kraj/musl/blob/v1.2.5/ldso/dynlink.c#L614) to
  `malloc`, which then writes to what is read-only. Cost: a second system call at each start.
- **That data starts with a page of 4 KiB**, where the proposal had one of 64 KiB: in a small file such a page
  holds the headers, and Linux [tells the loader](https://github.com/torvalds/linux/blob/v6.12/fs/binfmt_elf.c#L1178) of the last segment that has
  them. On aarch64 the start code asks the kernel for the size of a page. Refused: padding of up to 64 KiB in a small program.
- **For musl, a library beside the executable is named by its file, and its folder is told apart**, in `DT_RUNPATH`, as musl
  [expands `$ORIGIN`](https://github.com/kraj/musl/blob/v1.2.5/ldso/dynlink.c#L899) there alone. Two of one file's name are an error at
  `hype build`. Refused: an error for every `$ORIGIN`, by which no program for musl has a library of its own.

## Not planned

- **A target past the four there are.** Refused: WebAssembly, where a raw pointer and `syscall` mean nothing. A 32-bit one would bring the target to
  `layout`, which takes none today.
- **A struct for C is taken apart in `ir`, and its parts are placed in `codegen`**, where the proposal had both in `codegen`: the parts are values of
  the form, which are made before a register is chosen. Refused: a struct as one value of the form until then, a kind of value for one use.
