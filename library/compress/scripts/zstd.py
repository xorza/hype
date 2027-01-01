#!/usr/bin/env python3
"""Writes `src/zstd/test_data.hype`: what Python's `compression.zstd` packed and what is put together here, and whether that takes it.

    library/compress/scripts/zstd.py > library/compress/src/zstd/test_data.hype
"""

import zlib
from compression import zstd
from compression.zstd import CompressionParameter as Param

from texts import WORDS, grain, log, noise, whole

MAGIC = bytes.fromhex("28b52ffd")


def packed(text, level=3, parts=1, **options):
    """With a checksum, in as many parts as there are to be, of which each ends a block."""
    options = {Param.compression_level: level, Param.checksum_flag: 1} | {Param[name]: value for name, value in options.items()}
    pack = zstd.ZstdCompressor(options=options)
    if parts == 1:
        return pack.compress(text, pack.FLUSH_FRAME)
    size = -(-len(text) // parts)
    return b"".join(pack.compress(text[at : at + size], pack.FLUSH_BLOCK) for at in range(0, len(text), size)) + pack.flush()


def far(count):
    """2 MiB of the same lines again and again with others between, so what is copied is far away and near."""
    lines = log(300)
    return b"".join(b"%d: " % nth + lines[nth * 37 % 5000 :] + noise(9, nth) for nth in range(count))


WHOLE = {
    "nothing": packed(b""),
    "one byte": packed(b"a"),
    "stored": packed(noise(300)),
    "a byte over and over": packed(b"\0" * 1_000_000),
    "words": packed(WORDS),
    "few literals": packed(bytes(65 + byte % 3 for byte in noise(200)), 19),
    "grain": packed(grain(3000)),
    "a log at the first level": packed(log(500), 1),
    "a log at the last": packed(log(500), 22),
    "blocks that take the codes of others": packed(log(900), 19, 12),
    "a small window": packed(far(140), 5, window_log=17),
    "a window of 1 KiB": packed(log(300) * 2, 5, window_log=10),
}

USUAL = {
    "runs": (6, [4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1]),
    "distances": (5, [1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1]),
    "lens": (6, [1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1]),
}


def states(name):
    """Each state's symbol, how many bits are read after it and what is added to them."""
    log_len, shares = USUAL[name]
    count = 1 << log_len
    symbols = [None] * count
    high = count
    for symbol, share in enumerate(shares):
        if share < 0:
            high -= 1
            symbols[high] = symbol
    at = 0
    for symbol, share in enumerate(shares):
        for _ in range(share):
            symbols[at] = symbol
            at = (at + (count >> 1) + (count >> 3) + 3) % count
            while at >= high:
                at = (at + (count >> 1) + (count >> 3) + 3) % count
    following = [abs(share) for share in shares]
    table = []
    for symbol in symbols:
        nth = following[symbol]
        following[symbol] += 1
        bits = log_len - nth.bit_length() + 1
        table.append((symbol, bits, (nth << bits) - count))
    return table


def path(name, symbols):
    """The first state, and what is read after each symbol but the last."""
    table = states(name)
    state = next(at for at, (symbol, _, _) in enumerate(table) if symbol == symbols[-1])
    reads = []
    for wanted in reversed(symbols[:-1]):
        at, bits, base = next((at, bits, base) for at, (symbol, bits, base) in enumerate(table) if symbol == wanted and base <= state < base + (1 << bits))
        reads.append((state - base, bits))
        state = at
    return state, reads[::-1]


def bitstream(sequences, more=()):
    """Sequences of a run, the number of a distance and a length, by the usual states. Runs are up to 15 and lengths up to 34."""
    (run, runs), (distance, distances), (length, lens) = (
        path("runs", [run for run, _, _ in sequences]),
        path("distances", [number.bit_length() - 1 for _, number, _ in sequences]),
        path("lens", [length - 3 for _, _, length in sequences]),
    )
    bits = [(run, 6), (distance, 5), (length, 6)]
    for nth, (_, number, _) in enumerate(sequences):
        width = number.bit_length() - 1
        bits.append((number - (1 << width), width))
        if nth + 1 < len(sequences):
            bits += [runs[nth], lens[nth], distances[nth]]
    return backwards(bits + list(more))


def backwards(bits):
    """Bits of which the first stand last, below a one."""
    text = "1" + "".join(f"{value:0{width}b}" if width else "" for value, width in bits)
    return int(text, 2).to_bytes((len(text) + 7) // 8, "little")


def stored(text):
    """Literals as they are, by the shortest head."""
    count = len(text)
    if count < 32:
        return bytes([count << 3]) + text
    if count < 4096:
        return (1 << 2 | count << 4).to_bytes(2, "little") + text
    return (3 << 2 | count << 4).to_bytes(3, "little") + text


def block(kind, data, count=None, last=True):
    return ((len(data) if count is None else count) << 3 | kind << 1 | last).to_bytes(3, "little") + data


def frame(*blocks, head=b"\x00\x00"):
    """With a window of 1 KiB, unless its head says other."""
    return MAGIC + head + b"".join(blocks)


def copied(literals, sequences, ways=b"\0", count=None, more=()):
    return block(2, stored(literals) + (bytes([len(sequences)]) if count is None else count) + ways + bitstream(sequences, more))


def copied_of_one(count, sequences):
    """Of literals that are one byte over and over."""
    return block(2, (1 | 1 << 2 | count << 4).to_bytes(2, "little") + b"z" + bytes([len(sequences)]) + b"\0" + bitstream(sequences))


SKIPPED = bytes.fromhex("502a4d18") + b"\x03\0\0\0abc"
TEXT = b"abcdefgh"
ONE = [(4, 7, 5)]

MADE = {
    "a copy from 4 before": frame(copied(TEXT, ONE)),
    "a copy that is a part of itself": frame(copied(TEXT, [(1, 4, 34), (2, 5, 34)])),
    "the last distance, the one before and the third, behind a run": frame(copied(TEXT, [(4, 7, 3), (1, 1, 3), (1, 2, 3), (1, 3, 4), (1, 2, 5)])),
    "the last distances behind no run": frame(copied(TEXT, [(4, 7, 3), (0, 1, 3), (0, 2, 3), (0, 3, 4), (0, 1, 5)])),
    "a distance of none": frame(copied(TEXT, [(4, 3 + 1, 3), (0, 3, 3)])),
    "a copy of what was before the first byte": frame(copied(TEXT, [(4, 8, 3)])),
    "a copy from the first byte": frame(copied(TEXT, [(5, 8, 3)])),
    "a run of more literals than there are": frame(copied(TEXT, [(9, 4, 3)])),
    "a run of all literals": frame(copied(TEXT, [(8, 4, 3)])),
    "a bit too many": frame(copied(TEXT, ONE, more=[(0, 1)])),
    "a byte too many": frame(copied(TEXT, ONE, more=[(0, 8)])),
    "no one above the bits": frame(block(2, stored(TEXT) + b"\1\0" + b"\0\0\0")),
    "no bits": frame(block(2, stored(TEXT) + b"\1\0")),
    "a way that is no way": frame(copied(TEXT, ONE, ways=b"\1")),
    "a count of two bytes": frame(copied(TEXT, ONE, count=b"\x80\1")),
    "more copies than bits": frame(copied(TEXT, ONE, count=b"\x02")),
    "a count of three bytes and no bits for it": frame(copied(TEXT, ONE, count=b"\xff\0\0")),
    "one state for each number": frame(block(2, stored(TEXT) + b"\1\x54" + bytes([4, 2, 2]) + backwards([(3, 2)]))),
    "a run that no symbol has": frame(block(2, stored(TEXT) + b"\1\x54" + bytes([36, 2, 2]) + backwards([(3, 2)]))),
    "a distance that no symbol has": frame(block(2, stored(TEXT) + b"\1\x54" + bytes([4, 32, 2]) + backwards([(3, 2)]))),
    "a length that no symbol has": frame(block(2, stored(TEXT) + b"\1\x54" + bytes([4, 2, 53]) + backwards([(3, 2)]))),
    "states of a block before, and there is none": frame(copied(TEXT, ONE, ways=b"\xfc")),
    "states of the block before": frame(copied(TEXT, ONE)[:0] + block(2, stored(TEXT) + b"\1\0" + bitstream(ONE), last=False), copied(TEXT, ONE, ways=b"\xfc")),
    "no copies": frame(block(2, stored(TEXT) + b"\0")),
    "no copies and a byte more": frame(block(2, stored(TEXT) + b"\0\0")),
    "no literals and no copies": frame(block(2, b"\0\0")),
    "a block of one byte": frame(block(2, b"\0")),
    "a block of none": frame(block(2, b"")),
    "a literal over and over": frame(block(2, bytes([1 | 9 << 3]) + b"z" + b"\0")),
    "literals by a head of two bytes": frame(block(2, (1 << 2 | 8 << 4).to_bytes(2, "little") + TEXT + b"\0")),
    "literals by a head of three bytes": frame(block(2, (3 << 2 | 8 << 4).to_bytes(3, "little") + TEXT + b"\0")),
    "more literals than the block has": frame(block(2, bytes([9 << 3]) + TEXT)),
    "codes of a block before, and there is none": frame(block(2, (3 | 4 << 4 | 2 << 14).to_bytes(3, "little") + b"\x55\x05" + b"\0")),
    "a stored block, a byte 5 times and a stored one": frame(block(0, TEXT, last=False), block(1, b"x", 5, last=False), block(0, b"")),
    "a block that is no block": frame(block(3, b"")),
    "a block as large as the window": frame(block(1, b"x", 1024)),
    "a block larger than the window": frame(block(1, b"x", 1025)),
    "a copy up to what a block may give": frame(copied_of_one(1000, [(4, 7, 24)])),
    "a copy past what a block may give": frame(copied_of_one(1000, [(4, 7, 25)])),
    "literals past what a block may give": frame(copied_of_one(1001, [(4, 7, 24)])),
    "a copy from the end of the window": frame(block(1, b"x", 1000, last=False), block(0, TEXT * 4, last=False), copied(TEXT, [(4, 1024 + 3, 5)])),
    "a copy from before the window": frame(block(1, b"x", 1000, last=False), block(0, TEXT * 4, last=False), copied(TEXT, [(4, 1025 + 3, 5)])),
    "a length that is right": frame(block(0, TEXT), head=b"\x20\x08"),
    "a length that is too large": frame(block(0, TEXT), head=b"\x20\x09"),
    "a length that is too small": frame(block(0, TEXT), head=b"\x20\x07"),
    "a length of two bytes": frame(block(1, b"x", 256), head=b"\x60\0\0"),
    "a length of four bytes": frame(block(0, TEXT), head=b"\xa0\x08\0\0\0"),
    "a length of eight bytes and a window": frame(block(0, TEXT), head=b"\xc0\x08\x08" + bytes(7)),
    "a bit that has to be none": frame(block(0, TEXT), head=b"\x08\x00"),
    "a bit that says nothing": frame(block(0, TEXT), head=b"\x10\x00"),
    "a dictionary of the number 0": frame(block(0, TEXT), head=b"\x01\x00\x00"),
    "nothing but what is skipped": SKIPPED,
    "a frame between what is skipped": SKIPPED + frame(block(0, TEXT)) + SKIPPED,
    "two frames": frame(block(0, TEXT)) + frame(copied(TEXT, ONE)),
    "a copy from the frame before": frame(block(0, TEXT)) + frame(copied(TEXT, [(4, 10, 3)])),
    "no frame": b"abcd",
}


# Of `tests/golden-decompression` of zstd 1.6, and of the folder of errors beside it, of which `libzstd` itself takes some for right yet.
SAMPLES = {
    "empty-block": "28b52ffd00001500000000",
    "rle-first-block": "28b52ffda4000010000200100002001000020010000200100002001000020010000200100003001000f13e16e1",
    "zeroSeq_2B": "28b52ffd00008500006848656c6c6f20576f726c64210a8000",
}
BROKEN = {
    "huf_weights_symbol12": "28b52ffd00006d00004240020610f0fb014204001000",
    "huf_weights_symbol20": "28b52ffd00006d00004240020610f0fb5f4204001000",
    "off0.bin": "28b52ffd0000450000080002002f430bae",
    "truncated_fse_huffman_weights": "28b52ffd00007d000012c00209113004380127f002d60300",
    "truncated_fse_sequence_table": "28b52ffd000020000061626364750000000194804444444444444400152a",
    "truncated_huff_state": "28b52ffd000055000072800104207e1f02aa00",
    "zeroSeq_extraneous": "28b52ffd00009500006848656c6c6f20576f726c64210a80000000",
}


def told(name, data):
    """What all of the frames give, or `None`."""
    if name in BROKEN:
        return "None"
    if name == "a copy from before the window":
        # The RFC has it wrong, and `libzstd` takes it where it still has all in memory.
        return "None"
    text = b""
    try:
        while data:
            pack = zstd.ZstdDecompressor()
            text += pack.decompress(data)
            if not pack.eof:
                return "None"
            data = pack.unused_data
    except zstd.ZstdError:
        return "None"
    return f"Some((len: {len(text)}, sum: {zlib.adler32(text):#010x}))"


def turned(data, text):
    """The bits of which another one is a file of the same text too, with windows of up to 8 MiB."""
    bits = []
    for bit in range(len(data) * 8):
        other = bytearray(data)
        other[bit // 8] ^= 1 << bit % 8
        pack = zstd.ZstdDecompressor(options={zstd.DecompressionParameter.window_log_max: 23})
        try:
            gives = pack.decompress(bytes(other))
        except zstd.ZstdError:
            continue
        if pack.eof and not pack.unused_data:
            assert gives == text
            bits.append(bit)
    return bits


def main():
    print("//! Made by `scripts/zstd.py`: what other programs packed.")
    print("@when(test) module\n\nuse core.build.test\nuse packed.Packed\n")
    whole({name: (data, zstd.decompress(data)) for name, data in WHOLE.items()})
    print("/// By the name of a short one, the bits that say nothing of the text: each may be another one.")
    print("pub comptime TURNED: &[(name: &Str, bits: &[usize])] = &[")
    for name, data in WHOLE.items():
        if len(data) < 100:
            print(f'    (name: "{name}", bits: &{turned(data, zstd.decompress(data))}),')
    print("]\n")
    print("/// Frames put together by hand, and samples of zstd, in base 16, and what they give where they are right.")
    print("pub comptime MADE: &[(name: &Str, hex: &Str, gives: Option<(len: usize, sum: u32)>)] = &[")
    for name, data in (MADE | {name: bytes.fromhex(text) for name, text in (SAMPLES | BROKEN).items()}).items():
        print(f'    (name: "{name}", hex: "{data.hex()}", gives: {told(name, data)}),')
    print("]\n")
    print("/// How long the levels 1, 3 and 9 of zstd make 2,000 lines of a log, and 40,000 grains.")
    for name, text in (("LOG", log(2000)), ("GRAIN", grain(40000))):
        lens = ", ".join(str(len(packed(text, level))) for level in (1, 3, 9))
        print(f"pub comptime {name}: Array<usize, 3> = [{lens}]")


if __name__ == "__main__":
    main()
