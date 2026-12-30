#!/usr/bin/env python3
"""Holds `Terminal` of `std` to a terminal, by a pseudo one: what a person types there, what the program makes of it, and what is
left once it ended, however it did.

    library/std/tests/terminal.py <hype> <folder>
"""

import faulthandler
import os
import pathlib
import signal
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers

if os.name == "nt":
    from pseudo_console import Terminal
else:
    from pseudo_terminal import Terminal

# As long as a loaded machine may take to do any one thing.
PATIENCE_S = 10
# As long as all of it may take. Then it says where it stands still.
WHOLE_S = 180
# As long as the program waits for the rest of a sequence.
REST_S = 0.05
IS_WINDOWS = os.name == "nt"

FULL = ("\x1b[?1049h", "\x1b[?1049l")
ASKED = "\x1b[?2004h\x1b[>5u"
BACK = "\x1b[<u\x1b[?2004l"


def fail(what):
    raise SystemExit(f"failed: {what}")


def pressed(key, *held):
    names = ("shift", "ctrl", "alt", "super")
    told = ", ".join(f"has_{name}: {str(name in held).lower()}" for name in names)
    return f"Pressed(key: {key}, held: Modifiers({told}))"


class Run:
    """The program at a terminal of its own, and what it writes to its file."""

    def __init__(self, program, *args, colors="Palette", term="xterm-256color", **options):
        # Of the terminal that this one runs in none says anything of the program's.
        environment = {name: value for name, value in os.environ.items() if name not in ("NO_COLOR", "FORCE_COLOR", "COLORTERM")}
        environment["TERM"] = term
        handle, self.told = tempfile.mkstemp()
        os.close(handle)
        self.read_to = 0
        self.lines = []
        self.terminal = Terminal([program, self.told, *args], environment, **options)
        self.expect("80 columns, 24 rows", colors, "80 columns, 24 rows", colors)

    def next(self):
        until = time.monotonic() + PATIENCE_S
        while not self.lines:
            with open(self.told, encoding="utf-8") as file:
                file.seek(self.read_to)
                text = file.read()
                # A line may be there in part.
                whole = text.rfind("\n") + 1
                self.read_to += len(text[:whole].encode())
                self.lines = text[:whole].splitlines()
            if not self.lines:
                if time.monotonic() > until:
                    fail(f"nothing more was told, and the terminal shows {self.terminal.shown()!r}")
                time.sleep(0.002)
        return self.lines.pop(0)

    def expect(self, *lines):
        for line in lines:
            told = self.next()
            if told != line:
                fail(f"told {told!r} and not {line!r}, then {self.lines}")

    def type(self, text, *lines):
        self.terminal.type(text)
        self.expect(*lines)

    def end(self, status):
        """What the terminal was sent, once the program has ended so and left it as it was."""
        ended = self.terminal.wait(PATIENCE_S)
        if ended != status:
            fail(f"it ended with {ended} and not {status}, after {self.terminal.shown()!r}")
        if not self.terminal.is_as_it_was():
            fail(f"the terminal is not as it was after {status}")
        os.unlink(self.told)
        return self.terminal.shown()


def keys(program):
    run = Run(program)
    run.expect("open")
    run.type("a", pressed("Char('a')"), "the terminal is open already")
    run.type("É", pressed("Char('É')"))
    run.type("😀", pressed("Char('😀')"))
    run.type("\r", pressed("Enter"))
    run.type("\t", pressed("Tab"))
    run.type("\x7f", pressed("Backspace"))
    run.type("\x1b[A", pressed("Up"))
    run.type("\x1b[1;5C", pressed("Right", "ctrl"))
    run.type("\x1b[3~", pressed("Delete"))
    run.type("\x1bOP", pressed("F(1)"))
    # It ends no program while a `Screen` is open.
    run.type("\x03", pressed("Char('c')", "ctrl"))
    run.type("\x1b", pressed("Escape"))
    run.terminal.resize(100, 30)
    run.expect("Resized(Size(columns: 100, rows: 30))")
    run.type("t", pressed("Char('t')"), "nothing for a while")
    run.type("x", pressed("Char('x')"))
    run.type("r", pressed("Char('r')"), "closed", "open")
    run.type("y", pressed("Char('y')"))
    run.type("q", pressed("Char('q')"))
    return run.end(0)


def keys_of_a_terminal(program):
    """What a console of Windows takes for itself, or does not know."""
    run = Run(program)
    run.expect("open")
    run.type("\x1b[200~one\rtwo q\x1b[201~", r'Pasted("one\ntwo q")')
    run.type("\x1b[97;6u", pressed("Char('A')", "ctrl"))
    run.type("\x1bz", pressed("Char('z')", "alt"))
    # As one whose window is not there yet, which nobody could draw in.
    run.terminal.resize(0, 0)
    run.type("ab", pressed("Char('a')"), "the terminal is open already", pressed("Char('b')"))
    # Its end is late, and it is one key all the same where that is not by more than a hand is. A machine that is busy may
    # hold this program up for longer, and then its end is keys of its own.
    until = time.monotonic() + PATIENCE_S
    while True:
        began = time.monotonic()
        run.terminal.type("\x1b[1;")
        time.sleep(0.01)
        run.terminal.type("2B")
        if time.monotonic() - began < REST_S:
            break
        if time.monotonic() > until:
            fail("no sequence could be typed in time")
        run.terminal.type("z")
        while run.next() != pressed("Char('z')"):
            pass
    run.expect(pressed("Down", "shift"))
    run.type("q", pressed("Char('q')"))
    shown = run.end(0)
    if shown != f"{ASKED}one\r\ntwo\r\n{BACK}\x1b[0m\x1b[?25h":
        fail(f"the terminal was sent {shown!r}")


def full(program):
    run = Run(program, "--full")
    run.expect("open")
    run.type("q", pressed("Char('q')"))
    shown = run.end(0)
    if not IS_WINDOWS and shown != f"{FULL[0]}{ASKED}one\r\ntwo\r\n{BACK}\x1b[0m\x1b[?25h{FULL[1]}":
        fail(f"the terminal was sent {shown!r}")


def panics(program):
    run = Run(program, "--full")
    run.expect("open")
    run.type("p", pressed("Char('p')"))
    shown = run.end(101)
    back = FULL[1] if IS_WINDOWS else f"{BACK}\x1b[0m\x1b[?25h{FULL[1]}"
    after = shown[shown.find(back) + len(back) :]
    if back not in shown or "as it was asked" not in after:
        fail(f"the panic is not told after the terminal was put back: {shown!r}")


def stopped(program):
    for stop in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        run = Run(program, "--full")
        run.expect("open")
        os.kill(run.terminal.process, stop)
        if not run.end(-stop).endswith(FULL[1]):
            fail(f"{stop!r} leaves the other screen")
    run = Run(program, "--listens")
    run.expect("listens")
    os.kill(run.terminal.process, signal.SIGTERM)
    run.expect("asked to stop")
    run.end(0)
    # As its window is closed. The system tells of it by `SIGHUP` too, which may be first.
    run = Run(program)
    run.expect("open")
    run.terminal.hang_up()
    if run.terminal.wait(PATIENCE_S) not in (0, -signal.SIGHUP):
        fail("it goes on with no terminal")
    os.unlink(run.told)


def elsewhere(program):
    """What is typed comes from the terminal though the standard input is a file."""
    run = Run(program, input=os.devnull)
    run.expect("open")
    run.type("q", pressed("Char('q')"))
    run.end(0)
    for term in ("dumb", ""):
        run = Run(program, colors="Plain", term=term)
        run.expect("the terminal knows no escape sequences")
        if run.end(3) != "":
            fail("a terminal that knows no sequences was sent one")
    handle, told = tempfile.mkstemp()
    os.close(handle)
    pipe = subprocess.PIPE
    subprocess.run([program, told], stdin=pipe, stdout=pipe, stderr=pipe, start_new_session=True, timeout=PATIENCE_S)
    with open(told, encoding="utf-8") as file:
        lines = file.read().splitlines()
    if lines != ["no size", "Plain", "no size", "Plain", "there is no terminal"]:
        fail(f"with no terminal it told {lines}")
    os.unlink(told)


def main():
    given = peers.Arguments(__doc__).given()
    faulthandler.dump_traceback_later(WHOLE_S, exit=True)
    program = str(peers.build(given.hype, HERE / "terminal", given.folder / "terminal"))
    cases = [keys, full, panics]
    if not IS_WINDOWS:
        cases += [keys_of_a_terminal, stopped, elsewhere]
    for case in cases:
        case(program)
        print(f"{case.__name__}: ok", flush=True)


if __name__ == "__main__":
    main()
