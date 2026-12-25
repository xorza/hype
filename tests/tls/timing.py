#!/usr/bin/env python3
"""Runs what `hype.tls` makes of a secret under Valgrind, as `tests/crypto/timing.sh` does for `hype.crypto`.

    tests/tls/timing.py <hype> <folder>
"""

import pathlib
import subprocess
import sys

import inside

HERE = pathlib.Path(__file__).resolve().parent
OF_CRYPTO = HERE.parent / "crypto"


def main():
    hype, folder = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2]).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    modules = [HERE / "timing/main.hype", OF_CRYPTO / "timing/src/marks.hype"]
    package = inside.package_with(modules, folder / "tls_timing")
    return subprocess.run([OF_CRYPTO / "timing.sh", hype, folder, package]).returncode


if __name__ == "__main__":
    sys.exit(main())
