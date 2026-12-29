# Small encodings, a log and the terminal

2026-12-26. For the proposals on [encodings](../../library/std/AGENTS.md#the-small-encodings), [the log](../../library/std/src/log/AGENTS.md) and [the terminal](../../library/std/src/terminal/AGENTS.md).

## What was tried

With the compiler of `589c45b3`, on x86-64 Linux, by programs of a page or two. The times are of `hype bench` on a high-end laptop processor, each ±10 to 20%.

- **Bytes shown in base 16 and 64 by a `Show`** that borrows them write 64 KiB into a `String` in 86 and 77 µs, and base 64 is read back in 63 µs. That is some 0.8 to 1.4 GB/s with no vector code. The vectors of [RFC 4648](https://www.rfc-editor.org/rfc/rfc4648#section-10) come out, and eight wrong texts are refused, a bit set under the
  padding among them.
- **A UUID of version 7 with 12 bits of the time below the millisecond** took 0.3 µs, and 100,000 made in a row by one thread were each after the last.
- **The fields of a record are a tuple, whose names reflection gives**: `Log.info("served", (path:, status: 200))`. No list is built, as the fields are handed on one by one through a `&dyn`. A record with none takes `()`.
- **A record that is off costs 2.3 ns**, by one call that asks the level. One made into a line, and dropped, takes 0.54 µs, most of it for a `String` that grows five times.
- **What implements an effect cannot call that effect of another**: "`<Under as Log>.write` does not declare `Log`". So no log can stand around the one in force and add to what it is given. A value that keeps a `&dyn Log` and has methods that say `uses Log` can.
- **Nor can it call any other effect**: a log that keeps a `&File` is refused, as `File.write` uses `Fs`. So a program cannot send its log to a file without `unsafe` code.
- **A terminal's size and its raw mode by `ioctl` and `termios`**, under a pseudo-terminal: `é` came as its two bytes, an arrow as `ESC [ A`, Ctrl-C as the byte 3, and at the end the terminal was as before.
- **A panic in raw mode leaves the terminal raw**, as nothing is unwound. Its status was 101, and the shell after it would show nothing that is typed.

## What the repository has

- Base 64 in `hype.tls`, translated from `pki_types`, one reader of which looks nothing up by a secret. Base 16 in the manifest's `hex.hype`, and again in tests of `hype.http` and in `collections/sha256`. Percent-encoding in the language server's `uri.hype`, and the sets of characters of a URL in `hype.http`.
- The cells that a character takes in a terminal, with Unicode's table, in `compiler/hype/source`.
- `Out` with both streams, `In`, `Signals`. Nothing asks whether a stream is a terminal but the Windows part of `Out`.

## What others do

**Encodings**

- **[Base 64 that is read loosely](https://eprint.iacr.org/2022/361)** gives one value to several texts, by bits under the padding and by padding that may be missing. The paper found most readers of today to differ from each other. RFC 4648 lets a reader [refuse such bits](https://www.rfc-editor.org/rfc/rfc4648#section-3.5).
- **[RFC 3986](https://www.rfc-editor.org/rfc/rfc3986#section-2.1)** wants upper case after a `%`, and leaves letters, digits and `-._~` as they are. The [URL Standard](https://url.spec.whatwg.org/#percent-encoded-bytes) has eight sets, one for each part of a URL.
- **[RFC 9562](https://www.rfc-editor.org/rfc/rfc9562)** names version 7 for new programs in the place of 1 and 6, has a way to put the time's fraction in 12 bits, which [PostgreSQL 18](https://www.postgresql.org/docs/18/functions-uuid.html) takes, and says that no UUID is a secret.
- **Go** [has accepted](https://github.com/golang/go/issues/62026) UUIDs for its standard library, for 1.27, beside its `hex`, `base64` and `url`. Rust's has none of them.

**Logs**

- **[Go's `slog`](https://go.dev/blog/slog)**: four levels, a text and pairs of a name and a value, and a handler that can be swapped. Over 95% of the calls that its authors looked at had five fields or fewer. It asks the handler first whether a level is on. It came as each package had brought a log of its own.
- **[Rust's `log`](https://docs.rs/log/latest/log/) and [`tracing`](https://docs.rs/tracing/latest/tracing/)**: a library writes to a front, and the program picks what is behind it, for all of the process. With `tracing` the fields of a span stand on every record inside it.
- **[Swift's advice](https://www.swift.org/documentation/server/guides/libraries/log-levels.html)**: a library logs what helps to look into it, at its lowest levels, and gives an error back rather than logging it.
- **[Zig's `std.log`](https://github.com/ziglang/zig/blob/master/lib/std/log.zig)**: four levels, on the standard error, chosen as the program is compiled.
- **[Twelve-factor](https://12factor.net/logs)**: a program writes its records in order to a stream and leaves files, their turning over and their sending to what runs it. [OWASP](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html) lists what never belongs in one, and warns of a line end in a value that makes a second record.

**Terminals**

- **[`NO_COLOR`](https://no-color.org/)**, set and not empty, turns color off, and [`FORCE_COLOR`](https://force-color.org/) on. Where both are set, [CLICOLOR](https://bixense.com/clicolors/) has it off, and so does [Zig](https://github.com/ziglang/zig/blob/master/lib/std/Io/Terminal.zig).
- **[Microsoft](https://learn.microsoft.com/en-us/windows/console/classic-vs-vt)** names escape sequences for all new programs on Windows too, which a program [turns on](https://learn.microsoft.com/en-us/windows/console/console-virtual-terminal-sequences), and keeps `ReadConsoleInput` for whoever has to know that the window changed its size.
- **[crossterm](https://docs.rs/crossterm/latest/crossterm/event/)** gives keys, pasted text and new sizes as events. Programs built on it [put the terminal back in a panic](https://ratatui.rs/recipes/apps/panic-hooks/) by a hook of their own.
- **[kitty's protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/)** tells Esc from the start of a sequence, and Ctrl-I from Tab, which the old way cannot. A terminal is asked whether it has it.
