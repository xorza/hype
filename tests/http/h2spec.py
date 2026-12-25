#!/usr/bin/env python3
"""Holds the server of `hype.http` to h2spec, the tests of who reads RFC 9113 and RFC 7541 by the letter.

    tests/http/h2spec.py <hype> <folder>

`<hype>` is the compiler and `<folder>` where what is built is kept. It needs Go, OpenSSL 3 and the network, by which Go fetches what
h2spec/go.sum names.
"""

import argparse
import pathlib
import subprocess
import sys

import connect


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    connect.build(given.hype, ["server"], folder)
    tool = "github.com/summerwind/h2spec/cmd/h2spec"
    subprocess.run(["go", "build", "-o", folder / "h2spec", tool], cwd=connect.HERE / "h2spec", check=True)
    connect.make_certificates(folder)
    server = connect.Server(connect.server_command("hype", True, False, folder))
    # What it asks for is to have a body.
    asked = ["-t", "-k", "-h", "127.0.0.1", "-p", server.port, "-P", "/hello"]
    ran = subprocess.run([folder / "h2spec", *asked], capture_output=True, text=True)
    of_end = server.wrong_of_end()
    lines = ran.stdout.splitlines()
    if ran.returncode != 0:
        print("\n".join(lines[lines.index("Failures: ") :] if "Failures: " in lines else [*lines, ran.stderr]))
    print(f"{lines[-1] if lines else 'nothing ran'}, the end of the server: {of_end or 'as it is to be'}")
    return 1 if ran.returncode != 0 or of_end else 0


if __name__ == "__main__":
    sys.exit(main())
