# The terminal

`terminal.hype` has the effect `Terminal`, `terminal/colors.hype` which colors a stream shows, `terminal/paint.hype` text in them, and `terminal/width.hype` the cells that text takes. `terminal/screen.hype` has the effect `Screens`, by which a program has each key: `screen/device` is the terminal of each system, `screen/sequences.hype` makes events of its bytes, and `screen/shown.hype` reads it and puts it back.

- **It is an effect of its own.** A test puts in a terminal of a size.
  - Refused: a part of `Out`, whose every implementation would answer it, as `In` is none.
- **Color is off where the stream is no terminal, `TERM` is `dumb` or not set, or [`NO_COLOR`](https://no-color.org/) is set, and on by [`FORCE_COLOR`](https://force-color.org/)**, both to whatever is not empty. `NO_COLOR` wins over the other, as [CLICOLOR](https://bixense.com/clicolors/) has it. A program's own argument comes before all, by a `Paint` made of a `Colors`.
- **A terminal on Windows shows all colors**, as none sets `TERM` there and [each that knows the sequences](https://devblogs.microsoft.com/commandline/24-bit-color-in-the-windows-console/) shows them.
- **`Rgb` becomes the nearest color that there is**, so a program names one color for every terminal. The sixteen with a name follow the theme that a person has picked, so the library's own lines and the compiler's take no others.
- **`Painted` writes nothing but the text where there is no color.** So a line is written once for a person and for a file, and no text of a program holds an escape sequence.
- **On Windows by escape sequences too**, which `Out` turns on in the console, as [Microsoft advises](https://learn.microsoft.com/en-us/windows/console/classic-vs-vt). A console that cannot has no color.
- **`cells` goes by each character alone**, by the table that the compiler has for its messages.
  - Refused: a sequence joined by U+200D measured whole, as the crate [`unicode-width`](https://docs.rs/unicode-width) does, which is wrong on each terminal that does not join it.
  - Cost: a family of emoji is counted for each of its members on one that does.
- **`Screens` is an effect beside `Terminal`**, so who asks for a width does not say that it takes the keys, and a test with a width answers for no key.
  - Refused: `Terminal.open`, one effect for both, which the bootstrap would [leave out](../../../../compiler/c/AGENTS.md) too, and with it the colors of the compiler's own messages.
- **It is in `std`, as a panic has to put the terminal back.** A panic unwinds nothing, and leaves a shell that shows nothing of what is typed. What a program changed outside itself is a `Change`, whose place is [one of the words the program starts with](../platform/program.hype): a panic, a fault and a request to stop that nobody listens to put it back before the program says or does anything more. A program without a `Screen` holds nothing of it. No other package can do so, and nothing helps against `SIGKILL`.
- **A panic, a signal and `close` may all put it back at once**: whoever is first does, with no lock and no memory, as a signal comes at any place.
- **What is typed is read by a thread of [the pool](../tasks/blocking.hype), for one `next` at a time.** So what is typed after `close` is the next program's, and the system holds what waits, as it does for each program.
  - Refused: a thread that reads ahead into a queue, which takes from the shell what was typed for it, and has to be ended; the poller of the tasks, with a way of its own for each system, as Windows' terminal does not go through its port.
- **A `next` that is stopped loses nothing**: it ends the wait of its thread by a byte in a pipe, by an event on Windows, and what it has of a sequence stays. A new size ends the wait so too, by `SIGWINCH`, and the size is asked for then. So many sizes at once are one event, and one byte is in the pipe at most.
- **Every key is a sequence that one reader takes, on Windows too**: `ReadConsoleInputW` with the sequences turned on, as that alone tells of a new size. The reader has no system in it, so its tests cut each sequence at each byte.
- **[Kitty's protocol](https://sw.kovidgoyal.net/kitty/keyboard-protocol/) is asked for, and no answer waited for**: a terminal without it passes over that. With it Esc is itself at once, and Ctrl-I is no Tab. Without it an Esc after which nothing comes for 50 ms is the key, as [Vim's `ttimeoutlen`](https://vimhelp.org/options.txt.html#%27ttimeoutlen%27).
  - Refused: a question first, by which a terminal that does not answer has each program start late.
- **Shift is in the character**, `A` and no `a` with Shift, as many terminals tell nothing else. What is held is `held`, as `with` is a word of the language.
- **Ctrl-C is a key while a `Screen` is open**, as in [crossterm](https://docs.rs/crossterm/latest/crossterm/terminal/index.html#raw-mode).
- **A line that is printed still starts at the left**, unlike after `cfmakeraw`, so `Out.print` does what it does everywhere, on Windows too.
- **Pasted text comes whole**, up to 1 MiB in one event and the rest in more, so a line end in it presses no Enter. Its lines end with `\n`.
- **The keys come from whichever standard stream is a terminal**, the input first, so `ls | pick` has both.
  - Refused: `/dev/tty`, for which macOS has [no `poll`](https://github.com/crossterm-rs/crossterm/issues/500).
- **A terminal whose `TERM` is `dumb` or not set gives an error**, as sequences would stand there as text. Windows, where nothing sets it, is asked whether it takes them.
- **Left out until a program needs one**: the mouse, lines with a history, a secret typed unseen, a key held or let go, and all that draws. Widgets are a package's, over this. A program that is stopped by `SIGSTOP` finds the terminal as the shell left it.
- **It is held to a terminal** by `tests/terminal.py`, which types at a pseudo one, as a person does, and compares what the program there tells of in a file, as the terminal has the rest. It looks at what the terminal was sent, and whether it is as it was after the end, after a panic and after a signal. On Windows it goes by a pseudo-console, which has the keys of any terminal and takes the rest for itself.
