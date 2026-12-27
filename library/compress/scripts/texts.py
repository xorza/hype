"""Texts to pack, and how a packed one is written for the tests."""

import base64
import textwrap
import zlib


def noise(count, seed=1):
    out = bytearray()
    for _ in range(count):
        seed = (seed * 1103515245 + 12345) & 0x7FFFFFFF
        out.append(seed >> 16 & 255)
    return bytes(out)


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


def lines(text):
    return "\n".join(f'        "{line}",' for line in textwrap.wrap(text, 100))


def whole(cases):
    """Each name's packed bytes and what they were."""
    print("pub comptime WHOLE: &[Packed] = &[")
    for name, (data, text) in cases.items():
        print(f'    Packed(name: "{name}", lines: &[\n{lines(base64.b64encode(data).decode())}\n    ], len: {len(text)}, sum: {zlib.adler32(text):#010x}),')
    print("]\n")
