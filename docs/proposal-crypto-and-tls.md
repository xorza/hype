# `hype.crypto` and `hype.tls`

Two packages apart from `std`: cryptography translated line by line from code that was audited, and TLS over it. What was compared and measured is
[here](research/2026-12-24-cryptography-tls-http.md).

## Decided one by one

- **The cryptography is Go's `crypto`, translated line by line, and AES and GHASH are [BearSSL](https://bearssl.org/)'s.** Go's was audited in 2025
  with one finding of low severity, is in a language that is safe as Hype is, and has all that TLS needs. Its AES and GHASH without assembly look
  bytes up in tables by the key, which the cache tells, so those two come from the library made against that. Refused: Go's alone, for that; HACL* and
  libcrux, whose proof does not outlive a translation and which lack P-384 or RSA's older signatures; BearSSL alone, in beta and with no audit named.
  Cost: two sources, and no audit of BearSSL's part.
- **TLS is [rustls](https://github.com/rustls/rustls) and [webpki](https://github.com/rustls/webpki), translated.** Both were audited, in 2020. rustls
  has no `unsafe`, and does no input or output, so it stands over any `Net`. Refused: Go's `crypto/tls` and `x509`, which its audit left out and which
  read the connection themselves; one of our own, new code where a mistake costs most. Cost: some 28,000 lines before what is left out, and the values
  it shares by `Arc` become ones that are lent.
- **TLS 1.3 and 1.2, the last with a fresh key for each connection and authenticated ciphers alone**, as rustls has it. Refused: 1.3 alone, by which a
  client fails on a tenth of the sites there are. Cost: 2,300 lines and a second handshake.
- **macOS and Windows are asked whether a certificate is trusted, and on Linux webpki decides, by the system's list.** So what the machine's owner
  trusts or distrusts counts, as in Go. Refused: the system's lists read and judged by our code, which leave out what is distrusted; a list in the
  package, which ages with the program. Cost: a certificate may pass on one system and not on another.
- **The two are one repository, apart from this one, and [`hype.http`](proposal-http.md) another**, as the first two change for a mended hole and the
  third for a feature. A program raises `hype.tls` in its own manifest and waits for no release of `hype.http`. Refused: `library/`, by which a mended
  hole is a version of `std` too. Cost: a change of `std` that they need is two commits.
- **A product of two `u64` in 128 bits, `a.mul_wide(b)`, a `(high:, low:)`, is an operation of the language**, as the curves are made of it. Refused:
  four products of 32 bits, twice the time and no longer the source's lines.
- **AES and the product without carries go by the processor's instructions, where it has them, on [`Simd`](proposal-simd.md) values.** Refused: two
  operations on plain words, half the speed; none until TLS is measured, 169 MB/s.

## What makes it as safe as it can be

- **A translation has no audit, and says so.** The README names the source, its commit and its audits, and that nobody has audited the translation.
- **It keeps to its source**: the same files, functions, names and order, so a reader compares the two side by side, and a change there is carried
  over. Each file names the commit it is of. What differs, as a slice for a pointer or a named result for two, is listed in one place with its reason.
  Refused: code as Hype would have it, which nobody can compare.
- **It is held to more than its source's tests**: those, NIST's vectors, [Wycheproof](https://github.com/C2SP/wycheproof)'s, and made inputs given to
  it and to the original, whose bytes have to be the same. The table-free AES and the processor's are held to each other. TLS runs BoringSSL's
  [`bogo`](https://github.com/rustls/rustls/tree/main/bogo), as rustls does, and connects to OpenSSL and Go both ways.
- **The compiler makes no branch and no address of arithmetic**, a promise of `ir/AGENTS.md` held by a test that reads the machine code of a choice, a
  comparison and a swap on both processors. It is so today. An `if`, an index and `/` are what they say, so code that keeps a secret has none by it.
  `Simd`'s operations are under the same promise.
- **Neither package has `unsafe` code but `hype.tls`'s calls of the system for a certificate**, which stand in a module of their own.
- **A program's keys come from `Random`**, the system's unless its caller put another there, as is [decided](../library/AGENTS.md).

## Mine, to be refused

- **X25519MLKEM768 is there from the start**, as most connections to large sites have it, and what is recorded today is read once a quantum computer
  can. Cost: 1,100 lines, and the 700 of SHA-3.
- **Left out**: QUIC and ECH of rustls; TLS 1.0 and 1.1, CBC, 3DES, RC4, DSA, P-224 and P-521. MD5 and SHA-1 are there for protocols that name them,
  in a module `legacy`. Post-quantum signatures wait for certificates that have them.
- **ChaCha20 is offered first where the processor has no AES instructions**, as Go does.
- **A secret is wiped where its source wipes it, and nothing more is promised**: a value that moves leaves its bytes behind, and no compiler of the
  sources' languages promises otherwise either.
- **A choice that a program can make wrong is not there**: no protocol version, no cipher and no curve is asked for, and there is no switch that takes
  any certificate. A test, or a company's own authority, adds a certificate to those trusted.
- **What revokes a certificate on Linux is not asked**, as in Go and rustls. macOS and Windows do it themselves.
- **`TlsStream` keeps its `TcpStream`, is must-close, and has its `read`, `write` and `finish`.** The part that does no input or output is exported
  too, for a protocol that starts in the clear.
- **The licenses are those of the sources**, BSD for Go's part, MIT for the rest, each in its folder.

## Batches

1. `mul_wide`, in both compilers, and the promise with its test.
2. Hashes, HMAC, HKDF, ChaCha20-Poly1305, and what holds each to its source. The pattern for all others is set here.
3. X25519, ML-KEM, P-256 and P-384, Ed25519, and RSA.
4. AES-GCM without tables, then by the processor's instructions once [`Simd`](proposal-simd.md) is there.
5. webpki, and the three systems' trust.
6. rustls' client, then its server. `bogo` from the first handshake on.

An audit comes before a version `1.0.0`, or the README goes on saying that there was none.
