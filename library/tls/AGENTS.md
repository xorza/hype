# hype.tls

What the package is and what differs from its sources is in its [`README.md`](README.md), how a translation is kept in
[`library/AGENTS.md`](../AGENTS.md#what-is-translated), and what it is held to in [`tests/AGENTS.md`](../../tests/AGENTS.md). What was compared and measured before
is [here](../../docs/research/2026-12-24-cryptography-tls-http.md).

- **TLS is [rustls](https://github.com/rustls/rustls) and [webpki](https://github.com/rustls/webpki), translated.** Both were audited, in 2020. rustls
  has no `unsafe`, and does no input or output, so it stands over any `Net`. Refused: Go's `crypto/tls` and `x509`, which its audit left out and which
  read the connection themselves; one of our own, new code where a mistake costs most. Cost: some 28,000 lines before what is left out, and the values
  it shares by `Arc` become ones that are lent.
- **TLS 1.3 and 1.2, the last with a fresh key for each connection and authenticated ciphers alone**, as rustls has it. Refused: 1.3 alone, by which a
  client fails on a tenth of the sites there are. Cost: 2,300 lines and a second handshake.
- **macOS and Windows are asked whether a certificate is trusted, and on Linux webpki decides, by the system's list.** So what the machine's owner
  trusts or distrusts counts, as in Go. Refused: the system's lists read and judged by our code, which leave out what is distrusted; a list in the
  package, which ages with the program. Cost: a certificate may pass on one system and not on another.
- **Only the calls of the system for a certificate are `unsafe`**, and stand in modules of their own.
- **X25519MLKEM768 is offered first**, as most connections to large sites have it, and what is recorded today is read once a quantum computer
  can. Cost: 1,100 lines, and the 700 of SHA-3.
- **AES-GCM is offered first, and a server goes by the client's order**, as rustls does, since a phone with no AES instructions puts ChaCha20 first.
- **A secret is wiped where rustls wipes it**, by `wipe` of `core.mem`, and TLS runs without `even_timing`, whose closure waits for nothing.
- **A choice that a program can make wrong is not there**: no protocol version, no cipher and no curve is asked for, and there is no switch that takes
  any certificate. A test, or a company's own authority, adds a certificate to those trusted.
- **A type that a program names has a module at the top**: `server_name`, `certified_key`, `client_config`, `server_config` and `certificate_error`, beside `stream`, `conn`,
  `trust` and `authorities`. As rustls's own [root](https://docs.rs/rustls/latest/rustls/) has them. Refused: the paths of the source shown to a user; the whole tree
  anew, by which it no longer reads beside its source. Cost: five files that the source has not.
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
- **A read that fails sends why with no wait**, as far as there is room, and where another task has the turn to write that one sends it as it gives the turn
  back. Refused: the turn waited for, by which a peer that reads nothing holds up who reads. Cost: a peer that left no room is not told why.
- **`TlsStream` has `write_some` too, as `TcpStream` has it.** What it has sealed and not sent stays in it, 64 KiB at most, and whoever writes next
  sends it first.
- **`finish` sends that no more comes, and `close` sends nothing**, as it neither waits nor fails. A connection that ends without the other side's
  word is an error, not an end, as in rustls, or whoever cuts it shortens what is read.
- **The part with no input or output stops at the certificate and hands it out**, and goes on with the verdict. macOS and Windows are asked in
  `Tasks.blocking`, as they may ask the network, which would hold up every other task. Refused: a call from within, as rustls has it.
- **There are ALPN, a server's name, resumption, and certificates of a client.** The sessions lie in the client's settings, of 256 names at most, as
  rustls'. Left out too: early data, which can be sent again by whoever recorded it, a log of the keys, and compressed certificates.
- **`Trust.of(authorities)` trusts these alone, and webpki judges it on every system**, as an empty
  [`RootCertStore`](https://docs.rs/rustls/latest/rustls/struct.RootCertStore.html), for a program whose one authority is its own and for a server
  that asks a client's certificate. `Trust.system` is the other way to make one. Refused: a `Trust` of the system's alone, by which such a program takes
  each public authority too.
- **`add_pem` adds all of a text or none of it**, so a file with a mistake far down trusts nobody of it. Refused: those before the mistake, by which who is trusted
  hangs on the order of a file.
- **`SSL_CERT_FILE` is not read**, as `Trust.system` says `uses Fs` and no `Env`. A program that wants it gives the file to `add_pem`. Refused: `Env` in the
  signature of every program that connects, for the few that are told another list so. Cost: Go, OpenSSL and
  [rustls-native-certs](https://docs.rs/rustls-native-certs/latest/rustls_native_certs/) read it, so a system that sets it for all is not followed.
- **A Linux with no list of authorities is an error as it is read**, with what to install, and one certificate in it that cannot be read is passed over.
  Refused: a list of nobody, by which each connection fails later with a word on the server's certificate.
- **`hype.tls` is held to rustls by the chains of [x509-limbo](https://github.com/C2SP/x509-limbo)**, some 9,800 with BetterTLS's, and by the same with bytes
  changed, and each has to give the same error. `tests/compare.py` does it, and the peer is a cargo project at the versions translated. Refused: x509-limbo's own verdicts,
  from which [rustls differs](https://x509-limbo.com/) in some, on purpose.
- **`tests/bogo.py` runs BoringSSL's tests of the protocol**, whose other end is made to do wrong what can be done wrong. Which of them are
  left out, and what each error is called, is rustls' list with what differs here. How many pass is stated exactly, as [h2spec's](../http/AGENTS.md) are: a floor lets a test of a security protocol go unseen.
- **`tests/connect.py` has a client and a server speak with OpenSSL and with Go**, and `tests/timing.py` runs what makes something of a secret under Valgrind, by the script of [`hype.crypto`](../crypto/AGENTS.md).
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
- **`bogo` and `timing` are programs that `tests/inside.py` builds with a copy of the package's source**, as they use what no program sees: `bogo` takes any certificate, sends new keys when told, and looks at which group was
  chosen. Refused: exports for a test, which every program would have.
- **A server's sessions are tickets, sealed by ChaCha20-Poly1305 under a random key of its settings, which another replaces every six hours**, so one counts for
  6 to 12, and it keeps nothing of a client. Two go out with each handshake, as from [OpenSSL](https://docs.openssl.org/master/man3/SSL_CTX_set_num_tickets/), and one
  that would be longer than 16 KiB, by a client's certificates, does not. Go has [such keys](https://pkg.go.dev/crypto/tls#Config) by itself too.
  Refused: rustls' default, [256 sessions kept in memory](https://docs.rs/rustls/latest/rustls/server/struct.ServerConfig.html#structfield.session_storage), which a busy
  server forgets at once. Cost: a key that is stolen opens the tickets of its hours, which by 1.3 opens no connection, as each has a fresh exchange of keys,
  and by 1.2 opens those that a ticket came of or went on with; and servers that share a name do not know each other's.
- **A server has a certificate from the start, and `add_certificate` gives it others**, of which the client's name and signatures choose, else the first,
  as in [Go](https://pkg.go.dev/crypto/tls#Config.Certificates). Refused: a function that chooses, as rustls' `ResolvesServerCert`, until a program asks for it.
- **`connect` and `accept` take the time that a handshake may last**, and close the connection after it, as Go's
  [`TLSHandshakeTimeout`](https://pkg.go.dev/net/http#Transport) and
  [Kestrel](https://learn.microsoft.com/en-us/dotnet/api/microsoft.aspnetcore.server.kestrel.https.httpsconnectionadapteroptions.handshaketimeout) do. Refused:
  a caller's `Tasks.timeout`, whose closure may never run and so takes no connection that has to be closed.
- **The protocols that a connection offers are given with it**, not with the settings, as by rustls'
  [`new_with_alpn`](https://docs.rs/rustls/latest/rustls/client/struct.ClientConnection.html), so settings that are lent serve every protocol.
- **What goes on after a handshake refers to no settings**: a `TlsStream` has them beside its lock and keeps there the sessions that a ticket is for. Behind the
  lock they would hold each value that has a `TlsStream` to the very time they are lent for, and no function could be given a `&` to one and give back a part of
  it. Refused: the settings shared by an `Arc`, as rustls has them, a count that each connection changes.
- **A server's protocols go by its order, and a client that offers none of them is refused**, as [RFC 7301](https://www.rfc-editor.org/rfc/rfc7301#section-3.2) has it.
  One that offers no protocol at all is served.
- **Whom a program lists by itself is a type of its own, `Authorities`, and `ask_certificate` takes one and no `Trust`**, as rustls has a
  `RootCertStore` and two verifiers. So a server cannot ask its clients by the system's list, which would let in whoever has a certificate for a name of the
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
