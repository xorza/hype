# `hype.compress`

Bytes packed and unpacked, in safe code. Each algorithm is a module, `deflate.hype`, and its parts lie in the folder beside it. `Effort`, `Step`, `UnpackError` and the checksums are of them all.

- **One package, and a module for each algorithm**, as Python has them in [`compression`](https://docs.python.org/3.14/library/compression.html) and .NET in [`System.IO.Compression`](https://learn.microsoft.com/dotnet/api/system.io.compression), so who looks for one finds all there are, and what they share stands
  once. Refused: a package for each. Cost: a program that names the package has all of it checked.
- **It is named `compress`**, as Go's [folder of them](https://pkg.go.dev/compress) is. Refused: `compression`, longer in each line that names a module.
- **No format that stands for every algorithm**, by which a program that reads a PNG would have the code of all of them, as a `Format` is told apart where it runs.

## Deflate

As zlib, gzip and PNG have it, from [RFC 1950](https://www.rfc-editor.org/rfc/rfc1950), [1951](https://www.rfc-editor.org/rfc/rfc1951) and [1952](https://www.rfc-editor.org/rfc/rfc1952).

`deflate.hype` is what a program calls. `inflate.hype` reads what Deflate packed, by the tables of `codes.hype`, and `stream.hype` what stands around it. `unpack.hype` and `Unpacker` are the two that call it: with room for
all, and with room that slides. `pack.hype` goes over the bytes, `matches.hype` finds what was there before, and `block.hype` writes what comes of it, by the lengths of `code_lengths.hype`.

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
