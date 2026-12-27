# The compiler in Hype, measured (2026-12-22)

Building itself for x86-64 Linux: about 45,000 lines of Rust ported, and the library. On a high-end laptop CPU, the least of
three runs. Its code is the one-pass backend's, with every value on the stack; the one in Rust is built by LLVM with
optimizations.

| Stage | Time | Peak memory by its end |
| --- | --- | --- |
| Files read and parsed | 244 ms | 18 MiB |
| Check, `Mir` and borrow check | 8,614 ms | 107 MiB |
| Machine code, one thread | 496 ms | 128 MiB |
| Machine code, up to 32 threads | 139 ms | 143 MiB |
| Linking, with debug info | 88 ms | 149 MiB |
| Writing the file | 1 ms | 149 MiB |

- **The whole takes 9.6 s with one thread and 9.3 s with several**, the one in Rust 2.3 s and 91 MiB: 4 times as slow.
  Of that, the check alone is 9.05 s against 2.24 s.
- **The check is 92% of the time**, so threads in the machine code save 3% of the whole.
- **What the check spends it on**, by samples of the stack, each with what it calls, so the parts overlap: building the
  bodies of instances 39%, comptime evaluation 33%, borrow check 34%, of which walking loans 27%. The machine code is 5%,
  parsing and reading 3%, linking 1%.
- **One loop is 7% alone**: the borrow check going over the ids of a body's loans.
- **The library's heap asks the system for a block and gives it back 77,000 times** in one check, 1.4% of the time.
- **The library alone is checked in 197 ms**, and parsed in 23 ms.

## Files parsed by several threads

On 2026-12-27, on a high-end laptop CPU of 2023 with 32 threads, a check of the compiler's own packages, 4 MB of text, the mean of five runs:

| | Time | Of the processors |
| --- | --- | --- |
| Each file parsed where its module is declared | 2.62 s | 2.61 s |
| A thread for each file, as many as start in time | 2.53 s | 2.72 s |
| A thread for each 256 KiB of text | 2.54 s | 2.72 s |
| A thread for each 512 KiB | 2.51 s | 2.68 s |
| A thread for each 1 MiB | 2.53 s | 2.66 s |

Of the 130 ms that the parse takes on one thread some 25 are left.
