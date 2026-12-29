# `hype.compress`

Bytes packed and unpacked, in safe code.

- **One package, and a module for each algorithm**, as Python has them in [`compression`](https://docs.python.org/3.14/library/compression.html) and .NET in [`System.IO.Compression`](https://learn.microsoft.com/dotnet/api/system.io.compression), so who looks for one finds all there are, and what they share stands once.
- **It is named `compress`**, as Go's [folder of them](https://pkg.go.dev/compress) is.
- **No format that stands for every algorithm**, by which a program that reads a PNG would have the code of all of them, as a `Format` is told apart where it runs.
- **One `UnpackError` for all**, though Deflate gives neither `WindowTooLarge` nor `Unsupported`.
- **Left out until a program needs it**: Brotli, by which only an older browser is served better now that [all three engines read zstd](https://webkit.org/blog/17798/webkit-features-for-safari-26-3/), for [122,784 bytes](https://chromium.googlesource.com/chromium/src/+/524f39aaebe8cae07b34925fca8a981e93432d92/third_party/brotli/dec/dictionary.h) of words in each program that reads it; LZ4 and Snappy, near which zstd's least effort is; bzip2, which few pack with today.
