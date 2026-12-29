# xz

Files of `.xz`, by [their format](https://tukaani.org/xz/xz-file-format.txt) and the [specification of LZMA](https://www.7-zip.org/sdk.html).

- **It is unpacked and not packed.** [Zig](https://ziglang.org/download/) gives its releases for Linux and macOS as `.tar.xz` alone, so what unpacks archives has to read it. What a program packs itself is better packed by zstd, which unpacks several times as fast.
- **Of its filters, LZMA2 alone**, which is what `xz` packs by unless told otherwise. Those for the code of a processor and `delta` are `Unsupported`, and the older `.lzma` is no file of it.
- **CRC-32 and CRC-64 are checked, and SHA-256 is `Unsupported`**, as is a sum that the format has no name for yet. The format has a reader know CRC-32 and leaves the rest open; CRC-64 is what `xz` writes.
- **Streams that stand one after another are read, with the zeros between them**, and Python stops at those. The index is held to the blocks by how many there are and a sum over their sizes, as `liblzma` does, so that it takes no more memory the more there are.
- **A bit of a literal, a length or a distance is read with no branch**, as `liblzma` does since 5.6, since what is packed well is not foreseen. The three numbers of a reader are given to a function and back by value: by reference they stay in memory, at a quarter of the speed. It unpacks at [more than half of `liblzma`'s speed](../../../../docs/research/2026-12-26-compression-measured.md#unpacking-xz).
- **It is held to the samples of XZ Utils, and to what Python packs**, cut and changed, and to files put together by hand, by `scripts/xz.py`.
