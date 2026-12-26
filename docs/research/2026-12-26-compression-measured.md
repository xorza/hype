# zstd in Hype, measured

2026-12-26. For [`hype.compress`](../../library/compress/AGENTS.md#zstd). On x86-64 Linux, on a high-end laptop processor, on one core.

## Unpacking

In MB of what comes out in a second, the best of several runs, of files that `zstd` 1.6 packed at the level named: 2.7 MB of source text, and a program of 25 MB. `libzstd` 1.6 is that behind CPython 3.14's `compression.zstd`.

| | text, 1 | 3 | 9 | 19 | program, 1 | 3 | 9 | 19 |
|---|---|---|---|---|---|---|---|---|
| Hype | 732 | 761 | 827 | 847 | 831 | 831 | 990 | 1,063 |
| `libzstd` | 1,353 | 1,324 | 1,459 | 1,433 | 1,231 | 1,256 | 1,468 | 1,487 |

- **Tried and not kept**: two literals from one entry of the table, as our Deflate has it, is slower by a tenth to a fifth on the program, as its literals are few and each table costs one more pass. The last three distances in variables instead of an array: no change that shows.

## Where it is stricter than `libzstd`

Of 6,000 files of up to 30 KB, broken by chance at one to five places, `libzstd` 1.6 takes 160 that ours refuses, and none the other way. Each has a stream of literals that is not used up to its first bit, which [the RFC](https://www.rfc-editor.org/rfc/rfc8878#section-4.2.2) calls faulty.
Of 403 files that are right, by each level from -20 to 22 and of 0 to 2 MiB, all come out as they were, whole and in pieces of 1,000 and of 1,000,000 bytes.
