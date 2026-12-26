# `hype.compress`

Bytes packed and unpacked, in safe code. Each algorithm is a module, `deflate.hype`, and its parts lie in the folder beside it. `Effort`, `Step`, `UnpackError` and the checksums are of them all, and so are what writes bits, what finds the shortest codes, and what copies and compares bytes.

- **One package, and a module for each algorithm**, as Python has them in [`compression`](https://docs.python.org/3.14/library/compression.html) and .NET in [`System.IO.Compression`](https://learn.microsoft.com/dotnet/api/system.io.compression), so who looks for one finds all there are, and what they share stands
  once. Refused: a package for each. Cost: a program that names the package has all of it checked.
- **It is named `compress`**, as Go's [folder of them](https://pkg.go.dev/compress) is. Refused: `compression`, longer in each line that names a module.
- **No format that stands for every algorithm**, by which a program that reads a PNG would have the code of all of them, as a `Format` is told apart where it runs.
- **One `UnpackError` for all**, though Deflate gives neither `WindowTooLarge` nor `Unsupported`. Refused: an enum for each algorithm, which who takes several has to join again.
- **Left out until a program needs it**: Brotli, by which only an older browser is served better now that [all three engines read zstd](https://webkit.org/blog/17798/webkit-features-for-safari-26-3/), for [122,784 bytes](https://chromium.googlesource.com/chromium/src/+/524f39aaebe8cae07b34925fca8a981e93432d92/third_party/brotli/dec/dictionary.h) of words in each program that reads it;
  LZ4 and Snappy, near which zstd's least effort is; bzip2, which few pack with today.

## Deflate

As zlib, gzip and PNG have it, from [RFC 1950](https://www.rfc-editor.org/rfc/rfc1950), [1951](https://www.rfc-editor.org/rfc/rfc1951) and [1952](https://www.rfc-editor.org/rfc/rfc1952).

`deflate.hype` is what a program calls. `inflate.hype` reads what Deflate packed, by the tables of `codes.hype`, and `stream.hype` what stands around it. `unpack.hype` and `Unpacker` are the two that call it: with room for
all, and with room that slides. `pack.hype` goes over the bytes, `matches.hype` finds what was there before, and `block.hype` writes what comes of it.

- **Written from the RFCs, and how is taken from others**: tables that give two literals at once from [fdeflate](https://github.com/image-rs/fdeflate/blob/main/src/huffman.rs), 64 bits read at a time and whole steps copied from
  [libdeflate](https://github.com/ebiggers/libdeflate/blob/master/lib/deflate_decompress.c). Refused: a translation of zlib, whose speed is of another time.
- **No `unsafe`.** Each place is checked where it is read or written, and a sum that would only be checked before that wraps around. It unpacks at
  [three quarters of zlib-ng's speed](../../docs/research/2026-12-26-args-math-images-desktop.md#unpacking-measured) and half of libdeflate's.
- **One loop, that stops and goes on**, written behind what came before, as fdeflate's. Where little is left of the input or of the room, a slower one takes a symbol at a time. Refused: a second for whole buffers, as libdeflate is.
- **The format is a value and has the methods**, `Format.Gzip.unpack(heap, bytes, 10_000_000)`. Refused: a function in a module of the same name, `unpack.unpack`.
- **`unpack` takes the most it may give**, with no default: 1 KiB can unpack to 1 MiB. `Unpacker` has no bound, as its caller sees each piece.
- **Three efforts and no number.** One search with three depths: the first match, a look at the next byte too, and long chains. Refused: zlib's nine, of which people use three; libdeflate's search for the least size, until a program needs it.
- **A copy is taken for the bits that it saves**, by what each of its bytes would take as a literal, and of several the one that saves the most. Refused: the longest, as zlib and libdeflate take it, by which a copy of four bytes from far away costs
  more than the four in a picture: ours is [7 to 16% smaller than libdeflate's there](../../docs/research/2026-12-26-args-math-images-desktop.md#packing-measured), and as small elsewhere.
- **In a long run of literals it looks at fewer places**, as what is like this has seldom been there: a photo is packed in half the time, and no larger.
- **Codes are the shortest that 15 bits allow**, by package-merge. Refused: Huffman's with its longest cut to fit, which is quicker and gives a little more.
- **Packing piece by piece waits** for a server that packs what it sends.
- **Every checksum is checked**, that of a gzip file's head too, and its length. `Crc32` goes by the product without carries and `Adler32` by vectors.
- **All bytes belong to it**: after the end of a zlib stream another byte is an error of `unpack`, and what follows a gzip file is another one, as RFC 1952 has it, of which the text goes on. `Unpacker` stops at each end and says so.
- **Where it is malformed is told by how many bytes were read by then**.
- **What is packed is held to what `Unpacker` reads**, which is itself held to zlib, and its size to zlib's levels 1, 6 and 9: within one in a hundred. By hand, Python's `zlib` read back 828 of them, of four files cut at 23 places, by each format and effort.
- **`test_data/deflate.py` makes what the tests read**, by Python's `zlib` and by hand where no program packs so, and holds that `zlib` to say which of its own broken streams are right.

## zstd

From [RFC 8878](https://www.rfc-editor.org/rfc/rfc8878). `zstd.hype` is what a program calls. `frames.hype` reads what stands around the blocks, piece by piece, and `block.hype` a packed one, by the tables of `states.hype` and `huffman.hype`, both read backwards by `back_bits.hype`. `packing.hype` makes a frame: one of the two finders gives the copies of a block to `steps.hype`, and `block_writer.hype` writes them the shortest way that there is, by `state_codes.hype` and `literal_codes.hype`.

- **Written in Hype, with no `unsafe`**, from the RFC. Refused: a binding to `libzstd`, which Windows and macOS do not have, and by which a program for Linux is no longer one file for every Linux. It unpacks at
  [55 to 70% of its speed](../../docs/research/2026-12-26-compression-measured.md#unpacking).
- **A packed block is read once all of it came**, as it is read from its end: 128 KiB at the most. It stands between bytes that say nothing, so that several are read at once at either end without a look at how many are left.
- **A window bounds an `Unpacker` and not `unpack`**, whose history is what it gives, which `bytes_max` bounds. The room of an `Unpacker` grows by what fills it, whatever window the file states, and then begins again at its front.
- **The program says how large a window may be**, and the documentation names 8 MiB, which the RFC has every reader take. Refused: a default, by which a server and a tool that installs releases would have the same.
- **Where the RFC and `libzstd` differ, it is as the RFC has it**: a copy from before the window is an error, though all may still be in memory, so `unpack` and `Unpacker` take the same files; and so is [a stream of literals that is not used up](../../docs/research/2026-12-26-compression-measured.md#where-it-is-stricter-than-libzstd).
- **Frames that stand one after another are all read, and those to be skipped are.** One that needs a dictionary is `Unsupported`, until a program has one.
- **`test_data/zstd.py` makes what the tests read**, by Python's `compression.zstd` and by hand, and holds `libzstd` to say which are right, but where the RFC says other.
- **Three efforts**, near the levels 1, 3 and 9 [in size](../../docs/research/2026-12-26-compression-measured.md#packing), and at half of their speed. Refused: 22 numbers. The search of level 19, a third smaller at a hundredth of the speed, waits for a program.
- **`Fast` and `Default` are one finder with one table or two, and `Best` goes over a list of places** and looks from the next two bytes on too, as [`libzstd`](https://github.com/facebook/zstd/blob/dev/lib/compress/zstd_double_fast.c) has them.
- **Which way each part of a block is written is told by what each would take**, to the bit: codes of its own, those of the block before, the usual ones, or none. Refused: the rules by which `libzstd` guesses, which save it the time.
- **Shares of states are given one by one to who saves the most by it**, which is the best there is, or a bit off it.
- **A frame says how long it is and has a checksum**, as the tool `zstd` writes it. It asks a reader to keep 4 MiB at the most, of the 8 that every one has.
- **What is packed is held to what our own reader gives, and that to `libzstd`**, and its size to the levels 1, 3 and 9: within two in a hundred.

## xz

Files of `.xz`, by [their format](https://tukaani.org/xz/xz-file-format.txt) and the [specification of LZMA](https://www.7-zip.org/sdk.html).

`streams.hype` reads what stands around the bytes, streams of blocks of chunks and the index behind them, and `lzma.hype` a chunk. `unpacking.hype`, which it has together with zstd, keeps the room and the window.

- **It is unpacked and not packed.** [Zig](https://ziglang.org/download/) gives its releases for Linux and macOS as `.tar.xz` alone, so what unpacks archives has to read it. What a program packs itself is better packed by zstd, which unpacks several times as fast. Refused: to leave it out, as Go and .NET do.
- **Of its filters, LZMA2 alone**, which is what `xz` packs by unless told otherwise. Those for the code of a processor and `delta` are `Unsupported`, and the older `.lzma` is no file of it.
- **CRC-32 and CRC-64 are checked, and SHA-256 is `Unsupported`**, as is a sum that the format has no name for yet. The format has a reader know CRC-32 and leaves the rest open; CRC-64 is what `xz` writes. Refused: to unpack and not check, which it allows with a warning that nobody would read; `hype.crypto` as a dependency of each program that reads a PNG.
- **Streams that stand one after another are read, with the zeros between them**, and Python stops at those. The index is held to the blocks by how many there are and a sum over their sizes, as `liblzma` does, so that it takes no more memory the more there are.
- **A bit of a literal, a length or a distance is read with no branch**, as `liblzma` does since 5.6, since what is packed well is not foreseen. The three numbers of a reader are given to a function and back by value: by reference they stay in memory, at a quarter of the speed. It unpacks at [more than half of `liblzma`'s speed](../../docs/research/2026-12-26-compression-measured.md#unpacking-xz).
- **It is held to the samples of XZ Utils, and to what Python packs**, cut and changed, and to files put together by hand, by `test_data/xz.py`.
