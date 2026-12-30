# Deflate

As zlib, gzip and PNG have it, from [RFC 1950](https://www.rfc-editor.org/rfc/rfc1950), [1951](https://www.rfc-editor.org/rfc/rfc1951) and [1952](https://www.rfc-editor.org/rfc/rfc1952).

- **Written from the RFCs, and how is taken from others**: tables that give two literals at once from [fdeflate](https://github.com/image-rs/fdeflate/blob/main/src/huffman.rs), 64 bits read at a time and whole steps copied from [libdeflate](https://github.com/ebiggers/libdeflate/blob/master/lib/deflate_decompress.c).
- **No `unsafe`.** Each place is checked where it is read or written, and a sum that would only be checked before that wraps around. It unpacks at [three quarters of zlib-ng's speed](../../../../docs/research/2026-12-26-args-math-images-desktop.md#unpacking-measured) and half of libdeflate's.
- **One loop, that stops and goes on**, written behind what came before, as fdeflate's. Where little is left of the input, a slower one takes a symbol at a time.
- **The format is a value and has the methods**, `Format.Gzip.unpack(heap, bytes, 10_000_000)`.
- **`unpack` takes the most it may give**, with no default: 1 KiB can unpack to 1 MiB. `Unpacker` has no bound, as its caller sees each piece.
- **Three efforts and no number.** One search with three depths: the first match, a look at the next byte too, and long chains.
- **A copy is taken for the bits that it saves**, by what each of its bytes would take as a literal, and of several the one that saves the most.
  - Refused: the longest, as zlib and libdeflate take it, by which a copy of four bytes from far away costs more than the four in a picture: ours is [7 to 16% smaller than libdeflate's there](../../../../docs/research/2026-12-26-args-math-images-desktop.md#packing-measured), and as small elsewhere.
- **In a long run of literals it looks at fewer places**, as what is like this has seldom been there: a photo is packed in half the time, and no larger.
- **Codes are the shortest that 15 bits allow**, by package-merge.
- **Packing piece by piece waits** for a server that packs what it sends.
- **Every checksum is checked**, that of a gzip file's head too, and its length. `Crc32` goes by the product without carries and `Adler32` by vectors.
- **All bytes belong to it**: after the end of a zlib stream another byte is an error of `unpack`, and what follows a gzip file is another one, as RFC 1952 has it, of which the text goes on. `Unpacker` stops at each end and says so.
- **Where it is malformed is told by how many bytes were read by then**.
- **A zlib stream with a dictionary is `Unsupported`**, as one of zstd is.
- **What is packed is held to what `Unpacker` reads**, which is itself held to zlib, and its size to zlib's levels 1, 6 and 9: within one in a hundred.
- **`scripts/deflate.py` makes what the tests read**, by Python's `zlib` and by hand where no program packs so, and holds that `zlib` to say which of its own broken streams are right.
