#!/usr/bin/env python3
"""Runs `timing` under Valgrind, which tells of each branch and each address made of a secret.

    library/crypto/tests/timing.py <hype> <folder> [--package <package>]

`<package>` is one like `timing`, which it is without. It runs on Linux and needs a C compiler and Valgrind.
"""

import pathlib
import platform
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers


def main():
    arguments = peers.Arguments(__doc__)
    arguments.add_argument("--package", type=pathlib.Path, default=HERE / "timing")
    given = arguments.given()
    program = peers.build(given.hype, given.package, given.folder / "timing")
    if platform.machine() == "aarch64":
        subprocess.run([HERE / "timing/no_half_floats.py", program], check=True)
    subprocess.run(["cc", "-shared", "-fPIC", "-O2", "-o", given.folder / "libmarks.so", HERE / "timing/marks.c"], check=True)
    options = ["--error-exitcode=1", "--gen-suppressions=all", "--num-callers=20", f"--suppressions={HERE / 'timing/public.supp'}"]
    watched = ["valgrind", *options, program]

    # What follows says nothing unless a branch on a secret is told of.
    leaks = subprocess.run([*watched, "leaks"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    if leaks.returncode != 1 or "Conditional jump or move depends on uninitialised value" not in leaks.stdout:
        print(leaks.stdout)
        print(f"Valgrind says nothing of a branch on a secret, and ends with {leaks.returncode}")
        return 1
    return subprocess.run(watched).returncode


if __name__ == "__main__":
    sys.exit(main())
