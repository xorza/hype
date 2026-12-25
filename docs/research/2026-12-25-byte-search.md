# The search for a byte, by words and by vectors

2026-12-25. `find_byte` of `core.pattern` reads eight bytes at a time as a `u64`. Is it worth making it one over `Simd[u8, N]`?

Every byte `10` of a text is found, one call after another, in ns for the whole text, the least of 200 runs, by the optimizing backend. The
texts are of 1,000 bytes where nothing else is said. Two runs differed by up to 5%, and the short lines on the third by up to 70%.

| x86-64, a high-end laptop | words | 16 bytes | 32 bytes | words for 16 bytes, then 32 | words for 64 bytes, then 32 |
| --- | --- | --- | --- | --- | --- |
| lines of 5 to 12 | 321 | 299 | 375 | 321 | 327 |
| lines of 20 to 60 | 129 | 83 | 78 | 107 | 125 |
| one at the end | 66 | 52 | 28 | 27 | 38 |
| 12 bytes, at the end | 7.5 | 7.7 | 7.7 | 7.4 | 8.5 |
| 40 bytes, at the end | 6.7 | 6.2 | 5.4 | 7.5 | 7.9 |

| aarch64, a small board | words | 16 bytes | 32 bytes | words for 16 bytes, then 32 | words for 64 bytes, then 32 |
| --- | --- | --- | --- | --- | --- |
| lines of 5 to 12 | 882 | 1,175 | 1,474 | 1,148 | 1,165 |
| lines of 20 to 60 | 453 | 367 | 397 | 499 | 481 |
| one at the end | 329 | 178 | 144 | 155 | 158 |
| 12 bytes, at the end | 21 | 18 | 18 | 23 | 25 |
| 40 bytes, at the end | 21 | 20 | 18 | 27 | 23 |

| aarch64, a desktop | words | 16 bytes | 32 bytes | words for 16 bytes, then 32 | words for 64 bytes, then 32 |
| --- | --- | --- | --- | --- | --- |
| lines of 5 to 12 | 486 | 779 | 889 | 486 | 444 |
| lines of 20 to 60 | 174 | 190 | 181 | 252 | 168 |
| one at the end | 104 | 89 | 53 | 58 | 52 |
| 12 bytes, at the end | 8.1 | 8.5 | 8.5 | 9.6 | 10 |
| 40 bytes, at the end | 8.1 | 11 | 6.2 | 13 | 9.0 |

- **Vectors are 2 to 2.4 times as fast where the byte is far**, over 1,000 bytes, and 3.2 times over 64 KiB on x86-64.
- **They are up to 1.8 times as slow where it is near**, on aarch64, which has no instruction that gathers a bit of each byte: `to_bits` is a
  constant, an `and` and three sums of neighbours.
- **Words first and vectors after** lose less there and still lose, on the small board by a third.
- `to_bits` by shifts that add each part to the one before, which need no constant, took up to 1.3 times as long again in the short lines.
