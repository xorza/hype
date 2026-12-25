# hype.http

HTTP/1.1, as a client and as a server, over a connection of `std`. The [proposal](../../docs/proposal-http.md) says what is still to come: `https` and
HTTP/2.

**Nobody has audited this package**, or attacked it yet. It is written for Hype from the RFCs,
[9110](https://www.rfc-editor.org/rfc/rfc9110) and [9112](https://www.rfc-editor.org/rfc/rfc9112), and has no `unsafe` code.

```
use http.client.Client
use http.limits.ClientLimits
use http.url.Url

let client = Client.new(heap, ClientLimits())
let url = Url.parse(heap, "http://example.com/")?
let answer = client.get(&url).await()?
let page = answer.body.read_all(heap, 1_000_000).await()?
answer.close()
client.close()
```

- **A program has one `Client`** and lends it to each task that asks, as it keeps the connections for the requests that come after.
- **A status is no error**: `answer.status` tells what became of the request, and an error that nothing did.
- **`client.send` takes a method, headers and a whole body**, and follows redirects. `client.start` gives an `Exchange`, whose body is written piece by
  piece, while another task may read the answer:

  ```
  let exchange = client.start(Method.Post, &url, &headers, Length.Unknown).await()?
  exchange.write(piece).await()?
  exchange.finish().await()?
  let head = exchange.answer().await()?
  let count = exchange.body.read(&mut room).await()?
  exchange.close()
  ```
- **`Tasks.timeout` bounds a request**, as it does any other wait. Each wait for the server is bounded without it too, by `ClientLimits`: 60 s for the
  headers and for each piece of a body.
- **An answer that two programs could read apart is an error**, as one with two lengths, or a length beside chunks, and so is one longer than the
  limits.
- **No header is sent that the program did not give**, but for `host` and those that tell a body's length. Some servers want a `user-agent`.

A server is one call, which runs its last argument with each request:

```
use http.limits.ServerLimits
use http.server.serve
use http.status.Status
use std.net.address.Address

let listener = Net.listen(Address.any(80))?
let signals = Signals.listen()
let result = serve(
    heap,
    &listener,
    &ServerLimits(),
    async || signals.wait().await().drop(),
    async |request| match request.path() {
        "/" => request.answer(Status.OK, "hello".as_bytes()).await().drop(),
        _ => request.answer(Status.NOT_FOUND, "".as_bytes()).await().drop(),
    },
).await()
signals.close()
listener.close()
```

- **It goes on until the closure before the handler ends**, here by a request to stop. Then it takes no more connections, gives the requests that are there 30 s
  to be answered, and returns.
- **A request is must-close, so none is forgotten**: `request.answer` sends a whole body, `request.start` gives a `Reply` that is written piece by piece, and
  `request.close` ends the connection with no answer.
- **`request.body.read_all(heap, max)` takes the most it may hold**, and `request.body.read` a piece. A client that waits to be asked for its body is, as the
  handler first reads it.
- **What cannot be read in one way alone never comes to the handler**: it is answered by 400, or 414, 417, 431, 501 or 505, one that is late by 408, and the
  connection ends. `ServerLimits` has each bound.
