#!/usr/bin/env python3
"""Holds the server of `hype.http` to h2spec, the tests of who reads RFC 9113 and RFC 7541 by the letter.

    library/http/tests/h2spec.py <hype> <folder>

`<hype>` is the compiler and `<folder>` where what is built is kept. It needs Go, OpenSSL 3 and the network, by which Go fetches what
h2spec/go.sum names.
"""

import argparse
import pathlib
import subprocess
import sys

import connect

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers

TIMEOUT_SECONDS = 300

# What it says last, where it asked all there is and was answered right.
RIGHT = "146 tests, 146 passed, 0 skipped, 0 failed"


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    connect.build(given.hype, ["server"], folder)
    tool = "github.com/summerwind/h2spec/cmd/h2spec"
    subprocess.run(["go", "build", "-o", folder / "h2spec", tool], cwd=HERE / "h2spec", check=True)
    connect.make_certificates(folder)
    with peers.Program(connect.server_command("hype", True, False, folder), says_port=True) as server:
        if server.port is None:
            print(f"the server says no port: {server.ended()}")
            return 1
        # What it asks for is to have a body, and is not to be there before all of what is asked: behind its answer a server passes
        # over what is wrong with the rest.
        asked = ["-t", "-k", "-h", "127.0.0.1", "-p", server.port, "-P", "/heard"]
        ran = subprocess.run([folder / "h2spec", *asked], capture_output=True, text=True, timeout=TIMEOUT_SECONDS)
        of_end = connect.wrong_of_end(server)
    lines = ran.stdout.splitlines()
    last = lines[-1] if lines else "nothing ran"
    is_right = ran.returncode == 0 and last == RIGHT
    if not is_right:
        print("\n".join(lines[lines.index("Failures: ") :] if "Failures: " in lines else [*lines, ran.stderr]))
    print(f"{last}, the end of the server: {of_end or 'as it is to be'}")
    return 0 if is_right and not of_end else 1


if __name__ == "__main__":
    sys.exit(main())
