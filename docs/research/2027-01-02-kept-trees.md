# A library that is parsed once

Each `hype` parsed the `core` and the `std` that it holds, 54,000 lines, whatever the program. Measured on a laptop with a fast x86-64 processor of 16 logical cores, on a program of one line that uses `std`: milliseconds of the processor, the median of 15 runs or more.

## The form that the trees are kept in

| | `check --dump mir` | Load | Kept |
|---|---:|---:|---:|
| Parsed each time | 112 | 72 | |
| By `serial.packed` | 59 | 20 | 4.1 MB |
| As columns, copied by `unsafe` code | 48 | 11 | 8.1 MB |
| As columns, each number read by itself | 49 | 11 | 8.1 MB |

Loading the trees is most of what is left of the load once the line ends of the texts are searched 32 bytes at a time, which took 3 ms. With both, the check takes 47 ms, `check --stdin` 12 ms to load, and `build` 103 ms in place of 168.

A check whose answer is kept takes 3 to 4 ms, and reads no tree.

## How the bytes come to the process

A process that gets 15 MB and reads them, CPU of both sides:

| | ms |
|---|---:|
| A pipe from another process | 8.2 |
| A file that the system has in memory, read | 4.2 |
| The same file mapped, and copied | 4.0 |
| The same file mapped, and used in place | 1.3 |

Trees that are used in place would borrow their columns, and `std` maps no file.

## A process that stays

A prototype that checks the same program again and again in one process, and hands the trees from one to the next as the editor does: 36 to 40 ms for each, 40 MB after 41 of them. Refused, as what one program leaves could reach the next.

## Several programs as one workspace

32 cases of `tests/cases/run/` built one by one take 10.98 s of the processor, and as workspaces of 8, 16 and 32 10.34, 10.15 and 10.02: each member is built as a program of its own. The executables are the same.
