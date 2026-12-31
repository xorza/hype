# hype.crypto

Hashes, keys and ciphers, on every system Hype builds for, with no `unsafe` code.

**Nobody has audited this package.** It is Go's `crypto`, translated line by line, and an audit of a source says nothing of a translation.

- **The source is [Go](https://github.com/golang/go) 1.27.5**, the commit `f5502b774a978526436e7e00b1ddcdd37467d183`. Each file starts with the files it
  is of and their commit.
- **Go's was [audited in 2025](https://go.dev/blog/tob-crypto-audit)** by Trail of Bits, with one finding of low severity. The audit does not name
  ChaCha20 or Poly1305.
- **It is held to Go**: by its own tests, and by [`tests/`](tests), where both are given the same made inputs, and
  [Wycheproof](https://github.com/C2SP/wycheproof)'s vectors. There Valgrind watches that no branch and no address is made of a secret.

```
use crypto.hash.Hash
use crypto.sha256

let sum = sha256.sum256("abc".as_bytes())

mut digest = sha256.Digest.new()
digest.write("a".as_bytes())
digest.write("bc".as_bytes())
```

Its keys come from `Random`, so a program that names it says `allow_effects: (Random: ["hype.crypto"])`.

| Module | |
| --- | --- |
| `sha256`, `sha512`, `sha3`, `sha3.shake` | SHA-2, SHA-3 and SHAKE |
| `hmac`, `hkdf` | over each of these hashes |
| `aes.gcm`, `chacha20poly1305` | ciphers that authenticate, each an `aead.Aead` |
| `ecdh`, `mlkem` | two sides agree on a key: X25519, P-256 and P-384, and ML-KEM-768 |
| `ecdsa`, `ed25519`, `rsa` | signatures: over P-256 and P-384, Ed25519, and PKCS #1 v1.5 and PSS |
| `legacy.md5`, `legacy.sha1` | broken, for protocols that name them |

## What differs from Go

The files, the functions, their names and their order are Go's, but for:

- **Names have Hype's case**, and a type or a function stands in the module of its file: `New224` of `sha256.go` is `sha256.Digest.new224`.
- **An array where Go takes a slice of one length**, for a key, a nonce, a tag, so a wrong length does not compile, and the error for it is gone.
- **The caller gives the memory**: `finish(&mut out)` for `Sum(in) []byte`, and nothing here allocates. It has the name that every digest and encoder of these packages ends by.
- **A text is sealed and opened in its place**, with its tag beside it, as Hype has no two references to one memory of which one writes. The checks
  that Go makes of such an overlap are gone.
- **Each part of a key is a `Secret` of `core.mem`, which is wiped as it ends**: a key, a shared secret, a cipher, what a hash holds of its text, and
  the numbers that a function makes of them. Go leaves them to its collector. What a move left behind stays.
- **What is done with a private key runs in `even_timing` of `core.timing`**, as does the agreement on a secret, so an ARM processor is told that each
  instruction is to take the same time whatever its data is. A cipher, a MAC and a hash go without, as they are called for each text: a program that wants it
  for them puts the call in `even_timing` too. In Go a program asks for all of it by itself.
- **The hash of a digest that is signed is a `HashName`**, for PKCS #1, PSS and ECDSA, as Go's `crypto.Hash`, but with neither MD5 nor SHA-1.
- **A key of RSA is read of its ASN.1 here**, which is `crypto/x509`'s in Go, and `Hmac.verify` stands for `hmac.Equal`.
- **A signature of ECDSA is a type of its own**, `ecdsa.Signature`, as it is of RSA, and `constant_time_compare` gives a `bool`.
- **A whole text is hashed at once by the common hashes alone**, `sum256`, `sum384` and `sum512` of SHA-2 and `sum256` and `sum512` of SHA-3. For Go's `Sum224`, `Sum512_224`,
  `Sum512_256`, SHA-3's `Sum384` and `SumSHAKE128` a program writes to the `Digest` or the `Shake`.
- **A state is copied by `clone` where Go writes it as bytes and reads it back**, as `hmac` does for a second text by one key.
- **An addition that may wrap says so**, `wrapping_add`, as `+` panics where it overflows, which is a branch. The panics of Poly1305 for what its
  own bounds rule out are gone with it, as they are a branch on a secret.
- **A curve is an enum and a key a value of one type**, where Go has an interface, or a type parameter of its internal code.
- **What may fail for one reason gives an `Option`**, and whether a signature is right is a `bool`, for Go's error with a text.
- **A text to be opened that is longer than one is sealed is an `OpenError`**, where Go panics, as its length is the other side's.
- **A key is asked of the random source four times**, and a program whose source gives none that fits by then ends with a panic, where Go asks for ever.
- **A number has a fixed most, with no heap**: 8192 bits for RSA and the order's for a curve. So a longer key of RSA is refused, and a shorter one than
  2048 bits, which Go takes from 1024 on.
- **A key of RSA has two primes of the same length**, as FIPS 186-5 asks and *ring* does. Go signs by others too.
- **A salt of PSS is as long as the hash**, both signed and verified, as TLS has it. Go finds the length out of a signature.
- **P-384 has no table of the generator**, so a key is made as slowly as a secret is agreed on, in some 0.6 ms.
- **The tables of edwards25519 are written out**, where Go computes them when they are first needed, as nothing here is global and changes.
- **AES and GHASH are written on the processor's instructions**, by `Simd`, after Go's assembly for x86-64, and are the same on aarch64. Go's own for a
  processor without them looks bytes up in tables by the key, which the cache tells.
- **ChaCha20 is computed eight blocks at a time**, by `Simd`, where Go's code without assembly takes one after the other.
- **One implementation of each**, where Go has another in assembly for some processors.
- **Left out**: what serves FIPS 140 alone, `hkdf.Key`, which is `extract` and then `expand`, SHA-1 in constant time, which only the ciphers of old versions of TLS need, and XChaCha20 and cSHAKE,
  which nothing here uses. Of AES: keys of 192 bits, nonces and tags of another length, and its other modes. Of the keys: the compressed form of a point, which the certificates of the web do not
  have, P-224, P-521, ML-KEM-1024,
  the variants Ed25519ph and Ed25519ctx, and RSA's encryption and the making of its keys.

## License

Go's, and that of Fiat Cryptography, which wrote the arithmetic of three fields: [`LICENSE`](LICENSE), BSD with three clauses and with one.
