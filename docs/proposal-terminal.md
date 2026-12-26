# The terminal

An effect of `std`, `Terminal`: whether a stream is one, how large it is, its colors, and its keys one by one. The facts are [here](research/2026-12-26-encodings-log-terminal.md).

## Why

A program cannot tell whether a person or a file gets what it prints, so it can neither color a word nor fit a line. It gets what is typed by whole lines. `hype.args` [wraps its help](../library/args/AGENTS.md) at 80 columns for want of a width.

## What it looks like

```
use std.terminal.{Color, Event, Key, Screen, Stream, Style, Terminal}

let paint = Terminal.paint(Stream.Output)                           // knows whether there is color
Out.print("${paint.of(&"error", Style(color: Color.Red, is_bold: true))}: no such file")
let columns = match Terminal.size(Stream.Output) { Some(size) => size.columns, None => 80 }

let screen = Terminal.open(ScreenOptions(is_full: true))?           // keys one by one
defer screen.close()
loop {
    match screen.next().await()? {
        .Pressed(key: .Char('q'), with: _) => break,
        .Pressed(key: .Up, with: _) => list.up(),
        .Pasted(text) => list.add(text),
        .Resized(size) => list.fit(size),
        _ => (),
    }
}
```

## The library

```
export enum Stream { Output, Error }
export struct Size { export columns: usize, export rows: usize }
export enum Colors { None, Sixteen, Palette, All }

export effect Terminal {
    export fn size(self: &Self, stream: Stream) -> Option[Size]     // `None` where it is no terminal
    export fn colors(self: &Self, stream: Stream) -> Colors
    ...                                                             // what `Screen` asks, private
}
impl Terminal {
    export fn paint(stream: Stream) -> Paint uses Terminal
    export fn open(options: ScreenOptions) -> Result[Screen, OpenError] from Terminal uses Terminal
}

export enum Color { Default, Black, Red, Green, Yellow, Blue, Magenta, Cyan, White, BrightBlack, ..., BrightWhite, Rgb(r: u8, g: u8, b: u8) }
export struct Style { export color: Color = Color.Default, export behind: Color = Color.Default, export is_bold: bool = false, export is_dim: bool = false, export is_italic: bool = false, export is_underlined: bool = false }
impl Paint { export fn of(self: &Self, value: &dyn Show, style: Style) -> Painted }     // has `Show`

export struct ScreenOptions { export is_full: bool = false }        // the other screen, and the old one after
@must_close export struct Screen { ... }
impl Screen {
    export async fn next(self: &mut Self) -> Result[Event, IoError] uses Terminal
    export fn close(self: Self) uses Terminal
}
export enum Event { Pressed(key: Key, with: Modifiers), Pasted(text: String), Resized(size: Size), Ended }
export enum Key { Char(c: char), Enter, Tab, Backspace, Escape, Up, Down, Left, Right, Home, End, PageUp, PageDown, Insert, Delete, F(n: u8) }
export struct Modifiers { export has_shift: bool, export has_ctrl: bool, export has_alt: bool }

/// How many cells the text takes in a row.
export fn cells(text: &Str) -> usize
```

## Decided

- **It is in `std`, as a panic has to put the terminal back.** A panic unwinds nothing, and as tried it leaves a shell that shows nothing of what is typed. `runtime_panic` puts back what `open` changed, before it prints. No other package can do so.
- **So does a request to stop that nobody listens to**, while a `Screen` is open. Nothing helps against `SIGKILL`.
- **It is an effect of its own.** Refused: a part of `Out`, whose every implementation would answer it, as [`In`](../library/AGENTS.md#child-processes-and-the-standard-input) is none. A test puts in a terminal of a size and with keys of its own.
- **Color is off where the stream is no terminal, `TERM` is `dumb`, or `NO_COLOR` is set, and on by `FORCE_COLOR`**, both where they are not empty. `NO_COLOR` wins over the other, as [CLICOLOR](https://bixense.com/clicolors/) has it. `COLORTERM` tells of `All`, and `TERM` of `Palette`. A program's own argument comes before all, by a `Paint` made of a `Colors`.
- **`Rgb` becomes the nearest color that there is**, so a program names one color for every terminal. The sixteen names follow the theme that a person has picked, and the documentation says to take them first.
- **`Painted` writes nothing but the text where there is no color.** So a line is written once for a person and for a file. No text of a program holds an escape sequence.
- **On Windows by escape sequences too**, which `Out` turns on in the console, as [Microsoft advises](https://learn.microsoft.com/en-us/windows/console/classic-vs-vt). A console that cannot has no color, and `open` gives an error. Refused: the old calls for each color, a second way for consoles before 2016.
- **Keys are events, and one reader of the sequences serves every system.** On Windows they come through `ReadConsoleInputW` with the sequences turned on, as that alone tells of a new size.
- **One thread of the library's own reads while a `Screen` is open**, and hands each event on, 64 at most before it waits. Each system waits for a terminal in another way, and Windows' does not go through its port. Refused: the poller of the tasks, with a way of its own for each system.
- **Esc is told from a sequence by [kitty's protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/) where the terminal has it**, and else by 50 ms in which nothing follows. Refused: the wait alone, by which each Esc is late in every terminal.
- **Ctrl-C is a key while a `Screen` is open**, as in crossterm, since a program ended by it would leave the terminal as it is. The documentation begins with that.
- **Pasted text comes whole**, up to 1 MiB in one event and the rest in more, so a line end in it presses no Enter.
- **`cells` goes by each character alone**, by the table that the compiler has for its messages, which moves here. Cost: a family of emoji joined into one is counted for each of its members, as terminals differ in it.
- **Left out until a program needs one**: the mouse, lines with a history, a secret typed unseen, a key held or let go, and all that draws. Widgets are a package's, over this.

## The plan

1. **`Screen` on Windows** is written, and held to a pseudo-console in CI alone, which has not run yet.

## Changed

- **Each type is named by its module**, `std.terminal.paint.Paint`, as everywhere in the library, and `Colors.None` is `Colors.Plain`, as `None` is the language's name.
- **`cells_of` gives the cells of one character** beside `cells`, for the compiler's carets.
- **What the compiler says is cut to the terminal's width too**, and not only painted.
- **`parse` of `hype.args` lays the help out as for a file**, and `from_env` for the terminal, so whoever calls it and `tell` says `uses Terminal`, as does whoever makes a `LineLog`.
- **A `Screen` is opened by an effect of its own, `Screens`**, and `next` fails with `Stopped`, as a terminal that is gone is an event.
- **Nothing reads ahead**: each `next` has a thread of the pool read once, where the plan had a thread of its own and a queue of 64.
- **`open` takes a `Heap`**, for what is pasted, and `Modifiers` has `has_super`, as a Mac's command key is one.

What is decided stands in [`library/AGENTS.md`](../library/AGENTS.md#the-terminal).
