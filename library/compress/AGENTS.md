# `hype.compress`

Bytes packed and unpacked, in safe code.

- **One package, and a module for each algorithm**, as Python has them in [`compression`](https://docs.python.org/3.14/library/compression.html) and .NET in [`System.IO.Compression`](https://learn.microsoft.com/dotnet/api/system.io.compression), so who looks for one finds all there are, and what they share stands once.
- **It is named `compress`**, as Go's [folder of them](https://pkg.go.dev/compress) is.
- **No format that stands for every algorithm**, by which a program that reads a PNG would have the code of all of them, as a `Format` is told apart where it runs.
- **One `UnpackError` for all**, though Deflate gives neither `WindowTooLarge` nor `Unsupported`.
- **One driver, `Unpacking`, has the room, the place in it and the error of every format**, and a format is the `Stages` that it runs. So each has the same rule for a room that grows and for a size that a file states, which is believed up to 32 times what is left to read.
- **An `Unpacker` that failed stays failed**, and gives the same error at each call: what its stages hold after one says nothing.
- **Once the room is full, a window that is small beside it is moved to its front, and a large one stays.** To move 32 KiB takes a microsecond, where the copies across the front took a log 7% longer. To move 8 MiB takes more than all that is unpacked between.
- **The tables of a packer are sized by the input**, up to what its effort takes, so 10,000 small files of an archive cost what their bytes do.
- **What is packed is read by zlib and libzstd, and what they pack is read here**, on made texts, by `tests/compare.py` in CI: a fault that a packer and its own reader share shows nowhere else.
- **Each format is held to a test, `whatever comes`**: changed bytes, in pieces, with calls after an error, give what the whole gives, and what they give is packed again.
- **Left out until a program needs it**: Brotli, by which only an older browser is served better now that [all three engines read zstd](https://webkit.org/blog/17798/webkit-features-for-safari-26-3/), for [122,784 bytes](https://chromium.googlesource.com/chromium/src/+/524f39aaebe8cae07b34925fca8a981e93432d92/third_party/brotli/dec/dictionary.h) of words in each program that reads it; LZ4 and Snappy, near which zstd's least effort is; bzip2, which few pack with today.
