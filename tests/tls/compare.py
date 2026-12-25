#!/usr/bin/env python3
"""Holds `hype.tls` to rustls, whose translation it is: the same answer to each question.

    tests/tls/compare.py <hype> <folder> [--seed <n>] [--rounds <n>]

`<hype>` is the compiler and `<folder>` where what is built and fetched is kept. It needs cargo, curl, OpenSSL and the network.
"""

import argparse
import base64
import collections
import datetime
import json
import pathlib
import random
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).resolve().parent
SHOWN_MAX = 10

# Chains of certificates that are right and wrong, those of BetterTLS among them.
LIMBO = "815c1fbd1e84768bfb7d4b830f358a3e234a0901"


def limbo_cases(folder):
    kept = folder / f"limbo-{LIMBO}.json"
    if not kept.exists():
        url = f"https://raw.githubusercontent.com/C2SP/x509-limbo/{LIMBO}/limbo.json"
        fetch = ["curl", "--fail", "--silent", "--show-error", "--retry", "5", "--output"]
        subprocess.run([*fetch, kept, url], check=True)
    return json.loads(kept.read_text())["testcases"]


def der(pem):
    return base64.b64decode("".join(line for line in pem.splitlines() if not line.startswith("-----")))


class Question:
    """Whether a certificate is a server's, given who is trusted."""

    def __init__(self, case):
        self.id = case["id"]
        self.authorities = [der(pem) for pem in case["trusted_certs"]]
        self.end_entity = der(case["peer_certificate"])
        self.intermediates = [der(pem) for pem in case["untrusted_intermediates"]]
        name = case["expected_peer_name"]
        self.name = name["value"] if name else "example.com"
        time = case["validation_time"]
        time = datetime.datetime.fromisoformat(time) if time else datetime.datetime(2025, 6, 15, tzinfo=datetime.UTC)
        self.time = int(time.timestamp())

    def line(self):
        some = lambda certificates: ",".join(each.hex() for each in certificates) or "-"
        return f"{some(self.authorities)} {self.end_entity.hex()} {some(self.intermediates)} {self.name} {self.time}"

    def changed(self, made):
        """The line with one thing in it another."""
        old = self.authorities, self.end_entity, self.intermediates, self.time
        kind = made.randrange(8)
        if kind == 0:
            self.time += made.choice([-1, 1]) * made.choice([1, 86_400, 10**7, 10**9])
            self.time = max(self.time, 0)
        elif kind == 1 and self.intermediates:
            self.intermediates = made.sample(self.intermediates, made.randint(0, len(self.intermediates)))
        elif kind == 2:
            self.authorities = [self.end_entity]
        elif kind == 3 and self.authorities:
            at = made.randrange(len(self.authorities))
            self.authorities = [*self.authorities[:at], mutated(self.authorities[at], made), *self.authorities[at + 1:]]
        elif kind == 4 and self.intermediates:
            at = made.randrange(len(self.intermediates))
            self.intermediates = [*self.intermediates[:at], mutated(self.intermediates[at], made), *self.intermediates[at + 1:]]
        else:
            self.end_entity = mutated(self.end_entity, made)
        line = self.line()
        self.authorities, self.end_entity, self.intermediates, self.time = old
        return line


def openssl(*words):
    subprocess.run(["openssl", *words], check=True, capture_output=True)


def signed_questions(folder):
    """A chain for each algorithm that a certificate is signed by, and for some that are not taken."""
    folder.mkdir(exist_ok=True)
    keys = {
        "rsa": ["-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"],
        "short-rsa": ["-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:1024"],
        "p256": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"],
        "p384": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-384"],
        "p521": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-521"],
        "ed25519": ["-algorithm", "ED25519"],
    }
    for name, words in keys.items():
        openssl("genpkey", *words, "-out", folder / name)
    pss = lambda digest, salt: [f"-{digest}", "-sigopt", "rsa_padding_mode:pss", "-sigopt", f"rsa_pss_saltlen:{salt}"]
    ways = [(key, [f"-{digest}"]) for key in ["rsa", "p256", "p384", "p521"] for digest in ["sha1", "sha256", "sha384", "sha512"]]
    ways += [("rsa", pss("sha256", 32)), ("rsa", pss("sha384", 48)), ("rsa", pss("sha512", 64)), ("rsa", pss("sha256", 20))]
    ways += [("short-rsa", ["-sha256"]), ("ed25519", [])]
    extensions = folder / "extensions"
    extensions.write_text("subjectAltName = DNS:example.com\n")
    for number, (key, way) in enumerate(ways):
        authority, request, server = (folder / f"{kind}-{number}" for kind in ("authority", "request", "server"))
        of_ca = ["-subj", "/CN=authority", "-addext", "basicConstraints=critical,CA:TRUE"]
        openssl("req", "-x509", "-new", "-key", folder / key, "-days", "30", *of_ca, "-out", authority)
        openssl("req", "-new", "-key", folder / "p256", "-subj", "/CN=server", "-out", request)
        by = ["-CA", authority, "-CAkey", folder / key, "-days", "30", *way]
        openssl("x509", "-req", "-in", request, *by, "-extfile", extensions, "-out", server)
        yield Question({
            "id": f"{key} {' '.join(way)}",
            "trusted_certs": [authority.read_text()],
            "peer_certificate": server.read_text(),
            "untrusted_intermediates": [],
            "expected_peer_name": {"value": "example.com"},
            "validation_time": (datetime.datetime.now(datetime.UTC) + datetime.timedelta(days=1)).isoformat(),
        })


def mutated(certificate, made):
    """The certificate with a byte or two changed, taken out or put in."""
    changed = bytearray(certificate)
    for _ in range(made.randint(1, 2)):
        # The first half is where all is but the signature.
        at = made.randrange(max(1, made.choice([len(changed) // 2, len(changed)])))
        kind = made.randrange(4)
        if kind == 0:
            changed[at] ^= 1 << made.randrange(8)
        elif kind == 1:
            changed[at] = made.choice([0, 1, 0x7F, 0x80, 0x81, 0x82, 0xFF, 0x30, 0x02, 0x06, 0xA0, 0xA3])
        elif kind == 2 and len(changed) > 1:
            del changed[at]
        else:
            changed.insert(at, made.randrange(256))
    return bytes(changed)


def lines_of(folder, seed, rounds):
    questions = [Question(case) for case in limbo_cases(folder) if case["validation_kind"] == "SERVER"]
    assert questions
    questions += signed_questions(folder / "signed")
    # Those of BetterTLS are nearly all, and are much alike.
    alike = [question for question in questions if question.id.startswith("bettertls::")]
    others = [question for question in questions if not question.id.startswith("bettertls::")]
    # The largest take the most time, and a change tells no more of them.
    small = [question for question in others if len(question.line()) < 50_000]
    made = random.Random(seed)
    places = [question.id for question in questions]
    lines = [question.line() for question in questions]
    for number in range(rounds):
        question = made.choice(small if number % 2 else alike)
        places.append(f"{question.id}, changed")
        lines.append(question.changed(made))
    return places, lines


def answers_of(program, lines):
    text = "".join(line + "\n" for line in lines)
    ran = subprocess.run([program], input=text, stdout=subprocess.PIPE, text=True, check=True)
    answers = ran.stdout.split("\n")[:-1]
    assert len(answers) == len(lines), f"{len(answers)} answers to {len(lines)} lines"
    return answers


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    arguments.add_argument("--seed", default="1")
    arguments.add_argument("--rounds", type=int, default=20_000)
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    harness = folder / "harness"
    subprocess.run([given.hype.resolve(), "build", HERE / "harness", "--output", harness], check=True)
    target = folder / "target"
    build = ["cargo", "build", "--locked", "--release", "--quiet", "--manifest-path", HERE / "peer/Cargo.toml", "--target-dir", target]
    subprocess.run(build, check=True)

    places, lines = lines_of(folder, given.seed, given.rounds)
    with ThreadPoolExecutor() as pool:
        ours = pool.submit(answers_of, harness, lines)
        theirs = pool.submit(answers_of, target / "release/peer", lines)
        ours, theirs = ours.result(), theirs.result()

    wrong = 0
    for place, line, our, their in zip(places, lines, ours, theirs):
        if our != their:
            wrong += 1
            if wrong <= SHOWN_MAX:
                print(f"{place}\n    {line[:2000]}\n    gives {our}, where rustls gives {their}")
    for answer, count in collections.Counter(theirs).most_common():
        print(f"{count:7} {answer}")
    print(f"{len(lines)} asked, {wrong} wrong")
    sys.exit(wrong != 0)


if __name__ == "__main__":
    main()
