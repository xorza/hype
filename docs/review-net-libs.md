# net-libs: `library/crypto`, `library/tls`, `library/http`

Paths in this part are relative to the repository. In section 2 `http`, `tls` and `crypto` stand for `library/<name>/src`.

No item here changes a case of the suites or a message of a compiler. The harness runs the tests of the three packages and holds their formatting (`cargo gate-self` in `tests/harness`), and its test of releases
adds `library/crypto` and `library/tls` to a small program that uses `sum256` and `ServerName.parse` alone; batch 21 moves the path of `ServerName`, and that program with it.
`bootstrap-c` is not held to the three packages, as `hype` does not use them.

## 1. Root causes

**A statement about what the other end sends is written as a contract of the code.** An `unreachable()` or an `assert` stands where bytes from the network decide, because a
check elsewhere was thought to exclude the case, and it does not. A panic ends the process, so one connection ends all of them. The rule to hold: a panic states what this code
has done, never what was received.

**One type holds what was received and what may be sent.** `Headers` promises by `add` that nothing in it says how a message is framed, and the parsers put just that in by `push`.
The pseudo-headers of HTTP/2 lie in the same type, as names compared once by bytes and once ignoring case.

**One fact is kept in several places and moved by hand.** The places of the pool are a counter, a channel of hints and a count of those that wait; the state of a connection is
five atomics; the window of an HTTP/2 connection is given back where a body is read and not where a stream ends another way. Each has a path that forgets one of them.


**A bound stands on a part of what it is meant to bound, and the end of a wait is told to nobody.** Time and size are limited for a body and not for the lines between its chunks,
for the handshake and not for the connecting before it. A write that ran out of time leaves the message as if it still went on.

**The port moved a statement, or gave it a wider type.** What the source does once a peer has proved itself is done before that; seconds became nanoseconds; a constructor reads
more forms of a key than the source's caller does. Nothing compares the order of side effects, as the comparisons look at results alone.

**No rule says which keys are erased.** `SharedSecret` wipes itself, the private key it came of does not, and each caller decides by itself.

**More is public than a program uses, and enums are closed that a protocol extends.** What is exported by mistake is hard to take back.

**The tests stop before the states where these faults are.** They join two ends that agree; none breaks a record on the way, sends on what it received, or makes frames that are
right one by one in an order nobody meant.

## 2. Target

### Data structures: `library/http`

```
// headers.hype
export struct Headers { text: Vec[u8], fields: Vec[Field] }            // fields as today
impl Headers {
    /// For the parsers, before `strip_framing`, and for copies.
    pub fn push(self: &mut Self, name: &[u8], value: &[u8])
    /// Takes out what `add` refuses.
    pub fn strip_framing(self: &mut Self)
}
pub comptime COUNTED_MORE = 32_usize                                   // the one of h2/table.hype goes
```
Holds the headers of a message that say nothing of how it is sent.
- Each name is a token: the parser of either version checks it before `push`.
- A `Headers` that a program has holds none of `RESERVED`, and no `te` but `trailers`: `add` refuses them, and each of the two parsers calls `strip_framing` as the last step before
  it gives an `Asked`, an `AnswerHead` or trailers.

```
// answer_head.hype
export struct AnswerHead { export status: Status, export headers: Headers, export length: Option[u64] }
// message.hype
pub struct Asked { pub method: Method, pub target: String, pub host: String, pub headers: Headers, pub length: Option[u64], pub waits: bool }
// request.hype, client.hype: one field more
export struct Request { …, export length: Option[u64], … }
export struct Answer { …, export length: Option[u64], … }
```
`length` is what the other end said that the body has, `None` where it said nothing. It is read from the headers before `strip_framing`, in one place for each version.

```
// h2/fields.hype
@derive(Copy, Eq)
enum Pseudo { Method, Scheme, Authority, Path, Status }
impl Pseudo { fn of(name: &[u8]) -> Option[Pseudo] }                    // by its exact bytes

pub struct Fields {
    heap: Heap,
    limits: MessageLimits,
    method: Option[String], scheme: Option[String], authority: Option[String], path: Option[String], status: Option[String],
    /// Whether a header came, behind which no pseudo-header may stand.
    has_header: bool,
    headers: Headers,
    /// Its pieces, joined by `; `.
    cookie: Option[Vec[u8]],
    /// Of all that came, each counted with `COUNTED_MORE`.
    count: usize,
    size: usize,
    wrong: Option[HttpError],
}
```
Holds the headers of one block.
- No text of a name that starts with `:` is stored, so none is turned into a `Str`: `Pseudo.of` gives `None` for all but five, which is `Malformed.BadFirstLine`.
- Each pseudo-header is there once at most: `put` refuses one whose field is `Some`.
- `count` and `size` are what the limits say, every piece of a cookie among them: `put` alone changes them.

```
// h1/connection.hype
@must_close
pub struct Connection {
    transport: Transport,
    limits: MessageLimits,
    reading: Channel[Reader],
    writing: Channel[Writer],
    standing: Mutex[Standing],
    heard_at_ns: Atomic[i64],
}
struct Standing { is_read: bool, written: Written, is_last: bool, waits: bool }
@derive(Copy, Eq)
enum Written { Whole, Going, Failed }
```
`Standing` is what others ask of a connection while one reads and one writes. `is_free` is one look under one lock: `is_read && written == Whole && !is_last`.
That a message cannot be written and still go out is held by `Written`.

```
// h1/reader.hype
enum Next { …, Answer(to: Method, interim_count: usize), … }            // the other variants as today
impl Reader {
    /// One head: `None` where it says that the answer is still to come.
    pub async fn answer(self: &mut Self, transport: &Transport) -> Result[Option[AnswerHead], HttpError] uses Clock, Net, Random
    /// Waits for the first byte of a request that is not of an empty line.
    pub async fn hear_request(self: &mut Self, transport: &Transport) -> Result[(), HttpError] uses Clock, Net, Random
}
// input.hype
@derive(Copy, Eq)
pub enum LineError { BareEnd, TooLong }
impl Input { pub fn has_line(self: &mut Self) -> Result[bool, LineError] }
```
`Reader` has one more field, `framing_excess: usize`, the bytes that the lines of chunks took beyond what small chunks need. `read_piece` alone changes it, and it is 0 as a body starts.
The part that a `LineError` is of is named by who asked for the line.

```
// transport.hype
impl Transport {
    /// Writes every byte and has them leave this end, each piece in `piece_time`.
    pub async fn write_all(self: &Self, bytes: &[u8], piece_time: Duration) -> Result[(), HttpError] uses Net, Tasks
}
```

```
// h2/session.hype
enum Place { Free, Reserved(failure: Option[HttpError]), Taken(stream: Stream) }
@derive(Copy, Eq)
enum Opening { Preface, Settings, Done }
pub struct Session { …, streams: Vec[Place], opening: Opening, … }      // for `awaits_preface`, `awaits_settings`
impl Session {
    /// Ends this end's message, as a write of it failed or was stopped.
    pub fn give_up_on(self: &mut Self, nth: usize, error: HttpError)
    /// The one way a place becomes free: what nobody read of the stream goes back to the window of the connection.
    fn free(self: &mut Self, nth: usize)
}
// h2/stream.hype
pub enum Start { NotYet(interim_count: usize), Asked(asked: Asked), Answered(head: AnswerHead), Taken(waits: bool) }
```
- A `Stream` has a number that the wire knows: only `Taken` holds one, and `ask` or `take_request` makes it.
- With no stream left, `inbound.left + inbound.owed == WINDOW`: `free` is the only code that writes `Place.Free`.
- A stream that is over on the wire is one with `is_heard` and `rest is .Nothing`. It holds a place, and does not count against the limit that the client was told.

```
// pool.hype
@must_close
pub struct Pool { heap: Heap, config: &ClientConfig, limits: ClientLimits, connector: Connector, kept: Leases[Kept], state: Monitor[PoolState] }
struct PoolState { free_count: usize, trials: Vec[Trial], trial_count: u64 }
struct Trial { origin: Origin, id: u64 }
@must_close
struct Kept { origin: Origin, http: Http }
/// How a request goes on.
enum Turn {
    Use(lease: Lease[Kept], place: usize),
    /// It makes a connection, in the place of `idle` where there is one, which it closes first. Where `trial` is there, others wait for what comes of it.
    Connect(idle: Option[Kept], trial: Option[u64]),
}
@must_close
pub struct Held { lease: Lease[Kept], state: &Monitor[PoolState], place: usize, pub is_worn: bool }
```
`PoolState` is what decides whether a request may go on. `kept` stays beside it, and is searched and changed for a turn only inside a closure of `state`.
- `free_count` + the connections kept + those being made == `limits.connection_count_max`: `Connect` takes one or takes over that of `idle`, and who closes a kept connection, or fails to make one, gives one back.
- None waits for what is already there: whoever frees something ends with `state.lock`, and that asks the closure of each that waits.
- Locks are taken in the order `state`, the list of `kept`, `Mux.session`. No closure of a session asks the pool.

```
// error.hype
impl HttpError { pub fn refusal(self: Self) -> Option[Status] }         // 431, 501, 417
@non_exhaustive export enum Malformed { …, TooMuchFraming }
// limits.hype
export struct ClientLimits { …, export connect_time: Duration = Duration(ns: 30_000_000_000), … }
```

### Data structures: `library/tls`

```
// trust.hype
/// Certificates of authorities whose word counts, chosen by the program.
export struct Authorities { roots: RootCertStore }
impl Authorities {
    export fn new(heap: Heap) -> Authorities
    export fn add_der(self: &mut Self, certificate: &[u8]) -> Result[(), AddError]
    export fn add_pem(self: &mut Self, text: &[u8]) -> Result[(), AddError]
    pub fn verify_client(self: &Self, heap: Heap, chain: &CertificateChain, now: Time) -> Result[(), CertificateError]
    pub fn root_hint_subjects(self: &Self, heap: Heap) -> Vec[DistinguishedName]
}
/// Whom a client trusts to say who a server is.
export struct Trust { judge: Judge }
enum Judge { Own(authorities: Authorities), System(extra_roots: Vec[Vec[u8]]) }
impl Trust {
    export fn of(authorities: Authorities) -> Trust
    export fn system(heap: Heap) -> Result[Trust, TrustError] uses Fs
    export fn add_der(self: &mut Self, certificate: &[u8]) -> Result[(), AddError]
    export fn add_pem(self: &mut Self, text: &[u8]) -> Result[(), AddError]
    export fn verify_server(…) -> Result[(), CertificateError]           // as today
}
// server/config.hype
impl ServerConfig { export fn ask_certificate(self: &mut Self, authorities: Authorities, need: ClientCertificate) }
pub struct ClientAuth { pub authorities: Authorities, pub need: ClientCertificate }
```
- A server cannot be made to take the system's list for its clients: `ask_certificate` takes no `Trust`. The `assert`, `is_system` and two `unreachable()` go.
- `add_pem` adds all of a text or none of it: it reads every certificate before it adds the first.
- `root_hint_subjects` fits the two bytes of its length, or is empty.

```
// server/config.hype
impl ServerConfig {
    pub fn open_session(self: &Self, heap: Heap, ticket: &[u8]) -> Option[ServerSessionValue] uses Clock, Random   // decrypts and reads
    pub fn may_resume(self: &Self, heap: Heap, session: &ServerSessionValue) -> bool uses Clock                     // asks for the certificates
}
// client/hs.hype
comptime COOKIE_SIZE_MAX = 16 * 1024_usize
// error.hype, in PeerMisbehaved: IllegalHelloRetryRequestWithTooLongCookie, WrongSessionIdEcho; without the six that nothing makes
// record_layer.hype
impl RecordLayer { pub fn pre_encrypt_action(self: &Self, records_before: u64) -> PreEncryptAction }
// tls13/key_schedule.hype, tls13/traffic.hype: both give nothing
pub fn request_key_update_and_update_encrypter(self: &mut Self, common: &mut CommonState)
pub fn send_key_update_request(self: &mut Self, common: &mut CommonState)
// common_state.hype
impl CommonState { pub fn misbehaved(self: &mut Self, alert: AlertDescription, error: PeerMisbehaved) -> Error }
// msgs/deframer/buffers.hype: `heap: Heap` is a field more of DeframerVecBuffer
```

### Data structures: `library/crypto`

```
// secret_bytes.hype, if the owner decides for erasing
/// A secret of 48 bytes at most, made zeros at its end. It is not `Copy`.
pub struct SecretBytes { bytes: Array[u8, 48], len: usize }
impl Destroy for SecretBytes
// mlkem.hype
export struct SharedKey { bytes: Array[u8, SHARED_KEY_SIZE] }
impl Destroy for SharedKey
impl Destroy for DecapsulationKey
// ecdh.hype
export struct PrivateKey { curve: Curve, key: SecretBytes, public_key: PublicKey }
export struct SharedSecret { bytes: SecretBytes }
// ecdsa.hype
export struct PrivateKey { public_key: PublicKey, d: SecretBytes }
@derive(Copy) export struct Signature { bytes: KeyBytes }                // `KeyBytes` is `pub`
impl Signature { export fn as_slice(self: &Self) -> &[u8] }
// random_tries.hype
/// More tries in a row fail with a chance of about 2^-128, so the source is broken.
pub comptime TRIES_MAX = 4_usize
/// Panics with the text of `Random.below`: "the source of random numbers gives none that fits".
pub fn no_random() -> Never
```
A destructor wipes the place where a value ended. The places it was moved from are not reached, and the rule in `library/crypto/AGENTS.md` says so.

### Ownership graph

```
Client
└─ owns Pool
   ├─ borrows ClientConfig                 (from the program, for the life of the client)
   ├─ owns Leases[Kept]
   │  └─ owns Kept → Http → Connection | Mux
   └─ owns Monitor[PoolState]              shared by the tasks that ask
      └─ owns Vec[Trial]
Answer | Exchange
└─ owns Body → Held
   ├─ owns Lease[Kept]                     one use of a value that Leases owns
   └─ borrows Monitor[PoolState]           (from Pool)

Connection                                 HTTP/1.1; two tasks: one reads, one writes
├─ owns Transport
├─ channel(1) Reader                       who took it out reads
├─ channel(1) Writer                       who took it out writes
├─ shared Mutex[Standing]
└─ shared Atomic heard_at_ns

Mux                                        HTTP/2; one task for each request, one reads for all
├─ owns Transport
├─ shared Monitor[Session]
│  └─ owns Vec[Place] → Stream
├─ channel(1) Input
└─ channel(1) Outgoing

TlsStream                                  two tasks: one reads, one writes
├─ owns TcpStream
├─ shared Mutex[ConnectionCore[Traffic]]
├─ channel(1) DeframerVecBuffer
└─ channel(1) ByteQueue

ClientConfig ─ owns Trust ─ owns Judge ─ owns Authorities | Vec of certificates
ServerConfig ─ owns Option[ClientAuth] ─ owns Authorities
```

A task may go on on another thread at each wait, so every edge named shared crosses threads.

Shared ownership today, and the verdict:

| what | where | verdict |
|---|---|---|
| `Places`: `Mutex[usize]`, `Atomic[usize]`, `Channel[usize]` | `http/pool.hype` | replaced by `Monitor[PoolState]` |
| `Mutex[Trials]` | `http/pool.hype` | replaced: in `PoolState` |
| `Kept.is_used: Atomic[bool]` | `http/pool.hype` | replaced by the count of leases, which `Leases` gives |
| `Seen`, three atomics | `http/pool.hype` | replaced by locals: one task sees them |
| `Lease[Kept]` | `http/pool.hype` | kept: many requests use one connection of HTTP/2, and the last to end closes it |
| five `Atomic[bool]` | `http/h1/connection.hype` | replaced by `Mutex[Standing]` |
| `heard_at_ns` | `http/h1/connection.hype`, `http/h2/mux.hype` | kept: one number that the pool reads while another task reads the connection |
| `Channel[Reader]`, `Channel[Writer]`, `Channel[Input]`, `Channel[Outgoing]` | the same | kept: a turn that a stopped task gives back; each has one holder at a time |
| `Monitor[Session]` | `http/h2/mux.hype` | kept: all requests of a connection change its windows and its table of headers |
| `Stop` with its atomic and channel | `http/stop.hype` | kept: every connection of a server hears it |
| the channel `refused` in `ask` | `http/client.hype` | kept: it tells the task that writes that the one that reads has ended |
| `Mutex[ConnectionCore]`, `Channel[DeframerVecBuffer]`, `Channel[ByteQueue]` | `tls/stream.hype` | kept: a message that is read may change the key that is written with |
| `Mutex[Servers]`, `Mutex[TicketRotatorState]` | `tls/client/handy.hype`, `tls/ticketer.hype` | kept: one configuration serves all connections |
| objects of the systems | `tls/verification/apple.hype`, `windows.hype` | kept: each has one owner and a destructor |
| none | `library/crypto` | |

### Call graph

```
Pool.connection(&self, &Origin, Choice) -> Result[Held, HttpError]
├─ Pool.close_stale(&self)                                               [I/O: closes]
├─ Monitor.wait(|state| self.turn(state, origin, choice, &mut waited)) -> Result[Turn, WaitError]   [fails: WaitError, `Stopped` before core-std-13]
│  └─ Pool.turn(&self, &mut PoolState, &Origin, Choice, &mut Option[u64]) -> Option[Turn]
│     ├─ Leases.find(&mut fn(&Kept, usize) -> bool) -> Option[Lease[Kept]]     told how many leases there are
│     │  └─ Mux.reserve(&self) -> Option[usize]
│     └─ Leases.take(&mut fn(&Kept) -> bool) -> Option[Kept]                   an idle one, where no place is free
├─ Turn.Use → Way.is_open(self) -> Result[bool, HttpError]               [I/O: net] [fails: a stop, by which nothing is closed]
└─ Turn.Connect → Kept.close, Pool.connect(&self, &Origin)               [I/O: net] [fails: HttpError]
   ├─ Tasks.timeout(connect_time, Connector.connect)
   └─ Transport.connect(…, handshake_time)

Held.end(self)
├─ Lease.end(self) -> Option[Kept]
├─ Kept.close                                                            [I/O: closes]
└─ Monitor.lock(|state| free_count += closed)                            asks each that waits

Connection.answer(&self) -> Result[AnswerHead, HttpError]
└─ loop, until a head is there
   ├─ Reader.hear, each `piece_time` anew while `written == Going`       [I/O: net]
   └─ Reader.answer -> Result[Option[AnswerHead], HttpError]             [fails: HttpError]

Mux.write(&self, place, &[u8]) -> Result[(), HttpError]
├─ Mux.wait(|session| session.room(place))                               [I/O: net] [fails: HttpError]
├─ Session.put(&mut self, place, &[u8]) -> Result[usize, HttpError]
└─ where any of it fails: Session.give_up_on(&mut self, place, HttpError)

ConnectionCore.process_more_input(&mut self, &mut [u8], &mut BufferProgress) -> Result[Option[MessageSpan], Error]
└─ next_record gives nothing → a message begun and `buffer.len() >= MAX_HANDSHAKE_SIZE`
   → handle_deframe_error(HandshakePayloadTooLarge) -> Error             [fails: Error, with the alert `decode_error`]

ExpectServerHello.handle → handle_server_hello                           asks for the echoed session ID
ExpectFinished.handle                                                    after the Finished is right:
├─ ClientSessionMemoryCache.set_kx_hint(name, group)
└─ ClientSessionMemoryCache.remove_tls12_session(name)

tls13 find_session(&self, …) -> Result[Option[Resuming], Error]
├─ ServerConfig.open_session -> Option[ServerSessionValue]
├─ the binder                                                            [fails: Error]
└─ ServerConfig.may_resume -> bool                                       once for a hello at most
```

### Module layout

`library/http/src`: no file is added or removed. `COUNTED_MORE` is in `headers.hype`, and `h2/table.hype` uses it. The graph stays
`client, server → pool, request → way → h1.connection, h2.mux → h1.reader, h1.writer, h2.session → h1.head, h2.fields → headers, message → error`, with no cycle.

`library/tls/src`: with the owner's word, `server_name.hype`, `certified_key.hype`, `client_config.hype`, `server_config.hype` and `certificate_error.hype` hold the types that a program names, and the files that
follow the sources of rustls use them from there. They depend on nothing that depends on `conn`.

`library/crypto/src`: `random_tries.hype`, used by `ecdh` and `ecdsa`; with the owner's word `secret_bytes.hype`, used by `ecdh`, `ecdsa` and `mlkem`.

### Decisions

- **A message of a handshake that does not fit is refused where the records are taken apart**, in `process_more_input`, as that has the alert and the error in one step and serves both
  the stream and a program on `Connection`. rustls gives an error for the same condition, "message buffer full", in
  [`prepare_read`](https://github.com/rustls/rustls/blob/main/rustls/src/msgs/deframer/buffers.rs). Refused: a `Result` from `unfilled`, after which each of two callers has to send the alert.
- **The cookie of a retry has a fixed bound of 16 KiB.** [RFC 8446](https://www.rfc-editor.org/rfc/rfc8446#section-4.2.2) lets it be 65,535 bytes, which no hello can carry beside anything else. With a kept session of 32 KiB
  and 2 KiB for the rest some 14 KiB stay for the protocols a program names. Refused: dropping the session where the two do not fit, a second path that nobody would test. The number is own reasoning.
- **What is of HTTP/1.1's framing is taken out of the headers as they are read.** hyper leaves it in; Go takes `Host` and `Transfer-Encoding` out as it reads and passes over `Content-Length` as it
  [writes](https://github.com/golang/go/blob/go1.23.0/src/net/http/request.go). Refused: passing it over as it is written, by which a program reads a length in its headers that has no effect when they are sent on, and each version needs the list.
  Headers that `connection` names are not taken out: that is the duty of an intermediary ([RFC 9110, 7.6.1](https://www.rfc-editor.org/rfc/rfc9110#section-7.6.1)), and Go does it in `ReverseProxy` alone.
- **The five pseudo-headers are a closed set matched by bytes**, as [RFC 9113, 8.3](https://www.rfc-editor.org/rfc/rfc9113#section-8.3) has an endpoint refuse any other, and as the `Pseudo` of [h2](https://github.com/hyperium/h2/blob/master/src/frame/headers.rs). Refused: a check that the name behind the `:` is a token, which stores what nobody
  asks for.
- **The lines of chunks are bounded by Go's rule**: the length of each is added, 16 bytes and twice the size of its chunk are taken off, never below 0, and more than 16 KiB is refused, as Go's
  [`chunkedReader`](https://github.com/golang/go/blob/go1.23.0/src/net/http/internal/chunked.go) has it since CVE-2023-39326. Many small honest chunks pass. Refused: a field of `MessageLimits`, which nobody could choose a number for.
- **What a request needs of the pool is a closure of a `Monitor`**, as `library/AGENTS.md` has it for a value that many wait at. Refused: a hint handed on by who has no use for it, by which one can be lost between a look and the wait;
  a counter of changes, by which each that waits wakes at each change and loses its place in line. Cost: a change asks each that waits, and each looks at 100 connections at most.
- **A write that failed or was stopped ends its stream**, as it ends the message in HTTP/1.1. A client says `CANCEL`, a server `INTERNAL_ERROR`. Refused: letting the program write on, as nobody knows how much of the piece went out.
- **A `WINDOW_UPDATE` for a stream that has ended is passed over and not counted**, as [RFC 9113, 5.1](https://www.rfc-editor.org/rfc/rfc9113#section-5.1) asks. One of zero, or one that makes a window too large, counts as before, which is what
  [CVE-2025-8671](https://www.cve.org/CVERecord?id=CVE-2025-8671) takes.
- **A connection on which nothing was heard for the time of a piece takes no more requests.** Go asks such a one by a `PING` where [`ReadIdleTimeout`](https://pkg.go.dev/golang.org/x/net/http2#Transport) is set. Refused for now: a `PING`, which needs a task for each quiet connection. Own reasoning.
- **What a client learns of a server is kept after its Finished**, as rustls does in [`client/tls13.rs`](https://github.com/rustls/rustls/blob/main/rustls/src/client/tls13.rs).
- **The echo of the session ID is compared**, which rustls does not and [RFC 8446, 4.1.3](https://www.rfc-editor.org/rfc/rfc8446#section-4.1.3) demands. The README lists it beside RFC 5746.
- **A new key for writing asks nothing of what is read.** rustls has the check there too, where a `debug_assert!` follows it; the README names the difference.
- **Times of certificates are compared in whole seconds**, as `UnixTime` of rustls holds nothing smaller. A certificate is valid through the last second that it names.
- **A module of `tls` keeps the file, the functions and the order of its source.** Of rustls' two verifiers no common half is made, and `Modulus` of `crypto` stays one type for odd and even numbers.
- **`ecdsa.PublicKey.from_bytes` takes the uncompressed form alone**, as `ecdh` does, and the two square roots go. [RFC 5480](https://www.rfc-editor.org/rfc/rfc5480#section-2.2) has the compressed form as one that a reader may support. Refused: both forms, by which a certificate is taken that Go and *ring* refuse, or the certificate path needs a check of its own. Cost: a program that is given a compressed key cannot read it, until one needs to.
- **The headers a program receives hold none that says how the message is sent**: `host`, `content-length`, `transfer-encoding`, `connection` and the rest that `add` refuses are taken out as a message is read. The host is `Request.host`, and the length the field `length` of a `Request`, an `AnswerHead` and an `Answer`. As Go, which takes [`Host` and `Transfer-Encoding`](https://pkg.go.dev/net/http#Request) out. Refused: they stay and are passed over as a message is written, by which one `Headers` says one thing to the program and another on the wire, as Go has it of `Content-Length`; they stay and to send them is an error, by which each proxy needs its own list. Cost: a program reads `length`.
- **A lack of memory in the system does not stop a server**, and is a case of its own, `NetError.OutOfMemory`: `serve` waits 10 ms and asks again, as with `TooManyOpen`. nginx [goes on serving](https://github.com/nginx/nginx/blob/master/src/event/ngx_event_accept.c) after each error of `accept`; Go's [`Temporary`](https://github.com/golang/go/blob/master/src/syscall/syscall_unix.go) leaves this one out, so its server ends. Refused: told as `TooManyOpen`, by which a program cannot tell the two apart; the server ended, as today. Cost: who waits out the one names the other beside it.
- **A read that fails tries once to say why and does not wait**: `Channel.try_receive` takes the turn of the writer where it is free, and `TcpStream.try_write` writes what there is room for now, 0 where there is none. Refused: a time for it, by which `TlsStream.read` says `uses Tasks` in its public signature and an error comes later; the turn alone not waited for, by which a peer that reads nothing still holds the read. Cost: one operation more of `Net` on three systems, and a slow peer may not be told the reason. My own reasoning.
- **A request of HTTP/2 that is answered to its end frees its place while its handler still runs**, as the client counts by [RFC 9113](https://www.rfc-editor.org/rfc/rfc9113#section-5.1.2). One that was reset counts until its handler has ended, which is what stops Rapid Reset, and a connection has 200 handlers at most. Refused: 100 handlers and a queue of 400, as [Go](https://github.com/golang/net/blob/master/http2/server.go) has, more code and memory for what waits; a place kept until the handler has ended, by which a client that keeps to the limit is refused. Cost: up to 100 handlers more for each connection.
- **Headers of HTTP/2 that are too long while compressed have their 431 up to twice `headers_max`**, 64 KiB, and end the connection beyond it. Refused: the connection ended at 32 KiB, as today, by which one request ends the others and nobody is told why; a decoder that stops amid a field, as Go's does, in code that reads what anyone sends. Cost: 32 KiB more for a connection in the worst case. The factor is my own reasoning.
- **Connecting has a bound of its own, `ClientLimits.connect_time`, 30 s**, as Go's [`DefaultTransport`](https://pkg.go.dev/net/http#DefaultTransport). The wait for a free connection is the program's to bound, by `Tasks.timeout`, and the README says so. Refused: one limit for both, by which a program with more requests than connections has errors where it only had to wait; the system's bound, two minutes on Linux. Cost: a server that takes longer is an error until the limit is raised.
- **An enum that a protocol extends is `@non_exhaustive`**: `Part`, `Malformed`, `UrlError`, `HeaderError`, `Method`, `Over`, `HandshakeKind`, `HashName` and both `Curve`; each that stays closed says so. The rule is that of `std`. Refused: each as its author thinks.
- **Room is kept for HTTP and TLS over Unix sockets**: `peer()` gives an `Option[Address]`, and `serve` takes an enum `Listener`, `@non_exhaustive`, with one variant for now. Go's `http.Serve` takes any [`net.Listener`](https://pkg.go.dev/net/http#Serve). Refused: all of it now, which nobody asked for; a signature that rules it out.
- **A type of `tls` that a program names has a module at the top**: `ServerName` and `DnsName`, `CertifiedKey` and `KeyError`, `ClientConfig`, `ServerConfig` and `ClientCertificate`, `CertificateError`. As Go's `tls.Config` and rustls's own [root](https://docs.rs/rustls/latest/rustls/). The README names the difference. Refused: the paths of the source shown to a user; the whole tree anew, by which it no longer reads beside its source. Cost: five files that the source has not.
- **`Trust` is two types**: `Authorities` for what a program lists, and `Trust` for whom a client believes, the system's list among them. So a server cannot be given the system's list for its clients, which is refused as the program runs today. As rustls, with a `RootCertStore` and two verifiers. Refused: one type and the check as the server starts. Cost: each caller of `Trust.new` and `ask_certificate` changes.
- **A ChaCha20 on eight blocks at a time comes after the first release, if it is asked for.** It serves clients with no instructions for AES: with `quarter_round` inlined 16 KiB take 76 µs on a high-end laptop CPU, where AES-128-GCM takes 5.5. Refused for now: some 150 lines that are no translation, and their vectors.
- **A type of `hype.crypto` that holds a secret for longer than a call wipes it at its end**, as `SharedSecret` does and as `tls` does for its keys, blocks and secrets: first the private keys of ECDH and ML-KEM, then those of ciphers and of HMAC. rustls erases what it holds itself too; Go does not. Refused: `SharedSecret` as the one exception. Cost: these types are not `Copy`, and what a move leaves behind stays, which the rule says.

## 3. Questions for the owner

None is open: each answer is among the decisions of section 2.

## 4. Batches

Batches 1 and 2 come first, in any order; 3 and 4 need the helper of the tests that 2 brings, and stand in no order to each other. No batch needs a change of a compiler.

#### net-libs-1. What HTTP reads never ends the process
Files: `library/http/src/h2/fields.hype`, `h2/table.hype`, `headers.hype`, `url.hype`, `body.hype`, `h1/writer.hype`, `h2/session.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `library/http/src/h2/fields.hype:62`: a name that starts with `:` is stored unchecked, and one that is no UTF-8 meets the `unreachable()` at `headers.hype:200`. Two names that differ in case pass for two pseudo-headers. Target: `Pseudo.of` and
      the five fields in place of `first: Headers`; `first_of` goes, and `whole` no longer takes a list of names.
      Test: rows in "a request that has too little, too much or what is of 1.1 is none", and the same names for an answer and for trailers: `:` with a byte 0xff behind it, `:PATH`, `:path` and then `:PATH`, `:other`. Each is `Malformed(BadFirstLine)`.
- [ ] `library/http/src/h2/fields.hype:81`: pieces of `cookie` count neither with 32 bytes nor as headers, and an empty one leaves no trace, so a pseudo-header may follow it. Target: `has_header`, `cookie: Option[Vec[u8]]`, and `count` and `size` added to for each piece.
      Test: behind four pseudo-headers 96 pieces of one byte are one header of 286 bytes, and 97 are `TooLong(Headers)`; an empty `cookie` before `:path` is `Malformed(BadFirstLine)`.
- [ ] `library/http/src/h2/session_test.hype:676`: the made input rarely is a block of headers, so no made name reaches `Fields`. Target: a second test that makes names and values, puts them into a `Fields` and asks for the request, the answer and the trailers.
      Test: `@cases(300)`; each gives a value or an `HttpError`, and a request that is given has a `:path` that starts with `/` or is `*`.
- [ ] `library/http/src/url.hype:102`: `join` takes the target of the base apart as a reference, so in one that starts with `//` the first folder is read as a machine, and with nothing behind it `url.hype:116` panics. Target: the target is split at its first `?` and at nothing else.
      Test: in "a reference is followed as RFC 3986 has it" a second base `http://a//b/c?q`: `d` gives `http://a//b/d`, the empty reference `http://a//b/c?q`; and of the base `http://a//x`, `y` gives `http://a//y`.
- [ ] `library/http/src/body.hype:58`: `length_max + 1` overflows for the largest `usize`. Target: `min(max(length * 2, FIRST_ROOM) - 1, length_max) + 1`.
      Test: beside "a body longer than was asked for is an error": `read_all` of 5 bytes with the largest `usize` gives them.
- [ ] `library/http/src/h1/writer.hype:178` and `h2/session.hype:1033`: a handler that says `Length.Unknown`, answers 204 or 304 and gives trailers panics, and the server ends. Target: for a status that `is_bare` the message is silent of unknown length, and its trailers are passed over, as for `Head`.
      Test: rows `NO_CONTENT` and `NOT_MODIFIED` with `Length.Unknown` and `finish_with` in "a body whose length is known ends with its last byte" and in "a request is answered, and the connection is there for the next": the head goes out alone, and the next request is answered.

#### net-libs-2. A handshake has a bound for each of its parts
Files: `library/tls/src/conn.hype`, `stream.hype`, `client/hs.hype`, `client/handy.hype`, `error.hype`, `trust.hype`, `library/tls/README.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `library/tls/src/conn.hype:209`: a message of a handshake whose records take more room than the message fills the buffer before it is whole. `process` gives `Ok`, `room` gives `None`, and `stream.hype:187` and `:311` are `unreachable()`. By reading. Target: where `next_record` gives nothing, a message was begun and
      `buffer.len() >= MAX_HANDSHAKE_SIZE`, fail by `handle_deframe_error` with `HandshakePayloadTooLarge`. The comment at `stream.hype:186` then says why the room is there.
      Test: in `conn.hype`, a `Connection` of a server that is given a message stating 65,280 bytes in records of one byte gives that error, `sendable` holds the alert `decode_error`, and after each `Ok` before it `room()` is `Some`; a second row states 65,535 bytes in records of the full length.
- [ ] `library/tls/src/client/hs.hype:545`: only an empty cookie of a retry is refused, and a long one is echoed into a hello that does not fit, which ends in the `assert` of `msgs/codec.hype:325`. By reading. Target: `COOKIE_SIZE_MAX`, the variant
      `IllegalHelloRetryRequestWithTooLongCookie` with `illegal_parameter`; `SESSION_SIZE_MAX` becomes `pub`, and a `comptime` assert says that both and 2 KiB are below 65,535. A line in the README.
      Test: a retry with a cookie of 16,384 bytes and a kept session of `SESSION_SIZE_MAX` is answered by a hello that has the cookie; one with 16,385 is refused.
- [ ] `library/tls/src/trust.hype:134`: a server whose authorities have more than 65,535 bytes of names meets the same `assert` at its first client. By reading. Target: `root_hint_subjects` gives none where they do not fit, which both versions allow.
      Test: in `trust.hype`, the names of authorities whose encoded length is 65,535 are given, and with one more there are none.
- [ ] `library/tls/src/conn.hype:606`: no test changes a byte between two ends. Target: a helper of the tests, `joined(client, server, change: &mut fn(&mut Vec[u8]))`, which carries what one sends to the other until neither has more; batches 3 and 4 use it.
      Test: with no change, both ends are done with the handshake and a byte goes each way.

#### net-libs-3. A client of TLS keeps what a server has proved
Files: `library/tls/src/client/tls13.hype`, `client/handy.hype`, `error.hype`, `conn.hype`, `library/tls/README.md`
Needs: net-libs-2      Waits for the owner: nothing
- [ ] `library/tls/src/client/tls13.hype:139`: the group for the next connection is kept as the ServerHello comes, which nobody has signed yet, so who is between the two can have the next hello offer no post-quantum group. By reading. Target: `set_kx_hint` with `common.kx_group` in `ExpectFinished.handle`, behind the check of the Finished.
      Test: by `joined`, the record behind the ServerHello broken: `kx_hint(name)` is `None`; unbroken: it is the group.
- [ ] `library/tls/src/client/tls13.hype:496`: the session of 1.2 of a server stays when 1.3 was agreed on, so a later hello can offer it. By reading. Target: `remove_tls12_session` right behind `set_kx_hint`.
      Test: the same test puts a session of 1.2 in first and finds none after the handshake.
- [ ] `library/tls/src/client/tls13.hype:81`: the session ID that a ServerHello echoes is not compared, a MUST of RFC 8446, 4.1.3. By reading. Target: in `handle_server_hello`, before `input` is taken apart, `PeerMisbehaved.WrongSessionIdEcho` with `illegal_parameter`. A line in the README.
      Test: by `joined`, one byte of the echo changed: the client fails with that error and sends the alert.
- [ ] `library/tls/src/provider/kx.hype:206`: the shared key of ML-KEM is copied and the copy wiped. By reading. Target: `mut encapsulated`, `joined(&encapsulated.shared_key, &agreed)`, and `wipe` of that field.
      Test: none can see it; the exchange with every group in `kx.hype` holds that the key is the same.

#### net-libs-4. What TLS writes does not depend on what it reads
Files: `library/tls/src/tls13/key_schedule.hype`, `tls13/traffic.hype`, `conn.hype`, `common_state.hype`, `record_layer.hype`, `stream.hype`, `library/tls/README.md`
Needs: net-libs-2      Waits for the owner: nothing
- [ ] `library/tls/src/tls13/key_schedule.hype:304`: a new key for writing is refused while half a message of a handshake was read, with a fatal alert that the state of the connection does not note; the next failure then meets the `assert` of `send_fatal_alert`. By reading. Target: the check goes, and
      `request_key_update_and_update_encrypter` and `send_key_update_request` give nothing. `refresh_traffic_keys` keeps its `Result` for a handshake that is not over. A line in the README.
      Test: in `conn.hype`, with `write_seq_max` lowered to 1 and half of a ticket received, two writes succeed, a `key_update` stands between them, and the other half is then read.
- [ ] `library/tls/src/common_state.hype:176`: by 1.2 the end of the key is found inside the loop, so some records of a payload are sealed and the write tells an error, where `write_some` promises that none is written. By reading. Target: `pre_encrypt_action(records_before)`, asked for the last record first; by 1.2 the connection says
      `close_notify` and fails before it seals any. `write_in_turn` and `write_some_in_turn` (`stream.hype:212`, `:236`) send `queue` where `seal` failed, and then give the error.
      Test: in `common_state.hype`, by 1.2 with room for one record and a payload of two: `EncryptError`, and `sendable_tls` has one record, the alert. With room for two, both go out.

#### net-libs-5. A read of TLS that fails does not wait for the writer
Files: `library/tls/src/stream.hype`, `stream_test.hype`
Needs: net-libs-4, core-std-26      Waits for the owner: nothing
- [ ] `library/tls/src/stream.hype:177`: the error of a read is given only after the alert has gone out, and that waits for the turn of a writer and for room in the socket. By reading. Target: `writing.try_receive()`, and where that gives the queue one `tcp.try_write` of it; the queue goes back with what the socket did not take. Where the turn is taken, the writer sends the alert behind its own.
      Test: in `stream_test.hype` over a `World`: the other end reads nothing, one task writes until it waits, a record that does not open comes; `read` gives its error with the clock at 0.

#### net-libs-6. The headers of a message say nothing of its framing
Files: `library/http/src/headers.hype`, `answer_head.hype`, `message.hype`, `request.hype`, `client.hype`, `h1/reader.hype`, `h1/head.hype`, `h2/fields.hype`, `h2/session.hype`, `library/http/README.md`, `library/http/AGENTS.md`, `tests/http/{client,server}`
Needs: net-libs-1      Waits for the owner: nothing
- [ ] `library/http/src/h1/head.hype:171`: `host`, `content-length`, `transfer-encoding` and `connection` go into the `Headers` that a program is given, by `push`, though `add` refuses them. Sent on, they stand beside those that `h1/writer.hype:69`, `:122` and `h2/session.hype:872`, `:966` write, so one message states two framings.
      Target: `strip_framing` in `Reader.request`, `Reader.read_answer`, in the trailers of both versions and in `Fields`; `length` in `Asked`, `Request`, `AnswerHead` and `Answer`.
      Test: a handler answers with the headers of its own request added to its answer, and a client sends those of an answer with its next request; over HTTP/1.1 and over HTTP/2, for a body with a length and one in chunks. Each message has one `host`, and one of `content-length` and `transfer-encoding`; `length` is `Some(5)` and `None`.

#### net-libs-7. HTTP/1.1 reads by one clock and one bound
Files: `library/http/src/h1/connection.hype`, `h1/reader.hype`, `h1/head.hype`, `input.hype`, `error.hype`, `server.hype`, `limits.hype`, `library/http/README.md`
Needs: net-libs-1      Waits for the owner: nothing
- [ ] `library/http/src/h1/connection.hype:101`: once an answer that says "still to come" has started, the whole wait for the last one has 60 s, so an upload that takes longer fails. Target: `Reader.answer` gives one head or `None`, `Next.Answer` holds `interim_count`, and `Connection.answer` hears anew for each.
      Test: in `client_test.hype` beside "a server that says nothing is waited for as long as was said": a `100` at 0 s, a body written over 70 s, then 200 is given; with nothing behind the body, `TimedOut` 60 s after its end.
- [ ] `library/http/src/h1/reader.hype:208`: each chunk may bring a line of 8 KiB beside one byte of body, and only the body is counted, also where the rest of a body is read over. Target: `framing_excess` by the rule of section 2, more than 16 KiB is `Malformed.TooMuchFraming`; `Connection.read_rest` counts against `unread_max` what came off the connection.
      Test: beside "a chunk has a size, and what else its line says is passed over": 20,000 chunks of one byte with plain lines are read whole; chunks of one byte with lines of 1,018 bytes are refused at the 17th, as each adds 1,000 and 16,384 are borne.
- [ ] `library/http/src/h1/head.hype:125`: a request of 1.0 with a whole address and no `host` has its host unchecked. Target: the one value is taken first, from the address or the header, and then held to `is_host`; an empty one in an address is `BadHost`.
      Test: rows in "a request says once whom it is for": an address with a host that `is_host` refuses, and one with an empty host, are `BadHost`, `GET http://a/ HTTP/1.0` gives `a`.
- [ ] `library/http/src/h1/reader.hype:158`: a connection whose answer goes on to its end counts as one of which more may come, and is kept. By reading. Target: `is_last` also where the body is `Next.ToEnd`.
      Test: a row in "a connection of which more could come is not used again": such an answer, then a second request over a second connection, and none is open between them.
- [ ] `library/http/src/h1/connection.hype:108`: an empty line behind a body counts as the start of a request, so a client that is only idle is told 408 after 30 s. Target: `Reader.hear_request` takes one `\r\n` and waits on; the case of the empty line in `Reader.request` goes.
      Test: in `server_test.hype` beside "a slow client is waited for as long as was said": a `\r\n` behind a body and then nothing: the connection ends after 75 s with no answer.
- [ ] `library/http/src/input.hype:81`: a line of a chunk that is too long is told as `TooLong(FirstLine)`. Target: `LineError`, and who asked for the line names the part: `FirstLine`, `Headers`, or `Malformed.BadChunk`.
      Test: rows in "a request longer than it may be is refused" and "a body that is wrong is none, and nothing is read behind it": 414, 431, and `BadChunk` to the handler.

#### net-libs-8. What HTTP/1.1 writes leaves this end
Files: `library/http/src/transport.hype`, `h1/writer.hype`, `h2/mux.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `library/http/src/h1/writer.hype:269`: over TLS the last records of a write may stay sealed in this end when the socket was full, and go out with the next write or never. Target: `Transport.write_all` with the loop and the `flush`, each in `piece_time`; `h1.writer` and `Mux.write_out` call it, and the function here goes.
      Test: in `tls_test.hype` beside "what a write that was stopped has left goes out by a flush": a client reads nothing until the handler has ended, and then has all 65,530 bytes in no more time.

#### net-libs-9. HTTP/2 counts and gives back in one place
Files: `library/http/src/h2/session.hype`, `h2/stream.hype`, `h2/session_test.hype`
Needs: net-libs-1      Waits for the owner: nothing
- [ ] `library/http/src/h2/session.hype:1101`: what came of a body that nobody read is given back to the window of the connection by `close`, and not where the other end resets a request before a handler had it. After 512 KiB of such bytes no body comes any more. Target: `free(nth)` gives back what is unread, and all that empties a place calls it.
      Test: a `@cases(300)` test of a server over sequences of requests, bodies, resets, reads and ends: once no stream is left, `inbound.left + inbound.owed` is `WINDOW`.
- [ ] `library/http/src/h2/session.hype:721`: a `WINDOW_UPDATE` for a stream that has ended counts as a frame that says nothing, and the 101st ends the connection of an ordinary client. Target: it is passed over; one of zero, or one that makes a window too large, counts on.
      Test: 200 of them behind an answered request, and the next request is answered; the rows on zero and on too large a window in "what costs one end little and the other much has a bound" stay as they are.
- [ ] `library/http/src/h2/session.hype:504`: a block of headers for a stream that this end has reset, or that comes after its goodbye, is decoded and counted nowhere, and sets `empty_count` back. Target: both go to `count_wasted`, and `empty_count` falls only for a block that a stream takes.
      Test: a row in "what costs one end little and the other much has a bound": the 401st such block ends the connection.
- [ ] `library/http/src/h2/session.hype:922`: `is_awaited` puts out the word that a client waits for and does not set `is_left`, so it stays if the task is stopped before it writes. Target: it is named `tell_to_go_on` and sets `is_left`.
      Test: in "a client that waits to be told that its body is read is told so once", `is_left` is true after the call and false after `take_out`.

#### net-libs-10. A write of HTTP/2 that fails ends its message
Files: `library/http/src/h2/session.hype`, `h2/mux.hype`, `h2/mux_test.hype`, `h2/session_test.hype`
Needs: net-libs-9      Waits for the owner: nothing
- [ ] `library/http/src/h2/mux.hype:261`: a write that waited `piece_time` for room gives its error and tells the session nothing, so `answer` goes on waiting without end. After one that was stopped, `finish` says that a body of unknown length is whole. Target: `Session.give_up_on`, called where any step of `write` fails and by a guard where the task is stopped;
      `finish` and `answer` then give the failure.
      Test: rows in "a server that says nothing is waited for as long as was said" of a `Post` of 100,000 bytes with the first window, and of one byte with a window of 0: `TimedOut` after 60 s. In `session_test.hype`: a body of unknown length, part of it put, `give_up_on`: `finish` is `Err`, and `RESET 1` goes out and no end of the stream.
- [ ] `library/http/src/pool.hype:147`: a connection of which nothing is heard is handed out again after a `TimedOut`, so each request behind it waits as long. Target: `Mux.wait` that ends by its time and finds `heard_at_ns` as it was calls `session.end_soon()`.
      Test: a connection that says nothing after its first answer: the second request gives `TimedOut`, and the third goes over a second connection.

#### net-libs-11. What a server of HTTP/2 grants is what it takes
Files: `library/http/src/h2/session.hype`, `h2/session_test.hype`, `library/http/AGENTS.md`
Needs: net-libs-9, and core-std-26 for the last item      Waits for the owner: nothing
- [ ] `library/http/src/h2/session.hype:509`: a stream that is over on the wire holds a place until its handler has ended, so a client that keeps to the limit is refused. Target: the count for `STREAM_COUNT_MAX` leaves out streams that are over and were not reset; places have a bound of 200. The sentence in the notes changes.
      Test: in "a request keeps its place until its handler has ended, whoever took it back": 100 answered and not closed, 100 more are taken, the 201st is refused; 100 that were reset and one more is refused, as today.
- [ ] `library/http/src/h2/session.hype:470`: headers that are a little too long as sent end the connection, where the notes promise 431. Target: the bound for the compressed block is twice that for the headers.
      Test: a row of 33 KiB of literal headers has `:status=431`; one of 65 KiB has `GOAWAY` with 11.
- [ ] `library/http/src/server.hype:61`: a lack of memory for a socket ends a server, and a lack of descriptors does not. Target: `Err(.TooManyOpen | .OutOfMemory)` waits, and the sentence on a listener in the notes names both.
      Test: that of core-std-26 on the table of errors of each system.

#### net-libs-12. A request takes its turn at the pool under one lock
Files: `library/http/src/pool.hype`, `way.hype`, `h1/connection.hype`, `h2/mux.hype`, `limits.hype`, `library/http/README.md`, `library/http/AGENTS.md`
Needs: net-libs-10, core-std-26      Waits for the owner: nothing
- [ ] `library/http/src/pool.hype:194`: a hint that a connection has room can be taken by a request for another server before the one it is for waits, which then waits though there is room. By reading: it takes several threads and a connection of HTTP/2 with all its streams in use. Target: `Monitor[PoolState]` and `Pool.turn`; `Places`, `Trials`, `Seen`, `Kept.is_used`, `has_more_room` and each `tell` go.
      Test: in `mux_test.hype` over a `World`, `@cases(300)`: places all taken, one request waits for a server Y, one for X whose connection is full; a stream of X ends, and the request for X is answered before any other ends. The tests "a request waits for its turn where each connection is used" and "requests share a connection, and wait where there are no more" hold the rest.
- [ ] `library/http/src/h1/connection.hype:320`: a look at a kept connection in a task that was stopped fails, is taken for a connection that has ended, and closes every one that is kept for the server. Target: `is_quiet`, `Mux.is_open` and `Way.is_open` give a `Result`; at a stop the pool gives the lease back and fails.
      Test: in `client_test.hype`: two kept connections, a `send` in a task that is stopped, then two requests at once: no connection is opened.
- [ ] `library/http/src/pool.hype:272`: connecting has no bound but the system's, and holds a place and, for https, all who ask the same server. By reading: it takes an address that drops packets. Target: `ClientLimits.connect_time` around `Connector.connect`; the README says that the wait for a place is the program's to bound.
      Test: over a `World` whose network never answers a connect: `TimedOut` after 30 s, and the place is free again.

#### net-libs-13. `crypto` ends with an error where the other end chose the input
Files: `library/crypto/src/ecdh.hype`, `ecdsa.hype`, `random_tries.hype`, `aes/gcm.hype`, `chacha20poly1305.hype`, `aead.hype`, `hmac.hype`, `library/crypto/README.md`
Needs: nothing      Waits for the owner: nothing
- [ ] `library/crypto/src/ecdh.hype:66` and `ecdsa.hype:219`, `:246`: a source of random bytes that gives the same bytes on and on makes the search for a key go on without end. Target: `TRIES_MAX` tries and then `no_random()`.
      Test: `random_tries.hype` has the count as a function of the tries, held by a source that is wrong three times and then right, which gives a key at the fourth. That the fifth is not asked for ends in a panic, which no unit test holds.
- [ ] `library/crypto/src/aes/gcm.hype:212` and `chacha20poly1305.hype:51`: `open` asserts on the length of a text that the sender chose, from 64 GiB on. Target: `text` is wiped and `OpenError` is given; `seal` keeps its `assert`, and the trait's comment says so. A line in the README, as Go panics for ChaCha20.
      Test: the length is judged by `fn is_too_long(len: usize) -> bool` in each file, held at `TEXT_MAX` and at one more; a buffer of that size is not made.
- [ ] `library/crypto/src/hmac.hype:24`: a hash that something was written to gives another code, and nothing says so. Target: `reset()` first.
      Test: in `hmac.hype`, a `Digest` that was given `abc` and a new one give the same code.
- [ ] `library/crypto/src/ecdsa.hype:127`: `sign_deterministic` takes a digest of another length than its hash has. Target: `assert(digest.len() == hash.size())`, as `rsa` does.
      Test: none for the panic; all callers pass the right length.

#### net-libs-14. Certificates are judged as the source judges them
Files: `library/tls/src/webpki/verify_cert.hype`, `webpki/test_pki.hype`, `trust.hype`, `server/config.hype`, `server/tls13.hype`, `server/tls12.hype`, `library/crypto/src/ecdsa.hype`, `nistec/p256.hype`, `nistec/p384.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `library/tls/src/webpki/verify_cert.hype:244`: a certificate is refused within the last second that it is valid, on Linux alone. By reading. Target: `check_validity` compares `unix_s()`.
      Test: beside it: `not_after` with 0 and with 999,999,999 ns is taken, a second later is `CertExpired`; `not_before` less 1 ns is `CertNotValidYet`.
- [ ] `library/crypto/src/ecdsa.hype:200`: `PublicKey.from_bytes` takes compressed points, so `webpki/algs.hype:143` takes certificates that the source refuses. By reading for `tls`. Target: a first byte other than 4 is `None`; the compressed branches at `nistec/p256.hype:215` and `p384.hype:148` and both square roots go, with a line under "Left out".
      Test: that at `ecdsa.hype:479` turned round: both short forms are `None`.
- [ ] `library/tls/src/trust.hype:195`: no test names the usage of a client, so a wrong constant would let in who holds a certificate of a server. Target: `IS_CLIENT` in `test_pki.hype`.
      Test: a table of the usages none, server and client: `verify_server` gives `Ok`, `Ok`, `InvalidPurpose`, and `verify_client` gives `Ok`, `InvalidPurpose`, `Ok`.
- [ ] `library/tls/src/server/config.hype:89`: the certificates in a ticket are verified before the binder shows that the client has its key, and for each ticket of a hello. By reading. Target: `open_session` and `may_resume`, asked behind the binder; where that says no, `find_session` gives `None` and looks at no other ticket.
      Test: "a session of a client with no certificate is over once one is required" with a second client whose certificate has ended since: a whole handshake, which fails by the certificate.

#### net-libs-15. Two types for whom a server and a client believe
Files: `library/tls/src/trust.hype`, `server/config.hype`, `server/tls12.hype`, `server/tls13.hype`, `conn.hype`, `stream_test.hype`, `library/tls/README.md`, `library/http/src/{client_test,tls_test,tls_world}.hype`, `tests/tls/{harness,bogo,connect}`, `tests/http/{client,server}`
Needs: net-libs-2, net-libs-14      Waits for the owner: nothing
- [ ] `library/tls/src/server/config.hype:66`: that a server does not ask for clients by the system's list is an `assert` and two `unreachable()` over a flag that `Judge` could contradict. Target: `Authorities`, `Trust.of` and `ask_certificate(authorities, need)`.
      Test: "a server is trusted by the word of who is added" by `Trust.of`, and the tests of `ask_certificate` by `Authorities`.
- [ ] `library/tls/src/trust.hype:87`: `add` and `add_pem` take a heap that the value holds, give two types of error for one failure, and `add_pem` leaves the first half of a text that is wrong further on. Target: `add_der` and `add_pem`, both with `AddError`, and nothing added at an error.
      Test: in "a file of certificates is trusted": a text of one right and one wrong certificate is an error, and the count stays 2.

#### net-libs-16. The state of a connection is one value
Files: `library/http/src/h1/connection.hype`, `h1/writer.hype`, `h2/session.hype`, `h2/stream.hype`, `h2/mux.hype`, `error.hype`, `server.hype`, `client.hype`, `message.hype`
Needs: net-libs-7, net-libs-10, net-libs-12      Waits for the owner: nothing
- [ ] `library/http/src/h1/connection.hype:42`: five atomics hold one state, set one after the other and read three at a time. Target: `Mutex[Standing]` with `Written`; `Writer.is_at_end`, which nobody calls, goes.
      Test: those of the module, unchanged.
- [ ] `library/http/src/h2/session.hype:295`: a place that is reserved is a `Stream` with the number 0 and a made-up method, which seven places have to know. Target: `Place`, `Opening` and `Start.NotYet(interim_count)`.
      Test: "a client asks by one stream after another", with a `GOAWAY` between the reserving and the asking: `ask` gives `Refused`.
- [ ] `library/http/src/h2/session.hype:1143` and `server.hype:185`: which failure has which status is said twice. Target: `HttpError.refusal`, with the rows for 431, 501 and 417; `server.hype` keeps those that only HTTP/1.1 has.
      Test: a table beside it: `TooLong(Headers)` 431, `UnknownMethod` 501, `UnknownExpectation` 417, `BadChunk` none.
- [ ] `library/http/src/h2/mux.hype:40` and `h1/connection.hype:37`: `Mux.part` leaves with the turn to read, and in HTTP/1.1 `ask`, `trailers` and `is_quiet` write the taking and giving back out again. Target: `part` puts `input` back; the three go through one helper as `read_by` is.
- [ ] `library/http/src/client.hype:124` and `:158`: the same `RequestHead` is built twice. Target: `RequestHead.new(method, url, host, headers, length)`.

#### net-libs-17. Tests of HTTP and of TLS 1.2 on what is there
Files: `library/http/src/{client_test,server_test,script}.hype`, `library/tls/src/stream_test.hype`, `conn.hype`
Needs: net-libs-4, net-libs-12      Waits for the owner: nothing
- [ ] `library/http/src/client_test.hype:810`: the world, the listener, `serve` and the word to stop are written out four times, and the broken pieces of a body are two lists. Target: `served(heap, limits, weather, handler, client)` for all, and one list in `script.hype` for both ends.
      Test: the tests named in batches 6, 7 and 12 stand on it.
- [ ] `library/tls/src/stream_test.hype:50`: every test agrees on 1.3. Target: `joined` with a server that is held to 1.2.
      Test: a whole handshake of 1.2 with a byte each way; one whose random bytes end in the mark of a downgrade is refused by a client that offered 1.3; an end without `close_notify` is `CutOff`.

#### net-libs-18. What a check of constant time allows is as small as it says
Files: `library/crypto/src/bigmod.hype`, `ecdsa.hype`, `rsa.hype`, `mlkem.hype`, `tests/crypto/timing/public.supp`, `tests/crypto/timing/src/main.hype`, `tests/crypto/harness/src/operations.hype`
Needs: nothing      Waits for the owner: nothing
- [ ] `tests/crypto/timing/public.supp:115`: four entries allow every branch of `Nat.mul`, `Nat.exp`, `ecdsa.sign` and `rsa.PrivateKey.decrypt`, for one public decision in each. Target: `Modulus.assert_odd`, `ecdsa.is_zero_number` and `rsa.signature_if_right` hold those decisions, and the entries name them. By reading: the run needs Valgrind on Linux.
      Test: `tests/crypto/timing.sh` passes with the smaller entries.
- [ ] `library/crypto/src/mlkem.hype:192`: `encapsulate_with` is exported for tests alone. Target: it is private; the harness and the check of timing call `encapsulate` with a `Random` that gives the bytes, as `tests/tls/timing/main.hype` does.
      Test: the vectors in `mlkem.hype` and those of the harness, unchanged.

#### net-libs-19. Keys are erased by a rule
Files: `library/crypto/src/{secret_bytes,ecdh,ecdsa,mlkem,chacha20poly1305,hmac,key_bytes,subtle}.hype`, `aes.hype`, `library/tls/src/provider/kx.hype`, `library/crypto/{AGENTS,README}.md`
Needs: net-libs-13, net-libs-18, core-std-26      Waits for the owner: nothing
- [ ] `library/crypto/src/ecdh.hype:33`: private keys are `Copy` bytes that stay in memory after their end, though the secret made of them is wiped. Target: `SecretBytes` in both `PrivateKey` and in `SharedSecret`, `Destroy` for `DecapsulationKey`, and `mlkem.SharedKey`, which ends both calls of `wipe` in `kx.hype`. The rule and its limit in the notes.
      Test: `SecretBytes` has `fn wiped(&mut Self)`, which `destroy` calls, held to give zeros; that the types are not `Copy` is held by the compiler.
- [ ] `library/crypto/src/chacha20poly1305.hype:62`, `hmac.hype:56`, `:66`: `poly_key`, `hashed` and `expected` stay on the stack. Target: a `wipe` of each, and then `Destroy` for `ChaCha20Poly1305`, `aes.Block` and `Hmac`. `HmacDrbg`, `Mac` and the trait `Hash` stay as they are.
- [ ] `library/crypto/src/key_bytes.hype:10`: one exported type is a key, a secret and a signature. Target: `ecdsa.Signature`, and `KeyBytes` is `pub`; `constant_time_compare` gives a `bool` to a program and its `u64` stays inside.
      Test: those of `ecdsa` and `subtle`, with the names changed.

#### net-libs-20. Speed
Files: `library/crypto/src/{chacha20,sha3,sha3/keccakf}.hype`, `library/http/src/{headers,body,client}.hype`, `h1/writer.hype`, `library/tls/src/msgs/deframer/buffers.hype`
Needs: net-libs-16      Waits for the owner: nothing
- [ ] `library/crypto/src/chacha20.hype:40`: each quarter round is a call. Target: `@inline`, by which 16 KiB took 76 µs in place of 105 on a high-end laptop CPU.
      Test: the stream of RFC 8439, 2.4.2 in pieces of 1, 63, 64 and 65 bytes, which nothing holds today.
- [ ] `library/crypto/src/sha3.hype:123`: input goes in byte by byte and the state is turned into words and back for each block, about half of a block's time. Target: `a: Array[u64, 25]`, and `write` takes whole words where it can.
      Test: for each length from 0 to 300 the sum in one piece is that in two, cut at 1, 7, 8, 9, `rate - 1`, `rate` and `rate + 1`.
- [ ] `library/http/src/h1/writer.hype:120`: the status line, the date, the length and the size of each chunk are made as a `String` and copied. Target: they are written straight into `out`; `HttpDate` is a type with a `Show`. `Client.send` copies the address and the headers at the first redirect only.
      Test: those of the writer, unchanged.
- [ ] `library/http/src/body.hype:48`: a stated length over `length_max` is found out only after that many bytes were read. Target: `read_all` refuses it at once, and once the first MiB has come it makes room for the whole.
      Test: an answer that says 100 bytes and has sent none gives `TooLong(Body)` with a limit of 99, at 0 s.
- [ ] `library/http/src/headers.hype:197`: each look at a header proves again that its text is UTF-8. Target: the text is held as proved at the door and read by the unchecked conversion of `core`, with the reason beside it; only if a bench of 20 headers shows a gain of a tenth.
      Test: "bytes that are no UTF-8 are a character each".
- [ ] `library/tls/src/msgs/deframer/buffers.hype:78`: a connection keeps up to 64 KiB of room from its handshake for good. Target: in `unfilled`, with nothing held and a room above `MAX_WIRE_SIZE`, a new `Vec` of the first size.
      Test: at the end of "the room for what is received doubles where all of it was used, and has an end": after a room of 65,535 bytes was emptied, the next is 4096.

#### net-libs-21. The public names, before the first release
Files: the exported types of the three packages, their README, the programs of `tests/{http,tls,crypto}`, and `tests/harness/tests/hype/releases.rs`
Needs: net-libs-6, net-libs-12, net-libs-15      Waits for the owner: nothing
- [ ] `library/http/src/error.hype:40`: enums that a protocol extends are closed. Target: `@non_exhaustive` as the decision lists, and a sentence at those that stay closed.
- [ ] `library/http/src/client.hype:37` and `request.hype:41`: `Exchange` and `Reply` have one exported field and no other, so a program can build one of another's body and meets a panic. Target: `body` is private and `fn body(self: &Self) -> &Body` gives it.
      Test: that such a construction is refused is held by the visibility; the tests of both call `body()`.
- [ ] `library/tls/src/enums.hype:214`: `CipherSuite`, `NamedGroup` and `ProtocolVersion` are exported and no exported signature names them. Target: `pub`.
- [ ] `library/tls/src/pki_types/server_name.hype:16`: the types a program names lie under the paths of the source. Target: the five modules of the decision on paths, in a commit of moves alone. The program at `tests/harness/tests/hype/releases.rs:1431` changes its path.
- [ ] `library/http/src/error.hype:23`: `Refused` reads as an answer, and two enums have a `WrongLength`. Target: `NotLookedAt`, and `BodyLength` for what a program wrote. `serve` takes its limits by value, and `line_max`, `headers_max` and `unread_max` become `line_bytes_max`, `headers_bytes_max` and `unread_bytes_max`.
- [ ] `library/http/src/request.hype:80`: `peer` and `serve` can say TCP alone. Target: `Option[Address]` and the enum `Listener`.
- [ ] `library/http/src/status.hype:11`, `method.hype:12`, `library/tls/src/pki_types/server_name.hype:73`: no map can have these as keys. Target: `Hash` for `Method`, `Status` and `DnsName`, that of `DnsName` over its lower case, as its `Eq` ignores case; `Eq` for the public keys of `ecdh`, `ecdsa` and `mlkem`.
      Test: `Example.com` and `example.COM` have one hash.
- [ ] `library/crypto/src/hash.hype:6`: a hash of another package with a longer block panics by an index, and the bound is not public. Target: `export` for both constants and `Hmac.block_size`, a sentence in `Hash`, and an `assert` in `Hmac.new`. A line in the README for the short functions that are left out.

#### net-libs-22. What nothing uses
Files: `library/tls/src/{error,conn,common_state}.hype`, `msgs/handshake.hype`, `client/`, `server/`, `webpki/cert.hype`, `tls13/auth.hype`, `library/http/src/`, `library/crypto/src/ecdh.hype`, `tests/tls/bogo/main.hype`
Needs: net-libs-15, net-libs-16      Waits for the owner: nothing
- [ ] `library/tls/src/error.hype:172`, `:174`, `:202`, `:214`, `:216`, `:223`: six variants that nothing makes, and `CertificatePayloadTls13.new` has a parameter that is always empty (`msgs/handshake.hype:1164`). Target: they go, with the arm at `tests/tls/bogo/main.hype:743`.
- [ ] `library/tls/src/msgs/handshake.hype:672`: the count of the extensions of a hello is a 16 that nothing ties to the struct. Target: `Self.fields.len()`.
- [ ] `library/tls/src/server/hs.hype:336`, `:389`, `client/hs.hype:632`, `server/config.hype:31`: a parameter `config` that is not read, a function that stands twice, a field that nobody reads. Target: `CommonState.misbehaved`, and the others go.
- [ ] `library/tls/src/webpki/cert.hype:25`: three parts of a certificate are kept as bytes and asked only whether they are there. Target: three private `bool`s.
- [ ] Names in `use` lines that their file does not use, found by a search for each name: `tls`: `check`, `client/hs`, `client/tls12`, `client/tls13` (six), `common_state` (two), `msgs/message` (two), `server/hs`, `server/tls12`, `server/tls13` (two), `suites`, `tls13/key_schedule`; `http`: `client` (two), `client_test` (two), `h1/head`, `h2/fields`, `h2/hpack` (two), `h2/session`,
      `message`, `server` (two), `server_test` (two), `tls_test`; `crypto`: `ecdh`. Traits are left out, as a method needs its trait in reach.
- [ ] `library/http/src/h2/table.hype:12`: the 32 bytes that each header counts more stand twice. Target: the one of `headers.hype`, unless batch 1 has done so. [Z3]

