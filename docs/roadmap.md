# Roadmap

What is not built, in the order it is recommended to be taken in. The first release comes before all of it and has a [list of its
own](release-roadmap.md). What is decided of an item is in [`DESIGN.md`](DESIGN.md), in its proposal or here; the facts and sources are in
[`research/`](research/2026-12-21-compiler-architecture.md). An item gets a proposal when it is next, which takes over what stands here, and it leaves
this file when it lands.

## In order

What is small and missed by a program of today comes first, then what the large items are built and tested with, then those, and last
what an editor and a debugger lack.

1. **[Paths of 260 characters or more on Windows](proposal-long-paths.md)**, which fail there and nowhere else.
2. **[Upper and lower case of all of Unicode](proposal-letter-case.md).**
3. **[The rest of C](proposal-c-interop.md)**: musl, a library's data, a function that C calls back, and a struct by value. After the [hidden
   tags](proposal-layouts.md).
4. **[A request to stop, as Ctrl-C, and a connection whose other end is gone](proposal-stop-requests-and-keep-alive.md)**, in `std`. On Windows it is
   a function that C calls back.
5. **An executable at a random address, on Linux.** None there is, one that loads a library included, and C's code is what it would protect most. To
   find out first: what it costs one that loads nothing, which would move its own data as it starts. The code needs no change.
6. **[`hype bench`](proposal-bench.md)**, benches written as tests are and compared with an older build. The next ones are measured by it.
7. **Tests by properties**: a rule held to many made values, and a failing one made smaller. The values are made by reflection, as `Show` is derived.
   `Simd`, `f16` and each reader of a message from the network are held by such rules.
8. **[`Simd[T, N]`](proposal-simd.md)**, several numbers in one value on every target.
9. **[`f16`](proposal-f16.md)**, a float of 16 bits. Its vectors take `Simd`.
10. **[`hype.crypto` and `hype.tls`](proposal-crypto-and-tls.md)**, cryptography translated from Go and BearSSL and TLS from rustls, in a repository
    of their own. AES takes `Simd`.
11. **A scheduler of tasks that runs by a seed**, with a clock that is not real, so a test repeats an order exactly. `Tasks` and `Clock` are effects,
    so a test gives its own. HTTP/2 has many tasks on one connection, which is where it is needed.
12. **[`hype.http`](proposal-http.md)**, a client and a server of HTTP/1.1 and 2. After TLS.
13. **The language server offers to write what is missing**, as the `use` of a name or an arm for each variant left out, **and finds a name in the
    whole workspace**.
14. **Parameters, locals and their types in the debug info.**

## Not planned

- **A target past the four there are.** Refused: WebAssembly, where a raw pointer and `syscall` mean nothing. A 32-bit one would bring the target to
  `layout`, which takes none today.
