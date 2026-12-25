# `hype.crypto` and `hype.tls`

Two packages apart from `std`: cryptography translated line by line from code that was audited, and TLS over it. What was compared and measured is
[here](research/2026-12-24-cryptography-tls-http.md).

## Decided one by one

- **The cryptography is Go's `crypto`, translated line by line, but for AES and GHASH**, which are written on the [processor's
  instructions](DESIGN.md#several-numbers-at-once) after Go's assembly for them. Go's was audited in 2025 with one finding of low severity, is in a language that is
  safe as Hype is, and has all that TLS needs. Its AES and GHASH without assembly look bytes up in tables by the key, which the cache tells. Refused:
  those two without tables, as [BearSSL](https://bearssl.org/)'s, some fifteen times slower and with no audit named, for processors that Hype leaves
  out; HACL* and libcrux, whose proof does not outlive a translation and which lack P-384 or RSA's older signatures. Cost: some hundred lines that are
  a translation of no Hype-like code.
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
- **Every processor that starts a Hype program has AES and the product without carries**, by a [decision of the language](DESIGN.md), so there is one
  AES and no question to the processor. Refused: two operations on plain words, half the speed; none until TLS is measured, 169 MB/s.

## What makes it as safe as it can be

- **A translation has no audit, and says so.** The README names the source, its commit and its audits, and that nobody has audited the translation.
- **It keeps to its source**: the same files, functions, names and order, so a reader compares the two side by side, and a change there is carried
  over. Each file names the commit it is of. What differs, as a slice for a pointer or a named result for two, is listed in one place with its reason.
  Refused: code as Hype would have it, which nobody can compare.
- **rustls is taken from its newest release when that batch begins**, not from its main branch. Once a day CI lists the changes to each translated
  file since the commit it names, and no version is released while one is neither carried over nor said not to matter. rustls has
  [advisories](https://github.com/rustls/rustls/security/advisories) of its own each year.
- **It is held to more than its source's tests**: those, NIST's vectors, [Wycheproof](https://github.com/C2SP/wycheproof)'s, and made inputs given to
  it and to the original, whose bytes have to be the same. AES by the processor's instructions is held to the bodies those have in `core`. TLS runs
  BoringSSL's [`bogo`](https://github.com/rustls/rustls/tree/main/bogo), as rustls does, and connects to OpenSSL and Go both ways.
- **The compiler makes no branch and no address of `wrapping_` arithmetic, `& | ^`, a shift by a constant, `mul_wide`, or a comparison kept as a
  value**, a promise of `ir/AGENTS.md` held by a test that reads the machine code of a choice, a comparison and a swap on both processors. `+`, `-`,
  `*`, `from` and a shift by an unknown count end in a jump to a panic, and `if`, `&&`, `||`, `==` of slices, an index and `/` are what they say, so
  code that keeps a secret has none of them. `Simd`'s operations are under the same promise.
- **Each function that takes a secret runs under Valgrind with the secret marked as undefined**, as
  [BoringSSL's](https://boringssl.googlesource.com/boringssl/+/a6a049a6fb51a052347611d41583a0622bc89d60) do, so a branch or an address made of it
  fails CI on Linux. The marks are calls of a C library, in a program of the repository that is no part of either package.
- **ARM's bit for even timing is set where a program asks**, by `even_timing(|| …)` of `core`, as Go's
  [`WithDataIndependentTiming`](https://pkg.go.dev/crypto/subtle#WithDataIndependentTiming). ARM promises that an instruction's time tells nothing of
  its data only while the bit is set. Where the processor has none, as before ARMv8.4 and on x86-64, the closure just runs. Refused: set by each
  operation with a secret, two writes of the bit each time; never. Cost: who does not ask is without ARM's promise. The bit is a thread's, so the
  closure is plain and waits for nothing, and TLS runs without it.
- **Neither package has `unsafe` code but `hype.tls`'s calls of the system for a certificate**, which stand in a module of their own.
- **A program's keys come from `Random`**, the system's unless its caller put another there, as is [decided](../library/AGENTS.md).

## Mine, to be refused

- **X25519MLKEM768 is there from the start**, as most connections to large sites have it, and what is recorded today is read once a quantum computer
  can. Cost: 1,100 lines, and the 700 of SHA-3.
- **Left out**: QUIC and ECH of rustls; TLS 1.0 and 1.1, CBC, 3DES, RC4, DSA, P-224 and P-521. MD5 and SHA-1 are there for protocols that name them,
  in a module `legacy`. Post-quantum signatures wait for certificates that have them.
- **AES-GCM is offered first, and a server goes by the client's order**, as rustls does, since a phone with no AES instructions puts ChaCha20 first.
- **A secret is wiped where rustls wipes it, by `mem.wipe(&mut bytes)` of `core`, whose writes the compiler keeps**, as it may drop others that nobody
  reads, and does where the bytes are values in registers. Nothing more is promised: a value that moves leaves its bytes behind. Refused: registers
  and the stack wiped too, as Go's `runtime/secret`, an experiment on Linux alone.
- **A choice that a program can make wrong is not there**: no protocol version, no cipher and no curve is asked for, and there is no switch that takes
  any certificate. A test, or a company's own authority, adds a certificate to those trusted.
- **Whom a program trusts is a value, `Trust.system(heap)?`, which `uses Fs` on every system**, is made once and lent to each connection. On Linux it
  is the system's list, on macOS and Windows what the program added alone, as those are asked. As
  [rustls](https://docs.rs/rustls/latest/rustls/struct.RootCertStore.html) has its roots. Refused: the list read at each connection, a file parsed
  each time and `Fs` in each function that connects; read unseen, as Go does, which no signature would say. Cost: a line in each program, and a list
  that changes counts from the next start.
- **What revokes a certificate on Linux is not asked**, as in Go and rustls. macOS and Windows do it themselves.
- **`TlsStream` keeps its `TcpStream`, is must-close, and has its `read`, `write` and `finish`.** The part that does no input or output is exported
  too, for a protocol that starts in the clear.
- **`read` and `write` take `&self`, as a `TcpStream`'s do.** Whoever writes waits for its turn, from the numbering of a record until its last byte is
  sent, as records arrive in the order of their numbers. An answer that a read owes, as to a change of keys, takes a turn too.
- **`write_some` is a new call of `std`'s `TcpStream`, and `TlsStream` has it too**: it waits until the system takes at least one byte and gives how
  many, as [Rust's `write`](https://doc.rust-lang.org/std/io/trait.Write.html#tymethod.write). One that is stopped has written nothing, where after a
  `write` that is stopped nobody knows. What a `TlsStream` has sealed and not sent stays in it, 64 KiB at most, and whoever writes next sends it
  first. Cost: a second call beside `write`, whose number a caller may forget.
- **`finish` sends that no more comes, and `close` sends nothing**, as it neither waits nor fails. A connection that ends without the other side's
  word is an error, not an end, as in rustls, or whoever cuts it shortens what is read.
- **The part with no input or output stops at the certificate and hands it out**, and goes on with the verdict. macOS and Windows are asked in
  `Tasks.blocking`, as they may ask the network, which would hold up every other task. Refused: a call from within, as rustls has it.
- **There are ALPN, a server's name, resumption, and certificates of a client.** The sessions lie in the client's settings, of 256 names at most, as
  rustls'. Left out too: early data, which can be sent again by whoever recorded it, a log of the keys, and compressed certificates.
- **The licenses are those of the sources**: BSD for Go's part, with fiat-crypto's own notice, MIT for rustls',
  [ISC](https://raw.githubusercontent.com/rustls/webpki/main/LICENSE) for webpki's. Each folder has its text.

## Batches

1. `mul_wide`, `mem.wipe` and `even_timing`, in the compiler in Hype, whose declarations the one in Rust checks, and the promise with its test.
2. Hashes, HMAC, HKDF, ChaCha20-Poly1305, and what holds each to its source. The pattern for all others is set here.
3. X25519, ML-KEM, P-256 and P-384, Ed25519, and RSA.
4. AES-GCM, on [`Simd`](DESIGN.md#several-numbers-at-once).
5. webpki, and the three systems' trust.
6. rustls' records and its client of 1.3, with `bogo` from the first handshake on, then `write_some` in `std` and `TlsStream`.
7. The server of 1.3, resumption and certificates of a client.
8. TLS 1.2, both sides.

An audit comes before a version `1.0.0`, or the README goes on saying that there was none.
