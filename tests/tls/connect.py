#!/usr/bin/env python3
"""Has `hype.tls` speak with OpenSSL and with Go, each way of TLS by itself, and with what is no way of it.

    tests/tls/connect.py <hype> <folder>

`<hype>` is the compiler and `<folder>` where what is built is kept. It needs Go and OpenSSL 3.5 or later.
"""

import argparse
import dataclasses
import pathlib
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).resolve().parent
TIMEOUT_SECONDS = 30

NAME = "example.com"
LINE = "abcdefghij\n"
# More than any buffer between the two holds.
LONG = "".join(f"{number:07}\n" for number in range(400_000))

GROUPS = ["X25519MLKEM768", "X25519", "P-256", "P-384"]
SUITES = ["TLS_AES_128_GCM_SHA256", "TLS_AES_256_GCM_SHA384", "TLS_CHACHA20_POLY1305_SHA256"]
KEYS = {
    "p256": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"],
    "p384": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-384"],
    "rsa": ["-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"],
    "ed25519": ["-algorithm", "ED25519"],
}


def openssl(*words):
    subprocess.run(["openssl", *map(str, words)], check=True, capture_output=True)


def make_certificates(folder):
    """An authority, a certificate by it of each kind of key, one that is over, and an authority that made none of them."""
    for name in ["authority", "stranger"]:
        openssl("genpkey", *KEYS["p256"], "-out", folder / f"{name}-key")
        of_ca = ["-subj", f"/CN={name}", "-addext", "basicConstraints=critical,CA:TRUE"]
        openssl("req", "-x509", "-new", "-key", folder / f"{name}-key", "-days", "30", *of_ca, "-out", folder / name)
        openssl("x509", "-in", folder / name, "-outform", "DER", "-out", folder / f"{name}.der")
    extensions = folder / "extensions"
    extensions.write_text(f"subjectAltName = DNS:{NAME}\n")
    by = ["-CA", folder / "authority", "-CAkey", folder / "authority-key", "-extfile", extensions]
    for name, words in KEYS.items():
        openssl("genpkey", *words, "-out", folder / f"{name}-key")
        openssl("req", "-new", "-key", folder / f"{name}-key", "-subj", "/CN=server", "-out", folder / "request")
        openssl("x509", "-req", "-in", folder / "request", *by, "-days", "30", "-out", folder / name)
    openssl("req", "-new", "-key", folder / "p256-key", "-subj", "/CN=server", "-out", folder / "request")
    dates = ["-not_before", "20200101000000Z", "-not_after", "20200201000000Z"]
    openssl("x509", "-req", "-in", folder / "request", *by, *dates, "-out", folder / "over")
    (folder / "over-key").write_bytes((folder / "p256-key").read_bytes())


@dataclasses.dataclass
class Case:
    """One connection: what the server is told, what the client is, and what comes of it."""

    title: str
    server: str
    options: list[str] = dataclasses.field(default_factory=list)
    certificate: str = "p256"
    trusted: str = "authority"
    name: str = NAME
    protocol: str = ""
    text: str = LINE
    # What the client ends with: the text of its error, and with none what the server sends back.
    error: str | None = None


def cases():
    for server, group_option in [("openssl", "-groups"), ("go", "-group")]:
        for certificate in KEYS:
            yield Case(f"a certificate of {certificate}", server, certificate=certificate)
        for group in GROUPS:
            yield Case(f"keys by {group}", server, [group_option, group])
        yield Case("a protocol that both speak", server, ["-alpn" if server == "openssl" else "-protocol", "h2"], protocol="h2")
        yield Case("a certificate of the client is asked for", server, ["-verify", "1"] if server == "openssl" else ["-asks"])
        yield Case("another name", server, name="example.org", error="the certificate is not for this name")
        yield Case("another authority", server, trusted="stranger", error="of no authority that is trusted")
        yield Case("a certificate that is over", server, certificate="over", error="the certificate expired at")
    for suite in SUITES:
        yield Case(suite, "openssl", ["-ciphersuites", suite])
    yield Case("more than fits on the way", "go", text=LONG)
    yield Case("an end with no word of it", "go", ["-cuts"], error="the connection was cut off")


def server_of(case, folder):
    """The server, and the port it listens on."""
    files = folder / case.certificate, folder / f"{case.certificate}-key"
    if case.server == "openssl":
        command = ["openssl", "s_server", "-accept", "127.0.0.1:0", "-naccept", "1", "-rev", "-tls1_3"]
    else:
        command = [folder / "peer"]
    command += ["-cert", files[0], "-key", files[1], *case.options]
    server = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, text=True)
    for line in server.stdout:
        port = line.strip().removeprefix("ACCEPT 127.0.0.1:")
        if port.isdecimal():
            return server, port
    raise RuntimeError(f"no server: {command}")


def wrong_of(case, folder):
    """What went wrong with the case, and nothing where it is as it is to be."""
    server, port = server_of(case, folder)
    try:
        client = [folder / "client", port, case.name, folder / f"{case.trusted}.der", case.protocol]
        ran = subprocess.run(client, input=case.text, capture_output=True, text=True, timeout=TIMEOUT_SECONDS)
        said, _ = server.communicate(timeout=TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired as error:
        return f"it did not end: {error.cmd}"
    finally:
        server.kill()
    if case.error is not None:
        if ran.returncode == 1 and case.error in ran.stderr:
            return None
    else:
        # OpenSSL gives each line back from its end to its start.
        text = case.text[-2::-1] + "\n" if case.server == "openssl" else case.text
        if ran.returncode == 0 and ran.stdout == f"{case.protocol or '-'}\n{text}\n":
            return None
    return f"status {ran.returncode}, {ran.stdout[:200]!r}, {ran.stderr[:400]!r}; the server: {said[-600:]!r}"


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    subprocess.run([given.hype.resolve(), "build", HERE / "connect/client", "--output", folder / "client"], check=True)
    subprocess.run(["go", "build", "-o", folder / "peer", "."], cwd=HERE / "connect/peer", check=True)
    make_certificates(folder)

    every = list(cases())
    with ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(lambda case: wrong_of(case, folder), every))
    wrong = [(case, result) for case, result in zip(every, results) if result]
    for case, result in wrong:
        print(f"{case.server}, {case.title}: {result}")
    print(f"{len(every)} connections, {len(wrong)} wrong")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
