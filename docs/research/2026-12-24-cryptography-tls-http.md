# Cryptography, TLS and HTTP: what there is to translate, and what it needs

2026-12-24, at `305651cc`, on a high-end laptop CPU with x86-64 Linux. Sources read: Go 1.26.12, rustls 0.23.49, webpki's `main`, BearSSL 0.6.

## Which cryptography

What TLS on the web needs: X25519, P-256, P-384, RSA, SHA-2, HKDF, AES-GCM, ChaCha20-Poly1305.

| Library | Has all of it | Audit | Constant-time in portable code | License |
| --- | --- | --- | --- | --- |
| Go's `crypto` | Yes | [Trail of Bits, 2025](https://go.dev/blog/tob-crypto-audit): one finding of low severity, in code no longer supported | All but AES and GHASH | BSD |
| [BearSSL](https://bearssl.org/) | Yes, no TLS 1.3 | None mentioned; "beta-quality software" | Yes, by design | MIT |
| [HACL*](https://github.com/hacl-star/hacl-star) | No P-384, no RSA, AES-GCM in assembly alone, by its [table](https://hacl-star.github.io/Supported.html) of 2019 | Proved | Yes, proved for the source | MIT, the C |
| [libcrux](https://github.com/cryspen/libcrux) | RSA for PSS alone | Parts proved; "in pre-release" | Tried for, "*not* verified" | Apache-2.0 |
| RustCrypto | Yes | AES-GCM and ChaCha20-Poly1305; the [elliptic curves](https://github.com/RustCrypto/elliptic-curves/tree/master/p384) "never" | RSA had the [Marvin](https://github.com/RustCrypto/RSA) leak | MIT |
| [fiat-crypto](https://github.com/mit-plv/fiat-crypto) | The arithmetic of fields alone, which Go's curves use | Proved, but for what writes the code out | Yes | MIT |

- **Go's audit left out TLS, certificates**, and does not name ChaCha20. Its FIPS module has [certificates of its
  own](https://go.dev/doc/security/fips140).
- **Go's portable AES looks its bytes up in tables, and its GHASH says of itself that it is "variable-time"**, in `aes_generic.go` and `ghash.go`. On
  the processors it has assembly for, neither runs.
- What is needed of Go is some 10,300 lines with ML-KEM and SHA-3, and 4,300 more of `fiat` for P-256 and P-384, which a program wrote. BearSSL's AES
  and GHASH without tables are some 1,000.
- **Go's tests go through NIST's ACVP, and [Wycheproof](https://github.com/C2SP/wycheproof) has files for each of the above**, Apache-2.0.

## What the compiler does to code that must not tell its time

[Compilers put branches into such code](https://arxiv.org/abs/2410.13489) in "some of the most highly regarded hardened cryptographic libraries", and
a [few passes](https://arxiv.org/abs/2507.06112) of GCC and LLVM do most of it.

Five functions built for x86-64 and aarch64 and read as machine code: a choice by a mask, the same where a test has said that the condition is 0 or 1,
a comparison by arithmetic, one of 32 bytes, and a choice by an `if`.

- **The four of arithmetic stayed arithmetic on both**, the one of 32 bytes with a branch on its length alone.
- **The `if` is a branch on both**: the backend has no instruction that chooses.
- No step of `ir` makes a branch of an operator: `simplify.hype` gives operators and constants alone.

## What it costs

| | |
| --- | --- |
| A product of 128 bits by four of 32, in a chain, Hype | 2.36 ns |
| The same by the processor's own, GCC | 1.10 ns |
| ChaCha20 written plainly in Hype | 281 MB/s |
| ChaCha20 of BearSSL, GCC | 747 MB/s |
| AES-128 in counter mode without tables, BearSSL | 243 MB/s |
| GHASH without tables, BearSSL | 558 MB/s |
| So AES-GCM without tables, one after the other | 169 MB/s |
| AES and GHASH by the processor's instructions, BearSSL | 5,414 and 5,234 MB/s, so 2,660 together |
| AES-GCM of OpenSSL, 16 KiB at a time | 8,909 MB/s |

AES's instructions by the form a language gives them, in C:

| | |
| --- | --- |
| Values in registers of 128 bits | 9,438 MB/s |
| All rounds of a block as one operation on two words | 3,900 MB/s |
| Each round an operation on two words | 926 MB/s |

- **Neither AES nor a product without carries is in x86-64-v3 or in ARMv8.1**, the least a program asks for. Every Mac has both, by Go's
  `cpu_arm64_darwin.go`.

## TLS

- **rustls and webpki were audited by [Cure53 in 2020](https://github.com/rustls/rustls/blob/main/audit/TLS-01-report.pdf)**, 30 days: four findings,
  two of them notes and two of low severity.
- rustls does no input or output, and forbids `unsafe`. It is some 23,400 lines without its tests, its two providers of cryptography, QUIC and ECH,
  and webpki 4,400. What TLS 1.2 adds is some 2,300.
- Go's `crypto/tls` is 11,000 lines and its `x509` 5,900.
- **10.5% of the sites that answered have no TLS 1.3**, in [F5's survey of 2026](https://www.f5.com/labs/articles/2026-state-of-pqc-on-the-web).
- **73% of the HTTPS connections people make to Cloudflare use X25519MLKEM768**, by its [2026
  review](https://blog.cloudflare.com/radar-2026-year-in-review/).
- [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446#section-9.1), now obsoleted by RFC 9846, asks of every program AES-128-GCM, P-256, and signatures
  of RSA in both forms and of ECDSA with P-256.
- **Go asks macOS and Windows for a verdict on a certificate and reads a file on Linux**, in `root_darwin.go`, `root_windows.go` and `root_linux.go`.
  [rustls-platform-verifier](https://github.com/rustls/rustls-platform-verifier) does the same, and the project advises it over [reading the
  lists](https://github.com/rustls/rustls-native-certs), which leaves out what a system distrusts.

## HTTP

- **Of the requests to Cloudflare in 2025, 29% were HTTP/1.x, 50% HTTP/2 and 21% HTTP/3**, by its
  [review](https://blog.cloudflare.com/radar-2025-year-in-review/).
- Go's `net/http` has HTTP/2 in one file of 12,400 lines, and some 10,000 for the rest of a client and a server.
- **HTTP/2 was attacked by what a limit forgot**: streams opened and reset, [Rapid
  Reset](https://cloud.google.com/blog/products/identity-security/how-it-works-the-novel-http2-rapid-reset-ddos-attack/); headers with no end, the
  [CONTINUATION flood](https://www.radware.com/blog/security/http-2-continuation-flood/); and resets that the server is brought to send, which the
  count of the first did not see,
  [MadeYouReset](https://blog.cloudflare.com/madeyoureset-an-http-2-vulnerability-thwarted-by-rapid-reset-mitigations).
- [h2spec](https://github.com/summerwind/h2spec) holds a server to the RFC. Its last change is of June 2022.
