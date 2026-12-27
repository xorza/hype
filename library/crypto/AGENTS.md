# hype.crypto

What the package is and what differs from Go is in its [`README.md`](README.md), how a translation is kept in
[`library/AGENTS.md`](../AGENTS.md#what-is-translated), and what it is held to in [`tests/AGENTS.md`](../../tests/AGENTS.md).

- **The cryptography is Go's `crypto`, translated line by line, but for AES and GHASH**, which are written on the [processor's
  instructions](../../docs/DESIGN.md#several-numbers-at-once) after Go's assembly for them. Go's was audited in 2025 with one finding of low severity, is in a language that is
  safe as Hype is, and has all that TLS needs. Its AES and GHASH without assembly look bytes up in tables by the key, which the cache tells. Refused:
  those two without tables, as [BearSSL](https://bearssl.org/)'s, some [fifteen times slower](../../docs/research/2026-12-24-cryptography-tls-http.md#what-it-costs) and with no audit named, for processors that Hype leaves
  out; HACL* and libcrux, whose proof does not outlive a translation and which lack P-384 or RSA's older signatures. Cost: some hundred lines that are
  no translation.
- **Every processor that starts a Hype program has AES and the product without carries**, by a [decision of the language](../../docs/DESIGN.md), so there is one
  AES and no question to the processor. Refused: AES on plain words, less than [half the speed](../../docs/research/2026-12-24-cryptography-tls-http.md#what-it-costs), and code without the product, a fifteenth of it.
- **`tests/compare.py` gives made inputs to Go and to this package, and Wycheproof's vectors to the second.**
- **Each function that takes a secret runs under Valgrind with the secret marked as undefined**, as
  [BoringSSL's](https://boringssl.googlesource.com/boringssl/+/a6a049a6fb51a052347611d41583a0622bc89d60) do, so a branch or an address made of it
  fails CI on Linux, by `tests/timing.py`. The marks are calls of a C library, in a program that is no part of the package.
- **A program's keys come from `Random`**, the system's unless its caller put another there, as is [decided](../std/AGENTS.md).
- **What a function of the package gives away on purpose is a line of Valgrind's list `public.supp`**, by the function's name, as whether a tag is the right one, or a call of `told` where the
  answer comes back to the program, as BoringSSL marks such a value [in its
  code](https://boringssl.googlesource.com/boringssl/+/a6a049a6fb51a052347611d41583a0622bc89d60). Refused: that mark, code that every program has for one
  that is a test.
- **A text is sealed and opened in its place, with its tag beside it**, as [rustls's provider](https://docs.rs/ring/latest/ring/aead/struct.LessSafeKey.html) does.
  Refused: a text and an output, which is one copy more of each record. Cost: a program that keeps the clear text copies it.
- **A number of many limbs has a fixed most, `Nat[N]`, and no heap**, as [*ring*'s](https://github.com/briansmith/ring/blob/main/src/arithmetic.rs)
  are bounded at 8192 bits. Refused: Go's slice that grows, an allocation for each step of a signature. Cost: 1 KB for each number of RSA, however short.
- **P-256 has Go's table of its generator, 88 KB, and P-384 has none.** Refused: Go's table of P-384, 207 KB in each program, for a signature in [0.1 ms
  and not in 0.6](../../docs/research/2026-12-27-crypto-measured.md). Cost: that time, for each connection to a server whose certificate is of P-384.
- **A signature of ECDSA is hedged**, made of the key, of the digest and of new random bytes, as [Go's](https://pkg.go.dev/crypto/ecdsa#SignASN1) is, so
  a random source that fails gives no key away. `sign_deterministic` is there for who needs the same signature twice.
- **RSA signs and verifies, by keys of 2048 to 8192 bits with two primes of the same length**, as
  [*ring*](https://docs.rs/ring/latest/ring/signature/struct.RsaKeyPair.html). Refused: encryption, which TLS 1.2 without forward secrecy alone
  uses, and the making of keys, for which no protocol here asks.
- **A key of RSA that is of no primes tells so as it signs**, with `None`, as each signature is verified before it is given out. Refused: a test of
  the primes as the key is read, as slow as many signatures.
- **An answer of Wycheproof's that may be either is held to what this package does**: a public key of small order is taken by Ed25519, as by Go, and a
  compressed point is refused by ECDH.
- **AES-GCM works on eight blocks at a time, by calls of `Simd` after Go's assembly**, [4.5 GB/s where Go's own does 10.3](../../docs/research/2026-12-27-crypto-measured.md).
  Refused: the rounds and the products woven into each other by hand, as there, a thousand lines for the processor to do what it finds by itself in
  part. Cost: that half of the speed.
- **Of AES there are keys of 128 and 256 bits, as two constructors of one type**, as TLS has no other. Refused: a key as a slice, whose length can be
  wrong, as Go's.
- **A type that holds a secret for longer than a call wipes it at its end**: each private key, a `SharedSecret`, a `SharedKey`, a cipher with what it made of its key, and
  an `Hmac`. [rustls](https://docs.rs/rustls/latest/rustls/crypto/struct.SharedSecret.html) erases what it holds too, and Go does not. So none of them is `Copy`. The limit is `core.mem.wipe`'s: a
  value leaves its bytes where it was moved from, and what a function works with goes with its frame, but for the bytes of a key, a code or a seed, which are wiped there too.
  Refused: `SharedSecret` alone, by which each caller decides for the rest; a heap block for each key, which a move leaves nothing of, as nothing here allocates.
- **`constant_time_compare` of `hype.crypto` is for every program**, as Go's [`crypto/subtle`](https://pkg.go.dev/crypto/subtle#ConstantTimeCompare) is: `hype.tls` holds
  the end of a handshake to what it is to be by it, and who checks a token needs it as much. It gives a `bool`, as no program makes a choice by a number.
- **Left out**: DSA, P-224 and P-521, CBC, 3DES and RC4, which TLS without its old versions has no use for. MD5 and SHA-1 are there for protocols that name
  them, in a module `legacy`. Post-quantum signatures wait for certificates that have them.
