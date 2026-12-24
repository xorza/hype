# `hype.http`

A client and a server of HTTP/1.1 and HTTP/2, in a repository of its own, over `Net` and [`hype.tls`](proposal-crypto-and-tls.md). Facts and sources
are [here](research/2026-12-24-cryptography-tls-http.md#http).

## Decided one by one

- **It is written for Hype from the RFCs**, [9110](https://www.rfc-editor.org/rfc/rfc9110), [9112](https://www.rfc-editor.org/rfc/rfc9112),
  [9113](https://www.rfc-editor.org/rfc/rfc9113) and [7541](https://www.rfc-editor.org/rfc/rfc7541). Refused: Go's `net/http`, 22,000 lines with old
  behavior kept, whose goroutines outlive the call that made them; Rust's `h2` for the one half, two styles in a package. Cost: code that nobody has
  attacked yet.
- **It speaks 1.1 and 2 from the first version**, as half of the requests on the web are of 2 and gRPC needs it. Refused: 1.1 first. Cost: several
  times the code, and a class of attacks. HTTP/3 waits, as it takes QUIC.
- **The version is no part of the API**: TLS settles it with the other end, and a program sends a request and reads an answer.

## What keeps it safe

- **One reading of each message.** What the RFC lets a server refuse is refused: two lengths, a length beside chunks, a space before a colon, a bare
  `\r` or `\n`, a header folded over lines. A request that two servers read apart is how one is
  [smuggled](https://www.rfc-editor.org/rfc/rfc9112#section-11.2) past the first.
- **Everything the other end can make this one hold or do has a limit, with a number in one place**: a line, the headers together, the headers after
  unpacking, frames that go on with them, streams at once, streams reset by either side, frames that ask for an answer, and the time for each part of
  a request. Past one, the connection ends. Resets are counted whoever sent them, as MadeYouReset made servers send them.
- **It is held to [h2spec](https://github.com/summerwind/h2spec), to curl, nginx and Go both ways, and each attack named above is a test.** Parsers
  are given made bytes, and may fail but not panic.

## Mine, to be refused

- **No task runs that nobody asked for.** Whichever call waits for its answer reads the connection for all that share it, and hands that on as it
  ends. Refused: a task for each connection, as Go and hyper have it, which would outlive the scope it was made in, and [none
  does](DESIGN.md#threads-and-async). Cost: a ping is not answered while no request waits, so the other end may close a quiet connection, and the next
  request opens another.
- **A `Client` holds the connections that are kept open, is must-close and is shared by `&`.** So a program sees who holds them. Refused: one for the
  whole program, global state.
- **It has no effect of its own: what it asks is `Net`, `Tasks`, `Clock` and `Random`.** A test starts a server on this machine, or gives another
  `Net`. Refused: an effect `Http`, a second way to put something in the place of the same call.
- **A server is one call, `serve(listener, limits, handler)`, whose handler is an `async` closure from a request to an answer**, over `Tasks.each`, so
  connections have a bound, and stopping the call ends each after the request it is at. A request's handler runs in a task of its connection.
- **A plain connection and one of TLS are the two variants of one enum**, as the set is closed. Refused: a trait of streams, whose `async` methods [no
  `dyn` has](DESIGN.md#threads-and-async), so every type would be generic by it.
- **A body is read piece by piece, or whole with the most it may take**, which has no default: `body.read_all(heap, max)`.
- **A client follows 10 redirects at most, and drops the authorization where the host changes.** A cookie jar, a proxy, a cache and unpacking gzip
  wait for a program.
- **Routing a request to a function, forms and templates are other packages'.**

## Batches

1. The messages of 1.1, as values and bytes with no network, and the client over a plain connection.
2. The server, its limits, and each attack on 1.1.
3. TLS under both.
4. HPACK and the frames of 2 with no network, then the server, the client, `h2spec` and the attacks on 2.
