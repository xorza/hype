#!/usr/bin/env python3
"""Writes `src/xz/test_data.hype`: what Python's `lzma` packed and what is put together here, and whether that takes it.

    library/compress/scripts/xz.py > library/compress/src/xz/test_data.hype
"""

import base64
import lzma
import struct
import zlib

from texts import WORDS, grain, log, noise, whole


def filters(preset=6, **options):
    return [{"id": lzma.FILTER_LZMA2, "preset": preset, **options}]


def packed(text, preset=6, check=lzma.CHECK_CRC64, **options):
    return lzma.compress(text, check=check, filters=filters(preset, **options))


def far(count):
    """The same lines again and again with others between, so what is copied is far away and near."""
    lines = log(300)
    return b"".join(b"%d: " % nth + lines[nth * 37 % 5000 :] + noise(9, nth) for nth in range(count))


WHOLE = {
    "nothing": packed(b""),
    "one byte": packed(b"a"),
    "stored": packed(noise(300)),
    "a byte over and over": packed(b"\0" * 1_000_000),
    "words, with a sum of 4 bytes": packed(WORDS, check=lzma.CHECK_CRC32),
    "words, with no sum": packed(WORDS, check=lzma.CHECK_NONE),
    "few literals": packed(bytes(65 + byte % 3 for byte in noise(200))),
    "grain": packed(grain(3000), lc=0),
    "a log at the first preset": packed(log(500), 0),
    "a log at the last": packed(log(500), 9 | lzma.PRESET_EXTREME),
    "a log by where each byte is": packed(log(300), lc=1, lp=3, pb=4),
    "a log with nothing of the byte before": packed(log(300), lc=0, lp=0, pb=0),
    "a small window": packed(far(140), 1, dict_size=65_536),
    "a window of 4 KiB": packed(log(300) * 2, 5, dict_size=4096),
}


def number(value):
    out = bytearray()
    while value >= 0x80:
        out.append(value & 0x7F | 0x80)
        value >>= 7
    return bytes(out) + bytes([value])


def fours(data):
    return data + bytes(-len(data) % 4)


def summed(data):
    return data + struct.pack("<I", zlib.crc32(data))


def chunks(text, **options):
    """Those of LZMA2 but for the 0 that ends them."""
    return lzma.compress(text, format=lzma.FORMAT_RAW, filters=filters(**options))[:-1]


def block(text, data=None, packed_len=None, length=None, window=8, filter_id=0x21, more=b""):
    """Its bytes with a sum of 4, how long they are without the zeros, and how many they give."""
    data = (chunks(text) if data is None else data) + b"\0"
    flags = (packed_len is not None) << 6 | (length is not None) << 7
    head = bytes([flags]) + b"".join(number(it) for it in (packed_len, length) if it is not None) + number(filter_id) + bytes([1, window]) + more
    head = fours(b"\0" + head)
    head = summed(bytes([len(head) // 4]) + head[1:])
    return fours(head + data)[: len(head)] + fours(data) + struct.pack("<I", zlib.crc32(text)), len(head) + len(data) + 4, len(text)


def stream(*blocks, sizes=None, count=None, back=None, kinds=b"\0\1", end_kinds=None):
    """Of blocks and an index of them, unless `sizes` says another."""
    sizes = [(size, length) for _, size, length in blocks] if sizes is None else sizes
    index = summed(fours(b"\0" + number(len(blocks) if count is None else count) + b"".join(number(size) + number(length) for size, length in sizes)))
    foot = struct.pack("<I", len(index) // 4 - 1 if back is None else back) + (end_kinds or kinds)
    head = b"\xfd7zXZ\0" + summed(kinds)
    return head + b"".join(data for data, _, _ in blocks) + index + struct.pack("<I", zlib.crc32(foot)) + foot + b"YZ"


TEXT = b"abcdefgh" * 9
DATA = chunks(TEXT)
TWICE = DATA + DATA
# It is the same behind whatever byte.
EVEN = chunks(TEXT, lc=0)
KEPT = b"\1\0\7abcdefgh"

MADE = {
    "a block": stream(block(TEXT)),
    "two blocks": stream(block(TEXT), block(WORDS)),
    "a block of nothing": stream(block(b"", b"")),
    "three blocks of which one is of nothing": stream(block(TEXT), block(b"", b""), block(TEXT)),
    "sizes that are right": stream(block(TEXT, packed_len=len(DATA) + 1, length=len(TEXT))),
    "a packed size that is too large": stream(block(TEXT, packed_len=len(DATA) + 2)),
    "a packed size that is too small": stream(block(TEXT, packed_len=len(DATA))),
    "a packed size of none": stream(block(b"", b"", packed_len=0)),
    "a size that is too large": stream(block(TEXT, length=len(TEXT) + 1)),
    "a size that is too small": stream(block(TEXT, length=len(TEXT) - 1)),
    "two parts that begin anew": stream(block(TEXT * 2, TWICE, length=len(TEXT) * 2)),
    "two parts that begin anew and less than is said": stream(block(TEXT * 2, TWICE, length=len(TEXT) * 2 + 1)),
    "two parts that begin anew and more than is said": stream(block(TEXT * 2, TWICE, length=len(TEXT))),
    "stored": stream(block(b"abcdefgh", KEPT)),
    "stored twice": stream(block(b"abcdefgh" * 2, KEPT + b"\2" + KEPT[1:])),
    "stored, anew twice": stream(block(b"abcdefgh" * 2, KEPT * 2)),
    "stored and first not anew": stream(block(b"abcdefgh", b"\2" + KEPT[1:])),
    "stored and then packed anew": stream(block(b"abcdefgh" + TEXT, KEPT + DATA)),
    "stored and then packed with no window anew": stream(block(b"abcdefgh" + TEXT, KEPT + b"\xc0" + EVEN[1:])),
    "stored and then packed by odds that there are not": stream(block(b"abcdefgh" + TEXT, KEPT + b"\xa0" + DATA[1:5] + DATA[6:])),
    "packed twice, the second by odds of its own": stream(block(TEXT * 2, EVEN + b"\xa0" + EVEN[1:5] + EVEN[6:])),
    "packed twice, the second by odds and in a way of its own": stream(block(TEXT * 2, EVEN + b"\xc0" + EVEN[1:])),
    "packed twice, the second by the odds of the first": stream(block(TEXT * 2, EVEN + b"\x80" + EVEN[1:5] + EVEN[6:])),
    "packed first with no window": stream(block(TEXT, b"\xc0" + DATA[1:])),
    "a chunk that gives less than its copy": stream(block(TEXT[:-1], DATA[:1] + (len(TEXT) - 2).to_bytes(2, "big") + DATA[3:])),
    "a chunk that gives more": stream(block(TEXT + b"a", DATA[:1] + len(TEXT).to_bytes(2, "big") + DATA[3:])),
    "a chunk of a byte more": stream(block(TEXT, DATA[:3] + (len(DATA) - 6).to_bytes(2, "big") + DATA[5:] + b"\0")),
    "a chunk that begins with no 0": stream(block(TEXT, DATA[:6] + b"\1" + DATA[7:])),
    "a kind of chunk that is none": stream(block(TEXT, b"\3" + DATA[1:])),
    "the largest kind that is none": stream(block(TEXT, b"\x7f" + DATA[1:])),
    "a window of 4 KiB and half as much": stream(block(TEXT, window=1)),
    "a head with zeros": stream(block(TEXT, more=bytes(5))),
    "no blocks": stream(),
    "an index of more blocks": stream(block(TEXT), count=2, sizes=[(len(DATA) + 17, len(TEXT))] * 2),
    "an index of fewer blocks": stream(block(TEXT), block(TEXT), count=1, sizes=[(len(DATA) + 17, len(TEXT))]),
    "an index with another size": stream(block(TEXT), sizes=[(block(TEXT)[1] + 1, len(TEXT))]),
    "an index with another length": stream(block(TEXT), sizes=[(block(TEXT)[1], len(TEXT) + 1)]),
    "an index of blocks in another order": stream(block(TEXT), block(WORDS), sizes=[block(WORDS)[1:], block(TEXT)[1:]]),
    "an end that says another index": stream(block(TEXT), back=2),
    "an end of another kind": stream(block(TEXT), end_kinds=b"\0\4"),
    "two streams": stream(block(TEXT)) + stream(block(WORDS)),
    "two streams with zeros between and behind": stream(block(TEXT)) + bytes(8) + stream(block(WORDS)) + bytes(4),
    "two streams with three zeros between": stream(block(TEXT)) + bytes(3) + stream(block(WORDS)),
    "two zeros behind": stream(block(TEXT)) + bytes(2),
    "zeros first": bytes(4) + stream(block(TEXT)),
    "something else behind": stream(block(TEXT)) + b"abcdefghijkl",
}

# What asks for something else than LZMA2 and the sums that are known here, or for what the format has no meaning for yet.
UNSUPPORTED = {
    "a window of a size that is none": stream(block(TEXT, window=41)),
    "a filter of another number": stream(block(TEXT, filter_id=0x22)),
    "a head that ends with something": stream(block(TEXT, more=b"\0\1")),
}

# Those of `tests/files` of XZ Utils 5.8, which are free for any use by 0BSD, but one that is long.
SAMPLES = {
    "bad-0-backward_size": "/Td6WFoAAAFpIt42AAAAABzfRCE1kcXGAAAAAAABWVo=",
    "bad-0-empty-truncated": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWQ==",
    "bad-0-footer_magic": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVg=",
    "bad-0-header_magic": "/Td6WFkAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVo=",
    "bad-0-index-1": "/Td6WFoAAAFpIt42AP////8eESKQQpkNAQAAAAABWVo=",
    "bad-0-nonempty_index": "/Td6WFoAAAFpIt42AAEAACu1hiCQQpkNAQAAAAABWVo=",
    "bad-0cat-alone": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVpdAAABAP//////////AIP/+///wAAAAA==",
    "bad-0cat-header_magic": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVr9N3pYWQAAAWki3jYAAAAAHN9EIZBCmQ0BAAAAAAFZWg==",
    "bad-0catpad-empty": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVoAAAAAAP03elhaAAABaSLeNgAAAAAc30QhkEKZDQEAAAAAAVla",
    "bad-0pad-empty": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVoAAAAAAA==",
    "bad-1-block_header-1": "/Td6WFoAAAFpIt42AQAhAQydYGIBAAVIZWxsbwoCAAZXb3JsZCEKAEOjohUAASQNMCjfr5BCmQ0BAAAAAAFZWg==",
    "bad-1-block_header-2": "/Td6WFoAAAFpIt42AcAEDYCXihIBAAVIZWxsbwoCAAZXb3JsZCEKAEOjohUAASQNMCjfr5BCmQ0BAAAAAAFZWg==",
    "bad-1-block_header-3": "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMzAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpkNAQAAAAABWVo=",
    "bad-1-block_header-4": "/Td6WFoAAAFpIt42BED//////////38hAQgAAGPiOnABAAxIZWxsbwpXb3JsZCEKAAAAAEOjohUAASkNfVZxGpBCmQ0BAAAAAAFZWg==",
    "bad-1-block_header-5": "/Td6WFoAAAFpIt42A8AADSEBCAAAAAAAqTRVIwEADEhlbGxvCldvcmxkIQoAAAAAQ6OiFQABJQ1xGcS2kEKZDQEAAAAAAVla",
    "bad-1-block_header-6": "/Td6WFoAAAFpIt42AMARDSEBCAAAAAAAf9456wEADEhlbGxvCldvcmxkIQoAAAAAQ6OiFQABJQ1xGcS2kEKZDQEAAAAAAVla",
    "bad-1-check-crc32-2": "/Td6WFoAAAFpIt42A8ARDSEBCAAAAAAAf9456wEADEhlbGxvCldvcmxkIQoAAAAAQ6Oi/wABJQ1xGcS2kEKZDQEAAAAAAVla",
    "bad-1-check-crc32": "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IUAAEkDTAo36+QQpkNAQAAAAABWVo=",
    "bad-1-check-crc64": "/Td6WFoAAATm1rRGAgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgDvLogRnT+WywABKA08Z2oDH7bzfQEAAAAABFla",
    "bad-1-check-sha256": (
        "/Td6WFoAAArh+wyhAgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgCOWTXn4TNozZaI/o9IoJVSk2dqAhViWCx+hI2v4T+wRwABQA2Thk6uGJtLmgEA"
        "AAAAClla"
    ),
    "bad-1-index-huge-uncomp": "/Td6WFoAAAD/EtlBAgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgAAASDWqtWq1arVqlVpyIJPDdNWNwMAAAAAAFla",
    "bad-1-lzma2-1": "/Td6WFoAAAD/EtlBAgAhAQgAAADYDyMTAgAFSGVsbG8KAgAGV29ybGQhCgAAASANNO2zywZynnoBAAAAAABZWg==",
    "bad-1-lzma2-10": "/Td6WFoAAAD/EtlBAsAQMCEBCADm1XiYAf//SGVsbG8KV29ybGQhCgABHDDa2CjgBnKeegEAAAAAAFla",
    "bad-1-lzma2-11": "/Td6WFoAAAD/EtlBA8AQDSEBDAAAAAAAV/dqnwEADEhlbGxvIFdvcmxkIQoAASANNO2zywZynnoBAAAAAABZWg==",
    "bad-1-lzma2-2": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMT4ADiALZdACYbykZnWvJ3uH2G2EHbBTXNg6V8EqUF25C9LxTTcXKWqIp9hFZxjWoimKuePZCALcdeDBJS0z8HCHsc"
        "pHfzE7gXwO6RgTmzh/D/ALNqUkHtLrDyZJekmp5joa4ZdA2p1Vts7rHgLNxh3Mudhs/h3Ap6gRRf0EDIfg2XRM61wvwsWQi/A4Dc10SOs9Qt3uUWIW5HgqwI"
        "WdjkZilh1dH6SWOQET4g0Kni1RSB2SPQj0OuRVU2aaoA4ADlAK0LAIzxnUAr0H0dme7k3GN0ZEakoEpkZbL2TsHIaJ8nVK27pjQ8d+wPLhuOQiflaL9g9As6"
        "8Jsx698/2K+lVZJGBVgiCY+oYAgLo+k+vLQW28ejosAW1RSnIugv6LTQdxfFi+Tyu2vW75qBNE4d3Ow25kRyvym1PAUxYGa6LAMP1kfGfYXUxV5OV3PDQWm+"
        "DYyctRWp59J4UUvVKdD5NRrFXfSMenDVXqgxV4DIpdjgAAAA+0dI2wABggPJAwAACwSO3j4wDYsCAAAAAAFZWg=="
    ),
    "bad-1-lzma2-3": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMT4ADiALZdACYbykZnWvJ3uH2G2EHbBTXNg6V8EqUF25C9LxTTcXKWqIp9hFZxjWoimKuePZCALcdeDBJS0z8HCHsc"
        "pHfzE7gXwO6RgTmzh/D/ALNqUkHtLrDyZJekmp5joa4ZdA2p1Vts7rHgLNxh3Mudhs/h3Ap6gRRf0EDIfg2XRM61wvwsWQi/A4Dc10SOs9Qt3uUWIW5HgqwI"
        "WdjkZilh1dH6SWOQET4g0Kni1RSB2SPQj0OuRVU2aaoAwADlAK0IAIzxnUAr0H0dme7k3GN0ZEakoEpkZbL2TsHIaJ8nVK27pjQ8d+wPLhuOQiflaL9g9As6"
        "8Jsx698/2K+lVZJGBVgiCY+oYAgLo+k+vLQW28ejosAW1RSnIugv6LTQdxfFi+Tyu2vW75qBNE4d3Ow25kRyvym1PAUxYGa6LAMP1kfGfYXUxV5OV3PDQWm+"
        "DYyctRWp59J4UUvVKdD5NRrFXfSMenDVXqgxV4DIpdjgAAAA+0dI2wABggPJAwAACwSO3j4wDYsCAAAAAAFZWg=="
    ),
    "bad-1-lzma2-4": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQA0TG9yZW0gaXBzdW0gZG9sb3Igc2l0IGFtZXQsIGNvbnNlY3RldHVyIGFkaXBpc2ljaW5nIAqgAZMBJAAymwls"
        "VNculWz59zfVHOJGAoJ1+0l2jXNTtv1t28rb2UQLsS6+E7a6qOLz7XVU3EEgzL82WyCZXQ8hoQajli23l5zwe/7iEowtUfDbdnd9pHvTlen7Beb1l49i6dsw"
        "u7RwPRZ4A3c6i3rVuPhKJyX1jqokFKYpKGsvc+ChcbR7pIBQQMrv27SV/bvBjI5gl9vLfyHtwBBxGn3LzQnQ2f9tgMBnfT/GlM9b3VER0cvUINcrhE6oRbtC"
        "eBpoQF8kXok6Nn3bmCjM+YPsMgYxR0c7bBz0YjRAsyi7VDbdeg4cNiU4WAb4FaPOGMj9lh5pKQPDvSfz54/bc7QrTzhYJL+DFDl+c+7+z8q98yFqKIDIjl2B"
        "x7wX0CyTtQiVug6Sgmau/7gDAAD7R0jbAAHzAskDAADf85AjPjANiwIAAAAAAVla"
    ),
    "bad-1-lzma2-5": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQA0TG9yZW0gaXBzdW0gZG9sb3Igc2l0IGFtZXQsIGNvbnNlY3RldHVyIGFkaXBpc2ljaW5nIAqAAZMBJAAymwls"
        "VNculWz59zfVHOJGAoJ1+0l2jXNTtv1t28rb2UQLsS6+E7a6qOLz7XVU3EEgzL82WyCZXQ8hoQajli23l5zwe/7iEowtUfDbdnd9pHvTlen7Beb1l49i6dsw"
        "u7RwPRZ4A3c6i3rVuPhKJyX1jqokFKYpKGsvc+ChcbR7pIBQQMrv27SV/bvBjI5gl9vLfyHtwBBxGn3LzQnQ2f9tgMBnfT/GlM9b3VER0cvUINcrhE6oRbtC"
        "eBpoQF8kXok6Nn3bmCjM+YPsMgYxR0c7bBz0YjRAsyi7VDbdeg4cNiU4WAb4FaPOGMj9lh5pKQPDvSfz54/bc7QrTzhYJL+DFDl+c+7+z8q98yFqKIDIjl2B"
        "x7wX0CyTtQiVug6Sgmau/7gDAAD7R0jbAAHzAskDAADf85AjPjANiwIAAAAAAVla"
    ),
    "bad-1-lzma2-6": "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAwAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpkNAQAAAAABWVo=",
    "bad-1-lzma2-7": (
        "/Td6WFoAAATm1rRGAgAhAQgAAADYDyMT4AHIAVddACYbykZnWvJ3uH2G2EHbBTXNg6V8EqUF25C9LxTTcRJ8Tc0RqeNlAS6GSYaSQjJSlC4QX7eOj/31G8Ym"
        "AfCzu7tuxXqW4d/INMP1T4MGKFGBZPmAanFH0OKm1g1kMc+KMGL7czVKEAXEzu+0/tOFNuDpZ8DwtaEeUlhU3UBW+JvzWfHW4HoGVjw9vRWBuzrrhQ4SqrFg"
        "WWy+QI6NrgGWKHoTcTxThzWTuuIl6rU1rlBOvuDdDLqKw/AkF/bw5MzbvScrt6vBlWKwv4CVqAgCf9HWK3eNHG7OpdnaXdPmi7XneUGm0559J7xJmYUL8Q5F"
        "Hvsq99cOfM/w9FJIGHsRS/G5qYHpJwo3w1W9tFXbrbffeZ9GtZVLeXsR2S0T4wjVoYSgQTtuEdM2+XpVVBDfBuFM11dJvWZpfRug4YNoCB2g/TSGng3BIBtl"
        "dd07X3PKwoP//+hqUdgAALIHROkXM0uEAAHzAskDAADf85AjscRn+wIAAAAABFla"
    ),
    "bad-1-lzma2-8": (
        "/Td6WFoAAATm1rRGAgAhAQgAAADYDyMT4AC7AKFdACYbykZnWvJ3uH2G2EHbBTXNg6V8EqUF25C9LxTTcXKWqIp9hFZxjWoimKuePZCALcdeDBJS0z8HCHsc"
        "pHfzE7gXwO6Rc8q8z+s0ZqxIm2nZkweuzlCvaAkvW4gfwgiiLFhFsP9iCevu22NPb+DzH88SN5iWTvbysvtur0QC4iLe1eY0lzmjRS+umS95aY/pN4lI/sx+"
        "6qkorcPm3LnaqhZ+AQAmbGFib3JpcyBuaXNpIHV0IGFsaXF1aXAgZXggZWEgY29tbW9kbyAKoADlAL0AMZvKGcVU7LZU57F9xFeebImtSm0W2DwFlBAWmTgh"
        "o7nFgP/87tTVP92M1z2PduyIqjKrZdQ47/f5ir/3+KVW123XP4ULnj/iR2giCAU1uEFy+du+t46Gv0NLjg1DL0Fp32EMxOg3CErewnYWuEhOnrlTUB8zg+gp"
        "oGfIZjp/IhJi+0fkvPRRDxWISdjKCyWLXuja/TjAzkxzG//Qm+hMtxP4N5ni2pwvteq4pY3qV4KbJcr79ogKm99BA24AAAAAsgdE6RczS4QAAaoDyQMAAFCD"
        "cTWxxGf7AgAAAAAEWVo="
    ),
    "bad-1-lzma2-9": "/Td6WFoAAAFpIt42A8AUDSEBCAAAAAAAOxUQDQEADEhlbGxvCldvcmxkIQoC//94Q6OiFQABKA08Z2oDkEKZDQEAAAAAAVla",
    "bad-1-powerpc-1": "/Td6WFoAAAFpIt42AwEFBBUAAAAhAQgAPEbOkwEAA0hVVRUAEtpYpQABHARvLJzBkEKZDQEAAAAAAVla",
    "bad-1-stream_flags-1": "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo368qE5CUAQAAAAACWVo=",
    "bad-1-stream_flags-2": "/Td6WFoAAAFpIt52AgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpkNAQAAAAABWVo=",
    "bad-1-stream_flags-3": "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpgNAQAAAAABWVo=",
    "bad-1-vli-1": "/Td6WFoAAAFpIt42A4CNACEBCAAAAAAAoEipFwEADEhlbGxvCldvcmxkIQoAAAAAQ6OiFQABJQ1xGcS2kEKZDQEAAAAAAVla",
    "bad-1-vli-2": "/Td6WFoAAAFpIt42BICNgICAgICAgIABIQEIANJk8FwBAAxIZWxsbwpXb3JsZCEKAAAAAEOjohUAASkNfVZxGpBCmQ0BAAAAAAFZWg==",
    "bad-2-compressed_data_padding": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAAABFjWWMQIAIQEIAAAA2A8jEwEABldvcmxkIQoAAN3RylMAAhoGGwcAAAbc510+MA2LAgAAAAAB"
        "WVo="
    ),
    "bad-2-index-1": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAAAAFjWWMQIAIQEIAAAA2A8jEwEABldvcmxkIQoAAN3RylMAAhsGGgcAAMZoBy4+MA2LAgAAAAAB"
        "WVo="
    ),
    "bad-2-index-2": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAAAAFjWWMQIAIQEIAAAA2A8jEwEABldvcmxkIQoAAN3RylMAAhoNGwAAAJL7eC8+MA2LAgAAAAAB"
        "WVo="
    ),
    "bad-2-index-3": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAAAAFjWWMQIAIQEIAAAA2A8jEwEABldvcmxkIQoAAN3RylMAAhoGGwcAAZDs4Co+MA2LAgAAAAAB"
        "WVo="
    ),
    "bad-2-index-4": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAAAAFjWWMQIAIQEIAAAA2A8jEwEABldvcmxkIQoAAN3RylMAAhoGGwcAAAbc51w+MA2LAgAAAAAB"
        "WVo="
    ),
    "bad-2-index-5": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAAAAFjWWMQIAIQEIAAAA2A8jEwEABldvcmxkIQoAAN3RylMAAjUGAAcAAHu7BSw+MA2LAgAAAAAB"
        "WVo="
    ),
    "bad-3-index-uncomp-overflow": (
        "/Td6WFoAAAFpIt42AgAhAQwAAACPmEGcAQAFSGVsbG8KAAAAFjWWMQIAIQEMAAAAj5hBnAEABFdvcmxkAAAAAEc+tvsCACEBDAAAAI+YQZwBAAEhCgAAAALu"
        "ky0AAxr//////////38Z//////////9/FgIyic40KHKcEAYAAAAAAVla"
    ),
    "good-0-empty": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVo=",
    "good-0cat-empty": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVr9N3pYWgAAAWki3jYAAAAAHN9EIZBCmQ0BAAAAAAFZWg==",
    "good-0catpad-empty": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVoAAAAA/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVo=",
    "good-0pad-empty": "/Td6WFoAAAFpIt42AAAAABzfRCGQQpkNAQAAAAABWVoAAAAA",
    "good-1-3delta-lzma2": (
        "/Td6WFoAAATm1rRGBAMDAQADAQEDAQIhAQgAALwVZcYBAchMI7eE4glxT/q6ofdRYwisrvJYQg1m7qgBzWAuiFjXbts9JgAF8fuvNGcXwJ8/+fwNDgOk5q9p"
        "sWKeR5dDwy9Ho6P1BFrAmz0BzFs6+rPCTJ1PV/27r1P/Bv/1p1FepJxjtLRi90egUG6v4wtSw6c3wFRJAbm0/ztfBK+7KMz/hGRxvjA/1VswqWF/pidTtb8A"
        "Uz37urNeu/mBSbt0qaFO/bymTPG/VGbvpK1RIOMP7gwCpGM7/6jHVgKv3bFQwWf3S++0WkcGt1+jTarjF2W7qDAGtVJgp/TxFxX5Qa23OhW46p9mx1HRYRnt"
        "CLz/W3Hxb3pnjgWmVZpx/pyiBF1g+6e28k5RvgfqUMKnSPse+O4R/Qae6bVmdJ4sVL+3VOIRCbZWMAmp0P4sXgyqWZZnBam7OLBGYA+srjfATGWuiFy/vELh"
        "e8E1SvW+oxZiNAKrtVsDA5/sf4bRZt88F+wKuEo8FLpflzgKwbxP8BGuNlEKt5pMMfD8p+e4WMT5OrX8p65aFgeo4JZfuGmlnVW2+wdLtJoHbkvoUxad/rG6"
        "UvK/751ewlboXfsEoltT/beqW7E2VgvBV4tRuwUKSVT5jRfNuUHdvAQ0AAAAALIHROkXM0uEAAHpA8kDAACS+728scRn+wIAAAAABFla"
    ),
    "good-1-arm64-lzma2-1": (
        "/Td6WFoAAAFpIt42AgEKACEBCACi2H7x4CF/AcNuAABoI4hxY8KPUwrmsd/Qiq4bobB4qyhDE15/5JfFac/BCs3aiS46nvKsT4PcebULw/vx+BQUuqH2wxGX"
        "nlNxemtN3n+rtYEZ0oezjlnMrTL1c5qQDZl9RlVSoBUD5xzwl0+vwYvKK3ZjxtPcaNm/BCAaHYAlKIMwMqNk5CbdwBbWi7ARN4i94tm8LbdFPMpaD6ommJ25"
        "+BijVc2uAjAn8mKoDQ0gTbGAqkiSfJiZWo4PX/hYfl95NvPYPO8D1FAqt8k6PKbrM4rX+4y+MdN2ci5riR8ndOEC910eWeBv4d3M+ZDLJ1mgo2+Wc4LPTXEh"
        "Hk6/z9Apss9WbiGPyHeV62rvPNwAdrCUY3CMlF9/H4P5H85kT0W9+BNaeAwa3+QL3LoHM+xTqfsx5czDh5WQ9ZOOAu7jVqb506N4pQgkvB4qqZl4S+i7c0fO"
        "CAxaAc7hxZ2F3NQZWbU9r/Wkz2YS/Vv+Cnru92GBCgYJXcsQxW9oT+3tl8c3H95tLcImoOaUGAbDqMAPTOMcCpsD9xC2gauKXa4MqqirsWVVfzNS9iMPrCGk"
        "xfFEneC3OW0tSCCMgVFQYO+hAHHZ47VP/Ve2DvxASNMAAKB84dQAAdsDgEMAAEPHiWM+MA2LAgAAAAABWVo="
    ),
    "good-1-arm64-lzma2-2": (
        "/Td6WFoAAAFpIt42AwEKBADw//8hAQgAZ3RAHOAhfwGmbgAAPx7s+smL4OPU5ex1i2IB0bmuF7PhAYKxiDaWfNNeYBRS49eZDU4mNy6q8q5Jk/jPSACviP4F"
        "V+dcuIWqOBhJbTXHZMXVGauZBY9kKVs54wrAHOZp9HrMCgbd5SZTyamvL0QiPeWWO0BQ5QDh844CEKenP0MiLcGqLzra571y1IbWFiI14y1PBfPmNha1mG1W"
        "ZUdmDzWTov7gLzSt6TQFeU2KEPHa86fI1yTsKdd73DnlrDDnPY/CM2pjUwrW8EW6kv8xzD9Vb+jH8Pycou9LbM9n2a98Hbg5+0jGDX2Xc7lYGCBRhvFw1n47"
        "qvsrDpqZJlhxiuZp83ne3nTthk2h/t+JSJjf+V1LBxsjIFHBecKJcJ2mWTL0prRhu7SepNdrhHNyAz+H4xdnw/mb2kzLahyshfSTvmp2bLEO2jx1cZfoIiuw"
        "HzKJEBlY+PjCbZt0B+VPXwzwBkh3WNU+1NFYvRjmzyLXlKnSINUG4htX+Q2lAlxBjgy/HXjjaKGGNs4Oyya9SHMtqJ0qp0ApyufHxFeLquOPxlSBtBoET24i"
        "d5xa3xPQAAAAAKB84dQAAcIDgEMAABCUUEc+MA2LAgAAAAABWVo="
    ),
    "good-1-block_header-1": "/Td6WFoAAAFpIt42A8ARDSEBCAAAAAAAf9456wEADEhlbGxvCldvcmxkIQoAAAAAQ6OiFQABJQ1xGcS2kEKZDQEAAAAAAVla",
    "good-1-block_header-2": "/Td6WFoAAAFpIt42AkARIQEIAAA6TIjhAQAMSGVsbG8KV29ybGQhCgAAAABDo6IVAAEhDXXcqNKQQpkNAQAAAAABWVo=",
    "good-1-block_header-3": "/Td6WFoAAAFpIt42AoANIQEIAABREYFZAQAMSGVsbG8KV29ybGQhCgAAAABDo6IVAAEhDXXcqNKQQpkNAQAAAAABWVo=",
    "good-1-check-crc32": "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpkNAQAAAAABWVo=",
    "good-1-check-crc64": "/Td6WFoAAATm1rRGAgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgDvLogRnT+WygABKA08Z2oDH7bzfQEAAAAABFla",
    "good-1-check-none": "/Td6WFoAAAD/EtlBAgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgAAASANNO2zywZynnoBAAAAAABZWg==",
    "good-1-check-sha256": (
        "/Td6WFoAAArh+wyhAgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgCOWTXn4TNozZaI/o9IoJVSk2dqAhViWCx+hI2v4T+wRgABQA2Thk6uGJtLmgEA"
        "AAAAClla"
    ),
    "good-1-empty-bcj-lzma2": "/Td6WFoAAAFpIt42AgEFACEBAAB/4PHIAAAAAAAAAAAAAREAO5Zfc5BCmQ0BAAAAAAFZWg==",
    "good-1-lzma2-1": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMT4ADiALZdACYbykZnWvJ3uH2G2EHbBTXNg6V8EqUF25C9LxTTcXKWqIp9hFZxjWoimKuePZCALcdeDBJS0z8HCHsc"
        "pHfzE7gXwO6RgTmzh/D/ALNqUkHtLrDyZJekmp5joa4ZdA2p1Vts7rHgLNxh3Mudhs/h3Ap6gRRf0EDIfg2XRM61wvwsWQi/A4Dc10SOs9Qt3uUWIW5HgqwI"
        "WdjkZilh1dH6SWOQET4g0Kni1RSB2SPQj0OuRVU2aaoAwADlAK0LAIzxnUAr0H0dme7k3GN0ZEakoEpkZbL2TsHIaJ8nVK27pjQ8d+wPLhuOQiflaL9g9As6"
        "8Jsx698/2K+lVZJGBVgiCY+oYAgLo+k+vLQW28ejosAW1RSnIugv6LTQdxfFi+Tyu2vW75qBNE4d3Ow25kRyvym1PAUxYGa6LAMP1kfGfYXUxV5OV3PDQWm+"
        "DYyctRWp59J4UUvVKdD5NRrFXfSMenDVXqgxV4DIpdjgAAAA+0dI2wABggPJAwAACwSO3j4wDYsCAAAAAAFZWg=="
    ),
    "good-1-lzma2-2": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMT4ADiALZdACYbykZnWvJ3uH2G2EHbBTXNg6V8EqUF25C9LxTTcXKWqIp9hFZxjWoimKuePZCALcdeDBJS0z8HCHsc"
        "pHfzE7gXwO6RgTmzh/D/ALNqUkHtLrDyZJekmp5joa4ZdA2p1Vts7rHgLNxh3Mudhs/h3Ap6gRRf0EDIfg2XRM61wvwsWQi/A4Dc10SOs9Qt3uUWIW5HgqwI"
        "WdjkZilh1dH6SWOQET4g0Kni1RSB2SPQj0OuRVU2aaoAoADlAK8AjPGdQH2CTyRyFPGdhMtaMmyXakCDi/CvMcK0ZW+J/fvYi1RBghZUEtFN1YbFwFr6SWOR"
        "Ef7/9Y8UAoVheThKS09BY/iHLyzm4ukxj4sU06F+gehVAu8hMaJ7BcwfpGDngaqn2XiC5hiyqxyqGS/ChxTF2cs/0BimzSpLXajHXwFnKEws5MzVUp6TAn4Q"
        "XfUDsZgvJu2Ge1Z/E3lYj0QQ2dkPluk7v7W42ivh1oHxyQAA+0dI2wABgwPJAwAArtfSFT4wDYsCAAAAAAFZWg=="
    ),
    "good-1-lzma2-3": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQA0TG9yZW0gaXBzdW0gZG9sb3Igc2l0IGFtZXQsIGNvbnNlY3RldHVyIGFkaXBpc2ljaW5nIArAAZMBJF0AMpsJ"
        "bFTXLpVs+fc31RziRgKCdftJdo1zU7b9bdvK29lEC7EuvhO2uqji8+11VNxBIMy/NlsgmV0PIaEGo5Ytt5ec8Hv+4hKMLVHw23Z3faR705Xp+wXm9ZePYunb"
        "MLu0cD0WeAN3Oot61bj4Sicl9Y6qJBSmKShrL3PgoXG0e6SAUEDK79u0lf27wYyOYJfby38h7cAQcRp9y80J0Nn/bYDAZ30/xpTPW91REdHL1CDXK4ROqEW7"
        "QngaaEBfJF6JOjZ925gozPmD7DIGMUdHO2wc9GI0QLMou1Q23XoOHDYlOFgG+BWjzhjI/ZYeaSkDw70n8+eP23O0K084WCS/gxQ5fnPu/s/KvfMhaiiAyI5d"
        "gce8F9Ask7UIlboOkoJmrv+4AwD7R0jbAAH0AskDAABnw5U+PjANiwIAAAAAAVla"
    ),
    "good-1-lzma2-4": (
        "/Td6WFoAAATm1rRGAgAhAQgAAADYDyMT4AC7AKFdACYbykZnWvJ3uH2G2EHbBTXNg6V8EqUF25C9LxTTcXKWqIp9hFZxjWoimKuePZCALcdeDBJS0z8HCHsc"
        "pHfzE7gXwO6Rc8q8z+s0ZqxIm2nZkweuzlCvaAkvW4gfwgiiLFhFsP9iCevu22NPb+DzH88SN5iWTvbysvtur0QC4iLe1eY0lzmjRS+umS95aY/pN4lI/sx+"
        "6qkorcPm3LnaqhZ+AQAmbGFib3JpcyBuaXNpIHV0IGFsaXF1aXAgZXggZWEgY29tbW9kbyAKwADlAL1dADGbyhnFVOy2VOexfcRXnmyJrUptFtg8BZQQFpk4"
        "IaO5xYD//O7U1T/djNc9j3bsiKoyq2XUOO/3+Yq/9/ilVtdt1z+FC54/4kdoIggFNbhBcvnbvreOhr9DS44NQy9Bad9hDMToNwhK3sJ2FrhITp65U1AfM4Po"
        "KaBnyGY6fyISYvtH5Lz0UQ8ViEnYygsli17o2v04wM5Mcxv/0JvoTLcT+DeZ4tqcL7XquKWN6leCmyXK+/aICpvfQQNuAAAAsgdE6RczS4QAAasDyQMAAPVQ"
        "Lf6xxGf7AgAAAAAEWVo="
    ),
    "good-1-lzma2-5": "/Td6WFoAAAFpIt42AgAhARAAAACocI6GAAAAAAAAAAAAAREAO5Zfc5BCmQ0BAAAAAAFZWg==",
    "good-2-lzma2": (
        "/Td6WFoAAAFpIt42AgAhAQgAAADYDyMTAQAFSGVsbG8KAAAAFjWWMQIAIQEIAAAA2A8jEwEABldvcmxkIQoAAN3RylMAAhoGGwcAAAbc510+MA2LAgAAAAAB"
        "WVo="
    ),
    "unsupported-block_header": "/Td6WFoAAAFpIt42AgAhAQgAAAFOPyRkAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpkNAQAAAAABWVo=",
    "unsupported-check": "/Td6WFoAAALTc9evAgAhAQgAAADYDyMTAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo368qE5CUAQAAAAACWVo=",
    "unsupported-filter_flags-1": "/Td6WFoAAAFpIt42AgB/AAAAAAAAZ3PdAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpkNAQAAAAABWVo=",
    "unsupported-filter_flags-2": "/Td6WFoAAAFpIt42AgADAf8AAAD7hfZCAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpkNAQAAAAABWVo=",
    "unsupported-filter_flags-3": "/Td6WFoAAAFpIt42AgEhAQghAQjIkRubAQAFSGVsbG8KAgAGV29ybGQhCgBDo6IVAAEkDTAo36+QQpkNAQAAAAABWVo=",
}
# Of filters that are none here, and of a sum that none knows, which others take unchecked.
OTHERS = ("unsupported-check", "good-1-3delta-lzma2", "good-1-arm64-lzma2-1", "good-1-arm64-lzma2-2", "good-1-check-sha256", "good-1-empty-bcj-lzma2")


def unpacked(data):
    """What all of the streams give, or `None`. Python itself goes no further than zeros behind one."""
    text = b""
    try:
        while True:
            pack = lzma.LZMADecompressor(lzma.FORMAT_XZ)
            text += pack.decompress(data)
            if not pack.eof:
                return None
            data = pack.unused_data.lstrip(b"\0")
            if (len(pack.unused_data) - len(data)) % 4 != 0:
                return None
            if not data:
                return text
    except (lzma.LZMAError, EOFError):
        return None


def told(name, data):
    text = None if name in OTHERS else unpacked(data)
    return "None" if text is None else f"Some((len: {len(text)}, sum: {zlib.adler32(text):#010x}))"


def main():
    print("//! Made by `scripts/xz.py`: what other programs packed.")
    print("@when(test || bench) module\n\nuse core.build.{bench, test}\nuse packed.Packed\n")
    whole({name: (data, lzma.decompress(data)) for name, data in WHOLE.items()})
    print("/// Files put together by hand, and samples of XZ Utils, in base 16, and what they give where they are right.")
    print("pub comptime MADE: &[(name: &Str, hex: &Str, gives: Option<(len: usize, sum: u32)>)] = &[")
    for name, data in (MADE | {name: base64.b64decode(text) for name, text in SAMPLES.items()}).items():
        print(f'    (name: "{name}", hex: "{data.hex()}", gives: {told(name, data)}),')
    print("]\n")
    print("/// Those that are `Unsupported`.")
    print("pub comptime UNSUPPORTED: &[&Str] = &[")
    others = {name: base64.b64decode(SAMPLES[name]) for name in SAMPLES if name in OTHERS or name.startswith("unsupported")}
    for data in (UNSUPPORTED | others).values():
        print(f'    "{data.hex()}",')
    print("]")


if __name__ == "__main__":
    main()
