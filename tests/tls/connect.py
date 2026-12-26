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
# Those of 1.2, by the kind of key that signs in each.
SUITES_1_2 = {
    f"ECDHE-{signer}-{sealer}": certificate
    for signer, certificate in [("ECDSA", "p256"), ("RSA", "rsa")]
    for sealer in ["AES128-GCM-SHA256", "AES256-GCM-SHA384", "CHACHA20-POLY1305"]
}
SUITES = ["TLS_AES_128_GCM_SHA256", "TLS_AES_256_GCM_SHA384", "TLS_CHACHA20_POLY1305_SHA256"]
KEYS = {
    "p256": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"],
    "p384": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-384"],
    "rsa": ["-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"],
    "ed25519": ["-algorithm", "ED25519"],
}
# The keys that are written as before PKCS #8 too, by SEC 1 and PKCS #1.
TRADITIONAL = {"p256-traditional": "p256", "rsa-traditional": "rsa"}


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
    for name, of in TRADITIONAL.items():
        openssl("pkey", "-in", folder / f"{of}-key", "-traditional", "-out", folder / f"{name}-key")
        (folder / name).write_bytes((folder / of).read_bytes())
    openssl("req", "-new", "-key", folder / "p256-key", "-subj", "/CN=server", "-out", folder / "request")
    dates = ["-not_before", "20200101000000Z", "-not_after", "20200201000000Z"]
    openssl("x509", "-req", "-in", folder / "request", *by, *dates, "-out", folder / "over")
    (folder / "over-key").write_bytes((folder / "p256-key").read_bytes())


@dataclasses.dataclass
class Case:
    """A client that comes to a server, one of which is `hype.tls`, and what comes of it."""

    title: str
    # Whom `hype.tls` speaks with, and whether that is the server.
    peer: str
    is_peer_server: bool = True
    # The one version that the other end speaks, by its option.
    version: str = "-tls1_3"
    # What the other end is told beside what is below.
    options: list[str] = dataclasses.field(default_factory=list)
    certificate: str = "p256"
    trusted: str = "authority"
    # The certificate that the client shows, if any, and whom the server takes to vouch for it, if it asks.
    shown: str = ""
    asked: str = ""
    name: str = NAME
    protocol: str = ""
    text: str = LINE
    # Which handshakes `hype.tls` is to see, one after the other.
    kinds: list[str] = dataclasses.field(default_factory=lambda: ["Full"])
    # What `hype.tls` ends with: the text of its error.
    error: str | None = None

    def peer_status(self):
        """What the other end ends with: an error where `hype.tls` has one, unless it made it, or is a server that waits for the next client."""
        goes_on = self.peer == "openssl" and self.is_peer_server
        return 1 if self.error is not None and "-cuts" not in self.options and not goes_on else 0


RETRIED = "FullWithHelloRetryRequest"


def cases():
    yield from cases_of_a_client()
    yield from cases_of_a_server()
    for case in cases_of_1_2():
        yield dataclasses.replace(case, title=f"by 1.2, {case.title}", version="-tls1_2")


def cases_of_1_2():
    twice = ["Full", "Resumed"]
    for is_peer_server in [True, False]:
        for peer, group_option in [("openssl", "-groups"), ("go", "-group")]:
            for certificate in KEYS:
                yield Case(f"a certificate of {certificate}", peer, is_peer_server, certificate=certificate, kinds=twice)
                yield Case(
                    f"a certificate of the client of {certificate}", peer, is_peer_server, shown=certificate, asked="authority", kinds=twice
                )
            for group in ["X25519", "P-256", "P-384"]:
                # Before 1.3 a client says by its groups which curves a certificate may be of too.
                options = [group_option, group]
                yield Case(f"keys by {group}", peer, is_peer_server, options=options, certificate="rsa", kinds=twice)
            yield Case("a protocol that both speak", peer, is_peer_server, protocol="h2", kinds=twice)
        for suite, certificate in SUITES_1_2.items():
            yield Case(suite, "openssl", is_peer_server, options=["-cipher", suite], certificate=certificate, kinds=twice)
        yield Case("more than fits on the way", "go", is_peer_server, text=LONG)
    yield Case("a secret of no whole handshake", "openssl", options=["-no_ems"], kinds=["Full", "Full"])
    yield Case("a secret of no whole handshake", "openssl", False, options=["-no_ems"])
    yield Case("a session that the server keeps", "openssl", options=["-no_ticket"], kinds=twice)
    yield Case("a certificate of the client is asked for, and there is none", "openssl", options=["-verify", "1"], kinds=twice)
    yield Case("another authority", "go", trusted="stranger", error="of no authority that is trusted")
    yield Case("an end with no word of it", "go", options=["-cuts"], error="the connection was cut off")
    yield Case("a client that takes no ticket", "openssl", False, options=["-no_ticket"])
    yield Case("a client with no certificate", "go", False, asked="authority", error="peer sent no certificates")
    yield Case("a client that trusts nobody of it", "go", False, trusted="stranger", error="received fatal alert")


def cases_of_a_client():
    for peer, group_option in [("openssl", "-groups"), ("go", "-group")]:
        for certificate in KEYS:
            yield Case(f"a certificate of {certificate}", peer, certificate=certificate)
            yield Case(f"a certificate of the client of {certificate}", peer, shown=certificate, asked="authority", kinds=["Full", "Resumed"])
        for group in GROUPS:
            # The client sends keys of the first two, and knows better the next time.
            kinds = [RETRIED if group.startswith("P-") else "Full", "Resumed"]
            yield Case(f"keys by {group}", peer, options=[group_option, group], kinds=kinds)
        yield Case("a protocol that both speak", peer, protocol="h2")
        asks = ["-verify", "1"] if peer == "openssl" else ["-asks"]
        yield Case("a certificate of the client is asked for, and there is none", peer, options=asks)
        yield Case("another name", peer, name="example.org", error="the certificate is not for this name")
        yield Case("another authority", peer, trusted="stranger", error="of no authority that is trusted")
        yield Case("a certificate that is over", peer, certificate="over", error="the certificate expired at")
    for suite in SUITES:
        yield Case(suite, "openssl", options=["-ciphersuites", suite], kinds=["Full", "Resumed"])
    yield Case("more than fits on the way", "go", text=LONG)
    yield Case("an end with no word of it", "go", options=["-cuts"], error="the connection was cut off")


def cases_of_a_server():
    for peer, group_option in [("openssl", "-groups"), ("go", "-group")]:
        for certificate in [*KEYS, *TRADITIONAL]:
            yield Case(f"a certificate of {certificate}", peer, False, certificate=certificate)
        for certificate in KEYS:
            yield Case(f"a certificate of the client of {certificate}", peer, False, shown=certificate, asked="authority", kinds=["Full", "Resumed"])
        for group in GROUPS:
            yield Case(f"keys by {group}", peer, False, options=[group_option, group], kinds=["Full", "Resumed"])
        yield Case("a protocol that both speak", peer, False, protocol="h2")
        yield Case("a client with no certificate", peer, False, asked="authority", error="peer sent no certificates")
        # Go shows no certificate that the server says it would not take.
        error = "of no authority that is trusted" if peer == "openssl" else "peer sent no certificates"
        yield Case("a client of another authority", peer, False, shown="p256", asked="stranger", error=error)
        yield Case("a client that trusts nobody of it", peer, False, trusted="stranger", error="received fatal alert")
    for suite in SUITES:
        yield Case(suite, "openssl", False, options=["-ciphersuites", suite], kinds=["Full", "Resumed"])
    only_one_key = ["-groups", "*X25519/X25519MLKEM768"]
    yield Case("keys of a group that is not the best", "openssl", False, options=only_one_key, kinds=[RETRIED, "Resumed"])
    yield Case("more than fits on the way", "go", False, text=LONG)


def pair_of(folder, name):
    """The files of a certificate and its key."""
    return [str(folder / name), str(folder / f"{name}-key")] if name else ["", ""]


def version_of(case):
    """The option of the program in Go, which speaks 1.3 without it."""
    return ["-tls1_2"] if case.version == "-tls1_2" else []


def port_of(server, command):
    """The port that a server says it listens on."""
    for line in server.stdout:
        port = line.strip().removeprefix("ACCEPT 127.0.0.1:")
        if port.isdecimal():
            return port
    raise RuntimeError(f"no server: {command}")


def peer_server(case, folder):
    certificate, key = pair_of(folder, case.certificate)
    count = str(len(case.kinds))
    if case.peer == "openssl":
        command = ["openssl", "s_server", "-accept", "127.0.0.1:0", "-naccept", count, "-rev", case.version]
        if case.asked:
            command += ["-Verify", "1", "-verify_return_error", "-CAfile", folder / case.asked]
    else:
        command = [folder / "peer", "-count", count, *version_of(case)]
        if case.asked:
            command += ["-trusted", folder / case.asked]
    if case.protocol:
        command += ["-alpn" if case.peer == "openssl" else "-protocol", case.protocol]
    return [*command, "-cert", certificate, "-key", key, *case.options]


def peer_clients(case, folder, port):
    """The commands of the other end, which come one after the other."""
    count = len(case.kinds)
    shown = ["-cert", folder / case.shown, "-key", folder / f"{case.shown}-key"] if case.shown else []
    if case.peer == "go":
        protocol = ["-protocol", case.protocol] if case.protocol else []
        trusted = ["-name", case.name, "-trusted", folder / case.trusted, "-count", str(count)]
        yield [folder / "peer", *version_of(case), "-connect", port, *trusted, *protocol, *shown, *case.options]
        return
    session = folder / f"session-{port}"
    for number in range(count):
        command = ["openssl", "s_client", "-connect", f"127.0.0.1:{port}", "-servername", case.name, case.version, "-quiet"]
        command += ["-CAfile", folder / case.trusted, "-verify_return_error"]
        command += ["-sess_out" if number == 0 else "-sess_in", session]
        command += ["-alpn", case.protocol] if case.protocol else []
        yield [*command, *shown, *case.options]


def run(command, text):
    return subprocess.run(command, input=text, capture_output=True, text=True, timeout=TIMEOUT_SECONDS)


def wrong_of_client(case, folder):
    command = peer_server(case, folder)
    server = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, text=True)
    try:
        port = port_of(server, command)
        trusted = folder / f"{case.trusted}.der"
        options = ["--count", str(len(case.kinds)), *(["--protocol", case.protocol] if case.protocol else [])]
        if case.shown:
            options += ["--certificate", folder / case.shown, "--key", folder / f"{case.shown}-key"]
        client = [folder / "client", port, case.name, trusted, *options]
        ran = run(client, case.text)
        said, _ = server.communicate(timeout=TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired as error:
        return f"it did not end: {error.cmd}"
    finally:
        server.kill()
    # OpenSSL gives each line back from its end to its start.
    text = case.text[-2::-1] + "\n" if case.peer == "openssl" else case.text
    expected = "".join(f"{kind} {case.protocol or '-'}\n{text}\n" for kind in case.kinds)
    return wrong_of(case, ran.returncode, ran.stdout, ran.stderr, expected, [server.returncode], said)


def wrong_of_server(case, folder):
    options = ["--count", str(len(case.kinds)), *(["--protocol", case.protocol] if case.protocol else [])]
    if case.asked:
        options += ["--trusted", folder / f"{case.asked}.der"]
    command = [folder / "server", *pair_of(folder, case.certificate), str(len(case.text)), *options]
    server = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, stdin=subprocess.DEVNULL, text=True)
    try:
        port = port_of(server, command)
        ran = [run(client, case.text) for client in peer_clients(case, folder, port)]
        output, errors = server.communicate(timeout=TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired as error:
        return f"it did not end: {error.cmd}"
    finally:
        server.kill()
    said = "".join(client.stderr for client in ran)
    came = "".join(client.stdout for client in ran)
    if case.error is None and came != case.text * len(case.kinds):
        return f"the client had {came[:200]!r}; {said[-600:]!r}; the server: {errors!r}"
    expected = "".join(f"{kind} {case.protocol or '-'} {'true' if case.shown else 'false'}\n" for kind in case.kinds)
    return wrong_of(case, server.returncode, output, errors, expected, [client.returncode for client in ran], said)


def wrong_of(case, status, output, errors, expected, peer_statuses, said):
    """What went wrong at the end of `hype.tls` or at the other, and nothing where it is as it is to be."""
    is_right = status == 0 and output == expected if case.error is None else status == 1 and case.error in errors
    if is_right and all(one == case.peer_status() for one in peer_statuses):
        return None
    return f"status {status}, {output[:200]!r}, {errors[:400]!r}; the other end: status {peer_statuses}, {said[-600:]!r}"


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    for end in ["client", "server"]:
        subprocess.run([given.hype.resolve(), "build", HERE / "connect" / end, "--output", folder / end], check=True)
    subprocess.run(["go", "build", "-o", folder / "peer", "."], cwd=HERE / "connect/peer", check=True)
    make_certificates(folder)

    every = list(cases())
    with ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(lambda case: (wrong_of_client if case.is_peer_server else wrong_of_server)(case, folder), every))
    wrong = [(case, result) for case, result in zip(every, results) if result]
    for case, result in wrong:
        print(f"{case.peer} as a {'server' if case.is_peer_server else 'client'}, {case.title}: {result}")
    print(f"{len(every)} connections, {len(wrong)} wrong")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
