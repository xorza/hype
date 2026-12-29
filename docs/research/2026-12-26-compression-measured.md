# zstd in Hype, measured

2026-12-26. For [`hype.compress`](../../library/compress/src/zstd/AGENTS.md). On x86-64 Linux, on a high-end laptop processor, on one core.

## Unpacking

In MB of what comes out in a second, the best of several runs, of files that `zstd` 1.6 packed at the level named: 2.7 MB of source text, and a program of 25 MB. `libzstd` 1.6 is that behind CPython 3.14's `compression.zstd`.

| | text, 1 | 3 | 9 | 19 | program, 1 | 3 | 9 | 19 |
|---|---|---|---|---|---|---|---|---|
| Hype | 732 | 761 | 827 | 847 | 831 | 831 | 990 | 1,063 |
| `libzstd` | 1,353 | 1,324 | 1,459 | 1,433 | 1,231 | 1,256 | 1,468 | 1,487 |

- **Tried and not kept**: two literals from one entry of the table, as our Deflate has it, is slower by a tenth to a fifth on the program, as its literals are few and each table costs one more pass. The last three distances in variables instead of an array: no change that shows.

## Unpacking xz

The same text, program and numbers, packed by preset 6, by ours and by `liblzma` 5.8.5 with its loop in assembly, in MB/s of what is given:

| | bytes packed | ours | `liblzma` |
|---|---|---|---|
| text | 465,592 | 131 | 193 |
| program | 2,330,700 | 164 | 284 |
| numbers | 2,678,456 | 22 | 42 |

Tried, for the text: the reader's three numbers by reference 14, by value 64; the literals with no branch 80; lengths and high bits of distances too 92, and their low bits 99; the bits of a distance that are as likely as not 109.

Of 520 right files, of any of its ways, windows and sums, all gave the same as the tool `xz`. Of 9,000 cut and changed ones each was taken by both or by none, but for one that asks for a larger window than it was given. Of the 72 samples of XZ Utils six are not taken that `xz` takes: five by their filters and one by its SHA-256. `xz` takes a seventh with a sum that it does not know, and says that it did not check it, which here is an error.

## Packing

What the three efforts make of the same text and program, and of 4 MB of small numbers around a middle, beside the levels 1, 3 and 9 of `libzstd` 1.6, each with a checksum:

| | text | MB/s | program | MB/s | numbers | MB/s |
|---|---|---|---|---|---|---|
| `Fast` | 696,531 | 207 | 3,924,321 | 291 | 2,636,103 | 434 |
| level 1 | 714,454 | 349 | 3,865,895 | 505 | 2,636,279 | 973 |
| `Default` | 640,428 | 180 | 3,660,082 | 243 | 2,636,359 | 359 |
| level 3 | 639,870 | 244 | 3,649,458 | 429 | 2,636,472 | 750 |
| `Best` | 542,300 | 27 | 2,985,219 | 37 | 2,637,338 | 35 |
| level 9 | 545,169 | 56 | 3,002,515 | 83 | 2,655,489 | 99 |

Of 40 pieces of the text and of the program at each of 19 sizes from 0 to 300,000 bytes, the sums are 3.2% smaller to 2.2% larger than those of the level.

Each of 2,640 packs was read back by `libzstd`: of noise, few symbols, words, runs, one byte, turns of up to 40 bytes and what is far apart, of 1 byte to 5 MB, by each effort.

- **What of `Best` was tried**: 24 places looked at instead of 16 give 1.1% less of the text at four fifths of the speed. By four bytes instead of five the large files are 2 to 3% larger, and those of up to 256 KiB 1 to 2% smaller. That a copy has to save something more than its distance costs makes the numbers three times as quick, and smaller.
- **A place more that is known of each copy**, the last byte but one, makes the text 1.2% smaller for `Default`.

## Where it is stricter than `libzstd`

Of 6,000 files of up to 30 KB, broken by chance at one to five places, `libzstd` 1.6 takes 160 that ours refuses, and none the other way. Each has a stream of literals that is not used up to its first bit, which [the RFC](https://www.rfc-editor.org/rfc/rfc8878#section-4.2.2) calls faulty.
Of 403 files that are right, by each level from -20 to 22 and of 0 to 2 MiB, all come out as they were, whole and in pieces of 1,000 and of 1,000,000 bytes.

## Extract

- Of 1,830 packages of a Linux system, by zstd and 120 of them again by gzip and by xz, whole and in pieces of 64 KiB, 1,762 give the same names, bytes, links, times and rights to run as GNU `tar`. The other 68 have a link to an absolute path, and are refused.
- One of 63 MB, which gives 178 MB, takes 0.37 to 0.45 s, and `tar` with the tool `zstd` 0.26 s, which unpacks beside the writing.
