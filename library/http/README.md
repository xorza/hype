# hype.http

HTTP/1.1 and HTTP/2, as a client and as a server, by `http` and by `https`, whose TLS is that of [`hype.tls`](../tls/README.md). By `https` the two ends agree
on a version, HTTP/2 where both have it, and a program is the same for either. Without TLS it is 1.1. Why it is as it is stands in [`AGENTS.md`](AGENTS.md).

**Nobody has audited this package**, or attacked it yet. It is written for Hype from the RFCs,
[9110](https://www.rfc-editor.org/rfc/rfc9110), [9112](https://www.rfc-editor.org/rfc/rfc9112), [9113](https://www.rfc-editor.org/rfc/rfc9113) and
[7541](https://www.rfc-editor.org/rfc/rfc7541), and has no `unsafe` code.

```
use http.client.Client
use http.limits.ClientLimits
use http.url.Url
use tls.client_config.ClientConfig
use tls.trust.Trust

let trust = Trust.system{Fs}(heap)?
let config = ClientConfig.new(heap, &trust)
let client = Client.new{Net}(heap, heap, &config, ClientLimits())
defer client.move().close{Net}()
let url = Url.parse(heap, "https://example.com/")?
let answer = client.get{Clock, Net, Random, Tasks}(&url).await()?
defer answer.move().close{Net}()
let page = answer.body.read_all{Clock, Net, Random, Tasks}(heap, 1_000_000).await()?
```

- **A program has one `Client`** and lends it to each task that asks, as it keeps the connections for the requests that come after.
- **The settings of TLS are the program's**, lent to the client: whom it trusts to say who a server is, here whom the system does, and a certificate of its own
  where a server asks for one. A client of `http` alone is lent those of `Trust.of(Authorities.new(heap))`, which trusts nobody and reads no file.
- **A status is no error**: `answer.status` tells what became of the request, and an error that nothing did.
- **`client.send` takes a method, headers and a whole body**, and follows redirects. `client.start` gives an `Exchange`, whose body is written piece by
  piece, while another task may read the answer:

  ```
  let exchange = client.start{Clock, Net, Random, Tasks}(.Post, &url, &headers, .Unknown).await()?
  defer exchange.move().close{Net}()
  exchange.write{Clock, Net, Random, Tasks}(piece).await()?
  exchange.finish{Clock, Net, Tasks}().await()?
  let head = exchange.answer{Clock, Net, Random, Tasks}().await()?
  let count = exchange.body().read{Clock, Net, Random, Tasks}(&mut room).await()?
  ```
- **`Tasks.timeout` bounds a request**, as it does any other wait. Each wait for the server is bounded without it too, by `ClientLimits`: 30 s for reaching it, 60 s
  for the headers and for each piece of a body. The wait for a turn, where as many connections as may be are in use, is as long as the requests before it take, and
  has no bound of its own.
- **An answer that two programs could read apart is an error**, as one with two lengths, or a length beside chunks, and so is one longer than the
  limits.
- **No header is sent that the program did not give**, but for `host` and those that tell a body's length. Some servers want a `user-agent`.
- **`ClientLimits(packing: .Any)` asks for a packed answer**, and `get` and `send` give what was packed. The answer then tells no length.

A server is one call, which runs its last argument with each request:

```
use http.limits.ServerLimits
use http.server.serve
use http.status.Status
use std.net.address.Address
use tls.certified_key.CertifiedKey
use tls.server_config.ServerConfig

let certified = CertifiedKey.from_pem(heap, certificates, key)?
let config = ServerConfig.new{Clock, Random}(heap, certified.move())?
let listener = Net.listen(Address.any(443))?
defer listener.move().close{Net}()
let signals = Signals.listen()
defer signals.move().close{Signals}()
serve{Clock, Net, Random, Tasks}(
    heap,
    heap,
    &listener,
    .Tls(&config),
    ServerLimits(),
    async || signals.wait{Signals}().await().drop(),
    |refused| Log.info("refused", (peer: refused.peer, error: refused.error)),
    async |request| match request.path() {
        "/" => request
            .move()
            .answer{Clock, Net, Random, Tasks}(Status.OK, "hello".as_bytes()).await()
            .drop(),
        _ => request
            .move()
            .answer{Clock, Net, Random, Tasks}(Status.NOT_FOUND, "".as_bytes()).await()
            .drop(),
    },
).await()?
```

- **The second `heap` is the allocator of what the connections and their requests hold**, as is that of `Client.new`. Any that threads may share does.
- **`Over.Plain` speaks `http`**, and a program that has both calls `serve` twice, by `Tasks.join`.
- **The listener is one of `Net.listen` or of `Net.listen_at`**, by which a proxy of the same machine asks over a path, and `request.peer()` says which it was.
- **It goes on until the closure before the handler ends**, here by a request to stop. Then it takes no more connections, gives the requests that are there 30 s
  to be answered, and returns.
- **A request is must-close, so none is forgotten**: `request.answer` sends a whole body, `request.start` gives a `Reply` that is written piece by piece, and
  `request.close` ends the connection with no answer, or of HTTP/2 the stream.
- **`request.body.read_all(heap, max)` takes the most it may hold**, and `request.body.read` a piece. Where one fails, `request.refuse(error)` answers by the status of
  the error, 413 for a body that is too long. A client that waits to be asked for its body is, as the
  handler first reads it.
- **A client of HTTP/2 may have 100 requests at once on a connection**, so the handler runs as often at once for it.
- **What cannot be read in one way alone never comes to the handler**: it is answered by 400, or 414, 417, 431, 501 or 505, one that is late by 408, and the
  connection ends. Of HTTP/2 the stream does, with no status where the request is malformed. `ServerLimits` has each bound.
- **The function before the handler is told what never came to it**, a request that is none or a handshake that failed, with who sent it. Whoever connects may
  bring about as many of these as it likes, so bound what is written of them.
- **`request.peer_certificates` tells who the client is**, where the settings of TLS ask for that by `ask_certificate`.

It connects, so a program that names this package lets it and `hype.tls`:

```
allow_unsafe: ["hype.tls"],
allow_effects: (
    Clock: ["hype.http", "hype.tls"],
    Fs: ["hype.tls"],
    Net: ["hype.http", "hype.tls"],
    Tasks: ["hype.http", "hype.tls"],
    Random: ["hype.crypto", "hype.http", "hype.tls"],
),
```
