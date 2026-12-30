#!/usr/bin/env python3
"""Holds `hype.archive` to GNU tar, bsdtar, Python and Info-ZIP, by trees of made names: what they pack is unpacked here, and what is written here they unpack.

    library/archive/tests/compare.py <hype> <folder> [--seed <n>] [--rounds <n>]

`<hype>` is the compiler and `<folder>` where what is built and packed is kept.
"""

import gzip
import lzma
import os
import pathlib
import random
import shutil
import subprocess
import sys
import tarfile
import unicodedata
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers

LETTERS = ["a", "b", "Z", "0", " ", "-", ".", "_", "'", '"', "\\", ":", "*", "$", "=", "~", "\n", "\x01", "ä", "a\u0308", "文", "😀", "é"]
ENV = os.environ | {"LC_ALL": "C.UTF-8", "TZ": "UTC"}
SECOND = 10**9


def name_of(made):
    while True:
        name = "".join(made.choice(LETTERS) for _ in range(made.choice([1, 1, 2, 5, 12, 99, 100, 101, 155, 200])))
        while len(name.encode()) > 255:
            name = name[:-1]
        if name not in (".", ".."):
            return name


def make_tree(made, root):
    """Files, folders and links, each of a time from 1980 to 2037, which every format has."""
    root.mkdir()
    folders, files, names = [root], [], set()
    for _ in range(made.randrange(1, 40)):
        path = made.choice(folders) / name_of(made)
        name = composed(str(path.relative_to(root)))
        if name in names or len(name.encode()) > 1500:
            continue
        names.add(name)
        kind = made.random()
        if kind < 0.3:
            path.mkdir()
            folders.append(path)
        elif kind < 0.4 and files:
            os.link(made.choice(files), path)
        elif kind < 0.5:
            # To what stands beside it, which may not be there.
            os.symlink(name_of(made), path)
        else:
            path.write_bytes(made.randbytes(made.choice([0, 1, 511, 512, 513, 5000])) * made.choice([1, 1, 20]))
            path.chmod(made.choice([0o644, 0o755, 0o600, 0o700]))
            files.append(path)
    for path in sorted(root.rglob("*"), reverse=True):
        at = made.randrange(315_532_800, 2**31) * SECOND + made.choice([0, 1, 999_999_999, 123_456_700])
        os.utime(path, ns=(at, at), follow_symlinks=False)


def composed(name):
    """A letter and its accent as one."""
    return unicodedata.normalize("NFC", name)


def seen(root, unit, is_composed):
    """What stands in a folder. A folder's time is that of what was last put there."""
    text = composed if is_composed else str
    out = {}
    for path in root.rglob("*"):
        name = text(str(path.relative_to(root)))
        if path.is_symlink():
            out[name] = ("link", text(os.readlink(path)))
        elif path.is_dir():
            out[name] = ("folder",)
        else:
            about = path.stat()
            out[name] = ("file", path.read_bytes(), bool(about.st_mode & 0o100), about.st_mtime_ns // unit)
    return out


def by_program(*command):
    def pack(tree, path):
        subprocess.run([*command, "-C", tree, "-cf", path, "."], env=ENV, check=True)

    return pack


def by_python(form):
    def pack(tree, path):
        with tarfile.open(path, "w", format=form) as archive:
            for each in sorted(tree.rglob("*")):
                info = archive.gettarinfo(each, each.relative_to(tree))
                # It has a time as a `float`, which rounds one up to the next second.
                info.mtime = each.lstat().st_mtime_ns // SECOND
                archive.addfile(info, each.open("rb") if info.isreg() else None)

    return pack


def by_zipfile(method):
    def pack(tree, path):
        with zipfile.ZipFile(path, "w", method) as archive:
            for each in sorted(tree.rglob("*")):
                about = each.lstat()
                name = str(each.relative_to(tree)) + "/" * (each.is_dir() and not each.is_symlink())
                info = zipfile.ZipInfo(name)
                info.create_system = 3
                info.external_attr = about.st_mode << 16
                info.compress_type = method
                # Its clock has two seconds, and it writes no other.
                info.extra = b"UT\5\0\1" + int(about.st_mtime_ns // SECOND).to_bytes(4, "little")
                held = os.readlink(each).encode() if each.is_symlink() else b"" if each.is_dir() else each.read_bytes()
                archive.writestr(info, held)

    return pack


# Of each, how much of a time it keeps.
PACKED_BY = {
    "gnu.tar": (by_program("tar", "--format=gnu"), SECOND),
    "gnu-pax.tar": (by_program("tar", "--format=posix"), 1),
    "bsdtar-pax.tar": (by_program("bsdtar", "--format=pax"), 1),
    "bsdtar-gnu.tar": (by_program("bsdtar", "--format=gnutar"), SECOND),
    "bsdtar.zip": (by_program("bsdtar", "--format=zip"), SECOND),
    "python-gnu.tar": (by_python(tarfile.GNU_FORMAT), SECOND),
    "python-pax.tar": (by_python(tarfile.PAX_FORMAT), SECOND),
    "python.zip": (by_zipfile(zipfile.ZIP_DEFLATED), SECOND),
    "python-zstd.zip": (by_zipfile(zipfile.ZIP_ZSTANDARD), SECOND),
}
# And of each, whether it writes every name composed.
UNPACKED_BY = {
    "gnu": (lambda path, to: ["tar", "-C", to, "-xpf", path], ".tar", 1, False),
    "bsdtar": (lambda path, to: ["bsdtar", "-C", to, "-xpf", path], ".tar", 1, True),
    "bsdtar-zip": (lambda path, to: ["bsdtar", "-C", to, "-xpf", path], ".zip", SECOND, True),
    "unzip": (lambda path, to: ["unzip", "-q", "-^", path, "-d", to], ".zip", SECOND, False),
}


def differs(tree, there, unit, is_composed=False):
    wanted, found = seen(tree, unit, is_composed), seen(there, unit, is_composed)
    names = [name for name in wanted | found if wanted.get(name) != found.get(name)]
    return [f"{name!r}: {str(wanted.get(name))[:150]} and not {str(found.get(name))[:150]}" for name in names]


def main():
    arguments = peers.Arguments(__doc__)
    arguments.add_argument("--seed", type=int, default=1)
    arguments.add_argument("--rounds", type=int, default=20)
    given = arguments.given()
    made = random.Random(given.seed)
    trees = given.folder / "trees"
    if trees.exists():
        shutil.rmtree(trees)
    trees.mkdir()

    program = peers.build(given.hype, HERE / "compare/ours", given.folder / "ours")

    asked, held = [], []
    for nth in range(given.rounds):
        root = trees / str(nth)
        root.mkdir()
        tree = root / "tree"
        make_tree(made, tree)
        for name, (pack, unit) in PACKED_BY.items():
            path = root / name
            pack(tree, path)
            asked.append(f"extract\t{path}\t{root / name}.out")
            held.append((f"{name} of {nth}", tree, root / f"{name}.out", unit))
        whole = root / "gnu-pax.tar"
        for name, pack in {"tar.gz": gzip.compress, "tar.xz": lzma.compress}.items():
            path = root / name
            path.write_bytes(pack(whole.read_bytes()))
            asked.append(f"extract\t{path}\t{root / name}.out")
            held.append((f"{name} of {nth}", tree, root / f"{name}.out", 1))
        asked.append(f"again\t{whole}\t{root / 'ours.tar'}\t{root / 'ours.zip'}")
        held.append(None)
    requests = given.folder / "asked.txt"
    requests.write_text("".join(f"{line}\n" for line in asked))

    answers = peers.answers_of(program, requests)
    with peers.Wrong(given.folder) as wrong:
        for line, answer, what in zip(asked, answers, held):
            if answer != "done":
                wrong.add(f"{line}\n    gives {answer}")
            elif what:
                name, tree, there, unit = what
                for each in differs(tree, there, unit):
                    wrong.add(f"{name}\n    {each}")
        for nth in range(given.rounds):
            root = trees / str(nth)
            for name, (command, ending, unit, is_composed) in UNPACKED_BY.items():
                there = root / f"by-{name}"
                there.mkdir()
                ran = subprocess.run(command(root / f"ours{ending}", there), env=ENV, capture_output=True, text=True)
                if ran.returncode != 0:
                    wrong.add(f"{name} of {nth}\n    {ran.stderr.strip()}")
                for each in differs(root / "tree", there, unit, is_composed):
                    wrong.add(f"{name} of {nth}\n    {each}")
        print(f"{len(asked) + given.rounds * len(UNPACKED_BY)} archives, {wrong.count} wrong")
    sys.exit(wrong.count != 0)


if __name__ == "__main__":
    main()
