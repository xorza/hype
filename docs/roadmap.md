# Roadmap

What is not built, in the order it is recommended to be taken in. The first release comes before all of it and has a [list of its
own](release-roadmap.md). What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## In order

What a program of today misses comes first, the small before the large, then what the large items are tested and measured with, then those, and last
what an editor and a debugger lack.

1. **[Paths of 260 characters or more on Windows](proposal-long-paths.md)**, which fail there and nowhere else.
2. **[An executable at a random address, on Linux](proposal-random-address.md)**, a static one too. Before musl, so that its loader is
   tried once, with the start code that stays.
3. **[Upper and lower case of all of Unicode](proposal-letter-case.md).**
4. **[The rest of C](proposal-c-interop.md)**: musl, a library's data, a function that C calls back, and a struct by value. After the [hidden
   tags](proposal-layouts.md).
5. **[A request to stop, as Ctrl-C, and a connection whose other end is gone](proposal-stop-requests-and-keep-alive.md)**, in `std`. On Windows it is
   a function that C calls back.
6. **[Tests by properties](proposal-property-tests.md)**: a rule held to many made values, and a failing one made smaller. `Simd`, `f16` and each
   reader of a message from the network are held by such rules.
7. **[Tasks in an order made by chance](proposal-simulated-tasks.md)**, which a test repeats exactly, with a clock and a network that are not real.
   After tests by properties, and before TLS and HTTP/2, whose tasks share a connection.
8. **[`hype bench`](proposal-bench.md)**, benches written as tests are and compared with an older build. The next ones are measured by it.
9. **[`Simd[T, N]`](proposal-simd.md)**, several numbers in one value on every target.
10. **[`f16`](proposal-f16.md)**, a float of 16 bits. Its vectors take `Simd`.
11. **[`hype.crypto` and `hype.tls`](proposal-crypto-and-tls.md)**, cryptography translated from Go and BearSSL and TLS from rustls, in a repository
    of their own. AES takes `Simd`.
12. **[`hype.http`](proposal-http.md)**, a client and a server of HTTP/1.1 and 2. After TLS.
13. **[The language server offers to write what is missing, and refactorings](proposal-language-server-actions.md)**, and finds a name in the
    whole workspace.
14. **[Parameters, locals and their types in the debug info](proposal-debug-info.md)**. The file of its own that they go to comes [before the first
    release](release-roadmap.md#before-it).

## Not planned

- **A target past the four there are.** Refused: WebAssembly, where a raw pointer and `syscall` mean nothing. A 32-bit one would bring the target to
  `layout`, which takes none today.
