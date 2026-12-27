#!/usr/bin/env python3
"""Runs what `hype.tls` makes of a secret under Valgrind, as `library/crypto/tests/timing.py` does for `hype.crypto`.

    library/tls/tests/timing.py <hype> <folder>
"""

import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import inside
import peers

OF_CRYPTO = HERE.parents[1] / "crypto/tests"


def main():
    given = peers.Arguments(__doc__).given()
    modules = [HERE / "timing/main.hype", OF_CRYPTO / "timing/src/marks.hype"]
    package = inside.package_with(modules, given.folder / "tls_timing")
    return subprocess.run([OF_CRYPTO / "timing.py", given.hype, given.folder, "--package", package]).returncode


if __name__ == "__main__":
    sys.exit(main())
