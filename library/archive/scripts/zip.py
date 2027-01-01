#!/usr/bin/env python3
"""Writes `src/zip/test_data.hype`: zips of Python, `bsdtar` and `git`, and ones put together here, with what is in each.

    library/archive/scripts/zip.py > library/archive/src/zip/test_data.hype
"""

import io
import os
import struct
import subprocess
import tempfile
import zipfile
import zlib
from compression import zstd

from cases import of, show

AT = 1_700_000_000
STAMP = f"{AT}.000000000"
# The same moment, by a clock in UTC.
DATE = (2023, 11, 14, 22, 13, 20)
LINES = b"".join(b"line %d of a file\n" % nth for nth in range(200))
# Kind, name, what it holds or where it leads, and whether it is a program.
TREE = [
    ("D", "tree", b"", True),
    ("F", "tree/empty", b"", False),
    ("F", "tree/lines", LINES, False),
    ("F", "tree/run", b"#!/bin/sh\necho hello\n", True),
    ("F", "tree/größe 文.txt", b"other letters", False),
    ("L", "tree/link", b"run", True),
]


def lines(tree, links=True):
    out = ""
    for kind, name, data, runs in tree:
        led = f" -> {data.decode()}" if kind == "L" else ""
        out += of(name + led, b"" if kind == "L" else data, STAMP, kind + ("x" if runs and kind == "F" else "-"))
    return out + "end"


class Stream(io.BytesIO):
    """One that goes only forward, so sizes stand behind the bytes."""

    def seekable(self):
        return False

    def seek(self, *_):
        raise io.UnsupportedOperation

    def tell(self):
        raise io.UnsupportedOperation


def by_python(method, out=None, wide=False):
    out = out or io.BytesIO()
    with zipfile.ZipFile(out, "w", method) as archive:
        for kind, name, data, runs in TREE:
            info = zipfile.ZipInfo(name + "/" * (kind == "D"), DATE)
            info.create_system = 3
            info.external_attr = ({"D": 0o040000, "F": 0o100000, "L": 0o120000}[kind] | (0o755 if runs else 0o644)) << 16
            info.compress_type = method
            with archive.open(info, "w", force_zip64=wide) as file:
                file.write(data)
    return out.getvalue()


def on_disk(root):
    for kind, name, data, runs in TREE:
        path = os.path.join(root, name)
        if kind == "D":
            os.mkdir(path)
        elif kind == "L":
            os.symlink(data.decode(), path)
        else:
            with open(path, "wb") as file:
                file.write(data)
            os.chmod(path, 0o755 if runs else 0o644)
    for _, name, _, _ in TREE[::-1]:
        os.utime(os.path.join(root, name), (AT, AT), follow_symlinks=False)


def by_bsdtar(*options):
    with tempfile.TemporaryDirectory() as root:
        on_disk(root)
        names = "".join(name + "\n" for _, name, _, _ in TREE)
        # To a pipe it writes zeros behind the end.
        out = os.path.join(root, "out.zip")
        command = ["bsdtar", "--uid", "0", "--gid", "0", "--format=zip", *options, "--no-recursion", "-C", root, "-cf", out, "-T", "-"]
        subprocess.run(command, input=names.encode(), check=True)
        with open(out, "rb") as file:
            return file.read()


def by_git():
    """With the number of the commit as its comment."""
    with tempfile.TemporaryDirectory() as root:
        on_disk(root)
        who = {"GIT_AUTHOR_NAME": "a", "GIT_AUTHOR_EMAIL": "a", "GIT_COMMITTER_NAME": "a", "GIT_COMMITTER_EMAIL": "a"}
        when = {"GIT_AUTHOR_DATE": f"{AT} +0000", "GIT_COMMITTER_DATE": f"{AT} +0000", "GIT_CONFIG_GLOBAL": "/dev/null"}
        env = os.environ | who | when | {"TZ": "UTC"}
        for command in (["init", "-q"], ["add", "."], ["commit", "-qm", "a"]):
            subprocess.run(["git", *command], cwd=root, env=env, check=True)
        return subprocess.run(["git", "archive", "--format=zip", "HEAD"], cwd=root, env=env, check=True, capture_output=True).stdout


BY_NAME = sorted(TREE, key=lambda entry: entry[1].encode())
PROGRAMS = {
    "Python, stored": (by_python(zipfile.ZIP_STORED), lines(TREE)),
    "Python, Deflate": (by_python(zipfile.ZIP_DEFLATED), lines(TREE)),
    "Python, zstd": (by_python(zipfile.ZIP_ZSTANDARD), lines(TREE)),
    "Python, forward": (by_python(zipfile.ZIP_DEFLATED, Stream()), lines(TREE)),
    "Python, wide": (by_python(zipfile.ZIP_DEFLATED, wide=True), lines(TREE)),
    "Python, forward and wide": (by_python(zipfile.ZIP_DEFLATED, Stream(), wide=True), lines(TREE)),
    "bsdtar": (by_bsdtar(), lines(TREE)),
    "bsdtar, stored": (by_bsdtar("--options", "zip:compression=store"), lines(TREE)),
    "git": (by_git(), lines(BY_NAME)),
}


def extra(*fields):
    return b"".join(struct.pack("<HH", number, len(data)) + data for number, data in fields)


def wide(*numbers):
    return (1, struct.pack(f"<{len(numbers)}Q", *numbers))


def deflated(data):
    pack = zlib.compressobj(9, zlib.DEFLATED, -15)
    return pack.compress(data) + pack.flush()


FIELDS = "version flags method time date sum packed_len len name_len extra_len"


class Part:
    """A file by its head and its bytes, and by what the directory says of it, each of which may be told to say something else."""

    def __init__(self, name="a", data=b"text", method=0, packed=None, behind=b"", at=None, head=None, listed=None, extra=b"", head_extra=None, listed_extra=None, more=b""):
        self.name = name if isinstance(name, bytes) else name.encode()
        self.data = data
        self.packed = {0: lambda: data, 8: lambda: deflated(data), 93: lambda: zstd.compress(data)}.get(method, lambda: data)() if packed is None else packed
        # Midnight as 1980 begins.
        said = {"version": 20, "flags": 0, "method": method, "time": 0, "date": 1 << 5 | 1, "sum": zlib.crc32(data), "packed_len": len(self.packed), "len": len(data)}
        # With `None` they are right.
        self.behind = globals()["behind"](data) if behind is None else behind
        self.at, self.more = at, more
        self.head_name = (head or {}).get("name", self.name)
        self.head_extra = extra if head_extra is None else head_extra
        self.listed_extra = extra if listed_extra is None else listed_extra
        self.head = said | (head or {})
        self.listed = said | {"host": 3, "mode": 0o100644, "disk": 0} | (listed or {})

    def before(self):
        it = self.head
        numbers = [it[name] for name in FIELDS.split()[:8]]
        return b"PK\3\4" + struct.pack("<5H3I2H", *numbers, len(self.head_name), len(self.head_extra)) + self.head_name + self.head_extra

    def in_directory(self, at):
        it = self.listed
        numbers = [it[name] for name in FIELDS.split()[:8]]
        at = it.get("from", at)
        return (
            b"PK\1\2" + struct.pack("<BB5H3I5H", 63, it["host"], *numbers, len(self.name), len(self.listed_extra), len(self.more), it["disk"], 0)
            + struct.pack("<HHI", 0, it["mode"], at) + self.name + self.listed_extra + self.more
        )


def end(count, size, at, comment=b"", disk=0, count_here=None):
    return b"PK\5\6" + struct.pack("<4H2IH", disk, 0, count if count_here is None else count_here, count, size, at, len(comment)) + comment


def wide_end(count, size, at, place, more=b"", disks=1):
    whole = b"PK\6\6" + struct.pack("<Q2H2I4Q", 44 + len(more), 45, 45, 0, 0, count, count, size, at) + more
    return whole + b"PK\6\7" + struct.pack("<IQI", 0, place, disks)


def archive(*parts, order=None, first=b"", between=b"", last=b"", junk=b"", tail=end, count=None):
    """`first` stands before all, `between` behind each file, `last` before the directory and `junk` behind it."""
    out, listed = first, []
    for part in parts:
        listed.append(part.in_directory(len(out) if part.at is None else part.at))
        if part.at is None:
            out += part.before() + part.packed + part.behind + between
    out += last
    directory = b"".join(listed[nth] for nth in order or range(len(listed))) + junk
    return out + directory + tail(len(listed) if count is None else count, len(directory), len(out))


def behind(data, mark=True, form="<III", packed=None, total=None):
    packed = data if packed is None else packed
    return b"PK\7\x08" * mark + struct.pack(form, zlib.crc32(data) if total is None else total, len(packed), len(data))


OPEN = {"flags": 8, "sum": 0, "packed_len": 0, "len": 0}
SHUT = {"flags": 8}
ZERO = "315532800.000000000"
A = of("a", at=ZERO)
FAR = 0xFFFFFFFF


def a(name="a", data=b"text", at=ZERO, kind="F-"):
    return of(name, data, at, kind)


def both(**said):
    return {"head": dict(said), "listed": dict(said)}


UTF8 = "ä".encode()
OLD = b"\x84"
TWO = 46 + 1 + 30 + 1 + 4
FULL = archive(Part())
# Behind each mark one of the three is another one than of what stands before it, and the last goes on past the end.
NEARLY = b"text" + behind(b"text", total=1)
NEARLY += behind(NEARLY, packed=NEARLY[1:])
NEARLY += b"PK\7\x08" + struct.pack("<III", zlib.crc32(NEARLY), len(NEARLY), 1) + b"PK\7\x08"

# What each gives, or what is wrong. Of one file named "a" that holds "text", the head is of 31 bytes, and the directory is at 35.
MADE = {
    "one file": (FULL, A + "end"),
    "nothing": (archive(), "end"),
    "no byte": (b"", "CutShort"),
    "a comment": (archive(Part(), tail=lambda *it: end(*it, comment=b"hello")), A + "end"),
    "a comment that is cut": (archive(Part(), tail=lambda *it: end(*it, comment=b"hello"))[:-1], "Malformed 82"),
    "a comment with an end in it": (archive(Part(), tail=lambda *it: end(*it, comment=end(0, 0, 0))), "Malformed 82"),
    "something behind the end": (FULL + b"\0", "Malformed 82"),
    "something before the first": (archive(Part(), first=b"#!"), "Malformed 0"),
    "something before the first, that is not counted": (b"#!" + FULL, "Malformed 84"),
    "something between two": (archive(Part(), Part("b"), between=b"\0"), "Malformed 0"),
    "something before the directory": (archive(Part(), last=b"\0"), "Malformed 0"),
    "something and no file": (archive(first=b"\0"), "Malformed 0"),
    "something in the directory": (archive(Part(), junk=b"\0"), "Malformed 82"),
    "a file more than is said": (archive(Part(), Part("b"), count=1), "Malformed 117"),
    "a file less than is said": (archive(Part(), count=2), "Malformed 82"),
    "a directory in another order": (archive(Part(), Part("b"), order=[1, 0]), a("b") + A + "end"),
    "a directory elsewhere": (archive(Part(), tail=lambda count, size, at: end(count, size, at - 1)), "Malformed 82"),
    "a directory longer than all": (archive(Part(), tail=lambda count, size, at: end(count, size + 99, at)), "Malformed 82"),
    "two files of one name": (archive(Part(), Part()), "Malformed 35"),
    "a file and a folder of one name": (archive(Part(), Part("a/", b"", listed={"mode": 0})), "Malformed 35"),
    # As in the bomb of files that overlap.
    "two files of the same bytes": (archive(Part(), Part("a", at=0)), "Malformed 0"),
    "a file in the bytes of another": (archive(Part("a", Part("b").before() + b"text"), Part("b", at=31)), "Malformed 0"),
    "a file that is not listed": (archive(Part(), Part("b"))[:70] + archive(Part())[35:][:47] + end(1, 47, 70), "Malformed 0"),
    "a head with another name": (archive(Part(head={"name": b"b"})), "Malformed 0"),
    "a head with another way to pack": (archive(Part(head={"method": 8})), "Malformed 0"),
    "a head with another size": (archive(Part(head={"len": 5})), "Malformed 0"),
    "a head with another packed size": (archive(Part(head={"packed_len": 3})), "Malformed 0"),
    "a head with another sum": (archive(Part(head={"sum": 1})), "Malformed 0"),
    "a head with a lock": (archive(Part(head={"flags": 1})), "Malformed 0"),
    "a listed size that is too large": (archive(Part(listed={"len": 5, "packed_len": 5})), "Malformed 0"),
    "a listed place past the directory": (archive(Part(listed={"from": 99})), "Malformed 0"),
    "sizes behind the bytes": (archive(Part(head=OPEN, listed=SHUT, behind=behind(b"text"))), A + "end"),
    "sizes behind the bytes with no mark": (archive(Part(head=OPEN, listed=SHUT, behind=behind(b"text", False))), A + "end"),
    "wide sizes behind the bytes": (archive(Part(head=OPEN, listed=SHUT, behind=behind(b"text", True, "<IQQ"))), A + "end"),
    "wide sizes behind the bytes with no mark": (archive(Part(head=OPEN, listed=SHUT, behind=behind(b"text", False, "<IQQ"))), A + "end"),
    "sizes behind the bytes and before": (archive(Part(head=SHUT, listed=SHUT, behind=behind(b"text"))), A + "end"),
    "sizes behind the bytes and others before": (archive(Part(head=SHUT | {"len": 9}, listed=SHUT, behind=behind(b"text"))), "Malformed 0"),
    "another sum behind the bytes": (archive(Part(head=OPEN, listed=SHUT, behind=behind(b"text", total=1))), "Malformed 0"),
    "another size behind the bytes": (archive(Part(head=OPEN, listed=SHUT, behind=behind(b"text", packed=b"t"))), "Malformed 0"),
    "another mark behind the bytes": (archive(Part(head=OPEN, listed=SHUT, behind=b"PK\7\7" + behind(b"text", False))), "Malformed 0"),
    "sizes behind the bytes that are not there": (archive(Part(head=OPEN, listed=SHUT)), "Malformed 0"),
    # Who reads it from the front takes the first four bytes for "a", and finds a file "b" that is not listed.
    "sizes behind the bytes and in them": (archive(Part(data=b"text" + behind(b"text") + Part("b").before() + b"text", head=OPEN, listed=SHUT, behind=None)), "Malformed 0"),
    "sizes behind the bytes and wide ones in them": (archive(Part(data=b"text" + behind(b"text", True, "<IQQ") + Part("b").before() + b"text", head=OPEN, listed=SHUT, behind=None)), "Malformed 0"),
    "sizes behind the bytes and in them of nothing": (archive(Part(data=behind(b"") + b"text", head=OPEN, listed=SHUT, behind=None)), "Malformed 0"),
    "sizes behind the bytes and in them behind others": (archive(Part(data=NEARLY + behind(NEARLY), head=OPEN, listed=SHUT, behind=None)), "Malformed 0"),
    "sizes behind the bytes and others in them": (
        archive(Part(data=NEARLY, head=OPEN, listed=SHUT, behind=None)),
        a(data=NEARLY) + "end",
    ),
    "sizes before the bytes, and in them": (archive(Part(data=b"text" + behind(b"text"))), a(data=b"text" + behind(b"text")) + "end"),
    "wide numbers": (
        archive(Part(head={"packed_len": FAR, "len": FAR}, listed={"packed_len": FAR, "len": FAR, "from": FAR}, head_extra=extra(wide(4, 4)), listed_extra=extra(wide(4, 4, 0)))),
        A + "end",
    ),
    "a wide number that is not needed": (archive(Part(listed_extra=extra(wide(9)))), A + "end"),
    "a wide number that is missing": (archive(Part(listed={"packed_len": FAR, "len": FAR}, listed_extra=extra(wide(4)))), "Malformed 35"),
    "no wide numbers": (archive(Part(listed={"len": FAR})), "Malformed 35"),
    "wide numbers twice": (archive(Part(listed={"len": FAR}, listed_extra=extra(wide(4), wide(5)))), "Malformed 35"),
    "a wide end": (archive(Part(), tail=lambda count, size, at: wide_end(count, size, at, at + size) + end(0xFFFF, FAR, FAR)), A + "end"),
    "a wide end that says the same": (archive(Part(), tail=lambda count, size, at: wide_end(count, size, at, at + size) + end(count, size, at)), A + "end"),
    "a wide end that says something else": (archive(Part(), tail=lambda count, size, at: wide_end(count, size, at, at + size) + end(2, size, at)), "Malformed 158"),
    "a wide end with more in it": (archive(Part(), tail=lambda count, size, at: wide_end(count, size, at, at + size, b"abcd") + end(0xFFFF, FAR, FAR)), "Malformed 142"),
    "a wide end elsewhere": (archive(Part(), tail=lambda count, size, at: wide_end(count, size, at, 0) + end(0xFFFF, FAR, FAR)), "Malformed 138"),
    "a wide end that is none": (archive(Part(), tail=lambda count, size, at: b"PK\6\5" + wide_end(count, size, at, at + size)[4:] + end(0xFFFF, FAR, FAR)), "Malformed 82"),
    "a wide end on two disks": (archive(Part(), tail=lambda count, size, at: wide_end(count, size, at, at + size, disks=2) + end(0xFFFF, FAR, FAR)), "SeveralDisks"),
    "a second disk": (archive(Part(), tail=lambda *it: end(*it, disk=1)), "SeveralDisks"),
    "files on another disk": (archive(Part(), tail=lambda *it: end(*it, count_here=0)), "SeveralDisks"),
    "a file on another disk": (archive(Part(listed={"disk": 1})), "SeveralDisks"),
    "a second file listed past the directory": (archive(Part(), Part("b", listed={"from": 999})), "Malformed 0"),
    "a file with a password": (archive(Part(**both(flags=1))), "Encrypted"),
    "a directory with a password": (archive(Part(**both(flags=0x2000))), "Encrypted"),
    "a file by bzip2": (archive(Part(method=12)), "Method"),
    "Deflate": (archive(Part(data=LINES, method=8)), a(data=LINES) + "end"),
    "zstd": (archive(Part(data=LINES, method=93)), a(data=LINES) + "end"),
    "Deflate that is none": (archive(Part(method=8, packed=b"\7")), a()[: a().rindex(" 4 ")] + " Malformed 32"),
    "Deflate that is cut": (archive(Part(method=8, packed=deflated(b"text")[:-1])), a()[: a().rindex(" 4 ")] + " Malformed 31"),
    "Deflate with something behind": (archive(Part(method=8, packed=deflated(b"text") + b"\0")), a()[: a().rindex(" 4 ")] + " Malformed 37"),
    "Deflate that gives more": (archive(Part(method=8, packed=deflated(b"text!"))), a()[: a().rindex(" 4 ")] + " Malformed 31"),
    "Deflate that gives less": (archive(Part(method=8, packed=deflated(b"tex"))), a()[: a().rindex(" 4 ")] + " Malformed 31"),
    "Deflate of something else": (archive(Part(method=8, packed=deflated(b"test"))), a()[: a().rindex(" 4 ")] + " WrongChecksum"),
    "a sum that is wrong": (archive(Part(**both(sum=1))), a()[: a().rindex(" 4 ")] + " WrongChecksum"),
    "a size of 5 GiB": (archive(Part(method=8, head={"packed_len": FAR, "len": FAR}, listed={"len": FAR}, head_extra=extra(wide(5 << 30, 6)), listed_extra=extra(wide(5 << 30)))), a()[: a().rindex(" 4 ")] + " TooLarge"),
    "stored, and shorter than it is": (archive(Part(packed=b"tex")), "Malformed 34"),
    "a name that is no UTF-8": (archive(Part(OLD)), "NameCoding"),
    "a name that is marked": (archive(Part(UTF8, **both(flags=0x800))), a("ä") + "end"),
    "a name that is not marked": (archive(Part(UTF8)), a("ä") + "end"),
    "a second name in UTF-8": (archive(Part(OLD, extra=extra((0x7075, b"\1" + struct.pack("<I", zlib.crc32(OLD)) + UTF8)))), a("ä") + "end"),
    "a second name in the head alone": (archive(Part(head_extra=extra((0x7075, b"\1" + struct.pack("<I", zlib.crc32(b"a")) + b"b")))), "Malformed 0"),
    "a second name of another name": (archive(Part(OLD, extra=extra((0x7075, b"\1\0\0\0\0" + UTF8)))), "Malformed 46"),
    "a second name that is the first": (archive(Part(extra=extra((0x7075, b"\1" + struct.pack("<I", zlib.crc32(b"a")) + b"a")))), A + "end"),
    "a second name where the first will do": (archive(Part(extra=extra((0x7075, b"\1" + struct.pack("<I", zlib.crc32(b"a")) + b"b")))), "Malformed 45"),
    "a second name that is a folder's": (archive(Part(OLD, extra=extra((0x7075, b"\1" + struct.pack("<I", zlib.crc32(OLD)) + b"x/")))), "Malformed 46"),
    "a second name of a folder that is a file's": (archive(Part(OLD + b"/", b"", extra=extra((0x7075, b"\1" + struct.pack("<I", zlib.crc32(OLD + b"/")) + b"x")))), "Malformed 42"),
    "no name": (archive(Part("")), "Malformed 0"),
    "a name with a zero": (archive(Part("a\0b")), "Malformed 0"),
    "more that fills up with zeros": (archive(Part(head_extra=b"\0\0\0")), A + "end"),
    "more that is cut": (archive(Part(listed_extra=b"\x99\x99\5\0abcd")), "Malformed 35"),
    "more that is not known": (archive(Part(extra=extra((0x9999, b"abc")))), A + "end"),
    "a comment of a file": (archive(Part(more=b"hello")), A + "end"),
    "a program": (archive(Part(listed={"mode": 0o100755})), a(kind="Fx") + "end"),
    "rights of a system that has none": (archive(Part(listed={"mode": 0o100755, "host": 0})), A + "end"),
    "a folder": (archive(Part("b//", b"", listed={"mode": 0})), a("b", b"", kind="D-") + "end"),
    "a folder that is packed": (archive(Part("b/", b"", 8, listed={"mode": 0o040755})), a("b", b"", kind="D-") + "end"),
    "a folder that holds bytes": (archive(Part("b/", listed={"mode": 0})), "Malformed 36"),
    "a folder by a file's name": (archive(Part(data=b"", listed={"mode": 0o040755})), "Malformed 31"),
    "a file by a folder's name": (archive(Part("b/", b"", listed={"mode": 0o100644})), a("b", b"", kind="D-") + "end"),
    "a link": (archive(Part(data=b"../b", listed={"mode": 0o120777})), a("a -> ../b", b"", kind="L-") + "end"),
    "a link that leads nowhere": (archive(Part(data=b"", listed={"mode": 0o120777})), "Malformed 0"),
    "a link with a zero": (archive(Part(data=b"a\0b", listed={"mode": 0o120777})), "Malformed 0"),
    "a link that is long": (archive(Part(data=b"b" * 4097, listed={"mode": 0o120777})), "Malformed 0"),
    "a link that is no text": (archive(Part(data=b"\xff", listed={"mode": 0o120777})), "NameCoding"),
    "a device": (archive(Part(listed={"mode": 0o020644})), "EntryKind"),
    "a time of the clock": (archive(Part(**both(time=22 << 11 | 13 << 5 | 10, date=43 << 9 | 11 << 5 | 14))), a(at=STAMP) + "end"),
    "a day that is none": (archive(Part(**both(date=0))), A + "end"),
    "an hour that is none": (archive(Part(**both(time=31 << 11))), A + "end"),
    "a time by Unix": (archive(Part(extra=extra((0x5455, b"\1" + struct.pack("<i", -7))))), a(at="-7.000000000") + "end"),
    "a time by Unix that is not there": (archive(Part(extra=extra((0x5455, b"\2" + struct.pack("<i", -7))))), A + "end"),
    "a time by Windows": (
        archive(Part(extra=extra((0x000A, bytes(4) + struct.pack("<HHQQQ", 1, 24, (AT + 11_644_473_600) * 10**7 + 1234567, 0, 0))))),
        a(at=f"{AT}.123456700") + "end",
    ),
}


def main():
    print("//! Made by `scripts/zip.py`: zips, and what is in each.")
    print("@when(test) module\n\nuse core.build.test\nuse suite.Case\n")
    print("/// Of other programs, a whole tree.")
    show("PROGRAMS", PROGRAMS)
    print("/// Put together by hand.")
    show("MADE", MADE)


if __name__ == "__main__":
    main()
