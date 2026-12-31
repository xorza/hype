# hype.crypto

What the package is and what differs from Go is in its [`README.md`](README.md), how a translation is kept in [`library/AGENTS.md`](../AGENTS.md#what-is-translated), and what it is held to in [`tests/AGENTS.md`](../../tests/AGENTS.md).

- **The cryptography is Go's `crypto`, translated line by line, but for AES and GHASH**, which are written on the [processor's instructions](../../docs/DESIGN.md#several-numbers-at-once) after Go's assembly for them. Go's was audited in 2025 with one finding of low severity, is in a language that is safe as Hype is, and has all that TLS needs. Its AES and GHASH without assembly look bytes up in tables by the key, which the cache tells.
  - Refused: those two without tables, as [BearSSL](https://bearssl.org/)'s, some [fifteen times slower](../../docs/research/2026-12-24-cryptography-tls-http.md#what-it-costs) and with no audit named, for processors that Hype leaves out.
  - Cost: some hundred lines that are no translation.
- **Every processor that starts a Hype program has AES and the product without carries**, by a [decision of the language](../../docs/DESIGN.md), so there is one AES and no question to the processor.
- **`tests/compare.py` gives made inputs to Go and to this package, and Wycheproof's vectors to the second.**
- **Each function that takes a secret runs under Valgrind with the secret marked as undefined**, as [BoringSSL's](https://boringssl.googlesource.com/boringssl/+/a6a049a6fb51a052347611d41583a0622bc89d60) do, so a branch or an address made of it fails CI on Linux, by `tests/timing.py`. The marks are calls of a C library, in a program that is no part of the package.
- **What a function of the package gives away on purpose is a line of Valgrind's list `public.supp`**, by the function's name, as whether a tag is the right one, or a call of `told` where the answer comes back to the program, as BoringSSL marks such a value [in its code](https://boringssl.googlesource.com/boringssl/+/a6a049a6fb51a052347611d41583a0622bc89d60).
- **A text is sealed and opened in its place, with its tag beside it**, as [rustls's provider](https://docs.rs/ring/latest/ring/aead/struct.LessSafeKey.html) does.
  - Cost: a program that keeps the clear text copies it.
- **A number of many limbs has a fixed most, `Nat<N>`, and no heap**, as [*ring*'s](https://github.com/briansmith/ring/blob/main/src/arithmetic.rs) are bounded at 8192 bits.
  - Cost: 1 KB for each number of RSA, however short.
- **P-256 has Go's table of its generator, 88 KB, and P-384 has none.**
  - Refused: Go's table of P-384, 207 KB in each program, for a signature in [0.1 ms and not in 0.6](../../docs/research/2026-12-27-crypto-measured.md).
  - Cost: that time, for each connection to a server whose certificate is of P-384.
- **A signature of ECDSA is hedged**, made of the key, of the digest and of new random bytes, as [Go's](https://pkg.go.dev/crypto/ecdsa#SignASN1) is, so a random source that fails gives no key away. `sign_deterministic` is there for who needs the same signature twice.
- **ECDSA by a fixed number is told the hash by name**, as both paddings of RSA are, so a signature names its hash in one way.
- **RSA signs and verifies, by keys of 2048 to 8192 bits with two primes of the same length**, as [*ring*](https://docs.rs/ring/latest/ring/signature/struct.RsaKeyPair.html).
  - Refused: encryption, which TLS 1.2 without forward secrecy alone uses, and the making of keys, for which no protocol here asks.
- **A key of RSA that is of no primes tells so as it signs**, with `None`, as each signature is verified before it is given out.
  - Refused: a test of the primes as the key is read, as slow as many signatures.
- **An answer of Wycheproof's that may be either is held to what this package does**: a public key of small order is taken by Ed25519, as by Go, and a compressed point is refused by ECDH.
- **AES-GCM works on eight blocks at a time, by calls of `Simd` after Go's assembly**, [4.5 GB/s where Go's own does 10.3](../../docs/research/2026-12-27-crypto-measured.md).
  - Cost: that half of the speed.
- **Of AES there are keys of 128 and 256 bits, as two constructors of one type**, as TLS has no other.
- **Each part of a key is a `Secret` of `core.mem`, which wipes it as it ends**: in each private key, `SharedSecret`, `SharedKey`, cipher and digest, and where a function holds the bytes of a key, a code or a seed, or a number made of one, in a variable. [rustls](https://docs.rs/rustls/latest/rustls/crypto/struct.SharedSecret.html) erases what it holds too, and Go does not.
  - What an expression works with goes with its frame, and a value leaves its bytes where it was moved from.
  - A digest does so whatever its text, as an `Hmac` is made of them. Refused: a mark on those of a secret, which somebody forgets.
- **Each public function that computes with a private key or agrees on a secret runs in `even_timing`**, whole and not the parts that hold the secret, so what is changed in one stays covered. The two writes of the bit are not to be measured beside an Ed25519 signature of 22 us on Apple's ARM.
- **ChaCha20 is computed eight blocks at a time**, by `Simd`, which takes [half the time](../../docs/research/2026-12-30-chacha20.md) of one after the other.
  - Cost: a text of a few bytes takes as long as one of 448.
- **`constant_time_compare` of `hype.crypto` is for every program**, as Go's [`crypto/subtle`](https://pkg.go.dev/crypto/subtle#ConstantTimeCompare) is: `hype.tls` holds the end of a handshake to what it is to be by it, and who checks a token needs it as much.
- **Left out**: DSA, P-224 and P-521, CBC, 3DES and RC4, which TLS without its old versions has no use for. MD5 and SHA-1 are there for protocols that name them, in a module `legacy`. Post-quantum signatures wait for certificates that have them.
