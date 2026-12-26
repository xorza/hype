# A log

An effect of `std`, `Log`: a text, its fields and how much it matters go to what the program has put in force. The facts are [here](research/2026-12-26-encodings-log-terminal.md).

## Why

A server and a tool that runs for long have nothing but `Out.write_error`. Once a second library brings a log of its own, a program has two to set up, as [Go found](https://go.dev/blog/slog). One in `std` from the start is what they all agree on.

## What it looks like

```
use std.log.{Level, LineLog, Log}

fn serve(request: &Request) uses Log, Net {
    Log.info("served", (path: request.path(), status: 200, took_ms: 1.5))
    Log.debug("nothing kept", ())
}

fn main(heap: Heap) uses Net {
    with Log = LineLog.new(Level.Debug) { ... }         // else what is in force shows `Info` and above
}
```

On the standard error, with the level in color in a terminal:

```
2026-12-26T10:21:08.114Z info served path=/a status=200 took_ms=1.5
2026-12-26T10:21:08.114Z debug nothing kept
```

To a file, with the request on each record below, those of libraries among them:

```
let file = File.open("server.log", OpenMode.Append)?
defer file.close()
with Log = FileLog.new(&file, Level.Info) {                 // so this function says `uses Fs`
    with Log = Log.under((request: id)) { serve(&request) } // served request=17 path=/a status=200
}
```

A test looks at what was logged:

```
let kept = KeptLog.new(heap)
with Log = &kept { serve(&request) }
assert(kept.has(Level.Info, "served"))
```

## The library

```
export enum Level { Error, Warn, Info, Debug }

export effect Log {
    export fn is_on(self: &Self, level: Level) -> bool
    export fn write(self: &Self, record: &Record)
}
impl Log {
    export fn error[M: Show, T](text: M, fields: T) uses Log        // and `warn`, `info`, `debug`
    /// The log in force, with `fields` before those of each record.
    export fn under[T](fields: T) -> Under[T] from Log uses Log
}

export struct Record { export level: Level, export text: &dyn Show, export fields: &dyn Fields }
export trait Fields { fn each(self: &Self, give: &mut fn(&Str, &LogValue)) }
/// What a field is, so that a number is one in JSON too.
export enum LogValue { Bool(is_true: bool), Signed(value: i64), Unsigned(value: u64), Float(value: f64), Text(value: &Str), Other(value: &dyn Show) }
/// A type that may be a field: numbers, `bool`, texts, `Option`, `Time`, and by `@derive(Logged)` any with `Show`.
export trait Logged: Show { fn logged(self: &Self) -> LogValue { LogValue.Other(self) } }

export struct LineLog { ... }                                       // lines as above, on the standard error
export struct FileLog { file: &File, ... }                          // the same lines
impl Log for FileLog uses Fs { ... }
export struct Under[T] { log: &dyn Log, fields: T }
impl[T] Log for Under[T] uses Log { ... }
export struct KeptLog { ... }                                       // for tests
export struct NoLog { }
```

## Decided

- **An implementation may call effects, which its impl names: `impl Log for FileLog uses Fs`.** The function that puts it in force by `with` says `uses Fs` in turn, so a signature hides nothing. It calls them only through references that it keeps, as the `File` here: by name is an error, so none calls itself for ever. An operation's own signature
  stays as it is, and what is marked `@default` names none. This takes the place of the rule in [`DESIGN.md`](DESIGN.md) that an implementation declares no effects, by which a program can send its log to no file. It serves each effect: an `Fs` that counts, a `Net` that is slow. Refused: the effect it implements alone, by which `std` would
  have to bring every destination.
- **A function that logs says `uses Log`**, as for every effect. Cost: the first `Log.debug` deep in a program adds a word to each function above it. Refused: an effect that no signature names, the one exception in the language.
- **Fields for all that a request does are put around it**, `with Log = Log.under((request: id))`, so they stand on a library's records too. Refused: a value `log` that is handed on, which no library sees, and by which there are two ways to log.
- **It is an effect.** Swapping it is `with`, for a part of the program or all of it, and a test needs no more. Refused: one logger for the process that is set once, as Rust's `log`, which two tests share.
- **Fields are a tuple**, `(path:, status: 200)`, so a name is written once and a wrong one is no text. `()` is for none. Refused: names and values in turn, as `slog`, where a missing one is found as the program runs; fields in the text alone, which no program can search.
- **Four levels**, as Go and Zig: `Error` for what a person has to see to, `Warn` for what one may, `Info` for what the program did, `Debug` for whoever looks into it. Refused: `Trace` and more, between which nobody chooses alike.
- **What is off costs one call**, 2.3 ns as tried. Its fields are worked out all the same, so what is dear to work out stands under `if Log.is_on(Level.Debug)`.
- **`main` starts with a log on the standard error, of `Info` and above**: a tool's result is on the standard output, and nobody has to set up anything. Refused: no log until one is set, as Rust, by which the first question is why nothing is shown; the standard output, as twelve-factor has it.
- **One form of line, in a terminal and in a file**, with color in the first alone. A text or a value with a space, a quote, an `=` or what a terminal acts on stands in quotes with escapes, so [no value makes a second record](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html).
- **JSON is `serial.JsonLog`**, a line for each record, in [`hype.serial`](proposal-serial.md), which has the writer of JSON. `std` gets no second one.
- **A record is written whole and at once**, under a lock in `LineLog` and `FileLog`, so those of two threads do not mix. The default keeps no state and has none, so there a record of more than 4 KiB may.
- **A record that cannot be written is lost, and the program goes on.** A full disk ends no server. Cost: nobody is told.
- **The time is the implementation's**, of the clock of the world in UTC.
- **No variable of the environment is read.** A program takes the level from its own arguments. Refused: one for all programs, as `RUST_LOG`, a setting that no program's help shows.
- **A library logs at `Debug`, and gives back an error in the place of logging it**, as [Swift advises](https://www.swift.org/documentation/server/guides/libraries/log-levels.html). It goes into the documentation of `Log`.
- **No package of the library logs yet, `hype.http` neither.** Each that does puts `uses Log` on the functions of its callers, and a program has to [grant it](DESIGN.md) by `allow_effects = (Log: ["hype.http"])`. It waits for somebody who misses it.
- **Left out until a program needs one**: files that turn over, sending over a network, records kept and written later, levels for each library, spans with a start and an end.

## The plan

1. **`uses` on the impl of an effect**, in `hype` and `bootstrap-c`, with cases in `tests/check/`: a call that the impl does not name, a `with` whose function does not say it, a call by name inside, one on a `@default`. `DESIGN.md` gets the rule. It stands by itself, and other effects can use it at once.
2. **`Log`, `Record`, `Logged`, `LineLog` and the default**, each held to its exact lines, with values that try to break them.
3. **`FileLog`, `KeptLog`, `NoLog` and `Log.under`**, one `under` inside another among the tests.
4. **A server in `examples/`** logs each request with fields put around it. `serial.JsonLog` comes with `hype.serial`.
