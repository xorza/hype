"""Runs the programs beside it on the desktop of a Mac, as a person would: it types, moves the pointer, resizes and closes their
windows by `mac_hand.m`, and compares what `events` prints with what was done, and the triangle in its window with its colors.

`window.py` runs it, on macOS. A screen that is off or locked has no pace and shows no window: without a screen a timer
stands in, the picture is read that is presented, and what the system does to no window there is left out. On a lit
one the system holds the edge of a window for a real pointer alone, and that is left out. A GPU with no Metal 4 is none here. It needs `clang` with the system's SDK.
"""

import faulthandler
import os
import pathlib
import subprocess
import sys
import time
import unicodedata

import picture
from spoken import ALT, CONTROL, LOGO, PATIENCE_S, SHIFT, Spoken, check, fail, line

HERE = pathlib.Path(__file__).resolve().parent
# The numbers of an `NSEventType`.
LEFT_DOWN, LEFT_UP, RIGHT_DOWN, RIGHT_UP, MOVED, DRAGGED, _, ENTERED, EXITED = range(1, 10)
OTHER_DOWN, OTHER_UP = 25, 26


class Program(Spoken):
    """One that runs with the hand in it, which does what a line says."""

    def __init__(self, hand, *command, has_ticks):
        # What is asked of an object that is gone ends the program, and is not asked of what is in its place.
        with_hand = {**os.environ, "DYLD_INSERT_LIBRARIES": str(hand), "NSZombieEnabled": "YES"} | ({"HAND_TICKS": "1"} if has_ticks else {})
        super().__init__(*command, stdin=subprocess.PIPE, env=with_hand)

    # The system says so of its own accord too, as a menu bar goes away or comes back, and to a program that starts just then.
    def line(self, but=(), wanted=None):
        told = super().line((*([but] if isinstance(but, str) else but), "MonitorsChanged"), wanted)
        if told is None:
            # What it says now was there before, and nothing had it look.
            self.do("state")
        return told

    def rest(self):
        return [told for told in super().rest() if told != "MonitorsChanged"]

    def do(self, *words):
        try:
            self.process.stdin.write((" ".join(str(it) for it in words) + "\n").encode())
            self.process.stdin.flush()
        except BrokenPipeError:
            fail(f"the program ended with {self.process.wait()} before {words}, and said {super().rest()}")

    def act(self, *words, says=(), but=()):
        """Has the hand do something, of which the program says `says`, before or after the hand is done."""
        self.do(*words)
        self.expect(*says, but=("= done", *but))
        if not says:
            self.expect("= done", but=but)

    def ask(self, *words):
        """What the hand finds."""
        self.do(*words)
        while (told := self.line(("= done",))) is not None:
            if told.startswith("= "):
                return told[2:]
        fail(f"nothing is said to {words}")

    def end(self):
        self.act("close", says=["CloseAsked"], but=("Redraw",))
        self.wait()


def key(program, code, *lines, is_down=True, is_repeat=False, but=()):
    program.act("key", code, int(is_down), int(is_repeat), says=lines, but=but)


def tap(program, code, of, typed=None, held=""):
    """A key goes down and up again, of which `of` is what it gives, what a shortcut knows it by, and its place."""
    held = [held] if held else []
    key(program, code, line("Pressed", *of, *held), *([f"Text {typed}"] if typed else []))
    key(program, code, line("Released", *of, *held), is_down=False)


def function_key(number):
    of = f"Named(F({number}))"
    return (0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F)[number - 1], (of, of, f"Function({number})")


def press(program, number, *lines, but=()):
    """A function key, which has `events` do something, and `lines` are what it says of it."""
    code, of = function_key(number)
    program.act("key", code, 1, says=[line("Pressed", *of), *lines], but=but)
    program.act("key", code, 0, says=[line("Released", *of)], but=but)


A = ("Char('a')", "Char('a')", "A")
C = ("Char('c')", "Char('c')", "C")
E = ("Char('e')", "Char('e')", "E")
# Of a key: its numbers, and what `events` says of it.
SHIFT_KEY = ("Named(Shift)", "Named(Shift)", "ShiftLeft")
CONTROL_KEY = ("Named(Control)", "Named(Control)", "ControlLeft")
OPTION_KEY = ("Named(Alt)", "Named(Alt)", "AltLeft")
COMMAND_KEY = ("Named(Logo)", "Named(Logo)", "LogoLeft")


def play_start(program, *more):
    said = program.start(("PointerMoved", "PointerLeft", "Focused", "Second"))
    start = [f"{name} true" for name in ("Cursors", "PointerWarp", "Clipboard", "TextInput", "DroppedFiles")] + [*more, "Redraw", "Woken"]
    # Both threads may have come before the first was told of.
    ends = (["Redraw"], ["Woken", "Redraw"], ["Redraw", "Woken", "Redraw"])
    check(said in [start + end for end in ends], f"told {said} as it started")
    check(program.ask("state") == "state 800 600 0 0 0 'Events'", "the window is another than it was opened as")
    # Other programs may have the keys, and this one is told that it has them all the same.
    program.do("focus", 0)
    program.do("focus", 1)
    program.rest()
    program.act("focus", 0, says=["Focused false"])
    program.act("focus", 1, says=["Focused true"])


def play_keyboard(program):
    program.do("layout", "com.apple.keylayout.US")
    tap(program, 0x00, A, "a")
    key(program, 0x00, line("Pressed", *A), "Text a")
    key(program, 0x00, line("Repeated", *A), "Text a", is_repeat=True)
    key(program, 0x00, line("Released", *A), is_down=False)
    key(program, 0x38, line("Pressed", *SHIFT_KEY))
    tap(program, 0x00, ("Char('A')", "Char('a')", "A"), "A", SHIFT)
    # The other one goes down and up while this one is held.
    right = ("Named(Shift)", "Named(Shift)", "ShiftRight", SHIFT)
    key(program, 0x3C, line("Pressed", *right))
    key(program, 0x3C, line("Released", *right), is_down=False)
    key(program, 0x38, line("Released", *SHIFT_KEY, SHIFT), is_down=False)
    # A shortcut types nothing, and its key goes up while the other is held.
    for code, own, held in ((0x3B, CONTROL_KEY, CONTROL), (0x37, COMMAND_KEY, LOGO)):
        key(program, code, line("Pressed", *own))
        tap(program, 0x08, C, held=held)
        key(program, code, line("Released", *own, held), is_down=False)
    # Option chooses characters, and types them.
    key(program, 0x3A, line("Pressed", *OPTION_KEY))
    tap(program, 0x08, ("Char('ç')", "Char('c')", "C"), "ç", ALT)
    key(program, 0x3A, line("Released", *OPTION_KEY, ALT), is_down=False)
    # The lock is told as a key that goes down and up at once.
    lock = ("Named(CapsLock)", "Named(CapsLock)", "CapsLock")
    key(program, 0x39, line("Pressed", *lock), line("Released", *lock))
    tap(program, 0x00, ("Char('A')", "Char('a')", "A"), "A")
    key(program, 0x39, line("Pressed", *lock), line("Released", *lock), is_down=False)
    for code, name, place in ((0x7E, "Up", "Up"), (0x24, "Enter", "Enter"), (0x4C, "Enter", "NumpadEnter"),
                              (0x33, "Backspace", "Backspace"), (0x30, "Tab", "Tab"), (0x35, "Escape", "Escape")):
        tap(program, code, (f"Named({name})", f"Named({name})", place))
    tap(program, 0x55, ("Char('3')", "Char('3')", "NumpadDigit(3)"), "3")
    # Those that AppKit has a use for go to the program all the same.
    key(program, 0x3B, line("Pressed", *CONTROL_KEY))
    tap(program, 0x30, ("Named(Tab)", "Named(Tab)", "Tab"), held=CONTROL)
    tap(program, 0x35, ("Named(Escape)", "Named(Escape)", "Escape"), held=CONTROL)
    key(program, 0x3B, line("Released", *CONTROL_KEY, CONTROL), is_down=False)
    key(program, 0x37, line("Pressed", *COMMAND_KEY))
    tap(program, 0x2F, ("Char('.')", "Char('.')", "Period"), held=LOGO)
    key(program, 0x37, line("Released", *COMMAND_KEY, LOGO), is_down=False)

    program.do("layout", "com.apple.keylayout.Russian")
    tap(program, 0x08, ("Char('с')", "Char('c')", "C"), "с")
    key(program, 0x37, line("Pressed", *COMMAND_KEY))
    tap(program, 0x08, ("Char('с')", "Char('c')", "C"), held=LOGO)
    key(program, 0x37, line("Released", *COMMAND_KEY, LOGO), is_down=False)

    program.do("layout", "com.apple.keylayout.German")
    # Two keys for one character. The accent is no letter that a shortcut is named by, so that is of the other layout.
    dead = ("Dead", "Char('=')", "Equal")
    tap(program, 0x18, dead)
    tap(program, 0x0E, E, "é")
    tap(program, 0x0E, E, "e")
    # One that goes away with the keys, as the person goes to another window.
    tap(program, 0x18, dead)
    program.act("focus", 0, says=["Focused false"])
    program.act("focus", 1, says=["Focused true"])
    tap(program, 0x0E, E, "e")
    program.do("layout", "com.apple.keylayout.US")
    # One that was down as the keys went is not told to go up.
    key(program, 0x00, line("Pressed", *A), "Text a")
    program.act("focus", 0, says=["Focused false"])
    program.act("focus", 1, says=["Focused true"])
    program.act("key", 0x00, 0)
    program.expect_quiet()


def play_pointer(program):
    program.act("point", ENTERED, 100, 50, says=["PointerMoved 100.0 50.0"])
    # The same place again is nothing new.
    program.act("point", MOVED, 100, 50)
    program.act("point", MOVED, 100.5, 51, says=["PointerMoved 100.5 51.0"])
    for down, up, number, name in ((LEFT_DOWN, LEFT_UP, 0, "Left"), (RIGHT_DOWN, RIGHT_UP, 1, "Right"),
                                   (OTHER_DOWN, OTHER_UP, 2, "Middle"), (OTHER_DOWN, OTHER_UP, 3, "Back"),
                                   (OTHER_DOWN, OTHER_UP, 4, "Forward"), (OTHER_DOWN, OTHER_UP, 7, "Other(7)")):
        program.act("point", down, 100.5, 51, number, says=[f"Pressed {name} true"])
        program.act("point", up, 100.5, 51, number, says=[f"Pressed {name} false"])
    # With a key held.
    key(program, 0x38, line("Pressed", *SHIFT_KEY))
    program.act("point", RIGHT_DOWN, 100.5, 51, 1, says=[f"Pressed Right true {SHIFT}"])
    program.act("scroll", 1, 0, -7, says=[f"Scrolled Points(x: -7.0, y: 0.0) {SHIFT}"])
    key(program, 0x38, line("Released", *SHIFT_KEY, SHIFT), is_down=False)
    program.act("point", RIGHT_UP, 100.5, 51, 1, says=["Pressed Right false"])
    # A drag out of the window is told until the button goes up, and only then that the pointer left.
    program.act("point", LEFT_DOWN, 100.5, 51, says=["Pressed Left true"])
    program.act("point", DRAGGED, -20, 700, says=["PointerMoved -20.0 700.0"])
    program.act("point", EXITED, -20, 700)
    program.act("point", LEFT_UP, -20, 700, says=["Pressed Left false", "PointerLeft"])
    program.act("point", ENTERED, 5, 6, says=["PointerMoved 5.0 6.0"])
    program.act("scroll", 1, 5, -7, says=["Scrolled Points(x: -7.0, y: 5.0)"])
    program.act("scroll", 0, -1, 0, says=["Scrolled Notches(x: 0.0, y: -1.0)"])
    check(program.ask("cursor").startswith("cursor arrow"), "the pointer is another than at first")
    press(program, 1)
    check(program.ask("cursor").startswith("cursor text"), "the pointer is not that of a text")
    press(program, 2)
    check(program.ask("cursor") == "cursor another 1", "the pointer is seen")
    press(program, 3, "PointerMoved 10.5 20.0")
    check(program.ask("warped") == "warped 10.5 20", "the pointer was put elsewhere")
    program.act("point", EXITED, 10.5, 20, says=["PointerLeft"])
    program.expect_quiet()


def play_clipboard(program):
    had = subprocess.run(["pbpaste"], capture_output=True, check=True).stdout
    try:
        press(program, 5)
        utf8 = {**os.environ, "LC_CTYPE": "UTF-8"}
        given = subprocess.run(["pbpaste"], capture_output=True, check=True, env=utf8).stdout.decode()
        check(given == "é" * 100_000, f"the clipboard has {len(given)} characters")
        subprocess.run(["pbcopy"], input="a\né".encode(), check=True, env=utf8)
        press(program, 6, r'ClipboardRead Some("a\né")')
    finally:
        subprocess.run(["pbcopy"], input=had, check=True)


def play_files(program):
    def quiet():
        said = [told for told in program.rest() if told != "= done"]
        check(said == [], f"told {said}, where nothing was done")

    # What is no file, and files that are to be moved and not copied.
    program.act("board", "text")
    check(program.ask("drag", "enter", 10, 20, 1) == "drag 0", "a text is taken")
    check(program.ask("drag", "drop", 10, 20, 1) == "drag 0", "a text is taken")
    program.act("board", "files", "/a")
    check(program.ask("drag", "enter", 10, 20, 16) == "drag 0", "files that may not be copied are taken")
    quiet()
    # They move and leave.
    program.act("drag", "enter", 10.5, 20, 1, says=["= drag 1", "FilesOver 10.5 20.0"])
    program.act("drag", "move", 10.5, 20, 1, says=["= drag 1"])
    program.act("drag", "move", 11, 21, 1, says=["= drag 1", "FilesOver 11.0 21.0"])
    program.act("drag", "leave", says=["FilesLeft"])
    quiet()
    program.act("board", "files", "/a%20b", "/%C3%A9")
    program.act("drag", "enter", 10, 20, 17, says=["= drag 1", "FilesOver 10.0 20.0"])
    # The system gives a letter and its accent apart in the path of a file, and opens it by either.
    paths = unicodedata.normalize("NFD", '["/a b", "/é"]')
    program.act("drag", "drop", 12, 22, says=["= drag 1", f"FilesDropped 12.0 22.0 {paths}"])
    # There is nothing left to drop.
    check(program.ask("drag", "drop", 12, 22) == "drag 0", "files are dropped twice")
    quiet()


def play_pads(program):
    """One that is there and moved by nobody but the hand, which macOS makes for tests."""
    name = program.ask("pad", "make").removeprefix("pad '").removesuffix("'")
    program.act("pad", "come", says=[f"PadPlugged 1 {name}"])
    # It is told of again, and is there already.
    program.act("pad", "come")
    program.act("pad", "buttonA", 1, says=["PadPressed 1 South true"])
    program.act("pad", "buttonA", 0, says=["PadPressed 1 South false"])
    program.act("pad", "buttonY", 1, says=["PadPressed 1 North true"])
    program.act("pad", "leftShoulder", 1, says=["PadPressed 1 LeftShoulder true"])
    program.act("pad", "leftThumbstick.yAxis", 0.5, says=["PadMoved 1 LeftY 0.5"])
    program.act("pad", "rightThumbstick.xAxis", -1, says=["PadMoved 1 RightX -1.0"])
    program.act("focus", 0, says=["Focused false"])
    program.act("pad", "buttonB", 1)
    # What is down already is not told as pressed, and each axis is.
    program.act("focus", 1, says=["Focused true", "PadMoved 1 LeftY 0.5", "PadMoved 1 RightX -1.0"])
    program.act("pad", "buttonB", 0)
    program.act("pad", "go", says=["PadUnplugged 1"])
    program.act("pad", "buttonX", 1)
    said = [told for told in program.rest() if told != "= done"]
    check(said == [], f"told {said} after the gamepad")


def play_text(program):
    """The program says that the text is `a é`, whose last two characters are selected, by a method of input as the system calls one."""
    nowhere = "{9223372036854775807, 0}"
    check(program.ask("text").startswith(f"text {nowhere} none ''"), "there is a text before the program has one")
    press(program, 7)
    check(program.ask("text") == "text {2, 1} none 'é' 10.75 20 1.25 16 1", "the text is another than the program's")
    # The keys type through the system.
    tap(program, 0x00, A, "a")
    tap(program, 0x24, ("Named(Enter)", "Named(Enter)", "Enter"))
    program.act("mark", "ねん", 1, 1, says=["Composing ねん Some(Caret(start: 3, end: 6))"])
    check(program.ask("text").startswith("text {3, 1} {2, 2} "), "what is composed is elsewhere")
    program.act("insert", "年", -1, 0, says=["Composing  None", "Text 年"])
    program.act("mark", "n", 1, 0, says=["Composing n Some(Caret(start: 1, end: 1))"])
    program.act("unmark", says=["Composing  None"])
    # An accent that is chosen for a letter typed before: the space, and what is selected goes anyway.
    program.act("insert", "ü", 1, 2, says=["DeleteAround 1 0", "Text ü"])
    program.act("mark", "n", 1, 0, says=["Composing n Some(Caret(start: 1, end: 1))"])
    press(program, 8, "Composing  None", but=("Text",))
    program.expect_quiet()


def play_state(program):
    program.act("screens", says=["MonitorsChanged"])
    press(program, 9, but=("Monitor(", "on Some(MonitorId("))
    program.rest()
    program.do("resize", 640, 480)
    told = program.line(("= done",))
    check(told is not None and told.startswith("Resized "), f"told {told!r} as the size changed")
    _, width, height, scale = told.split(" ")
    # The window may be on a screen with more pixels.
    check((int(width), int(height)) == (640 * float(scale), 480 * float(scale)), f"told {told!r} of 640 by 480")
    program.expect("Redraw", but=("= done",))
    press(program, 12, but=CHANGES)
    until_state(program, lambda _w, _h, is_zoomed, *_: is_zoomed == "1", "the window does not fill the screen")
    press(program, 12, but=CHANGES)
    until_state(program, lambda *state: state[:3] == ("640", "480", "0"), "the window is not as large as it was")
    program.rest()


CHANGES = ("Resized", "Redraw", "Focused", "PointerLeft", "PointerMoved")


def until_state(program, holds, what):
    until = time.monotonic() + PATIENCE_S
    while not holds(*(state := program.ask("state").split(" ")[1:])):
        check(time.monotonic() < until, f"{what}: {state}")
        time.sleep(0.05)


def play_pace(program):
    """A program that draws without a pause does so once for each picture of the screen, and one that does not has no pace at all."""
    program.ask("pace")
    press(program, 4)
    program.ask("pace")
    start = time.monotonic()
    time.sleep(1)
    _, count, gap, duration = program.ask("pace").split(" ")
    pictures = (time.monotonic() - start) / float(duration)
    # No picture twice, where the times of two may be off by a part of one.
    check(float(gap) > float(duration) * 0.9, f"two ticks are {gap} s apart, and two pictures {duration} s")
    # A machine that is busy misses some. One more may stand at each end.
    check(pictures / 2 < int(count) <= pictures + 2, f"{count} ticks in the time of {pictures:.1f} pictures")
    print(f"the pace is {count} ticks for {pictures:.1f} pictures")
    press(program, 4, but=("Redraw",))
    program.rest()
    program.ask("pace")
    time.sleep(0.3)
    count = program.ask("pace").split(" ")[1]
    check(count == "0", f"{count} ticks while nobody draws")


def play_screen(program):
    """What the system does to a window that is seen, each of which takes it a moment."""

    def presses(number):
        # A key that comes while the system moves the window may be lost, as it goes down or up.
        code, _ = function_key(number)
        program.do("key", code, 1)
        program.do("key", code, 0)
        return program.rest()

    def says(what):
        until = time.monotonic() + PATIENCE_S
        while True:
            told = presses(9)
            if any(it.endswith(what) for it in told):
                return
            check(time.monotonic() < until, f"told {told}, none of which ends in {what!r}")

    presses(10)
    until_state(program, lambda *state: state[4] == "1", "the window has no screen for itself")
    says("is_fullscreen: true)")
    # It comes back, and is minimized once it did, though the system passes over it twice.
    program.act("pass_over", 2)
    presses(11)
    until_state(program, lambda *state: state[3:5] == ("1", "0"), "the window is not minimized")


def play_end(program):
    """By the menu of the program, or as the person leaves."""
    program.act("quit", says=["CloseAsked"], but=CHANGES)
    program.wait()


def play_menu(program):
    """By the key of the menu, of which the program is told nothing else."""
    key(program, 0x37, line("Pressed", *COMMAND_KEY))
    program.act("key", 0x0C, 1, says=["CloseAsked"])
    program.wait()


def play_menus(program):
    """Those that the program shows beside the system's own."""
    program.act("menus", says=[
        "= File", "=  Open 'o' 100000 0 1", "=  -", "=  More", "=   é '' 100000 1 1", "=   Not now '' 100000 0 0", "=  Change 'c' 1a0000 0 1", "= Empty",
    ])
    program.act("choose", "é", says=["MenuChosen 3"])
    # A key that a menu shows is the window's.
    key(program, 0x37, line("Pressed", *COMMAND_KEY))
    O = ("Char('o')", "Char('o')", "O")
    key(program, 0x1F, line("Pressed", *O, LOGO))
    key(program, 0x1F, line("Released", *O, LOGO), is_down=False)
    key(program, 0x37, line("Released", *COMMAND_KEY, LOGO), is_down=False)
    program.act("choose", "Change", says=["MenuChosen 2"])
    program.act("menus", says=["= Changed", "=  Last '' 100000 0 1"])
    program.act("choose", "Last", says=["MenuChosen 4294967295"])
    # The system's own is still there.
    play_menu(program)


def play_dialogs(program):
    folder = program.folder
    # A real pointer that rests above the window leaves it as a dialog comes, and is back once that is gone.
    aside = ("Focused", "Key Released", "Redraw", "Pointer")

    def dialog(number, state):
        code, of = function_key(number)
        program.act("key", code, 1, says=[line("Pressed", *of)], but=aside)
        program.act("key", code, 0, but=aside)
        until = time.monotonic() + PATIENCE_S
        while (told := program.ask("sheet", "state")) == "no sheet":
            check(time.monotonic() < until, "no dialog came")
            time.sleep(0.05)
        check(told == state, f"the dialog is {told!r}, not {state!r}")

    def end(how, told):
        program.act("sheet", how, says=[told], but=aside)
        until = time.monotonic() + PATIENCE_S
        while program.ask("sheet", "state") != "no sheet":
            check(time.monotonic() < until, "the dialog stays")
            time.sleep(0.05)
        # AppKit gives the keys back some time after that, and the program is told of none until then.
        while not program.has_keys:
            check(time.monotonic() < until, "the window does not get the keys back")
            time.sleep(0.05)

    # Of filters of which one has every file, none is left.
    dialog(1, f"sheet 'Which é?' '' {folder} 100")
    end("cancel", "FilesChosen []")
    dialog(2, f"sheet '' '' {folder} 101")
    end("cancel", "FilesChosen []")
    dialog(3, f"sheet 'Where?' 'a b.png' {folder} .png .h5")
    end("ok", f'FilesChosen ["{folder}/a b.png"]')
    dialog(5, f"sheet '' '' {folder} 010")
    end("ok", f'FilesChosen ["{folder}"]')
    # The window is closed before its dialog.
    dialog(1, f"sheet 'Which é?' '' {folder} 100")
    program.act("leave", says=["CloseAsked"], but=aside)
    program.wait()


def play_closing(program):
    """A second window was closed in the middle of its first draw."""
    program.end()


def play_drag(program):
    """The person holds the edge as the program goes on, which draws each size, and ends it."""
    program.act("point", LEFT_DOWN, 799, 599)
    program.act("point", DRAGGED, 700, 500)
    told = program.line(("= done", "Pointer"))
    check(told is not None and told.startswith("Resized "), f"told {told!r} as the edge is held")
    program.expect("Redraw", but=("= done",))
    program.act("close", says=["CloseAsked"], but=("Resized", "Redraw"))
    program.wait()


def play_edge(program):
    """The same by a loop that stands in for that of the system."""
    program.act("edge")
    play_drag(program)


def play_triangle(program, folder):
    """What the window shows is the triangle at each size, and it turns."""
    path = folder / "picture"

    def shows(what, width, height):
        until = time.monotonic() + PATIENCE_S
        while True:
            told = program.ask("picture", path)
            lines = None
            if told.startswith("picture "):
                columns, rows = (int(it) for it in told.split(" ")[1:])
                scale = columns // width
                data = path.read_bytes()
                lines = [data[at * columns * 4 : (at + 1) * columns * 4] for at in range(rows)]
                wrong = None if (columns, rows) == (width * scale, height * scale) else f"it is {columns} by {rows}"
                # The system rounds the corners of a window.
                wrong = wrong or picture.wrong_with(lines, columns, rows, inset=20 * scale)
            else:
                wrong = told
            if wrong is None:
                return data
            if time.monotonic() >= until:
                fail(f"{what}: {wrong}" + (f", in {picture.kept(lines, columns, rows)}" if lines else ""))
            time.sleep(0.05)

    until = time.monotonic() + PATIENCE_S
    while "800 600" not in program.ask("state"):
        check(time.monotonic() < until, "no window came")
    first = shows("as it starts", 800, 600)
    check(shows("a little later", 800, 600) != first, "the triangle does not turn")
    for width, height in ((640, 480), (333, 500), (701, 501)):
        program.act("resize", width, height)
        shows("with another size", width, height)
    program.act("close")
    said = [told for told in program.wait() if not told.startswith("= ")]
    check(said == [], f"the triangle says {said}")


# As long as all of it may take. Then it says where it stands still.
WHOLE_S = 420


def play(events, triangle, folder, without):
    """`triangle` is `None` where nothing can draw it."""
    faulthandler.dump_traceback_later(WHOLE_S, exit=True)
    has_ticks = "screen" in without
    hand = folder / "hand.dylib"
    files = folder / "files"
    files.mkdir(exist_ok=True)
    # Of a function that was given up there is no other that takes the picture of a window without the person's leave.
    subprocess.run(["clang", "-fobjc-arc", "-dynamiclib", "-Wall", "-Werror", "-Wno-deprecated-declarations", "-framework", "AppKit",
                    "-framework", "Carbon", "-framework", "GameController", "-framework", "IOSurface", "-framework", "Metal", "-framework", "QuartzCore", "-framework", "UniformTypeIdentifiers", HERE / "mac_hand.m", "-o", hand], check=True)
    parts = [play_keyboard, play_pointer, play_clipboard, play_files, play_text, play_state, *([] if has_ticks else [play_pace, play_screen]), play_end]
    for played in (parts, *([] if "pads" in without else [[play_pads]]), *([[play_drag]] if has_ticks else []), [play_edge], [play_closing], [play_menu], [play_menus], [play_dialogs]):
        # What the program is started with, and what it says of it first.
        more, says = {
            play_pads: (["--pads"], ["Gamepads true"]),
            play_closing: (["--closes"], []),
            play_menus: (["--menus"], []),
            play_dialogs: (["--dialogs", files], ["FileDialogs true"]),
        }.get(played[0], ([], []))
        program = Program(hand, events, "--shown", *more, has_ticks=has_ticks)
        program.folder = files
        part = play_start
        try:
            play_start(program, *says)
            for part in played:
                part(program)
        except SystemExit:
            print(f"in {part.__name__}")
            raise
        finally:
            program.process.kill()
    print("each event is told")
    if triangle:
        program = Program(hand, triangle, has_ticks=has_ticks)
        try:
            play_triangle(program, folder)
        finally:
            program.process.kill()
        print("the triangle is as large as its window")
