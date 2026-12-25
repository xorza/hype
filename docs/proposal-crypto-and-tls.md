# `hype.crypto` and `hype.tls`

Two packages beside `std` in [`library/`](../library/AGENTS.md): `library/crypto`, cryptography translated line by line from code that was audited, and
`library/tls`, TLS over it. What was compared and measured is [here](research/2026-12-24-cryptography-tls-http.md).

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
- **The two are in `library/`, and so is [`hype.http`](proposal-http.md).** What they need of `std`, of `core`, of the compiler or of each other is one
  commit with them, and a change of the compiler by which a secret decides a branch fails the CI of that change. Go has
  [`crypto/tls`](https://pkg.go.dev/crypto/tls) and [`net/http`](https://pkg.go.dev/net/http) beside its compiler, and Zig its
  [`std.crypto.tls`](https://ziglang.org/documentation/master/std/). Refused: a repository of the two and another of `hype.http`, by which a change of
  `std` that they need is two commits, and what the compiler makes of them is seen after its release. Cost: [one tag is the version of
  all](DESIGN.md#packages), so a mended hole is a release of `std`, of `hype.http` and of the compiler, as Go's [minor
  ones](https://go.dev/doc/devel/release) are, and who raises `hype.tls` raises all of them that it uses, with what is new in each.
- **Each is a package, and no part of `std`**, so a program that names neither checks none of their lines.
- **Every processor that starts a Hype program has AES and the product without carries**, by a [decision of the language](DESIGN.md), so there is one
  AES and no question to the processor. Refused: two operations on plain words, half the speed; none until TLS is measured, 169 MB/s.

## What makes it as safe as it can be

- **A translation has no audit, and says so.** The README in each package's folder names the source, its commit and its
  audits, and that nobody has audited the translation.
- **It keeps to its source**: the same files, functions, names and order, so a reader compares the two side by side, and a change there is carried
  over. Each file names the commit it is of. What differs, as a slice for a pointer or a named result for two, is listed in one place with its reason.
  Refused: code as Hype would have it, which nobody can compare.
- **rustls is taken from its newest release when that batch begins**, not from its main branch. Once a day CI lists the changes to each translated
  file since the commit it names, and no version is released while one is neither carried over nor said not to matter. rustls has
  [advisories](https://github.com/rustls/rustls/security/advisories) of its own each year. Cost: a change there holds up a release of `std` and of the
  compiler, until somebody has read it.
- **It is held to more than its source's tests**: those, NIST's vectors, [Wycheproof](https://github.com/C2SP/wycheproof)'s, and made inputs given to
  it and to the original, whose bytes have to be the same. AES by the processor's instructions is held to the bodies those have in `core`. TLS runs
  BoringSSL's [`bogo`](https://github.com/rustls/rustls/tree/main/bogo), as rustls does, and connects to OpenSSL and Go both ways.
- **Each function that takes a secret runs under Valgrind with the secret marked as undefined**, as
  [BoringSSL's](https://boringssl.googlesource.com/boringssl/+/a6a049a6fb51a052347611d41583a0622bc89d60) do, so a branch or an address made of it
  fails CI on Linux. The marks are calls of a C library, in a program of this repository that is no part of either package.
- **Neither package has `unsafe` code but `hype.tls`'s calls of the system for a certificate**, which stand in a module of their own.
- **A program's keys come from `Random`**, the system's unless its caller put another there, as is [decided](../library/AGENTS.md).

## Mine, to be refused

- **Their own tests, those of the source and NIST's vectors, run with the workspace's, and the rest in a job of CI apart**: Wycheproof, the bytes of
  the originals, `bogo`, Valgrind, and OpenSSL and Go at the other end. It runs for every push, as the compiler makes the code they judge. So the
  gate on a developer's machine needs neither Go nor OpenSSL. Cost: a mistake that only these find is told by CI alone.
- **What that job compares with is fetched by it, at a commit named here, and not kept in the repository.** Who names `std` fetches every file of a
  commit, 36 MB before they are packed, and Wycheproof's for these algorithms are 34 MB more. Cost: that job needs the network.
- **The compiler in Rust is not held to the two**, as it knows [only what the compiler in Hype uses](DESIGN.md), which is neither, nor `async`. It parses
  them, as it does every file here. Cost: there is no second opinion on their check.
- **X25519MLKEM768 is there from the start**, as most connections to large sites have it, and what is recorded today is read once a quantum computer
  can. Cost: 1,100 lines, and the 700 of SHA-3.
- **Left out**: QUIC and ECH of rustls; TLS 1.0 and 1.1, CBC, 3DES, RC4, DSA, P-224 and P-521. MD5 and SHA-1 are there for protocols that name them,
  in a module `legacy`. Post-quantum signatures wait for certificates that have them.
- **AES-GCM is offered first, and a server goes by the client's order**, as rustls does, since a phone with no AES instructions puts ChaCha20 first.
- **A secret is wiped where rustls wipes it**, by `wipe` of `core.mem`, and TLS runs without `even_timing`, whose closure waits for nothing.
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
- **`TlsStream` has `write_some` too, as `TcpStream` has it.** What it has sealed and not sent stays in it, 64 KiB at most, and whoever writes next
  sends it first.
- **`finish` sends that no more comes, and `close` sends nothing**, as it neither waits nor fails. A connection that ends without the other side's
  word is an error, not an end, as in rustls, or whoever cuts it shortens what is read.
- **The part with no input or output stops at the certificate and hands it out**, and goes on with the verdict. macOS and Windows are asked in
  `Tasks.blocking`, as they may ask the network, which would hold up every other task. Refused: a call from within, as rustls has it.
- **There are ALPN, a server's name, resumption, and certificates of a client.** The sessions lie in the client's settings, of 256 names at most, as
  rustls'. Left out too: early data, which can be sent again by whoever recorded it, a log of the keys, and compressed certificates.
- **The licenses are those of the sources**: BSD for Go's part, with fiat-crypto's own notice, MIT for rustls',
  [ISC](https://raw.githubusercontent.com/rustls/webpki/main/LICENSE) for webpki's. Each folder has its text, and the
  README of the repository names them, as it does Unicode's.

## Batches

Each is done.

A version says nothing of an audit, as it is that of `std` and the compiler too: the README of each package says that there was none until there is one.

## Decisions

- **What changed upstream is told by the newest release, not by the main branch**: Go's tag, by [its own word for it](https://go.dev/VERSION?m=text), and the
  latest release of rustls and webpki. Refused: the main branch, where a third of Go's files here differ already and nothing of it is out. Cost: a
  mend is seen when it is released, as those of Go are [within weeks](https://go.dev/doc/security/policy).
- **What a function of the package gives away on purpose is a line of a list of Valgrind's**, by the function's name, as BoringSSL marks such a value [in its
  code](https://boringssl.googlesource.com/boringssl/+/a6a049a6fb51a052347611d41583a0622bc89d60). Refused: that mark, code that every program has for one
  that is a test.
- **A text is sealed and opened in its place, with its tag beside it**, as [rustls's provider](https://docs.rs/ring/latest/ring/aead/struct.LessSafeKey.html) does.
  Refused: a text and an output, which is one copy more of each record. Cost: a program that keeps the clear text copies it.
- **A number of many limbs has a fixed most, `Nat[N]`, and no heap**, as [*ring*'s](https://github.com/briansmith/ring/blob/main/src/arithmetic.rs)
  are bounded at 8192 bits. Refused: Go's slice that grows, an allocation for each step of a signature. Cost: 1 KB for each number of RSA, however short.
- **P-256 has Go's table of its generator, 88 KB, and P-384 has none.** Refused: Go's table of P-384, 200 KB in each program, for a signature in 0.1 ms
  and not in 0.6. Cost: that time, for each connection to a server whose certificate is of P-384.
- **A signature of ECDSA is hedged**, made of the key, of the digest and of new random bytes, as [Go's](https://pkg.go.dev/crypto/ecdsa#SignASN1) is, so
  a random source that fails gives no key away. `sign_deterministic` is there for who needs the same signature twice.
- **RSA signs and verifies, by keys of 2048 to 8192 bits with two primes of the same length**, as
  [*ring*](https://docs.rs/ring/latest/ring/signature/struct.RsaKeyPair.html). Refused: encryption, which TLS 1.2 without forward secrecy alone
  uses, and the making of keys, for which no protocol here asks.
- **A key of RSA that is of no primes tells so as it signs**, with `None`, as each signature is verified before it is given out. Refused: a test of
  the primes as the key is read, as slow as many signatures.
- **An answer of Wycheproof's that may be either is held to what this package does**: a public key of small order is taken by Ed25519, as by Go, and a
  compressed point is refused by ECDH.
- **AES-GCM works on eight blocks at a time, by calls of `Simd` after Go's assembly**, 4.6 GB/s on a high-end laptop CPU, where Go's own does 10.6.
  Refused: the rounds and the products woven into each other by hand, as there, a thousand lines for the processor to do what it finds by itself in
  part. Cost: that half of the speed.
- **Of AES there are keys of 128 and 256 bits, as two constructors of one type**, as TLS has no other. Refused: a key as a slice, whose length can be
  wrong, as Go's.
- **`Trust.new` trusts nobody but who is added, and webpki judges it on every system**, as an empty
  [`RootCertStore`](https://docs.rs/rustls/latest/rustls/struct.RootCertStore.html), for a program whose one authority is its own and for a server
  that asks a client's certificate. `Trust.system` is the other way to make one. Refused: a `Trust` of the system's alone, by which such a program takes
  each public authority too.
- **`SSL_CERT_FILE` is not read**, as `Trust.system` says `uses Fs` and no `Env`. A program that wants it gives the file to `add_pem`. Refused: `Env` in the
  signature of every program that connects, for the few that are told another list so. Cost: Go, OpenSSL and
  [rustls-native-certs](https://docs.rs/rustls-native-certs/latest/rustls_native_certs/) read it, so a system that sets it for all is not followed.
- **A Linux with no list of authorities is an error as it is read**, with what to install, and one certificate in it that cannot be read is passed over.
  Refused: a list of nobody, by which each connection fails later with a word on the server's certificate.
- **`hype.tls` is held to rustls by the chains of [x509-limbo](https://github.com/C2SP/x509-limbo)**, some 9,800 with BetterTLS's, and by the same with bytes
  changed, and each has to give the same error. The peer is a cargo project of `tests/tls` at the versions translated. Refused: x509-limbo's own verdicts,
  from which [rustls differs](https://x509-limbo.com/) in some, on purpose.
- **What macOS or Windows finds and has no name here is an error with their number.** Refused: their text for it, in the system's language and one more
  call.
- **One `Connection` and one `TlsStream` are for both sides**, whose state is an enum, as OpenSSL's `SSL` and Go's
  [`tls.Conn`](https://pkg.go.dev/crypto/tls#Conn) are one. Refused: a type of each side as [rustls'](https://docs.rs/rustls/latest/rustls/enum.Connection.html),
  by which all that takes a connection is written twice or is generic. Cost: which side it is is known as it runs.
- **A program is not able to say that a certificate is right**: `Connection.verify_certificate` asks the settings' `Trust`, and the call that takes a verdict
  is the package's own. Refused: the certificate handed out and any answer taken, by which `Ok(())` is the switch that takes any certificate.
- **A turn to read or to write is a `Channel` of one, which holds that side's buffer.** It is given back by `try_send`, which `std` has for it, as a
  stopped task has to give it back and may not wait. Refused: a lock that is held while a task waits, which `std`
  has not, and which one stopped would have to free too.
- **`bogo` drives a program that is built of a copy of the package's source**, as it takes any certificate, sends new keys when told, and looks at which group was
  chosen. Refused: exports for a test, which every program would have.
- **A server's sessions are tickets, sealed by ChaCha20-Poly1305 under a random key of its settings, which another replaces every six hours**, so one counts for
  6 to 12, and it keeps nothing of a client. Two go out with each handshake, as from [OpenSSL](https://docs.openssl.org/master/man3/SSL_CTX_set_num_tickets/), and one
  that would be longer than 16 KiB, by a client's certificates, does not. Go has [such keys](https://pkg.go.dev/crypto/tls#Config) by itself too.
  Refused: rustls' default, [256 sessions kept in memory](https://docs.rs/rustls/latest/rustls/server/struct.ServerConfig.html#structfield.session_storage), which a busy
  server forgets at once. Cost: a key that is stolen opens the tickets of its hours, which by 1.3 opens no connection, as each has a fresh exchange of keys,
  and by 1.2 opens those that a ticket came of or went on with; and servers that share a name do not know each other's.
- **A server has a certificate from the start, and `add_certificate` gives it others**, of which the client's name and signatures choose, else the first,
  as in [Go](https://pkg.go.dev/crypto/tls#Config.Certificates). Refused: a function that chooses, as rustls' `ResolvesServerCert`, until a program asks for it.
- **A server's protocols go by its order, and a client that offers none of them is refused**, as [RFC 7301](https://www.rfc-editor.org/rfc/rfc7301#section-3.2) has it.
  One that offers no protocol at all is served.
- **`ask_certificate` takes a `Trust` of the program's own and refuses `Trust.system`**, which would let in whoever has a certificate for a name of the
  internet, and which only two of the systems could be asked about. So a server judges a client as it comes, and never stops at a certificate as a client does.
- **A certificate is judged again as a session goes on, or the session ends**: a server judges its client's at each connection, and a client's sessions end
  seven days after the server showed itself, however many followed, as [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446#section-4.6.1) recommends.
  Refused: rustls' way, by which a session that is renewed each day never ends.
- **A client's certificate is a part of its settings, and setting one ends the sessions of before**, as those were of nobody, or of another.
- **The time comes from the effect `Clock`**, so a test has its own, and `connect`, `accept` and `read` say so. Refused: a time that the caller hands in, which
  each call would need for the ticket that may come.
- **What a connection owes for new keys goes out with what is written next**, as in rustls, so who asks for keys and reads nothing fills no memory.
- **A session of 1.2 goes on by its first ticket until that is over**, and no new one is given, so a master secret is of use for 12 hours at most. Refused: a
  new ticket each time, as [rustls](https://github.com/rustls/rustls/blob/v/0.23.49/rustls/src/server/tls12.rs) gives, by which one secret lives for as
  long as its client comes. Cost: a full handshake twice a day.
- **A server says in each handshake by 1.2 that it speaks 1.3**, by the last bytes of its random number, and a client that sees them gives up, as [RFC
  8446](https://www.rfc-editor.org/rfc/rfc8446#section-4.1.3) has it. So nobody on the way takes two ends of `hype.tls`, or of another that speaks 1.3, down to
  1.2.
- **A handshake by 1.2 without the [extended master secret](https://www.rfc-editor.org/rfc/rfc7627#section-5.3) is taken, gives no key material and
  leaves no session**, as two connections could have the same secret, and what that is a hole of is those two and a second handshake in a connection. Refused:
  such a session gone on with, as rustls and Go do; whoever has no such secret left out, some older than 2016. Cost: a full handshake each time with those.
- **`export_keying_material` takes an `Option` of a context**, as 1.2 gives [other bytes for none than for an empty
  one](https://www.rfc-editor.org/rfc/rfc5705#section-4). By 1.3 they are the same.
- **`constant_time_compare` of `hype.crypto` is for every program**, as Go's [`crypto/subtle`](https://pkg.go.dev/crypto/subtle#ConstantTimeCompare) is: `hype.tls` holds
  the end of a handshake to what it is to be by it, and who checks a token needs it as much.
