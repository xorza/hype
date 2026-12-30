# The log

`log.hype` has the effect `Log`, what a program starts with and what logs nothing, `log/logged.hype` what a field is, `log/log_line.hype` a record as a line for people, and `log/lines.hype` the lines of one place, which are `LineLog`'s and `FileLog`'s.

- **`std` has a log from the start**, so that all agree on one: Go had [several](https://go.dev/blog/slog) before its library had one.
- **It is an effect, and a function that logs has `{Log}`.** Swapping it is `with`, for a part of a program or all of it, and a test needs no more.
  - Refused: one logger for the process that is set once, as Rust's `log`, which two tests share; an effect that no signature names, the one exception in the language.
  - Cost: the first `Log.debug` deep in a program adds a word to each function above it.
- **Fields for all that a request does are put around it**, `with Log = Log.under((request: id))`, so they stand on a library's records too.
  - Refused: a value `log` that is handed on, which no library sees, and by which there are two ways to log.
- **Fields are a tuple**, `(path:, status: 200_u16)`, so a name is written once and a wrong one is no text. They stand in the order of their names, as [a tuple's do](../../../../docs/DESIGN.md), so the lines of two calls agree.
- **A field's type has `Logged`**, which says whether it is a number, a `bool` or a text, so that it is one in JSON too. `f32` and `f64` stand apart, as the one is not the other's shortest text.
- **Four levels**, as Go and Zig.
  - Refused: `Trace` and more, between which nobody chooses alike.
- **What is off costs one call**, [2.3 ns](../../../../docs/research/2026-12-26-encodings-log-terminal.md). Its fields are worked out all the same, so what is dear stands under `if Log.is_on(Level.Debug)`.
- **`main` starts with a log on the standard error, of `Info` and above.** A tool's result is on the standard output, and nobody has to set up anything.
  - Refused: none until one is set, as Rust, by which the first question is why nothing is shown.
- **One form of line, in a terminal and in a file**, told apart by the color alone. What a reader could take for a part of something else stands in quotes with escapes, so [no value makes a second record](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html).
- **Another form of line is a `LogForm`**, which `LineLog` and `FileLog` are given: that of JSON is [`hype.serial`](../../../serial/AGENTS.md)'s.
  - Refused: a log for each pair of a form and a place, and an effect in a package that has a form alone, which each program that names it would have to grant.
- **The level has a color where the standard error shows some**, and the time and the names of the fields are dim, so that what the program says stands out. A file never has any, as the form that a `FileLog` takes has no `Paint`.
- **The time of a record is taken under the lock**, so the lines of a log are in the order of their times.
- **A record of up to 4 KiB is one write.** A longer one is several, under the lock of a `LineLog` or a `FileLog`. The log a program starts with keeps no state and has no lock, as a `@default` has no fields, so there the parts of two threads may mix.
- **A record that cannot be written is lost, and the program goes on.** A full disk ends no server. It may have taken a part of the line, so the next one goes on a new line.
- **The time is the system's own, in UTC**, and no `Clock` in force changes it. No variable of the environment is read: a program takes the level from its own arguments.
  - Refused: `RUST_LOG`, a setting that no program's help shows.
- **`FileLog` asks the `Fs` that opened its file**, so [whoever puts it in force](../../../../docs/DESIGN.md#side-effects) has `{Fs}`, and what logs does not.
- **No package of the library logs yet, `hype.http` neither.** Each that does puts `{Log}` on the functions of its callers, and a program has to grant it by `allow_effects`. It waits for somebody who misses it.
- **Left out until a program needs one**: files that turn over, sending over a network, records kept and written later, levels for each library, spans with a start and an end.
