"""Wycheproof's vectors as requests that `harness` answers."""

import json
import pathlib
import urllib.request

COMMIT = "cb2308fa39a7451e03405ef4796d62dc9924d82d"
SOURCE = f"https://raw.githubusercontent.com/C2SP/wycheproof/{COMMIT}/testvectors_v1/"


def is_bytes(want):
    return lambda answer: answer == want


def starts(want):
    return lambda answer: answer.startswith(want)


def is_another(than):
    return lambda answer: not answer.startswith(than)


def aead(name):
    def requests(group, test):
        if group["ivSize"] != 96 or group["tagSize"] != 128:
            return
        words = [test["key"], test["iv"]]
        opened = is_bytes(test["msg"] if test["result"] == "valid" else "error")
        yield ["open", name, *words, test["ct"], test["aad"], test["tag"]], opened
        if test["result"] == "valid":
            yield ["seal", name, *words, test["msg"], test["aad"]], is_bytes(test["ct"] + test["tag"])

    return requests


def hmac(name):
    def requests(_, test):
        right = starts if test["result"] == "valid" else is_another
        yield ["hmac", name, test["key"], test["msg"]], right(test["tag"])

    return requests


def hkdf(name):
    def requests(_, test):
        want = test["okm"] if test["result"] == "valid" else "error"
        yield ["hkdf", name, test["ikm"], test["salt"], test["info"], test["size"]], is_bytes(want)

    return requests


HASHES = ["sha1", "sha224", "sha256", "sha384", "sha512", "sha512_224", "sha512_256"]
HASHES += ["sha3_224", "sha3_256", "sha3_384", "sha3_512"]

FILES = {
    "chacha20_poly1305": aead("chacha20poly1305"),
    **{f"hmac_{name}": hmac(name) for name in HASHES},
    **{f"hkdf_{name}": hkdf(name) for name in ["sha1", "sha256", "sha384", "sha512"]},
}


def fetched(name, folder):
    kept = folder / COMMIT / f"{name}_test.json"
    if not kept.exists():
        kept.parent.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(f"{SOURCE}{name}_test.json", timeout=60) as answer:
            kept.write_bytes(answer.read())
    return json.loads(kept.read_text())


def line(words):
    return " ".join("-" if word == "" else str(word) for word in words)


def all_requests(folder):
    """Each request with what its answer is to be, and where it is from."""
    for name, requests in FILES.items():
        for group in fetched(name, pathlib.Path(folder))["testGroups"]:
            for test in group["tests"]:
                for words, is_right in requests(group, test):
                    yield line(words), is_right, f"{name} {test['tcId']}: {test['comment']}"
