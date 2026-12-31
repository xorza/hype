# hype.tls

TLS 1.3 and 1.2 as a client and as a server, over a connection of `std` or over any bytes, and whether a certificate is that of the server one means
to speak to, on every system Hype builds for. Of 1.2 there is what has a fresh key for each session, by ECDHE, and seals by AES-GCM or
ChaCha20-Poly1305.

**Nobody has audited this package.** It is translated line by line of projects that are widely used and in part audited, and an audit of a source
says nothing of a translation.

- **The sources** are those rustls is made of. Each file starts with the files it is of and their commit.

  | | | |
  | --- | --- | --- |
  | [webpki](https://github.com/rustls/webpki) 0.103.17 | `7d4f8d83cc13d3f4169ef774aebb6319a376e000` | `webpki` |
  | [pki-types](https://github.com/rustls/pki-types) 1.16.0 | `26de75cf1eab9143c5a97faa1effca237b401b86` | `pki_types` |
  | [rustls](https://github.com/rustls/rustls) 0.23.49 | `b2228364e2f5165f81be82d9d1e8f871a22cf190` | `verification`, `client`, `server`, `msgs`, `provider`, `tls12`, `tls13`, `conn` and the others |
  | [rustls-platform-verifier](https://github.com/rustls/rustls-platform-verifier) 0.7.1 | `252e25161a91af476cbea620e29d277592d27ec7` | `verification.apple`, `.windows` |
  | [rustls-native-certs](https://github.com/rustls/rustls-native-certs) 0.8.5 | `4bcc4bb91d0b0bdffa49a9b3c85bb0fc03d49899` | `native_certs` |
  | [openssl-probe](https://github.com/rustls/openssl-probe) 0.2.2 | `f5964f9e8994251dea150d3e82fcabca8433731c` | `native_certs` |

- **rustls and webpki were [audited in 2020](https://github.com/rustls/rustls/blob/main/audit/TLS-01-report.pdf)** by Cure53, in versions of then:
  four findings, two of them notes and two of low severity. The others were not.
- **It is held to rustls**: by [`tests/`](tests), where both are given the chains of [x509-limbo](https://github.com/C2SP/x509-limbo),
  BetterTLS among them, and the same with bytes changed, and name the same error for each. It passes the tests of BoringSSL,
  [`bogo`](https://github.com/google/boringssl/tree/master/ssl/test), that rustls passes, but for those of what is left out here, and speaks with OpenSSL
  and Go there.
- **`unsafe` code is in `verification.apple` and `verification.windows` alone**, which ask the system.

```
use tls.client_config.ClientConfig
use tls.stream.TlsStream
use tls.trust.Trust

let trust = Trust.system{Fs}(heap)?
let config = ClientConfig.new(heap, &trust)

let stream = TlsStream.connect_by_name{Clock, Net, Random, Tasks}(
    heap,
    "example.com",
    443,
    &config,
    &["http/1.1"],
    Duration.from_s(10),
).await()?
defer stream.move().close{Net}()
stream.write{Net}(request).await()?
stream.finish{Net}().await()?
let count = stream.read{Clock, Net, Random}(&mut room).await()?
```

A server shows its certificate, whose key PKCS #8, PKCS #1 or SEC 1 has:

```
use tls.certified_key.CertifiedKey
use tls.server_config.ServerConfig

let certified = CertifiedKey.from_pem(heap, certificates, key)?
let config = ServerConfig.new{Clock, Random}(heap, certified.move())?

let tcp = listener.accept{Net}().await()?
let stream = TlsStream.accept{Clock, Net, Random, Tasks}(
    heap,
    tcp.move(),
    &config,
    &["http/1.1"],
    Duration.from_s(10),
).await()?
defer stream.move().close{Net}()
```

- **The settings and who is trusted are made once** and lent to each connection.
- **A connection takes its memory from the allocator that `connect` or `accept` is given**, such as an arena that ends with it.
- **A connection that ends without the other end's word is an error**, `TlsError.CutOff`, as anybody on the way can cut it. Some servers never say it,
  Google's among them, so a protocol that tells the length of what it sends, as HTTP does, goes by that and asks for no more.
- **`connect` does so over a connection that there is**, for a protocol that starts another way, and takes the name as `ServerName.parse` gives it.
- **`connect`, `connect_by_name` and `accept` take the time that they may last**, as whoever says nothing holds up the other end without it. `Tasks.timeout` bounds
  any other wait.
- **A second connection by the same settings goes on with the session of the first**, which saves the certificates and their signatures. A client keeps
  the sessions of 256 servers in its settings, and a server gives its own to the clients, sealed by a key of its settings, so two processes that share a
  name do not know each other's.
- **`ServerConfig.add_certificate` serves another name**, chosen by the one that the client asks for.
- **`ServerConfig.ask_certificate` has clients show who they are**, by one of the `Authorities` that the program lists, and `peer_certificates` gives what one showed.
  A client shows its own by `ClientConfig.present_certificate`.
- **`version`, `protocol`, `server_name` and `peer_certificates` of a connection** tell what the two ends agreed on, at either of them.
- **`conn.Connection` is the same with no input or output**, for a protocol that starts in the clear or runs over something else.
- **`Trust.verify_server` answers about a certificate alone.**

It connects, and reads files on a Linux, so a program that names this package lets it:

```
allow_unsafe: ["hype.tls"],
allow_effects: (
    Clock: ["hype.tls"],
    Fs: ["hype.tls"],
    Net: ["hype.tls"],
    Tasks: ["hype.tls"],
    Random: ["hype.crypto", "hype.tls"],
),
```

## Who decides

macOS and Windows are asked about each certificate, so who the machine's owner trusts or distrusts counts, and what was revoked is refused. On Linux
webpki decides by the list that the distribution keeps, and nobody is asked what was revoked, as in Go. `SSL_CERT_FILE` is not read: a program
that wants it gives the file to `add_pem`. `Trust.of(authorities)` trusts the `Authorities` that a program lists and nobody else, and is judged by webpki on every system.

## What differs from its sources

The files, the functions, their names and their order are those of the sources, but for:

- **What a program names stands at the top**: `server_name`, `certified_key`, `client_config`, `server_config` and `certificate_error` are taken out of the folders
  they lie in there.
- **What a closure reads of a value in DER stands after the call**, which gives a `Reader` for it, and `Reader.end` is an error where bytes are left:
  Rust's `nested(…, |contents| …)`.
- **An error names the case, and not all that it saw.** The names a certificate has and the algorithms that are taken are left out.
- **An algorithm is an enum**, `webpki.algs.Algorithm`, for a trait and a value of each.
- **The certificates that a server sends are read once, before the search for a path**, which holds their places in the list.
- **The keys that are distrusted come with the options of the search**, so a test has its own.
- **`Time`, `Date` and `Ip` are those of `std`**, for the types of pki-types and the reading of a date and of an address there.
- **PEM is read of a text, not of a stream**, and of its sections those that nothing here takes are passed over.
- **Authorities are in one block of bytes**, for a value of each with three of its own.
- **A folder's certificates are told apart by what they hold**, where rustls-native-certs also asks the system which files are one.
- **macOS says of a certificate of nobody it trusts that it is not trusted, as well as that there is no path**, and both are `UnknownIssuer` here. Both
  systems call one expired whose time is still to come, so the certificate is read to tell.
- **On Windows the authorities that a program added are given to the system at each certificate it does not trust by itself**, where
  rustls-platform-verifier keeps the handle. Cost: some of the system's cache for them.
- **A connection is one type, `Connection`, and so is what waits for the next message, an enum**, for rustls' `Connection` of three layers, its trait
  `State` and a type of each side.
- **The certificate is judged outside of the handshake**, which stops at it: `Connection.verify_certificate` asks whom the settings trust and goes on.
  `TlsStream` calls it by `Tasks.blocking`, as macOS and Windows may ask the network. No program gives a verdict of its own.
- **`provider` is rustls' `crypto` with its `ring`**, whose traits for a program's own ciphers, hashes and groups are enums of those that there are, in
  rustls' order. Its folder has another name, as `crypto` is the package's.
- **A message that was read has its bytes**, where rustls borrows from the buffer, and the bytes of an application are borrowed. A buffer's part is told
  by its place, `MessageSpan`.
- **The extensions of a hello are a struct that is written and read by reflection**, for rustls' macro, and a random number sets their order, as there.
- **What a connection holds is on an allocator that it is given**, where Rust has one for the program, so each type of a message names it.
- **The settings are lent to a state with each message**, where each state of rustls holds a reference to them, and the certificate of a client is chosen as
  it is sent, where rustls chooses it as it is asked for.
- **What waits to be sent or read is one block of bytes**, `ByteQueue`, for rustls' list of records.
- **A server looks at a client's certificate at once**, and again each time that the client goes on with a session, and a client's sessions end seven days
  after the server showed its certificate.
- **Tickets are the only sessions of a server**, for rustls' store of 256 of them, and its trait. One of 1.2 is not made anew as a session goes on.
- **`provider.tls12` has the function that keys are made by in 1.2**, and `tls12.handshake` what rustls has once for each side.
- **A server chooses a suite of 1.2 by the key of its certificate**, where rustls leaves out the suites that do not go with it before.
- **A word on another handshake in the first of a connection has to be empty**, by [RFC 5746](https://www.rfc-editor.org/rfc/rfc5746#section-3.4),
  where rustls does not look.
- **Key material of a connection by 1.2 whose secret is not of the whole handshake is an error**, `ExporterUnavailable`, as in Go, where rustls gives it. Nor is
  its session kept, or a ticket given.
- **`CertifiedKey` is one type with an enum of keys**, for rustls' traits `SigningKey` and `Signer`, and a server's certificates are chosen by the
  signatures that the client takes too.
- **The protocols that are offered are given with each connection**, for rustls' field of the settings, which its client may
  [go without](https://docs.rs/rustls/0.23.49/rustls/client/struct.ClientConnection.html#method.new_with_alpn), so settings that are lent serve every
  protocol a program speaks.
- **An error of the protocol has a name and no text**, so `Error` is `Copy`.
- **A new key for sending waits for nothing that is received**, where rustls refuses one while a message of a handshake is there in part. By 1.2 what is
  written as the key wears out is sealed whole or not at all.
- **A client compares the echo of its session ID by 1.3 too**, as [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446#section-4.1.3) demands, where rustls
  does not.
- **The cookie of a retry has 16 KiB at most**, and the names of a server's authorities, which a request for a certificate says, are left out where they
  take more than 63 KiB, so that what one end says always fits in a message of the other.
- **A message of a handshake whose records take more than 64 KiB is refused**, where rustls says that its buffer is full, and one that is too long is told so by an
  alert.
- **A label for key material has 249 bytes at most, and a longer one panics**, as in rustls.
- **A sealed record of a handshake or an alert that holds nothing ends the connection**, as [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446#section-5.4) demands, where rustls
  takes 32 of them.
- **A ticket's key opens for as long from the time it was due to be replaced**, where rustls counts from the time that somebody came.
- **Writing after `finish` is an error of its own**, `Finished`, and a certificate in a folder of the system is an authority only where it says so.
- **Left out**: lists of what is revoked, keys without a certificate, and Android; QUIC, ECH, data before the handshake is over, an answer of OCSP that a server shows, a log of the keys, compressed
  certificates, a smaller size of records, and each setting by which a program may choose versions, ciphers or groups.

## License

[`LICENSE`](LICENSE): MIT for what is of rustls, pki-types, rustls-native-certs, openssl-probe and rustls-platform-verifier, and webpki's own, in the
style of ISC.
