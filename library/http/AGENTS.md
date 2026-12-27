# `hype.http`

A client and a server of HTTP/1.1 and HTTP/2, over `Net` and [`hype.tls`](../tls/README.md). Facts and sources are
[here](../../docs/research/2026-12-24-cryptography-tls-http.md#http). What a program does with it is in the [README](README.md).

A `Client` keeps `Http`s in a `Pool`, and `serve` runs a task for each connection. An `Http` is a `Connection` of `h1/` or a `Mux` of `h2/`, over a
`Transport`, which is TCP or TLS. A `Way` is what one request has of it, by which `Body`, `Exchange`, `Request` and `Reply` know no version. In `h2/` the `Session` has all of the protocol and
touches no network, and the `Mux` reads and writes for it.

## What it is

- **It is written for Hype from the RFCs**, [9110](https://www.rfc-editor.org/rfc/rfc9110), [9112](https://www.rfc-editor.org/rfc/rfc9112),
  [9113](https://www.rfc-editor.org/rfc/rfc9113) and [7541](https://www.rfc-editor.org/rfc/rfc7541). Refused: Go's `net/http`, 22,000 lines with old behavior
  kept, whose goroutines outlive the call that made them; Rust's `h2` for the one half, two styles in a package. Cost: code that nobody has attacked yet.
- **It speaks 1.1 and 2 from the first version**, as half of the requests on the web are of 2 and gRPC needs it. Refused: 1.1 first. Cost: several times the
  code, and a class of attacks. HTTP/3 waits, as it takes QUIC.
- **The version is no part of the API**: TLS settles it with the other end, and a program sends a request and reads an answer.
- **It is a package in `library/`, beside `std` and `hype.tls`**, for the [reasons that `hype.tls` is](../AGENTS.md#what-is-translated), and no part of
  either, so a program that does not name it checks none of its lines. Refused: a repository of its own, by which a feature here waits for no fix of TLS and
  none waits for it, but a change of `std` or of `hype.tls` that it needs is two commits. Cost: it has their version, so what is new in it comes with a
  release of the compiler.
- **It has no effect of its own: what it asks is `Net`, `Tasks`, `Clock` and `Random`**, and a client is lent the [settings of TLS](../tls/AGENTS.md) its
  program made. A test starts a server on this machine, or gives another `Net`. Refused: an effect `Http`, a second way to put something in the place of the
  same call.
- **A plain connection and one of TLS are the two variants of one enum**, as the set is closed. Refused: a trait of streams, whose `async` methods [no `dyn`
  has](../../docs/DESIGN.md#threads-and-async), so every type would be generic by it.
- **Routing a request to a function, forms and templates are other packages'.**

## What keeps it safe

- **One reading of each message.** What the RFC lets a server refuse is refused: two lengths, a length beside chunks, a space before a colon, a bare `\r` or
  `\n`, a header folded over lines. A request that two servers read apart is how one is [smuggled](https://www.rfc-editor.org/rfc/rfc9112#section-11.2) past
  the first. On 2 so are a name in upper case, a header that is 1.1's alone, a `\r`, `\n` or zero in a value, and a length that is not the body's. A client
  refuses the same in an answer, but reads a folded header as one with spaces, as the [RFC](https://www.rfc-editor.org/rfc/rfc9112#section-5.2) asks. A header
  a program makes is checked as it is made, and the length, the chunks and `Connection` are this package's alone to write.
- **Everything the other end can make this one hold or do has a limit, with a number in one place.** A stream too many is refused alone. A request too long is
  answered 414, 431 or 413, and a late one 408. Past any other limit the connection ends. The numbers: a line 8 KiB; the headers 32 KiB, each counted with 32
  bytes more, and 100 of them, and 64 KiB as HTTP/2 packs them; 30 s for the headers; 60 s for each next piece of a body, read or written; 75 s with no request; 100 streams, and 200 requests whose handlers have not ended; 400 refused
  streams; 16 KiB of the lines of chunks beyond what small chunks need, by the rule of Go's
  [`chunkedReader`](https://github.com/golang/go/blob/go1.23.0/src/net/http/internal/chunked.go); 1 MiB of a body not yet read, for a stream and for a
  connection; 64 KiB of answers to frames not yet written; 100 frames in a row that carry nothing; 4 KiB for each table of HPACK. They are those of
  [Kestrel](https://learn.microsoft.com/en-us/dotnet/api/microsoft.aspnetcore.server.kestrel.core.kestrelserverlimits),
  [nginx](https://nginx.org/en/docs/http/ngx_http_core_module.html) and Go, but for the 64 KiB and the 100 empty frames, which are my own. Resets are counted
  whoever sent them, as MadeYouReset made servers send them. Cost: one byte each 59 s holds a place.
- **It is held to [h2spec](https://github.com/summerwind/h2spec), to curl, nginx and Go both ways, and each attack that is known by a name is a test**, in [a
  world with its own clock and network](../AGENTS.md#tasks), so a slow client takes no time. `h2spec` holds the server alone. What needs one of those programs
  runs in the [job of CI apart](../../tests/AGENTS.md) that `hype.tls` has. Parsers are held by [rules over made bytes](../../docs/DESIGN.md#attributes), and
  may fail but not panic.
- **A header is a text, and what was sent that is no UTF-8 is read by ISO 8859-1**, which each byte of it [once
  was](https://www.rfc-editor.org/rfc/rfc9110#section-5.5-4). As [Python's client](https://docs.python.org/3/library/http.client.html) reads all of them.
  Refused: bytes, by which each `get` of a program is followed by a check; the message refused, for a file's name that some servers send so. Cost: who passes
  such a header on sends two bytes for one.
- **A program's header names are checked as its values are, and an error names what is wrong.** `add` refuses `host`, `content-length`, `transfer-encoding`,
  `connection`, `keep-alive`, `proxy-connection`, `upgrade`, and `te` but for `trailers`.
- **The headers of a message that came have none of those either**, so a proxy may send them on and no message states two framings, and `length` says what
  `content-length` did. As Go, which has [`Host`](https://pkg.go.dev/net/http#Request) and `ContentLength` beside the headers. What a `connection` names
  [beside them](https://www.rfc-editor.org/rfc/rfc9110#section-7.6.1) stays. Refused: to take that out too, by which a client hides any header from a program,
  as [some attacks do](https://nathandavison.com/blog/abusing-http-hop-by-hop-request-headers).
- **A target may have any visible ASCII but `#`**, as clients send `|` and `[` unescaped, and a handler gets it as it was sent. What stands for a machine is
  held to the grammar of a host.
- **A `Url` is parsed once, by [RFC 3986](https://www.rfc-editor.org/rfc/rfc3986).** A user or password in it, and a host not in ASCII, are errors. A handler
  gets the path as it was sent, neither decoded nor shortened. Refused: a browser's repairs, by which two programs read one address apart.
- **A `Method` has a word for each that is asked for daily, and `Other` for the rest, 24 bytes at most**, so it is `Copy`. Refused: a text, which `match`
  tells nothing of; a name of any length, which the [RFC](https://www.rfc-editor.org/rfc/rfc9112#section-3-4) lets a server refuse.
- **A `Status` is a number from 200 to 999**, as one below is this package's to read, and servers send some above
  [599](https://www.rfc-editor.org/rfc/rfc9110#section-15-6).

## A client

- **A `Client` holds the connections that are kept open, is must-close and is shared by `&`.** So a program sees who holds them. It holds 100 at most, past
  which a request waits its turn, and one quiet for 90 s is not used again. A kept one is asked for its end before it is used. Refused: one for the whole
  program, global state.
- **A request that failed before its answer is sent again only where the connection had been used before, its method may be repeated and its body is whole, or
  where the server says that it has not looked at it**, three times at most and at once, as [Go](https://pkg.go.dev/net/http#Transport) and the
  [RFC](https://www.rfc-editor.org/rfc/rfc9113#section-8.7) have it. Refused: a wait between them, for which no server says how long.
- **The connections of a client lie in a `Leases` of `std`**, as no list of the language holds a must-close value and none is shared but by who outlives its
  users; [why it is no `Arc`](../AGENTS.md#tasks).
- **A request waits for its turn at a `Monitor`, by a closure that says whether it may go on**, and whoever gives something back changes the state after that, so nobody
  waits for what is already there. Refused: a hint handed on by who has no use for it, which can be lost between a look and the wait; a counter of changes, by which
  each that waits wakes at each change and loses its place in line. Cost: a change asks each that waits, and each looks at 100 connections at most.
- **A client is lent the settings of TLS, `Client.new(heap, &config, limits)`**, and so has its program's `Trust` and its certificate, as Go's
  [`TLSClientConfig`](https://pkg.go.dev/net/http#Transport). Refused: the `Trust` alone, with the settings made by the client, as no struct holds a value
  that refers to another of its own, and none could show a certificate; an `Option`, by which a client that was given nothing learns so at its first `https`.
  Cost: two lines in each program, also of one that asks by `http` alone.
- **`client.send` follows redirects, and `client.start` never does**, so a program that wants to see one starts the request. Refused: a switch.
- **A client follows 10 redirects at most, and the next is an error.** It drops `Authorization`, `Cookie` and `Proxy-Authorization` for good once scheme, host
  or port changes, where curl once [missed the last two](https://curl.se/docs/CVE-2022-27774.html). 303, and 301 or 302 after a POST, go on as GET. 307 and
  308 send a whole body again, and with a streamed one the redirect is the answer.
- **A client answers a `Location` that is no address with an error**, `BadRedirect`, and one that is missing is an answer.
- **A long body and its answer cross**: the client reads while it writes, and stops writing once a status from 400 on comes, as
  [curl](https://github.com/curl/curl/blob/curl-8_11_0/lib/http.c) does. A body up to 16 KiB goes out with the headers in one write.
- **`client.send` gives the answer once the whole body is out**, as [httpcore](https://github.com/encode/httpcore/blob/master/httpcore/_async/http11.py) does,
  so a server that answers as it reads is asked by `start`, where one task writes as another reads. Refused: the answer given before, with the rest of the
  body going out as the answer is read, for which it would refer to the body, and no function could make a body and return the answer to it. Cost: `send` of a
  long body to a server that gives it back as it comes waits for 60 s, then fails.
- **What is waited for the start of an answer is 60 s from the end of the request, or from the last that said that it is still to come**,
  as [nginx](https://nginx.org/en/docs/http/ngx_http_proxy_module.html#proxy_read_timeout) waits as a client. Refused: no
  bound, as Go's, for which a program that forgot one hangs.
- **No header is added that a program did not give**, as `user-agent`, by which a program tells of itself what it did not mean to.
- **A client asks for zstd and gzip, and unpacks what comes, where its limits say `packing: Packing.Any`, and else does neither**, as no header is added unasked. So do
  [curl](https://curl.se/docs/manpage.html#--compressed) and [reqwest](https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html#method.gzip), and
  [Go](https://pkg.go.dev/net/http#Transport) unasked, by gzip. The answer then has no `length` and no `content-encoding`, as in Go, since both tell of what was
  sent and not of what `read` gives. A `length_max` counts what is unpacked, so a small body that gives a [large
  one](https://cwe.mitre.org/data/definitions/409.html) stops there. An `Exchange` never unpacks, as it changes nothing of what is sent or answered. Refused: a `Packing` for each, as a program that wants less traffic
  does not care by which; `deflate`, by which [two formats](https://www.rfc-editor.org/rfc/rfc9110#section-8.4.1.2) are sent; `br`, which no package here unpacks.
- **zstd stands first of the two and may have 8 MiB kept**, as [RFC 9659](https://www.rfc-editor.org/rfc/rfc9659#section-3) has every client allow and no server exceed. Cost: up to that for each such answer that is open, where gzip takes some 300 KiB; it is taken only as the
  body fills it.
- **A client closes a connection with no word to the server**, where the [RFC](https://www.rfc-editor.org/rfc/rfc9112#section-9.8) demands one, as `close`
  neither waits nor fails, and the word is a write. The server loses nothing by it, as no request is under way then. Refused: a `close` that waits, in each
  place where a kept connection is let go.
- **A name that no certificate can have is told as one that is not found**, before anything connects.

## A server

- **A handler answers through its request**, a must-close `Request`: `request.answer(status, body)` whole, or `request.start(status)`, which gives a writer
  with `write` and `finish`. So the compiler refuses one that forgets to answer, and an open file is sent from where it is held. As Go's
  [`ResponseWriter`](https://pkg.go.dev/net/http#ResponseWriter). Refused: an answer as its result, as `Tasks.each` alone may run one closure many times at
  once and takes nothing from it; a trait, by which each server is a type and a stream needs a second one; a change of that rule of the language. Cost: a test
  reads what was sent, not what was returned.
- **A server is one call, `serve(heap, listener, over, limits, until, handler)`, whose handler is an `&async fn(Request) + Sync`**, over `Tasks.each`, so
  connections have a bound. A connection of 2 has one task that always reads, beside the `Tasks.each` of its handlers, which reads nothing while its places
  are full. A request keeps its place until its handler has ended, also after a reset, which is what stops Rapid Reset. One whose answer is whole counts no more
  for the 100 that the client was told of, as it [does not for the client](https://www.rfc-editor.org/rfc/rfc9113#section-5.1.2). A handler whose client left is told by
  its next read or write. It gives nothing, so what fails in it is its own to tell. A request closed with no answer ends its stream, or its connection of 1.1.
- **The type of a handler declares the effects a request asks**, `uses dyn Clock, dyn Net, dyn Random, dyn Tasks`, as the connection is of the `Net` that
  `serve` was given; [`Net.serve`](../AGENTS.md#tasks) runs it.
- **Room is kept for sockets of Unix**: `serve` takes an enum `Listener`, which has `Tcp` alone for now, and `peer` gives an `Option[Address]`, also of a `TlsStream`. Go's
  `http.Serve` takes any [`net.Listener`](https://pkg.go.dev/net/http#Serve). Refused: all of it now, which nobody asked for; signatures that rule it out.
- **What a server speaks over is an argument, `Over.Tcp` or `Over.Tls(&config)`**, so nobody serves in the clear by leaving something out. Refused: a second
  function for TLS, as Go's [`ServeTLS`](https://pkg.go.dev/net/http#Server.ServeTLS); a listener of either sort, which takes a trait for the two there are.
- **Once the closure `until` ends, `serve` takes no more, closes the quiet connections, lets each request end for 30 s and stops the rest.** So it is given a
  wait for [a request to stop](../AGENTS.md#requests-to-stop). As axum's
  [`with_graceful_shutdown`](https://docs.rs/axum/latest/axum/serve/struct.Serve.html#method.with_graceful_shutdown). A stop from outside cuts all, as
  everywhere. Refused: a `Server` with a `stop()`, for which a second task has to hold it; a stop that cuts all, by which each new version fails requests.
  Cost: one more argument for a server that never stops.
- **An answer that starts once the server is to stop says `connection: close`**, and a connection on which nobody asks is closed at once.
- **A listener that has no more room, of open files or of memory, is asked again 10 ms later, and a connection that was gone before it was taken is passed over**. Any other error stops
  the server as `until` does, and is what `serve` gives. As Go's [`Server.Serve`](https://github.com/golang/go/blob/go1.23.0/src/net/http/server.go), which
  waits 5 ms and twice as long each time, up to 1 s.
- **What is wrong with a request is told by its status**: 400 for what two programs could read apart, 501 for a method or a coding that is unknown, 505 for a
  version, 417 for an expectation other than `100-continue`, 414 and 431 for what is too long, 408 for what is late. The connection ends behind it, as nobody
  knows where the next request starts. Refused: a hook by which the program answers these, until one asks for it.
- **An answer has a `date` where the program gave none**, as the [RFC](https://www.rfc-editor.org/rfc/rfc9110#section-6.6.1) asks of who has a clock. It is
  the one header added that a program may give itself.
- **A connection that ends with something unread is read on for 5 s and 256 KiB at most**, once this end has said that it writes no more, as the last answer
  is [lost](https://www.rfc-editor.org/rfc/rfc9112#section-9.6-9) otherwise. nginx's
  [`lingering_close`](https://nginx.org/en/docs/http/ngx_http_core_module.html#lingering_close) waits 5 s for each piece, and 30 s in all.
- **A request with `expect` whose body nobody read is the last of its connection**, as the client may send the body or
  [not](https://www.rfc-editor.org/rfc/rfc9110#section-10.1.1).

## A body

- **A body is read piece by piece, or whole with the most it may take**, which has no default: `body.read_all(heap, max)`.
  One that is announced as longer is refused before it comes. Behind the first MiB there is room at once for 16 times what came, up to what was announced.
  Refused: room for all of it as soon as it is announced, by which a line of text takes any amount of memory.
- **The length of a body is said as it is started, `Length.Known` or `Length.Unknown`**, as a program that has a file's length tells it, and the header is not
  the program's to write. Trailers are for a body of unknown length alone, on both versions, as 1.1 has no place for them elsewhere.
- **An answer is must-close, and `close` neither waits nor fails.** Before the body's end it closes a connection of 1.1. On 2 the reset goes out with the next
  write of any request. A server reads 256 KiB at most of a body its handler left, then closes. Cost: until that write the other end sends on, up to its
  window.
- **Trailers are read and written, and a body goes both ways at once**, as [gRPC](https://github.com/grpc/grpc/blob/master/doc/PROTOCOL-HTTP2.md) needs. `100
  Continue` is sent as a handler first reads the body. A request of 1.0 is answered, and its connection closed. Without TLS it is 1.1 alone. A status is no
  error. Left out: server push, priorities, `CONNECT` and WebSocket. A cookie jar, a proxy and a cache wait for a program.

## HTTPS

- **A handshake may take 10 s at either end**, as [Go's client](https://pkg.go.dev/net/http#pkg-variables) and
  [Kestrel](https://learn.microsoft.com/en-us/dotnet/api/microsoft.aspnetcore.server.kestrel.https.httpsconnectionadapteroptions.handshaketimeout) have it. It
  runs in the task of its connection, so one that says nothing holds up nobody else, and takes one of the places.
- **A server says by TLS that no more comes only behind an answer that is whole**, so a body that goes to the end of the connection and was cut [is seen to
  be](https://www.rfc-editor.org/rfc/rfc9112#section-9.8). A client takes such a body with no word of its end as `CutOff`.

## HTTP/2

- **No task runs that nobody asked for.** Whichever call waits for its answer reads the connection for all that share it, and hands that on as it ends. As
  [httpcore](https://github.com/encode/httpcore/blob/master/httpcore/_async/http2.py). Whole frames go to one buffer under a lock, and one task at a time
  writes it, so HPACK's order is the order sent. Refused: a task for each connection, as Go and hyper have it, which would outlive the scope it was made in,
  and [none does](../../docs/DESIGN.md#threads-and-async). Cost: a ping is not answered while no request waits, so the other end may close a quiet connection,
  and the next request opens another.
- **A request that is stopped as it writes harms no other of its connection**, as frames go out by [`write_some`](../tls/AGENTS.md) and what is left stays in
  the buffer for whoever writes next. Refused: the connection ended for all, as httpcore does; a task for each connection in a closure that the program works
  in.
- **The state of a connection is a `Monitor` of `std`**, at which each request [waits for what it needs](../AGENTS.md#tasks): an answer, bytes of its body,
  room to write.
- **A first connection to a server of `https` is waited for by all who ask that server**, as one is enough where it turns out to be of 2, and each makes its
  own where it is of 1.1. As [httpcore](https://github.com/encode/httpcore/blob/master/httpcore/_async/connection.py). More are made once 100 requests, or as
  many as the server takes, are on one. Where the first comes to nothing nobody waits for a second. Refused: a connection for each and all but one closed, as
  Go's client does. Cost: the first requests to a server of 1.1 wait for one handshake more.
- **A client gives back the room of a connection as bodies come, and that of a stream as its body is read**, so an answer that a program leaves unread holds
  up no other. Cost: 100 answers unread hold 100 MiB. A server gives back both as bodies are read, as it does not choose who sends.
- **What tells the other end that there is room again goes out with whoever waits or writes next**, as `read` gives what is there and waits for nothing else.
- **`authorization`, `cookie`, `proxy-authorization` and `set-cookie` are never put in a table of HPACK**, and are marked so for who passes them on, as
  others' requests on one connection could [guess at them](https://www.rfc-editor.org/rfc/rfc7541#section-7.1) by the length of what is sent. Nor is what
  differs each time, as a path or a date, which would push out what does not.
- **Of 400 streams that ended for nothing each that is answered makes up for one**, so a client that takes back one of many requests goes on for ever, and one
  that takes back all is left at the 401st.
- **A malformed request has its stream reset and is given no status**, as the [RFC](https://www.rfc-editor.org/rfc/rfc9113#section-8.1.1) has it. One that is
  well formed and refused is answered: 431, 501 or 417.
- **A server that is to stop says so once, with the last request it takes.** The RFC [proposes](https://www.rfc-editor.org/rfc/rfc9113#section-6.8) a first
  word that names no request, and a second one a round trip later. Refused, as what comes between is not looked at, which its client is told and so may send
  again.
