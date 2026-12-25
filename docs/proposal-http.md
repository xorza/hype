# `hype.http`

A client and a server of HTTP/1.1 and HTTP/2, in [`library/http`](../library/AGENTS.md), over `Net` and [`hype.tls`](proposal-crypto-and-tls.md). Facts
and sources are [here](research/2026-12-24-cryptography-tls-http.md#http).

## Decided one by one

- **It is written for Hype from the RFCs**, [9110](https://www.rfc-editor.org/rfc/rfc9110), [9112](https://www.rfc-editor.org/rfc/rfc9112),
  [9113](https://www.rfc-editor.org/rfc/rfc9113) and [7541](https://www.rfc-editor.org/rfc/rfc7541). Refused: Go's `net/http`, 22,000 lines with old
  behavior kept, whose goroutines outlive the call that made them; Rust's `h2` for the one half, two styles in a package. Cost: code that nobody has
  attacked yet.
- **A handler answers through its request**, a must-close `Request`: `request.answer(status, body)` whole, or `request.start(status)`, which gives a
  writer with `write` and `finish`. So the compiler refuses one that forgets to answer, and an open file is sent from where it is held. As Go's
  [`ResponseWriter`](https://pkg.go.dev/net/http#ResponseWriter). Refused: an answer as its result, as `Tasks.each` alone may run one closure many
  times at once and takes nothing from it; a trait, by which each server is a type and a stream needs a second one; a change of that rule of the
  language. Cost: a test reads what was sent, not what was returned.
- **It speaks 1.1 and 2 from the first version**, as half of the requests on the web are of 2 and gRPC needs it. Refused: 1.1 first. Cost: several
  times the code, and a class of attacks. HTTP/3 waits, as it takes QUIC.
- **The version is no part of the API**: TLS settles it with the other end, and a program sends a request and reads an answer.
- **It is a package in `library/`, beside `std` and `hype.tls`**, for the [reasons that `hype.tls` is](proposal-crypto-and-tls.md), and no part of
  either, so a program that does not name it checks none of its lines. Refused: a repository of its own, by which a feature here waits for no fix of
  TLS and none waits for it, but a change of `std` or of `hype.tls` that it needs is two commits. Cost: it has their version, so what is new in it
  comes with a release of the compiler.

## What keeps it safe

- **One reading of each message.** What the RFC lets a server refuse is refused: two lengths, a length beside chunks, a space before a colon, a bare
  `\r` or `\n`, a header folded over lines. A request that two servers read apart is how one is
  [smuggled](https://www.rfc-editor.org/rfc/rfc9112#section-11.2) past the first. On 2 so are a name in upper case, a header that is 1.1's alone, a
  `\r`, `\n` or zero in a value, and a length that is not the body's. A client refuses the same in an answer, but reads a folded header as one with
  spaces, as the [RFC](https://www.rfc-editor.org/rfc/rfc9112#section-5.2) asks. A header a program makes is checked as it is made, and the length,
  the chunks and `Connection` are this package's alone to write.
- **Everything the other end can make this one hold or do has a limit, with a number in one place.** A stream too many is refused alone. A request too
  long is answered 414, 431 or 413, and a late one 408. Past any other limit the connection ends. The numbers: a line 8 KiB; the headers 32 KiB, each
  counted with 32 bytes more, and 100 of them; 30 s for the headers; 60 s for each next piece of a body, read or written; 75 s with no request; 100
  streams; 400 refused streams; 1 MiB of a body not yet read, for a stream and for a connection; 64 KiB of answers to frames not yet written; 100
  frames in a row that carry nothing; 4 KiB for each table of HPACK. They are those of
  [Kestrel](https://learn.microsoft.com/en-us/dotnet/api/microsoft.aspnetcore.server.kestrel.core.kestrelserverlimits),
  [nginx](https://nginx.org/en/docs/http/ngx_http_core_module.html) and Go, but for the 64 KiB and the 100 empty frames, which are my own. Resets are
  counted whoever sent them, as MadeYouReset made servers send them. Cost: one byte each 59 s holds a place.
- **It is held to [h2spec](https://github.com/summerwind/h2spec), to curl, nginx and Go both ways, and each attack named here and in the note is a
  test**, in [a world with its own clock and network](../library/AGENTS.md#tasks), so a slow client takes no time. `h2spec` holds the server alone.
  What needs one of those programs runs in the [job of CI apart](proposal-crypto-and-tls.md) that `hype.tls` has.
  Parsers are held by [rules over made bytes](DESIGN.md#attributes), and may fail but not panic.

## Mine, to be refused

- **No task runs that nobody asked for.** Whichever call waits for its answer reads the connection for all that share it, and hands that on as it
  ends. As [httpcore](https://github.com/encode/httpcore/blob/master/httpcore/_async/http2.py). Whole frames go to one buffer under a `Mutex`, and one
  task at a time writes it, so HPACK's order is the order sent. Refused: a task for each connection, as Go and hyper have it, which would outlive the
  scope it was made in, and [none does](DESIGN.md#threads-and-async). Cost: a ping is not answered while no request waits, so the other end may close
  a quiet connection, and the next request opens another.
- **A `Client` holds the connections that are kept open, is must-close and is shared by `&`.** So a program sees who holds them. It holds 100 at most,
  past which a request waits its turn, and one quiet for 90 s is not used again. A kept one is asked for its end before it is used. A request that
  failed before its answer is sent once more only where its method may be repeated and its body is whole, or the server said it was not processed, as
  [Go](https://pkg.go.dev/net/http#Transport) and [RFC 9113](https://www.rfc-editor.org/rfc/rfc9113#section-8.7) have it. Refused: one for the whole
  program, global state.
- **It has no effect of its own: what it asks is `Net`, `Tasks`, `Clock` and `Random`**, and a client of https is lent the
  [`Trust`](proposal-crypto-and-tls.md) its program made. A test starts a server on this machine, or gives another `Net`. Refused: an effect `Http`, a
  second way to put something in the place of the same call.
- **A server is one call, `serve(listener, limits, until, handler)`, whose handler is an `&async fn(Request) + Sync`**, over `Tasks.each`, so
  connections have a bound. A connection of 2 has one task that always reads, beside the `Tasks.each` of its handlers, which reads nothing while its
  places are full. A request keeps its place until its handler has ended, also after a reset, which is what stops Rapid Reset. A handler whose client
  left is told by its next read or write. It gives nothing, so what fails in it is its own to tell. A request closed with no answer ends its stream,
  or its connection of 1.1.
- **Once the closure `until` ends, `serve` takes no more, closes the quiet connections, lets each request end for 30 s and stops the rest.** So it is
  given a wait for [a request to stop](../library/AGENTS.md#requests-to-stop). As axum's
  [`with_graceful_shutdown`](https://docs.rs/axum/latest/axum/serve/struct.Serve.html#method.with_graceful_shutdown). A stop from outside cuts all, as
  everywhere. Refused: a `Server` with a `stop()`, for which a second task has to hold it; a stop that cuts all, by which each new version fails
  requests. Cost: one more argument for a server that never stops.
- **A request that is stopped as it writes harms no other of its connection**, as frames go out by [`write_some`](proposal-crypto-and-tls.md) and what
  is left stays in the buffer for whoever writes next. Refused: the connection ended for all, as httpcore does; a task for each connection in a
  closure that the program works in.
- **A plain connection and one of TLS are the two variants of one enum**, as the set is closed. Refused: a trait of streams, whose `async` methods [no
  `dyn` has](DESIGN.md#threads-and-async), so every type would be generic by it.
- **A body is read piece by piece, or whole with the most it may take**, which has no default: `body.read_all(heap, max)`.
- **An answer is must-close, and `close` neither waits nor fails.** Before the body's end it closes a connection of 1.1. On 2 the reset goes out with
  the next write of any request. A server reads 256 KiB at most of a body its handler left, then closes. Cost: until that write the other end sends
  on, up to its window.
- **A client follows 10 redirects at most, and the next is an error.** It drops `Authorization`, `Cookie` and `Proxy-Authorization` for good once
  scheme, host or port changes, where curl once [missed the last two](https://curl.se/docs/CVE-2022-27774.html). 303, and 301 or 302 after a POST, go
  on as GET. 307 and 308 send a whole body again, and with a streamed one the redirect is the answer.
- **A `Url` is parsed once, by [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986).** A user or password in it, and a host not in ASCII, are errors. A
  handler gets the path as it was sent, neither decoded nor shortened. Refused: a browser's repairs, by which two programs read one address apart.
- **Trailers are read and written, and a body goes both ways at once**, as [gRPC](https://github.com/grpc/grpc/blob/master/doc/PROTOCOL-HTTP2.md)
  needs. `100 Continue` is sent as a handler first reads the body. A request of 1.0 is answered, and its connection closed. Without TLS it is 1.1
  alone. A status is no error. Left out: server push, priorities, `CONNECT` and WebSocket. A cookie jar, a proxy, a cache and unpacking gzip wait for
  a program.
- **Routing a request to a function, forms and templates are other packages'.**

## Batches

1. `library/http`, a member of the workspace: the messages of 1.1, as values and bytes with no network, and the client over a plain connection.
2. The server, its limits, and each attack on 1.1.
3. TLS under both.
4. HPACK and the frames of 2 with no network, then the server, the client, `h2spec` and the attacks on 2.
