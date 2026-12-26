# `hype.deflate`

Bytes packed and unpacked by Deflate, as zlib, gzip and PNG have it, from [RFC 1950](https://www.rfc-editor.org/rfc/rfc1950), [1951](https://www.rfc-editor.org/rfc/rfc1951) and
[1952](https://www.rfc-editor.org/rfc/rfc1952), in safe code.

`format.hype` is what a program calls. `inflate.hype` reads what Deflate packed, by the tables of `codes.hype`, and `stream.hype` what stands around it. `unpack.hype` and `unpacker.hype` are the two that call it: with room for
all, and with room that slides.

- **Written from the RFCs, and how is taken from others**: tables that give two literals at once from [fdeflate](https://github.com/image-rs/fdeflate/blob/main/src/huffman.rs), 64 bits read at a time and whole steps copied from
  [libdeflate](https://github.com/ebiggers/libdeflate/blob/master/lib/deflate_decompress.c). Refused: a translation of zlib, whose speed is of another time.
- **No `unsafe`.** Each place is checked where it is read or written, and a sum that would only be checked before that wraps around. It unpacks at
  [three quarters of zlib-ng's speed](../../docs/research/2026-12-26-args-math-images-desktop.md#unpacking-measured) and half of libdeflate's.
- **One loop, that stops and goes on**, written behind what came before, as fdeflate's. Where little is left of the input or of the room, a slower one takes a symbol at a time. Refused: a second for whole buffers, as libdeflate is.
- **The format is a value and has the methods**, `Format.Gzip.unpack(heap, bytes, 10_000_000)`. Refused: a function in a module of the same name, `unpack.unpack`.
- **`unpack` takes the most it may give**, with no default: 1 KiB can unpack to 1 MiB. `Unpacker` has no bound, as its caller sees each piece.
- **Every checksum is checked**, that of a gzip file's head too, and its length. `Crc32` goes by the product without carries and `Adler32` by vectors.
- **All bytes belong to it**: after the end of a zlib stream another byte is an error of `unpack`, and what follows a gzip file is another one, as RFC 1952 has it, of which the text goes on. `Unpacker` stops at each end and says so.
- **Where it is malformed is told by how many bytes were read by then**.
- **`test_data.py` makes what the tests read**, by Python's `zlib` and by hand where no program packs so, and holds that `zlib` to say which of its own broken streams are right.
