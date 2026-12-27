# `hype.crypto` beside Go's `crypto`, 2026-12-27

One thread on a high-end laptop processor of x86-64: `hype bench library/crypto`, and the benchmarks of Go 1.27.5 for the same, `go test -bench`. Go has assembly
for each of these on this processor, but for P-384.

| | Hype | Go |
| --- | --- | --- |
| AES-128-GCM seals, 16 KiB and 8 KiB at a time | 4.5 GB/s | 10.3 GB/s |
| P-256 by the generator | 23 µs | 8.3 µs |
| P-384 by the generator | 602 µs | 73 µs |
| P-384 by a point | 614 µs | |
| ECDSA signs by P-256 | 53 µs | 22 µs |
| ECDSA signs by P-384 | | 113 µs |
| ECDSA verifies by P-256 | 205 µs | 43 µs |
| ECDSA verifies by P-384 | 1.3 ms | 0.35 ms |

Go's tables of a generator: 43 of 32 points of 64 bytes for P-256, 88 KB, and 96 of 15 points of 144 bytes for P-384, 207 KB.
