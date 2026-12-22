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
