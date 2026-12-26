#!/usr/bin/env python3
"""Writes `src/tar/test_data.hype`: archives of GNU tar, `bsdtar` and Python, and ones put together here, with what is in each.

    library/archive/test_data/tar.py > library/archive/src/tar/test_data.hype
"""

import base64
import gzip
import io
import os
import subprocess
import tarfile
import tempfile
import zlib

LONG = "a folder of a long name/" + "another/" * 12 + "the file.txt"
LONGEST = "/".join("abcdefghij" * 9 for _ in range(3)) + "/end"
AT = 1_700_000_000

# Kind, name, bytes or where it leads, whether it is a program, and its time in nanoseconds.
SHORT = [
    ("D", "tree", b"", True, AT * 10**9),
    ("F", "tree/empty", b"", False, AT * 10**9),
    ("F", "tree/a block", b"0123456789abcdef" * 32, False, AT * 10**9),
    ("F", "tree/a block and a byte", b"0123456789abcdef" * 32 + b"!", False, 0),
    ("F", "tree/run", b"#!/bin/sh\necho hello\n", True, AT * 10**9),
    ("L", "tree/link", "run", True, AT * 10**9),
    ("S", "tree/same", "tree/run", True, AT * 10**9),
]
WHOLE = SHORT + [
    ("F", "tree/" + LONG, b"far down", False, AT * 10**9),
    ("F", "tree/" + LONGEST, b"farther", False, AT * 10**9),
    ("L", "tree/leads far", LONG, True, AT * 10**9),
    ("F", "tree/größe 文.txt", b"other letters", False, AT * 10**9),
    ("F", "tree/exact", b"to a nanosecond", False, AT * 10**9 + 123_456_789),
    ("F", "tree/early", b"before 1970", False, -1_500_000_000),
]


def on_disk(root, tree):
    for kind, name, data, runs, at in tree:
        path = os.path.join(root, name)
        os.makedirs(path if kind == "D" else os.path.dirname(path), exist_ok=True)
        if kind == "F":
            with open(path, "wb") as file:
                file.write(data)
            os.chmod(path, 0o755 if runs else 0o644)
        elif kind == "L":
            os.symlink(data, path)
        elif kind == "S":
            os.link(os.path.join(root, data), path)
    for _, name, _, _, at in tree[::-1]:
        os.utime(os.path.join(root, name), ns=(at, at), follow_symlinks=False)


def by_program(tree, *command):
    with tempfile.TemporaryDirectory() as root:
        on_disk(root, tree)
        names = "".join(name + "\n" for _, name, _, _, _ in tree)
        more = ["--no-recursion"]
        return subprocess.run([*command, "-C", root, "-cf", "-", *more, "-T", "-"], input=names.encode(), capture_output=True, check=True).stdout


def by_python(tree, form):
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w", format=form) as archive:
        for kind, name, data, runs, at in tree:
            info = tarfile.TarInfo(name)
            info.type = {"F": tarfile.REGTYPE, "D": tarfile.DIRTYPE, "L": tarfile.SYMTYPE, "S": tarfile.LNKTYPE}[kind]
            info.mode = 0o755 if runs else 0o644
            info.mtime = at // 10**9
            if kind == "F":
                info.size = len(data)
                archive.addfile(info, io.BytesIO(data))
            else:
                info.linkname = data or ""
                archive.addfile(info)
    return out.getvalue()


def lines(tree, whole_seconds):
    """What the test tells of each entry."""
    out = []
    for kind, name, data, runs, at in tree:
        if whole_seconds:
            at = at // 10**9 * 10**9
        led = f" -> {data}" if kind in "LS" else ""
        held = data if kind == "F" else b""
        out.append(f"{kind}{'x' if runs or kind == 'L' else '-'} {name}{led} {at // 10**9}.{at % 10**9:09} {len(held)} {zlib.adler32(held):08x}\n")
    return "".join(out)


GNU = ("tar", "--owner=0", "--group=0")
BSD = ("bsdtar", "--uid", "0", "--gid", "0")
# Of each, whether it leaves out what is below a second.
PROGRAMS = {
    "GNU tar, v7": (by_program(SHORT, *GNU, "--format=v7"), SHORT, True),
    "GNU tar, oldgnu": (by_program(WHOLE, *GNU, "--format=oldgnu"), WHOLE, True),
    "GNU tar, gnu": (by_program(WHOLE, *GNU, "--format=gnu"), WHOLE, True),
    "GNU tar, ustar": (by_program(SHORT, *GNU, "--format=ustar"), SHORT, True),
    "GNU tar, posix": (by_program(WHOLE, *GNU, "--format=posix"), WHOLE, False),
    "bsdtar, ustar": (by_program(SHORT, *BSD, "--format=ustar"), SHORT, True),
    # It writes the time of the last, which is 1.5 s before 1970, as -2.5, where POSIX and GNU have -1.5.
    "bsdtar, pax": (by_program(WHOLE[:-1], *BSD, "--format=pax"), WHOLE[:-1], False),
    "bsdtar, gnutar": (by_program(WHOLE[:-1], *BSD, "--format=gnutar"), WHOLE[:-1], True),
    "Python, ustar": (by_python(SHORT, tarfile.USTAR_FORMAT), SHORT, True),
    "Python, gnu": (by_python(WHOLE[:-2], tarfile.GNU_FORMAT), WHOLE[:-2], True),
    # Without the times that it has as a `float` alone.
    "Python, pax": (by_python(WHOLE[:-2], tarfile.PAX_FORMAT), WHOLE[:-2], False),
}


def head(name="a", kind=b"0", size=0, magic=b"ustar\00000", prefix=b"", link=b"", mode=b"0000644", at=b"00000000000", signed=False, **fields):
    size = size if isinstance(size, bytes) else b"%011o" % size
    name = name if isinstance(name, bytes) else name.encode()
    block = bytearray(512)
    places = {0: name, 100: mode, 108: b"0000000", 116: b"0000000", 124: size, 136: at, 156: kind, 157: link, 257: magic, 345: prefix}
    for place, value in places.items():
        block[place : place + len(value)] = value
    block[148:156] = b" " * 8
    total = sum(byte - 256 if signed and byte > 127 else byte for byte in block)
    block[148:156] = fields.get("total", b"%06o\0 " % total)
    return bytes(block)


def padded(data):
    return data + bytes(-len(data) % 512)


def file(name="a", data=b"text", **more):
    return head(name, size=more.pop("size", len(data)), **more) + padded(data)


def pax(*pairs, kind=b"x"):
    text = b""
    for key, value in pairs:
        value = value if isinstance(value, bytes) else value.encode()
        rest = len(key) + len(value) + 3
        count = next(it for it in range(rest, rest + 9) if rest + len(str(it)) == it)
        text += b"%d %s=%s\n" % (count, key.encode(), value)
    return head("././@PaxHeader", kind, len(text)) + padded(text)


def raw(text):
    return head("././@PaxHeader", b"x", len(text)) + padded(text)


def gnu(kind, text):
    return head("././@LongLink", kind, len(text) + 1, magic=b"ustar  \0") + padded(text + b"\0")


END = bytes(1024)
ZERO = "0.000000000"
A = f"F- a {ZERO} 4 {zlib.adler32(b'text'):08x}\n"
INNER = file("inner", b"text") + END


def of(name, data=b"text", at=ZERO, kind="F-"):
    return f"{kind} {name} {at} {len(data)} {zlib.adler32(data):08x}\n"


# What each gives, up to its end or to what is wrong.
MADE = {
    "one file": (file() + END, A + "end"),
    "nothing": (END, "end"),
    "no byte": (b"", "cut short"),
    "one block of zeros": (file() + bytes(512), A + "cut short"),
    "no end": (file(), A + "cut short"),
    "a file behind one block of zeros": (file() + bytes(512) + file() + END, A + "malformed 1024"),
    "zeros behind the end": (file() + END + bytes(700), A + "end"),
    "something behind the end": (file() + END + bytes(700) + file(), A + "malformed 2748"),
    # Of CVE-2025-62518: who believes the head reads the inner archive as a part of this one.
    "a size in the lines, and none in the head": (pax(("size", str(len(INNER)))) + file("nested", INNER, size=0) + file("b") + END, of("nested", INNER) + of("b") + "end"),
    "a size in the lines, and more in the head": (pax(("size", "4")) + file(size=9999) + END, A + "end"),
    "a name in the lines": (pax(("path", "b")) + file() + END, of("b") + "end"),
    "a name in the lines twice": (pax(("path", "b"), ("path", "c")) + file() + END, of("c") + "end"),
    "a name in the lines is of one file": (pax(("path", "b")) + file() + file() + END, of("b") + A + "end"),
    "lines that say nothing": (raw(b"") + file() + END, A + "end"),
    "a line that says something else": (pax(("comment", "of git"), ("SCHILY.fflags", "x=y")) + file() + END, A + "end"),
    "lines of all files": (pax(("mtime", "7"), ("comment", "0123456789"), kind=b"g") + file() + file("b") + END, of("a", at="7.000000000") + of("b", at="7.000000000") + "end"),
    "lines of all files, and of one": (pax(("mtime", "7"), kind=b"g") + pax(("mtime", "8")) + file() + file("b") + END, of("a", at="8.000000000") + of("b", at="7.000000000") + "end"),
    "lines of all files twice": (pax(("mtime", "7"), ("path", "c"), kind=b"g") + pax(("mtime", "8"), kind=b"g") + file() + END, of("c", at="8.000000000") + "end"),
    "lines of all files behind lines of one": (pax(("mtime", "8")) + pax(("mtime", "7"), kind=b"g") + file() + END, "malformed 1024"),
    "a time with more digits than are kept": (pax(("mtime", "1.0000000019")) + file() + END, of("a", at="1.000000001") + "end"),
    "a time less than a second before 1970": (pax(("mtime", "-0.25")) + file() + END, of("a", at="-1.750000000") + "end"),
    "a whole time before 1970": (pax(("mtime", "-3")) + file() + END, of("a", at="-3.000000000") + "end"),
    "a time that is none": (pax(("mtime", "1.2.3")) + file() + END, "malformed 0"),
    "a time of nothing": (pax(("mtime", "")) + file() + END, "malformed 0"),
    "a size below zero": (pax(("size", "-1")) + file() + END, "malformed 0"),
    "a size of 2^63": (pax(("size", str(1 << 63))) + file() + END, "malformed 0"),
    "a name of nothing": (pax(("path", "")) + file() + END, "malformed 0"),
    "a name with a zero": (pax(("path", "b\0c")) + file() + END, "malformed 0"),
    "a name in the lines that is no UTF-8": (pax(("path", b"b\xff")) + file() + END, "NameCoding"),
    "a name in the head that is no UTF-8": (file(b"b\xff") + END, "NameCoding"),
    "no name at all": (file("") + END, "malformed 0"),
    "a line that is too long": (raw(b"99 path=b\n") + file() + END, "malformed 0"),
    "a line that is too short": (raw(b"9 path=b\n") + file() + END, of("b") + "end"),
    "a line that ends elsewhere": (raw(b"8 path=b\n") + file() + END, "malformed 0"),
    "a line of no length": (raw(b"0 path=b\n") + file() + END, "malformed 0"),
    "a line with no number": (raw(b" path=b\n") + file() + END, "malformed 0"),
    "a line with no value": (raw(b"7 path\n") + file() + END, "malformed 0"),
    "zeros behind the lines": (raw(b"9 path=b\n\0\0") + file() + END, "malformed 0"),
    "lines and no file": (pax(("path", "b")) + END, "malformed 1024"),
    "two times lines that say other things": (pax(("path", "b")) + pax(("mtime", "7")) + file() + END, of("b", at="7.000000000") + "end"),
    "two times lines that say the same thing": (pax(("path", "b")) + pax(("path", "b")) + file() + END, "malformed 1024"),
    "GNU's name": (gnu(b"L", b"b") + file(magic=b"ustar  \0") + END, of("b") + "end"),
    "GNU's name and POSIX's size": (gnu(b"L", b"b") + pax(("size", "4")) + file(size=0) + END, of("b") + "end"),
    "GNU's name and POSIX's": (gnu(b"L", b"b") + pax(("path", "c")) + file() + END, "malformed 1024"),
    "GNU's name twice": (gnu(b"L", b"b") + gnu(b"L", b"b") + file() + END, "malformed 1024"),
    "GNU's name with a zero in it": (gnu(b"L", b"b\0c") + file() + END, "malformed 0"),
    "GNU's name with no zero behind it": (head("././@LongLink", b"L", 1, magic=b"ustar  \0") + padded(b"bc") + file() + END, "malformed 0"),
    "GNU's name with zeros behind it": (gnu(b"L", b"b\0\0") + file() + END, of("b") + "end"),
    "GNU's name of a link": (gnu(b"K", b"to") + gnu(b"L", b"b") + head(kind=b"2", link=b"t") + END, of("b -> to", b"", kind="L-") + "end"),
    "a name in the head in two parts": (file("b", prefix=b"a/long") + END, of("a/long/b") + "end"),
    "GNU's head has no second part": (file("b", magic=b"ustar  \0", prefix=b"14000000000") + END, of("b") + "end"),
    "a head from before POSIX": (file("b", magic=b"", prefix=b"x", kind=b"\0") + END, of("b") + "end"),
    "a folder from before POSIX": (head("b//", magic=b"", kind=b"\0") + END, of("b", b"", kind="D-") + "end"),
    "a file from before POSIX by a folder's name": (file("b/", magic=b"", kind=b"\0") + END, "malformed 0"),
    "a file by a folder's name": (head("b/") + END, "malformed 0"),
    "a file of the kind 7": (file(kind=b"7") + END, A + "end"),
    "the root": (head("/", b"5") + END, of("/", b"", kind="D-") + "end"),
    "a folder that holds bytes": (file(kind=b"5") + END, "malformed 0"),
    "a link that holds bytes": (file(kind=b"2", link=b"b") + END, "malformed 0"),
    "a second name that holds bytes": (file(kind=b"1", link=b"b") + END, "malformed 0"),
    "a link that leads nowhere": (head(kind=b"2") + END, "malformed 0"),
    "a device": (head(kind=b"3") + END, "EntryKind"),
    "a pipe": (head(kind=b"6") + END, "EntryKind"),
    "a kind that is none": (head(kind=b"Z") + END, "EntryKind"),
    "a file in parts by GNU": (file(kind=b"S", magic=b"ustar  \0") + END, "SparseFile"),
    "a file in parts by POSIX": (pax(("GNU.sparse.major", "1")) + file() + END, "SparseFile"),
    "a size in base 256": (file(size=b"\x80" + bytes(10) + b"\4") + END, A + "end"),
    "a size below zero in base 256": (file(size=b"\xff" * 12) + END, "malformed 0"),
    "a size past all in base 256": (file(size=b"\x80\0\0\0" + b"\x80" + bytes(7)) + END, "malformed 0"),
    "a time below zero in base 256": (file(at=b"\xff" * 11 + b"\xfe") + END, of("a", at="-2.000000000") + "end"),
    "numbers with spaces": (file(size=b"         4 \0", mode=b"   755 ") + END, of("a", kind="Fx") + "end"),
    "a number of all bytes there are": (file(size=b"000000000004") + END, A + "end"),
    "a number with a letter": (file(size=b"0000000000a") + END, "malformed 0"),
    "a number with an 8": (file(mode=b"0000648") + END, "malformed 0"),
    "a sum of signed bytes": (file("ä", signed=True) + END, of("ä") + "end"),
    "a sum that is wrong": (file(total=b"000001\0 ") + END, "malformed 0"),
    "lines of a mebibyte": (raw(b"1048576 comment=" + b"x" * ((1 << 20) - 17) + b"\n") + file() + END, A + "end"),
    "lines of more than a mebibyte": (head("x", b"x", (1 << 20) + 1), "TooLarge"),
}


def stored(data):
    return base64.b64encode(gzip.compress(data, 9, mtime=0)).decode()


def quoted(text):
    return '"' + text.replace("\n", "\\n").replace('"', '\\"') + '"'


def show(name, rows):
    print(f"pub comptime {name}: &[Case] = &[")
    for title, (data, told) in rows.items():
        print(f"    Case(name: {quoted(title)}, packed: {quoted(stored(data))}, told: {quoted(told)}),")
    print("]\n")


def main():
    print("//! Made by `test_data/tar.py`: archives, and what is in each.")
    print("@when(test) module\n\nuse suite.Case\n")
    print("/// Of other programs, whole trees.")
    show("PROGRAMS", {name: (data, lines(tree, whole) + "end") for name, (data, tree, whole) in PROGRAMS.items()})
    print("/// Put together by hand.")
    show("MADE", MADE)


if __name__ == "__main__":
    main()
