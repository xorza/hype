"""How archives are written for the tests."""

import base64
import gzip
import zlib


def stored(data):
    return base64.b64encode(gzip.compress(data, 9, mtime=0)).decode()


def quoted(text):
    return '"' + text.replace("\n", "\\n").replace('"', '\\"') + '"'


def show(name, rows):
    print(f"pub comptime {name}: &[Case] = &[")
    for title, (data, told) in rows.items():
        print(f"    Case(name: {quoted(title)}, packed: {quoted(stored(data))}, told: {quoted(told)}),")
    print("]\n")


def of(name, data=b"text", at="0.000000000", kind="F-"):
    """The line of a file."""
    return f"{kind} {name} {at} {len(data)} {zlib.adler32(data):08x}\n"
