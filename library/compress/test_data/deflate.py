#!/usr/bin/env python3
"""Writes `src/deflate/test_data.hype`: what Python's `zlib` packed and what is put together here, and whether that `zlib` takes it.

    library/compress/test_data/deflate.py > library/compress/src/deflate/test_data.hype
"""

import base64
import textwrap
import zlib

LENS = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258]


class Bits:
    """A stream of Deflate, bit by bit."""

    def __init__(self):
        self.whole = 0
        self.count = 0

    def put(self, value, count):
        self.whole |= value << self.count
        self.count += count

    def code(self, value, count):
        self.put(int(f"{value:0{count}b}"[::-1], 2), count)

    def symbol(self, value):
        """By the fixed code."""
        if value < 144:
            self.code(0x30 + value, 8)
        elif value < 256:
            self.code(0x190 + value - 144, 9)
        elif value < 280:
            self.code(value - 256, 7)
        else:
            self.code(0xC0 + value - 280, 8)

    def copy(self, length, distance):
        at = max(nth for nth, least in enumerate(LENS) if least <= length)
        self.symbol(257 + at)
        if 8 <= at < 28:
            self.put(length - LENS[at], at // 4 - 1)
        least, code = 1, 0
        while True:
            more = max(code // 2 - 1, 0)
            if distance < least + (1 << more):
                break
            least += 1 << more
            code += 1
        self.code(code, 5)
        self.put(distance - least, more)

    def bytes(self):
        return self.whole.to_bytes((self.count + 7) // 8, "little")


def copies(first, pairs):
    """A block by the fixed code of these bytes and then of copies."""
    bits = Bits()
    bits.put(3, 3)
    for byte in first:
        bits.symbol(byte)
    for length, distance in pairs:
        bits.copy(length, distance)
    bits.symbol(256)
    raw = bits.bytes()
    text = zlib.decompress(raw, -15)
    return b"\x78\x9c" + raw + zlib.adler32(text).to_bytes(4, "big")


def noise(count, seed=1):
    out = bytearray()
    for _ in range(count):
        seed = (seed * 1103515245 + 12345) & 0x7FFFFFFF
        out.append(seed >> 16 & 255)
    return bytes(out)


def packed(text, level=9, strategy=zlib.Z_DEFAULT_STRATEGY, flush=None):
    pack = zlib.compressobj(level, zlib.DEFLATED, 15, 8, strategy)
    if flush is None:
        return pack.compress(text) + pack.flush()
    half = len(text) // 2
    return pack.compress(text[:half]) + pack.flush(flush) + pack.compress(text[half:]) + pack.flush()


def skewed():
    """Bytes of which each is about 1.6 times as frequent as the next, so the last have the longest codes."""
    counts = [1, 1]
    while len(counts) < 21:
        counts.append(counts[-1] + counts[-2])
    text = b"".join(bytes([65 + nth]) * count for nth, count in enumerate(counts))
    order = sorted(range(len(text)), key=lambda at: (at * 7919) % len(text))
    return bytes(text[at] for at in order)[:6000] + bytes(range(65, 86)) * 3



def log(count):
    """Lines of a server's log, as `log_of` of the tests makes them."""
    pages = [b"index.html", b"style.css", b"about/team.html", b"images/logo.png", b"feed"]
    text = b""
    for nth, at in enumerate(noise(count, 7)):
        text += b"10.0.%d.%d GET /%s %d %d\n" % (at % 4, at, pages[at % 5], 200 if at % 9 else 404, nth * at)
    return text


def grain(count):
    """Small numbers around zero, as a filter leaves them of a picture, as `grain_of` makes them."""
    sums = noise(count * 4, 9)
    return bytes((sum(sums[at * 4 : at * 4 + 4]) // 64 - 8) & 255 for at in range(count))


WORDS = b"the quick brown fox jumps over the lazy dog, and the dog does not mind at all. " * 9

WHOLE = {
    "nothing": packed(b""),
    "one byte": packed(b"a"),
    "stored": packed(noise(300), 0),
    "the fixed code": packed(WORDS, strategy=zlib.Z_FIXED),
    "codes of its own": packed(WORDS + noise(200) + WORDS[::-1]),
    "no copies": packed(WORDS, strategy=zlib.Z_HUFFMAN_ONLY),
    "long codes": packed(skewed(), strategy=zlib.Z_HUFFMAN_ONLY),
    "copies of what is just before": packed(b"\0" * 5000 + b"ab" * 700, strategy=zlib.Z_RLE),
    "blocks that end between": packed(WORDS, flush=zlib.Z_FULL_FLUSH),
    "blocks behind an empty one": packed(WORDS, flush=zlib.Z_SYNC_FLUSH),
    "each short distance": copies(noise(40), [(length, distance) for distance in range(1, 35) for length in (3, 15, 16, 17, 33, 258)]),
    "each length": copies(noise(20), [(length, 19) for length in range(3, 259)]),
    "the farthest copy": copies(b"farthest", [(258, 1)] * 126 + [(252, 1), (8, 32768), (258, 32768), (3, 24577)]),
}

# Of zlib's `test/infcover.c`, without what stands around it, and by whether it is right.
RAW = """
0 0 0 0 0
3 0
6
1 1 0 fe ff 0
fc 0 0
4 0 fe ff
4 0 24 49 0
4 0 24 e9 ff ff
4 0 24 e9 ff 6d
4 80 49 92 24 49 92 24 71 ff ff 93 11 0
4 80 49 92 24 49 92 24 f b4 ff ff c3 84
4 c0 81 8 0 0 0 0 20 7f eb b 0 0
2 7e ff ff
c c0 81 0 0 0 0 0 90 ff 6b 4 0
5 c0 21 d 0 0 0 80 b0 fe 6d 2f 91 6c
5 e0 81 91 24 cb b2 2c 49 e2 f 2e 8b 9a 47 56 9f fb fe ec d2 ff 1f
ed c0 1 1 0 0 0 40 20 ff 57 1b 42 2c 4f
ed cf c1 b1 2c 47 10 c4 30 fa 6f 35 1d 1 82 59 3d fb be 2e 2a fc f c
ed c0 81 0 0 0 0 80 a0 fd a9 17 a9 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 6
"""


def told(raw):
    pack = zlib.decompressobj(-15)
    try:
        text = pack.decompress(raw)
    except zlib.error:
        return "None"
    if not pack.eof:
        return "None"
    if pack.unused_data:
        raise SystemExit(f"there is more than it took: {raw.hex()}")
    return f"Some((len: {len(text)}, sum: {zlib.adler32(text):#010x}))"


def lines(text):
    return "\n".join(f'        "{line}",' for line in textwrap.wrap(text, 100))


def main():
    print("//! Made by `test_data.py`: what other programs packed.")
    print("@when(test) module\n\nuse core.marker.Copy\n")
    print("/// What was packed as zlib has it, in base64, how many bytes it was and the sum of those.")
    print("@derive(Copy)\npub struct Packed { pub name: &Str, pub lines: &[&Str], pub len: usize, pub sum: u32 }\n")
    print("pub comptime WHOLE: &[Packed] = &[")
    for name, data in WHOLE.items():
        text = zlib.decompress(data)
        print(f'    Packed(name: "{name}", lines: &[\n{lines(base64.b64encode(data).decode())}\n    ], len: {len(text)}, sum: {zlib.adler32(text):#010x}),')
    print("]\n")
    print("/// Streams with nothing around them, in base 16, and what they give where they are right.")
    print("pub comptime RAW: &[(hex: &Str, gives: Option[(len: usize, sum: u32)])] = &[")
    for line in RAW.strip().splitlines():
        raw = bytes(int(part, 16) for part in line.split())
        print(f'    (hex: "{raw.hex()}", gives: {told(raw)}),')
    print("]\n")
    print("/// How long zlib's levels 1, 6 and 9 make 2,000 lines of a log, and 40,000 grains.")
    for name, text in (("LOG", log(2000)), ("GRAIN", grain(40000))):
        lens = ", ".join(str(len(packed(text, level))) for level in (1, 6, 9))
        print(f"pub comptime {name}: Array[usize, 3] = [{lens}]")
        print(f"pub comptime {name}_SUM = {zlib.adler32(text):#010x}_u32")


if __name__ == "__main__":
    main()
