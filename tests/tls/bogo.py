#!/usr/bin/env python3
"""Runs BoringSSL's tests of TLS, `bogo`, against `hype.tls`, as rustls runs them against itself.

    tests/tls/bogo.py <hype> <folder> [--test <patterns>]

`<hype>` is the compiler and `<folder>` where what is built and fetched is kept. It needs Go, git, curl, a C preprocessor and the network.
"""

import argparse
import json
import pathlib
import re
import shutil
import subprocess
import sys

import inside

HERE = pathlib.Path(__file__).resolve().parent
SHOWN_MAX = 40

# What rustls tests itself with at the commit that `hype.tls` is a translation of.
RUSTLS = "b2228364e2f5165f81be82d9d1e8f871a22cf190"
RUNNER = "9389a4af2c6c47a59ec39bfb51e4da2fe971d1bc"

# How many pass, and how many are of what is not there. Of any other number a test was left out, or one more is there to be counted.
COUNTS = (1061, 1043)

# Of the tests that rustls passes, those of what `hype.tls` leaves out or tells otherwise.
DISABLED = {
    "DisabledCurve-HelloRetryRequest-TLS13": "which groups there are is no choice of a program",
    "JustConfiguringMLKEMWorks-*": "which groups there are is no choice of a program",
    "MLKEMKeyShareIncluded*": "which groups there are is no choice of a program",
    "UnsupportedCurve": "which groups there are is no choice of a program",
    "MinimumVersion-*-TLS13-TLS12-TLS": "which versions there are is no choice of a program",
    "*-Sign-Negotiate-RSA_PSS_SHA256-*": "how a key signs is no choice of a program",
    "*-Sign-Negotiate-RSA_PSS_SHA384-*": "how a key signs is no choice of a program",
    "*-Sign-Negotiate-RSA_PKCS1_SHA*-TLS12": "how a key signs is no choice of a program",
    "Agree-Digest-SHA1": "nothing is signed by SHA-1",
    "NoCommonAlgorithms": "a client whose certificate the server does not take shows none, and the server is to judge",
    "NoCommonAlgorithms-TLS13": "a client whose certificate the server does not take shows none, and the server is to judge",
    "Client-TLS12-NoSign-RSA_PKCS1_MD5_SHA1": "a client whose certificate the server does not take shows none, and the server is to judge",
    "DuplicateCertCompressionExt-TLS13": "nothing of compressed certificates is read",
    "ExtendedMasterSecret-NoToNo-*": "a session goes on only with a secret of its whole handshake",
    "ExtendedMasterSecret-NoToYes-Client": "a session goes on only with a secret of its whole handshake",
    "*-Server-NoTickets-*": "a server keeps no sessions",
    "ALPNServer-Async-TLS-TLS12": "a server keeps no sessions",
    "SupportTicketsWithSessionID": "a server keeps no sessions",
}

# Tests that rustls leaves out and `hype.tls` has.
ENABLED = ["*MLKEM*", "PostQuantumEnabledByDefaultForAServer", "PostQuantumEnabledByDefaultInClients"]

# The word that `hype.tls` has for a test where rustls has another.
ERRORS = {
    "DoubleAlert": ":BAD_HANDSHAKE_MSG:",
    "FragmentAlert": ":BAD_HANDSHAKE_MSG:",
}


def run(*command, **options):
    subprocess.run([str(part) for part in command], check=True, **options)


def runner(folder):
    """The folder of BoringSSL's runner, built."""
    checkout = folder / f"boringssl-{RUNNER}"
    place = checkout / "ssl/test/runner"
    if not (place / "runner.test").exists():
        shutil.rmtree(checkout, ignore_errors=True)
        checkout.mkdir(parents=True)
        run("git", "init", "--quiet", "--initial-branch", "main", ".", cwd=checkout)
        run("git", "config", "core.sparsecheckout", "1", cwd=checkout)
        kept = "go.mod\ngo.sum\nssl/test/runner\nutil/testresult\n"
        (checkout / ".git/info/sparse-checkout").write_text(kept)
        run("git", "fetch", "--quiet", "--depth=1", "https://github.com/rustls/boringssl.git", RUNNER, cwd=checkout)
        run("git", "checkout", "--quiet", "FETCH_HEAD", cwd=checkout)
        run("go", "test", "-c", "-o", "runner.test", ".", cwd=place)
    return place


def config(folder):
    """Which tests are left out and what each error is called: rustls', and what differs here."""
    url = f"https://raw.githubusercontent.com/rustls/rustls/{RUSTLS}/bogo/config.json.in"
    fetch = ["curl", "--fail", "--silent", "--show-error", "--retry", "5"]
    text = subprocess.run([*fetch, url], stdout=subprocess.PIPE, check=True).stdout
    made = subprocess.run(["cpp", "-P", "-DRING"], input=text, stdout=subprocess.PIPE, check=True)
    settings = json.loads(made.stdout)
    for name in ENABLED:
        del settings["DisabledTests"][name]
    settings["DisabledTests"].update(DISABLED)
    settings["TestErrorMap"].update(ERRORS)
    path = folder / "config.json"
    path.write_text(json.dumps(settings, indent=2))
    return path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("hype", type=pathlib.Path)
    parser.add_argument("folder", type=pathlib.Path)
    parser.add_argument("--test", default="")
    given = parser.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    place = runner(folder)
    program = folder / "bogo_shim"
    inside.build(given.hype.resolve(), inside.package_with([HERE / "bogo/main.hype"], folder / "shim"), program)
    command = [
        "./runner.test", "-shim-path", program, "-shim-config", config(folder), "-pipe", "-allow-unimplemented",
        "-test.timeout", "300s", "-test", given.test,
    ]
    ran = subprocess.run(command, cwd=place, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    (folder / "bogo.txt").write_text(ran.stdout)

    names = {}
    for status, name in re.findall(r"^(PASSED|UNIMPLEMENTED|FAILED) \((.*)\)$", ran.stdout, re.MULTILINE):
        names.setdefault(status, []).append(name)
    failed = names.get("FAILED", [])
    counts = (len(names.get("PASSED", [])), len(names.get("UNIMPLEMENTED", [])))
    print(f"{counts[0]} passed, {counts[1]} of what is not there, {len(failed)} failed")
    for name in failed[:SHOWN_MAX]:
        print(f"  {name}")
    if ran.returncode != 0 or failed:
        print(f"see {folder / 'bogo.txt'}")
        return 1
    if not given.test and counts != COUNTS:
        print(f"{COUNTS[0]} are to pass, and {COUNTS[1]} to be of what is not there")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
