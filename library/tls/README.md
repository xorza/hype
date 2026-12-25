# hype.tls

Whether a certificate is that of the server one means to speak to, on every system Hype builds for. TLS itself is [to
come](../../docs/proposal-crypto-and-tls.md).

**Nobody has audited this package.** It is translated line by line of projects that are widely used and in part audited, and an audit of a source
says nothing of a translation.

- **The sources** are those rustls is made of. Each file starts with the files it is of and their commit.

  | | | |
  | --- | --- | --- |
  | [webpki](https://github.com/rustls/webpki) 0.103.17 | `7d4f8d83cc13d3f4169ef774aebb6319a376e000` | `webpki` |
  | [pki-types](https://github.com/rustls/pki-types) 1.16.0 | `26de75cf1eab9143c5a97faa1effca237b401b86` | `pki_types` |
  | [rustls](https://github.com/rustls/rustls) 0.23.49 | `b2228364e2f5165f81be82d9d1e8f871a22cf190` | `verification` |
  | [rustls-platform-verifier](https://github.com/rustls/rustls-platform-verifier) 0.7.1 | `252e25161a91af476cbea620e29d277592d27ec7` | `verification.apple`, `.windows` |
  | [rustls-native-certs](https://github.com/rustls/rustls-native-certs) 0.8.5 | `4bcc4bb91d0b0bdffa49a9b3c85bb0fc03d49899` | `native_certs` |
  | [openssl-probe](https://github.com/rustls/openssl-probe) 0.2.2 | `f5964f9e8994251dea150d3e82fcabca8433731c` | `native_certs` |

- **rustls and webpki were [audited in 2020](https://github.com/rustls/rustls/blob/main/audit/TLS-01-report.pdf)** by Cure53, in versions of then:
  four findings, two of them notes and two of low severity. The others were not.
- **It is held to rustls**: by [`tests/tls`](../../tests/tls), where both are given the chains of [x509-limbo](https://github.com/C2SP/x509-limbo),
  BetterTLS among them, and the same with bytes changed, and name the same error for each.
- **`unsafe` code is in `verification.apple` and `verification.windows` alone**, which ask the system.

```
use tls.pki_types.server_name.ServerName
use tls.trust.Trust

mut trust = Trust.system(heap)?
trust.add_pem(heap, own_authority)?
let name = ServerName.parse("example.com")?
trust.verify_server(heap, certificate, intermediates, name, &[], Clock.time())?
```

`Trust.system` reads files on a Linux, so a program that names this package says `allow_effects = (Fs: ["hype.tls"])`, and allows it `unsafe`.

## Who decides

macOS and Windows are asked about each certificate, so who the machine's owner trusts or distrusts counts, and what was revoked is refused. On Linux
webpki decides by the list that the distribution keeps, and nobody is asked what was revoked, as in Go. `SSL_CERT_FILE` is not read: a program
that wants it gives the file to `add_pem`. `Trust.new` trusts nobody but who is added, and is judged by webpki on every system.

## What differs from its sources

The files, the functions, their names and their order are those of the sources, but for:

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
- **Left out**: lists of what is revoked, keys without a certificate, and Android.

## License

[`LICENSE`](LICENSE): MIT for what is of rustls, pki-types, rustls-native-certs, openssl-probe and rustls-platform-verifier, and webpki's own, in the
style of ISC.
