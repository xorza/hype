"""Wycheproof's vectors as requests that `harness` answers."""

import json
import pathlib
import subprocess

COMMIT = "cb2308fa39a7451e03405ef4796d62dc9924d82d"
SOURCE = f"https://raw.githubusercontent.com/C2SP/wycheproof/{COMMIT}/testvectors_v1/"


def is_bytes(want):
    return lambda answer: answer == want


def starts(want):
    return lambda answer: answer.startswith(want)


def is_another(than):
    return lambda answer: not answer.startswith(than)


def aead(**names):
    """`names` has the cipher for each size of a key that is there."""

    def requests(group, test):
        name = names.get(f"of_{group['keySize']}")
        if name is None or group["ivSize"] != 96 or group["tagSize"] != 128:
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


def hkdf(name, hash_size):
    def requests(_, test):
        # More than 255 hashes is a mistake of the program that asks, and a panic, which gives no answer.
        if test["size"] <= 255 * hash_size:
            assert test["result"] == "valid", test
            yield ["hkdf", name, test["ikm"], test["salt"], test["info"], test["size"]], is_bytes(test["okm"])

    return requests


def ecdh(curve):
    def requests(_, test):
        # A compressed point is one that need not be taken, and a secret of zeros of X25519 one that must not be.
        is_refused = test["result"] == "invalid" or "CompressedPoint" in test["flags"]
        is_refused = is_refused or (curve == "x25519" and not test["shared"].strip("0"))
        # A number as DER writes it, with a zero before it or without those it starts with.
        private = test["private"] if curve == "x25519" else test["private"].lstrip("0").zfill(SCALAR_DIGITS[curve])
        yield ["ecdh", curve, private, test["public"]], is_bytes("error" if is_refused else test["shared"])

    return requests


def verified(operation, *parameters, key, by_hash=True, taken=("valid",)):
    """A signature, of which the answer is whether it is right."""

    def requests(group, test):
        names = [hash_name(group["sha"])] if by_hash else []
        want = "01" if test["result"] in taken else "00"
        yield [operation, *names, *parameters, key(group), test["msg"], test["sig"]], is_bytes(want)

    return requests


def der_numbers(der):
    """The numbers of a sequence whose length is written in two bytes."""
    at, numbers = 4, []
    while at < len(der):
        size, at = der[at + 1], at + 2
        if size & 0x80:
            digits = size & 0x7F
            size, at = int.from_bytes(der[at : at + digits], "big"), at + digits
        numbers.append(int.from_bytes(der[at : at + size], "big"))
        at += size
    return numbers


def rsa_signed(group, test):
    if group["sha"] != "SHA-1":
        # The key without the header of PKCS #8, which tells its algorithm.
        _, key = group["privateKeyPkcs8"].split("300d06092a864886f70d0101010500")
        # Go takes primes that are not each of half the modulus's bits.
        _, n, _, _, p, q, *_ = der_numbers(bytes.fromhex(key[8:]))
        is_refused = 2 * p.bit_length() != n.bit_length() or 2 * q.bit_length() != n.bit_length()
        want = "error" if is_refused else test["sig"]
        yield ["rsa_sign", hash_name(group["sha"]), key[8:], test["msg"]], is_bytes(want)


def mlkem(_, test):
    if test["result"] == "valid":
        yield ["mlkem_key", test["seed"]], is_bytes(test["ek"])
    yield ["mlkem_open", test["seed"], test["c"]], is_bytes(test["K"] or "error")


def mlkem_key(_, test):
    yield ["mlkem_key", test["seed"]], is_bytes(test["ek"])


def mlkem_sealed(_, test):
    want = test["K"] + test["c"] if test["result"] == "valid" else "error"
    yield ["mlkem_seal", test["ek"], test["m"]], is_bytes(want)


def hash_name(name):
    return name.lower().replace("sha-", "sha").replace("-", "_").replace("/", "_")


def ec_key(group):
    return group["publicKey"]["uncompressed"]


def ed_key(group):
    return group["publicKey"]["pk"]


def rsa_key(group):
    return group["publicKeyAsn"]


SCALAR_DIGITS = {"p256": 64, "p384": 96}

HASHES = ["sha1", "sha224", "sha256", "sha384", "sha512", "sha512_224", "sha512_256"]
HASHES += ["sha3_224", "sha3_256", "sha3_384", "sha3_512"]

ECDSA = ["256r1_sha256", "256r1_sha512", "256r1_sha3_256", "256r1_sha3_512"]
ECDSA += ["384r1_sha256", "384r1_sha384", "384r1_sha512", "384r1_sha3_384", "384r1_sha3_512"]

RSA_PKCS1 = ["2048_sha224", "2048_sha256", "2048_sha384", "2048_sha512", "2048_sha512_224", "2048_sha512_256"]
RSA_PKCS1 += ["2048_sha3_224", "2048_sha3_256", "2048_sha3_384", "2048_sha3_512"]
RSA_PKCS1 += ["3072_sha256", "3072_sha384", "3072_sha512", "4096_sha256", "4096_sha384", "4096_sha512"]
RSA_PKCS1 += ["8192_sha256", "8192_sha384", "8192_sha512"]

# With a salt as long as the hash.
RSA_PSS = ["2048_sha256_mgf1_32", "2048_sha384_mgf1_48", "2048_sha512_224_mgf1_28", "2048_sha512_256_mgf1_32"]
RSA_PSS += ["3072_sha256_mgf1_32", "4096_sha256_mgf1_32", "4096_sha384_mgf1_48", "4096_sha512_mgf1_64"]

FILES = {
    "chacha20_poly1305": aead(of_256="chacha20poly1305"),
    "aes_gcm": aead(of_128="aes_128_gcm", of_256="aes_256_gcm"),
    **{f"hmac_{name}": hmac(name) for name in HASHES},
    **{f"hkdf_{name}": hkdf(name, size) for name, size in [("sha1", 20), ("sha256", 32), ("sha384", 48), ("sha512", 64)]},
    "x25519": ecdh("x25519"),
    "ecdh_secp256r1_ecpoint": ecdh("p256"),
    "ecdh_secp384r1_ecpoint": ecdh("p384"),
    **{f"ecdsa_secp{name}": verified("ecdsa_verify", f"p{name[:3]}", key=ec_key) for name in ECDSA},
    # As Go, which takes a public key of small order.
    "ed25519": verified("ed25519_verify", key=ed_key, by_hash=False, taken=("valid", "acceptable")),
    "mlkem_768": mlkem,
    "mlkem_768_keygen_seed": mlkem_key,
    "mlkem_768_encaps": mlkem_sealed,
    **{f"rsa_signature_{name}": verified("rsa_verify", key=rsa_key) for name in RSA_PKCS1},
    **{f"rsa_pss_{name}": verified("rsa_pss_verify", key=rsa_key) for name in RSA_PSS},
    **{f"rsa_pkcs1_{size}_sig_gen": rsa_signed for size in [2048, 3072, 4096]},
}


def fetched(name, folder):
    kept = folder / COMMIT / f"{name}_test.json"
    if not kept.exists():
        # GitHub turns some of so many away for a while.
        fetch = ["curl", "--fail", "--silent", "--show-error", "--retry", "5", "--create-dirs", "--output"]
        subprocess.run([*fetch, kept, f"{SOURCE}{name}_test.json"], check=True)
    return json.loads(kept.read_text())


def line(words):
    return " ".join("-" if word == "" else str(word) for word in words)


def all_requests(folder):
    """Each request with what its answer is to be, and where it is from."""
    for name, requests in FILES.items():
        count = 0
        for group in fetched(name, pathlib.Path(folder))["testGroups"]:
            for test in group["tests"]:
                for words, is_right in requests(group, test):
                    count += 1
                    yield line(words), is_right, f"{name} {test['tcId']}: {test.get('comment', '')}"
        if count == 0:
            raise RuntimeError(f"no vector of {name} is asked for")
