"""Runs the programs beside it on the desktop of Windows, as a person would: it types, moves the pointer, resizes and closes
their windows, and compares what `events` prints with what was done, and the triangle on the screen with its colors.

`window.py` runs it, on Windows. For the gamepads there has to be a GameInput that makes one for tests, of version 4.1 or later, as where its library lies
beside `events`.
"""

import ctypes
import ctypes.wintypes as w
import faulthandler
import os
import pathlib
import subprocess
import sys
import tempfile
import time

import drag_source
import picture
from spoken import ALT, CONTROL, PATIENCE_S, SHIFT, Spoken, check, fail, line

user32 = ctypes.WinDLL("user32", use_last_error=True)
gdi32 = ctypes.WinDLL("gdi32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
dwmapi = ctypes.WinDLL("dwmapi")


class MouseInput(ctypes.Structure):
    _fields_ = [("dx", w.LONG), ("dy", w.LONG), ("data", w.DWORD), ("flags", w.DWORD), ("time", w.DWORD),
                ("extra", ctypes.c_size_t)]


class KeyInput(ctypes.Structure):
    _fields_ = [("key", w.WORD), ("scan", w.WORD), ("flags", w.DWORD), ("time", w.DWORD), ("extra", ctypes.c_size_t)]


class AnyInput(ctypes.Union):
    _fields_ = [("mouse", MouseInput), ("key", KeyInput)]


class Input(ctypes.Structure):
    _anonymous_ = ["any"]
    _fields_ = [("type", w.DWORD), ("any", AnyInput)]


VISIT = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
user32.EnumWindows.argtypes = [VISIT, w.LPARAM]
user32.GetWindowLongPtrW.restype = ctypes.c_ssize_t
user32.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user32.SendMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
user32.SetProcessDpiAwarenessContext.argtypes = [w.HANDLE]
user32.SetWindowPos.argtypes = [w.HWND, w.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, w.UINT]


def wait_until(is_so, what):
    until = time.monotonic() + PATIENCE_S
    while not is_so():
        check(time.monotonic() < until, what)
        time.sleep(0.01)


def send(*inputs):
    row = (Input * len(inputs))(*inputs)
    check(user32.SendInput(len(row), row, ctypes.sizeof(Input)) == len(row), "the desktop takes no input")


def key(scan, is_down, is_extended=False):
    flags = 8 | (0 if is_down else 2) | (1 if is_extended else 0)
    return Input(type=1, any=AnyInput(key=KeyInput(scan=scan, flags=flags)))


class Program(Spoken):
    """One that runs, its window and the lines it says."""

    def __init__(self, *command):
        super().__init__(*command)
        self.window = self.find()

    def find(self):
        until = time.monotonic() + PATIENCE_S
        found = []

        @VISIT
        def visit(window, _):
            of = w.DWORD()
            user32.GetWindowThreadProcessId(window, ctypes.byref(of))
            if of.value == self.process.pid and user32.IsWindowVisible(window):
                found.append(window)
            return True

        while not found and time.monotonic() < until and self.process.poll() is None:
            user32.EnumWindows(visit, 0)
            time.sleep(0.01)
        if not found:
            fail(f"no window came, and the program said {self.rest()}")
        return found[0]

    def post(self, message, wparam=0, lparam=0):
        check(user32.PostMessageW(self.window, message, wparam, lparam), "a message was not sent")

    def rect(self):
        """What the program draws of the screen."""
        rect = w.RECT()
        user32.GetClientRect(self.window, ctypes.byref(rect))
        corner = w.POINT(0, 0)
        user32.ClientToScreen(self.window, ctypes.byref(corner))
        return corner.x, corner.y, rect.right, rect.bottom

    def end(self):
        self.post(WM_CLOSE)
        self.expect("CloseAsked", but=("Redraw",))
        self.wait()


# Told as the window moves under the pointer too, which is not what is looked at.
POINTER = ("PointerMoved", "PointerLeft")


def function_key(program, number, is_down):
    of = f"Named(F({number}))"
    send(key((*range(0x3B, 0x45), 0x57, 0x58, 0x64)[number - 1], is_down))
    program.expect(line("Pressed" if is_down else "Released", of, of, f"Function({number})"), but=POINTER)


def press(program, number, *lines):
    """A function key, which has `events` do something, and `lines` are what it says of it."""
    function_key(program, number, True)
    program.expect(*lines, but=POINTER)
    function_key(program, number, False)


def play_start(program, *more):
    # The pointer is where the person left it, which may be in the window.
    said = program.start(POINTER)
    start = [f"{name} true" for name in ("Cursors", "PointerWarp", "Clipboard", "TextInput", "DroppedFiles")]
    start += [*more, "Focused true", "Redraw", "Woken"]
    # Both threads may have come before the first was told of.
    ends = (["Redraw"], ["Woken", "Redraw"], ["Redraw", "Woken", "Redraw"])
    check(said in [start + end for end in ends], f"told {said} as it started")
    check(user32.GetForegroundWindow() == program.window, "another program has the keys")
    move(user32.GetSystemMetrics(0) - 1, 0)
    program.rest()
    _, _, width, height = program.rect()
    scale = user32.GetDpiForWindow(program.window) / 96
    check((width, height) == (round(800 * scale), round(600 * scale)), f"the window is {width} by {height}")


class Layouts:
    """Those of the keys that a test takes, of which the ones that were not there go again."""

    def __init__(self):
        self.had = set(self.all())

    def all(self):
        count = user32.GetKeyboardLayoutList(0, None)
        row = (w.HKL * count)()
        user32.GetKeyboardLayoutList(count, row)
        return [of or 0 for of in row]

    def take(self, program, name):
        layout = user32.LoadKeyboardLayoutW(name, 0)
        check(layout, f"there is no layout {name}")
        program.post(WM_INPUTLANGCHANGEREQUEST, 0, layout)
        thread = user32.GetWindowThreadProcessId(program.window, None)
        is_taken = lambda: user32.GetKeyboardLayout(thread) == layout
        wait_until(is_taken, f"the window does not take the layout {name}")

    def end(self):
        for layout in set(self.all()) - self.had:
            user32.UnloadKeyboardLayout(w.HKL(layout))


def play_keyboard(program, layouts):
    def act(scan, is_down, *lines, is_extended=False):
        send(key(scan, is_down, is_extended))
        program.expect(*lines)

    a = ("Char('a')", "Char('a')", "A")
    left_shift = ("Named(Shift)", "Named(Shift)", "ShiftLeft")
    left_control = ("Named(Control)", "Named(Control)", "ControlLeft")
    layouts.take(program, "00000409")
    act(0x1E, True, line("Pressed", *a), "Text a")
    act(0x1E, True, line("Repeated", *a), "Text a")
    act(0x1E, False, line("Released", *a))
    act(0x2A, True, line("Pressed", *left_shift))
    act(0x2A, True)
    act(0x1E, True, line("Pressed", "Char('A')", "Char('a')", "A", SHIFT), "Text A")
    act(0x1E, False, line("Released", "Char('A')", "Char('a')", "A", SHIFT))
    act(0x2A, False, line("Released", *left_shift, SHIFT))
    act(0x1D, True, line("Pressed", *left_control))
    act(0x2E, True, line("Pressed", "Char('c')", "Char('c')", "C", CONTROL))
    act(0x2E, False, line("Released", "Char('c')", "Char('c')", "C", CONTROL))
    act(0x1D, False, line("Released", *left_control, CONTROL))
    # The right one, an arrow and the number by whose place it is, by the bit that tells them apart.
    act(0x1D, True, line("Pressed", "Named(Control)", "Named(Control)", "ControlRight"), is_extended=True)
    act(0x1D, False, line("Released", "Named(Control)", "Named(Control)", "ControlRight", CONTROL), is_extended=True)
    up = ("Named(Up)", "Named(Up)", "Up")
    act(0x48, True, line("Pressed", *up), is_extended=True)
    act(0x48, False, line("Released", *up), is_extended=True)
    enter = ("Named(Enter)", "Named(Enter)")
    act(0x1C, True, line("Pressed", *enter, "Enter"))
    act(0x1C, False, line("Released", *enter, "Enter"))
    act(0x1C, True, line("Pressed", *enter, "NumpadEnter"), is_extended=True)
    act(0x1C, False, line("Released", *enter, "NumpadEnter"), is_extended=True)
    # Alt alone opens no menu, by which the next key would go nowhere.
    left_alt = ("Named(Alt)", "Named(Alt)", "AltLeft")
    act(0x38, True, line("Pressed", *left_alt))
    act(0x38, False, line("Released", *left_alt, ALT))
    act(0x38, True, line("Pressed", *left_alt))
    act(0x1E, True, line("Pressed", *a, ALT))
    act(0x1E, False, line("Released", *a, ALT))
    act(0x38, False, line("Released", *left_alt, ALT))
    # A character that no key has, in two halves.
    for unit in (0xD83D, 0xDE00):
        for flags in (4, 6):
            send(Input(type=1, any=AnyInput(key=KeyInput(scan=unit, flags=flags))))
    program.expect("Text \U0001f600")

    layouts.take(program, "00000419")
    act(0x2E, True, line("Pressed", "Char('с')", "Char('c')", "C"), "Text с")
    act(0x2E, False, line("Released", "Char('с')", "Char('c')", "C"))
    act(0x1D, True, line("Pressed", *left_control))
    act(0x2E, True, line("Pressed", "Char('с')", "Char('c')", "C", CONTROL))
    act(0x2E, False, line("Released", "Char('с')", "Char('c')", "C", CONTROL))
    act(0x1D, False, line("Released", *left_control, CONTROL))

    layouts.take(program, "00000407")
    # Two keys for one character, and one that is given up as it has no place in it.
    # Its shortcut is the other layout's, as it is no letter.
    dead = ("Dead", "Char('`')", "Backquote")
    e = ("Char('e')", "Char('e')", "E")
    act(0x29, True, line("Pressed", *dead))
    act(0x29, False, line("Released", *dead))
    act(0x12, True, line("Pressed", *e), "Text ê")
    act(0x12, False, line("Released", *e))
    act(0x12, True, line("Pressed", *e), "Text e")
    act(0x12, False, line("Released", *e))
    # One that chooses a character is no Alt, nor the Control that Windows says with it.
    choose = ("Named(AltGraph)", "Named(AltGraph)", "AltRight")
    act(0x38, True, line("Pressed", *choose), is_extended=True)
    act(0x10, True, line("Pressed", "Char('@')", "Char('q')", "Q"), "Text @")
    act(0x10, False, line("Released", "Char('@')", "Char('q')", "Q"))
    act(0x38, False, line("Released", *choose), is_extended=True)
    layouts.take(program, "00000409")
    program.expect_quiet()


def move(x, y):
    """The pointer to a pixel of the screen, as a mouse does it."""
    width, height = user32.GetSystemMetrics(0), user32.GetSystemMetrics(1)
    # The middle of the pixel, of 65536 parts.
    at = [((2 * n + 1) * 65536 // size) // 2 for n, size in ((x, width), (y, height))]
    send(mouse(0x8001, dx=at[0], dy=at[1]))


def mouse(flags, data=0, dx=0, dy=0):
    return Input(type=0, any=AnyInput(mouse=MouseInput(dx=dx, dy=dy, data=data & 0xFFFFFFFF, flags=flags)))


def play_pointer(program):
    left, top, width, height = program.rect()
    scale = user32.GetDpiForWindow(program.window) / 96

    def at(x, y):
        return f"PointerMoved {x / scale} {y / scale}"

    move(left + 100, top + 50)
    program.expect(at(100, 50))
    for down, up, data, name in ((2, 4, 0, "Left"), (8, 16, 0, "Right"), (32, 64, 0, "Middle"), (128, 256, 1, "Back"),
                                 (128, 256, 2, "Forward")):
        send(mouse(down, data), mouse(up, data))
        program.expect(f"Pressed {name} true", f"Pressed {name} false")
    send(mouse(0x800, 120))
    program.expect("Scrolled Notches(x: 0.0, y: -1.0)")
    send(mouse(0x800, -60))
    program.expect("Scrolled Notches(x: 0.0, y: 0.5)")
    send(mouse(0x1000, 120))
    program.expect("Scrolled Notches(x: 1.0, y: 0.0)")

    # With a key held.
    shift, control = (0x2A, "Shift", SHIFT), (0x1D, "Control", CONTROL)
    for (scan, name, held), sent, said in ((shift, (mouse(2), mouse(4)), ("Pressed Left true", "Pressed Left false")),
                                           (control, (mouse(0x800, 120),), ("Scrolled Notches(x: 0.0, y: -1.0)",))):
        of = (f"Named({name})", f"Named({name})", f"{name}Left")
        send(key(scan, True))
        program.expect(line("Pressed", *of))
        send(*sent)
        program.expect(*(f"{it} {held}" for it in said))
        send(key(scan, False))
        program.expect(line("Released", *of, held))

    # A button that is held has the window hear of the pointer outside of it.
    send(mouse(2))
    program.expect("Pressed Left true")
    move(left + width + 30, top + 60)
    program.expect(at(width + 30, 60))
    send(mouse(4))
    program.expect("Pressed Left false", "PointerLeft")
    move(left + 7, top + 9)
    program.expect(at(7, 9))

    for number, shape in ((1, 32513), (2, 0)):
        press(program, number)
        info = CursorInfo(size=ctypes.sizeof(CursorInfo))
        user32.GetCursorInfo(ctypes.byref(info))
        wanted = user32.LoadCursorW(None, w.LPCWSTR(shape)) if shape else None
        check(info.cursor == wanted, f"the cursor is {info.cursor} and not {wanted}")
    place = f"PointerMoved {int(10.5 * scale) / scale} {int(20 * scale) / scale}"
    function_key(program, 3, True)
    program.expect(place)
    function_key(program, 3, False)


class PointerInfo(ctypes.Structure):
    _fields_ = [("kind", w.DWORD), ("number", w.UINT), ("frame", w.UINT), ("flags", w.UINT), ("source", w.HANDLE),
                ("window", w.HWND), ("at", w.POINT), ("himetric", w.POINT), ("raw", w.POINT), ("raw_himetric", w.POINT),
                ("time", w.DWORD), ("history", w.UINT), ("data", ctypes.c_int), ("keys", w.DWORD),
                ("count", ctypes.c_uint64), ("change", ctypes.c_int)]


class TouchInfo(ctypes.Structure):
    _fields_ = [("pointer", PointerInfo), ("flags", w.UINT), ("mask", w.UINT), ("contact", w.RECT),
                ("raw_contact", w.RECT), ("orientation", w.UINT), ("pressure", w.UINT)]


def play_touch(program):
    """Two fingers, of which each is told by itself and none as a mouse."""
    left, top, _, _ = program.rect()
    scale = user32.GetDpiForWindow(program.window) / 96
    check(user32.InitializeTouchInjection(2, 3), "there is no touch")
    down, held, up = 0x10006, 0x20006, 0x40000

    def touch(*fingers):
        row = (TouchInfo * len(fingers))()
        for info, (number, flags, x, y) in zip(row, fingers):
            at = w.POINT(left + x, top + y)
            info.pointer = PointerInfo(kind=2, number=number, flags=flags, at=at)
            info.mask, info.orientation, info.pressure = 7, 90, 32000
            info.contact = w.RECT(at.x - 2, at.y - 2, at.x + 2, at.y + 2)
        check(user32.InjectTouchInput(len(row), row), f"no finger is taken: {ctypes.get_last_error()}")

    # One after another, as Windows takes a finger away of which it hears nothing for a tenth of a second.
    touch((0, down, 100, 200))
    touch((0, held, 100, 200), (1, down, 300, 220))
    touch((0, held, 110, 205), (1, held, 300, 220))
    touch((0, up, 110, 205), (1, held, 300, 220))
    touch((1, up, 300, 220))
    numbers = {}
    for finger, phase, x, y in ((0, "Down", 100, 200), (1, "Down", 300, 220), (0, "Moved", 110, 205),
                                (0, "Up", 110, 205), (1, "Up", 300, 220)):
        said = program.line(POINTER) or ""
        words = said.split(" ")
        # Windows numbers them anew.
        number = numbers.setdefault(finger, words[1] if len(words) > 1 else None)
        wanted = f"Touched {number} {phase} {x / scale} {y / scale}"
        check(said == wanted, f"told {said!r} and not {wanted!r}")
    check(numbers[0] != numbers[1], "two fingers have one number")
    said = [it for it in program.rest() if not it.startswith(POINTER)]
    check(said == [], f"a touch is told as {said} too")


class CursorInfo(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("flags", w.DWORD), ("cursor", w.HANDLE), ("at", w.POINT)]


def open_clipboard():
    # By a window, as what is set by nobody's is not kept.
    wait_until(lambda: user32.OpenClipboard(own_window()), "the clipboard is another's")


def clipboard():
    open_clipboard()
    memory = user32.GetClipboardData(CF_UNICODETEXT)
    text = ctypes.wstring_at(kernel32.GlobalLock(memory)) if memory else None
    if memory:
        kernel32.GlobalUnlock(memory)
    user32.CloseClipboard()
    return text


def set_clipboard(text, is_kept=False):
    """Leaves it open where it `is_kept`."""
    units = text.encode("utf-16-le") + b"\0\0"
    memory = kernel32.GlobalAlloc(2, len(units))
    ctypes.memmove(kernel32.GlobalLock(memory), units, len(units))
    kernel32.GlobalUnlock(memory)
    open_clipboard()
    user32.EmptyClipboard()
    user32.SetClipboardData(CF_UNICODETEXT, memory)
    if not is_kept:
        user32.CloseClipboard()


def own_window(kept=[]):
    if not kept:
        kept.append(user32.CreateWindowExW(0, "STATIC", "", 0, 0, 0, 0, 0, None, None, None, None))
    return kept[0]


def play_clipboard(program):
    had = clipboard()
    try:
        press(program, 5)
        check(clipboard() == "é" * 100_000, "the clipboard has another text than was given")
        set_clipboard("one\r\ntwo é\n")
        press(program, 6, "ClipboardRead Some(\"one\\ntwo é\\n\")")
        # Another program has it open, and lets go of it.
        set_clipboard("late", is_kept=True)
        press(program, 6)
        program.expect_quiet()
        user32.CloseClipboard()
        program.expect('ClipboardRead Some("late")')
        open_clipboard()
        user32.EmptyClipboard()
        user32.CloseClipboard()
        press(program, 6, "ClipboardRead None")
    finally:
        if had is not None:
            set_clipboard(had)


def play_files(program):
    left, top, _, _ = program.rect()
    scale = user32.GetDpiForWindow(program.window) / 96
    drag = drag_source.Drag(program, move, lambda is_down: send(mouse(2 if is_down else 4)), POINTER)

    def over(x, y):
        return (left + x, top + y), f"FilesOver {x / scale} {y / scale}"

    # A text is nothing for it.
    data = drag_source.words("a")
    check(drag.run(data, [((left + 100, top + 50), None)], True) == 0, "a text was taken")
    # They leave, and are given up over the window.
    data = drag_source.files("C:\\a")
    drag.run(data, [over(100, 50), over(120, 60), ((left - 30, top + 60), "FilesLeft")], False)
    drag.run(drag_source.files("C:\\a"), [over(100, 50)], False)
    program.expect("FilesLeft", but=POINTER)
    # Of a name that is no text nothing is said.
    data = drag_source.files("C:\\a b\\é.txt", "C:\\\ud800", "D:\\c")
    check(drag.run(data, [over(100, 50), over(140, 70)], True) == 1, "the files were not copied")
    named = r'["C:\\a b\\é.txt", "D:\\c"]'
    program.expect(f"FilesDropped {140 / scale} {70 / scale} {named}", but=POINTER)
    check(drag.run(drag_source.files("C:\\\ud800"), [over(100, 50)], True) == 0, "a file of no name was copied")
    program.expect("FilesLeft", but=POINTER)
    said = [it for it in program.rest() if not it.startswith(POINTER)]
    check(said == [], f"told {said} after the files")


def class_of(window):
    name = ctypes.create_unicode_buffer(64)
    user32.GetClassNameW(window, name, len(name))
    return name.value


def words_of(window):
    words = ctypes.create_unicode_buffer(256)
    user32.GetWindowTextW(window, words, len(words))
    return words.value


def type_words(words):
    units = words.encode("utf-16-le")
    for at in range(0, len(units), 2):
        unit = int.from_bytes(units[at : at + 2], "little")
        send(*(Input(type=1, any=AnyInput(key=KeyInput(scan=unit, flags=4 | up))) for up in (0, 2)))


class Dialog:
    """A dialog for files, which a function key of `number` opened."""

    def __init__(self, program, number):
        self.program = program
        send(key(0x3A + number, True), key(0x3A + number, False))
        of = f"Named(F({number}))"
        program.expect(line("Pressed", of, of, f"Function({number})"), but=self.ASIDE)
        # The dialog of the system has this class, and the window as its owner.
        wait_until(self.find, "no dialog came")
        wait_until(lambda: user32.GetForegroundWindow() == self.window, "the dialog does not get the keys")
        # It takes keys once it has filled itself.
        time.sleep(1)

    # What the window is told as another gets the keys and gives them back.
    ASIDE = ("Focused", "Key Released", "Redraw", *POINTER)

    def find(self):
        found = []

        @VISIT
        def visit(window, _):
            if user32.GetWindow(window, 4) == self.program.window and user32.IsWindowVisible(window) and class_of(window) == "#32770":
                found.append(window)
            return True

        user32.EnumWindows(visit, 0)
        self.window = found[0] if found else None
        return self.window

    def pick(self, words, told):
        """Types it as the name and picks it. What is a folder may first be gone to."""
        type_words(words)
        until = time.monotonic() + PATIENCE_S
        while user32.IsWindow(self.window) and user32.IsWindowVisible(self.window):
            check(time.monotonic() < until, f"{words!r} is not taken")
            send(key(0x1C, True), key(0x1C, False))
            time.sleep(1)
        self.program.expect(told, but=self.ASIDE)

    def leave(self):
        send(key(0x01, True), key(0x01, False))
        self.program.expect("FilesChosen []", but=self.ASIDE)


def play_dialogs(program, folder):
    def told(*names):
        paths = ", ".join(str(folder / name).replace("\\", "\\\\").join('""') for name in names)
        return f"FilesChosen [{paths}]"

    play_start(program, "FileDialogs true")
    dialog = Dialog(program, 1)
    check(words_of(dialog.window) == "Which é?", f"its title is {words_of(dialog.window)!r}")
    dialog.pick("one é.ini", told("one é.ini"))
    Dialog(program, 1).leave()
    Dialog(program, 2).pick('"one é.ini" "two.ini"', told("one é.ini", "two.ini"))
    # The name that it has, and one that is given the filter's extension.
    Dialog(program, 3).pick("", told("a b.png"))
    Dialog(program, 3).pick("c", told("c.png"))
    Dialog(program, 5).pick(str(folder / "sub"), told("sub"))
    # The window is closed before its dialog, by which the program goes on meanwhile.
    Dialog(program, 1)
    program.post(WM_CLOSE)
    program.expect("CloseAsked", but=Dialog.ASIDE)
    program.wait()


def play_state(program):
    monitor = MonitorInfo(size=ctypes.sizeof(MonitorInfo))
    handle = user32.MonitorFromWindow(program.window, 2)
    user32.GetMonitorInfoW(handle, ctypes.byref(monitor))
    whole = monitor.monitor.right - monitor.monitor.left, monitor.monitor.bottom - monitor.monitor.top
    scale = user32.GetDpiForWindow(program.window) / 96
    window = program.rect()

    def state(is_maximized, is_fullscreen):
        function_key(program, 9, True)
        said = []
        while (told := program.line(POINTER)) and told.startswith("Monitor"):
            said.append(told)
        flag = {True: "true", False: "false"}
        wanted = (
            f"on Some(MonitorId(number: {handle})) "
            f"WindowState(is_maximized: {flag[is_maximized]}, is_fullscreen: {flag[is_fullscreen]})"
        )
        check(told == wanted, f"told {told!r} and not {wanted!r}")
        shown = [it for it in said if it.startswith(f"Monitor(id: MonitorId(number: {handle})")]
        size = f"size: Pixels(width: {whole[0]}, height: {whole[1]})"
        check(len(shown) == 1 and size in shown[0], f"the monitors are {said}")
        function_key(program, 9, False)

    def change(number, wanted=None):
        """Has the key change the size, once and to that of the window or of what is `wanted`, and draw once."""
        function_key(program, number, True)
        told = program.line(POINTER)
        now = program.rect()
        check(told == f"Resized {now[2]} {now[3]} {scale:.1f}", f"told {told!r}, where the window is {now}")
        check(wanted in (None, now), f"the window is {now}, not {wanted}")
        program.expect("Redraw", but=POINTER)
        function_key(program, number, False)

    state(False, False)
    change(12)
    check(user32.IsZoomed(program.window), "the window is not maximized")
    state(True, False)
    change(12, window)
    state(False, False)
    change(10, (monitor.monitor.left, monitor.monitor.top, *whole))
    state(False, True)
    # It leaves, and is minimized, in which it is not drawn.
    function_key(program, 11, True)
    said = program.rest()
    check(user32.IsIconic(program.window), "the window is not minimized")
    check("Focused false" in said, f"told {said} as it was minimized")
    program.expect_quiet()
    send(key(0x57, False))
    user32.ShowWindow(program.window, 9)
    said = program.rest()
    check("Focused true" in said and "Redraw" in said, f"told {said} as it was shown again")
    check(program.rect() == window, f"the window went back to {program.rect()}, not {window}")
    state(False, False)


class ThreadInfo(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("flags", w.DWORD), ("windows", w.HWND * 6), ("caret", w.RECT)]


def is_being_resized(program):
    info = ThreadInfo(size=ctypes.sizeof(ThreadInfo))
    user32.GetGUIThreadInfo(user32.GetWindowThreadProcessId(program.window, None), ctypes.byref(info))
    return info.flags & 2 != 0


class WholeWindows:
    """Has Windows resize a window as the person drags it and not an outline, as it does in a session from elsewhere."""

    def __enter__(self):
        had = w.BOOL()
        user32.SystemParametersInfoW(SPI_GETDRAGFULLWINDOWS, 0, ctypes.byref(had), 0)
        self.had = had.value
        self.set(1)

    def __exit__(self, *_):
        self.set(self.had)

    def set(self, value):
        user32.SystemParametersInfoW(SPI_SETDRAGFULLWINDOWS, value, None, 0)


class MonitorInfo(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("monitor", w.RECT), ("work", w.RECT), ("flags", w.DWORD)]


def to_edge(program):
    """The pointer to the lower right corner of the window, by which it is resized."""
    # Within the edge that is not seen, 8 wide, where nothing of the desktop is over it. It is at the top, as Windows keeps the pointer above
    # the bar of tasks meanwhile, and a screen may have 768 rows.
    user32.SetWindowPos(program.window, None, 100, 0, 0, 0, 0x5)
    outer = w.RECT()
    user32.GetWindowRect(program.window, ctypes.byref(outer))
    x, y = outer.right - 4, outer.bottom - 4
    move(x, y)
    return x, y


def take_hold(program):
    send(mouse(2))
    wait_until(lambda: is_being_resized(program), "the edge was not taken hold of")


def play_resizing(program):
    """The person has hold of the edge, while Windows waits for what they do and not the program."""
    _, _, width, height = program.rect()
    scale = user32.GetDpiForWindow(program.window) / 96
    x, y = to_edge(program)
    program.rest()
    take_hold(program)
    for step in (40, 80):
        move(x + step, y + step // 2)
        program.expect(f"Resized {width + step} {height + step // 2} {scale:.1f}", "Redraw")
    program.expect_quiet()
    # Asked to close, it ends the wait by itself.
    program.post(WM_CLOSE)
    program.expect("CloseAsked")
    program.wait()
    send(mouse(4))


def play_triangle(program):
    def shows(what, wanted=None):
        """A picture as large as the window, which the screen may take a moment to have."""
        until = time.monotonic() + PATIENCE_S
        while True:
            x, y, width, height = program.rect()
            rows = None
            if wanted in (None, (width, height)):
                rows = screen_of(x, y, width, height)
                # Windows rounds the lower corners of a window.
                wrong = picture.wrong_with(rows, width, height, inset=12)
            else:
                wrong = f"the window is {width} by {height}"
            if wrong is None:
                return rows
            if time.monotonic() >= until:
                fail(f"{what}: {wrong}" + (f", in {picture.kept(rows, width, height)}" if rows else ""))

    user32.SetWindowPos(program.window, None, 100, 50, 0, 0, 0x5)
    first = shows("as it starts")
    check(shows("a little later") != first, "the triangle does not turn")
    for width, height in ((640, 480), (333, 600), (801, 601)):
        rect = w.RECT(0, 0, width, height)
        user32.AdjustWindowRectExForDpi(ctypes.byref(rect), 0xCF0000, 0, 0, user32.GetDpiForWindow(program.window))
        user32.SetWindowPos(program.window, None, 0, 0, rect.right - rect.left, rect.bottom - rect.top, 0x6)
        shows("with another size", wanted=(width, height))
    # Held by the edge it is as large as the window, and goes on turning.
    _, _, width, height = program.rect()
    x, y = to_edge(program)
    take_hold(program)
    for step in range(0, 101, 4):
        move(x - step, y - step)
    first = shows("while the person has hold of the edge", wanted=(width - 100, height - 100))
    check(shows("a little later") != first, "the triangle stops while the person has hold of the edge")
    send(mouse(4))
    wait_until(lambda: not is_being_resized(program), "the edge is still held")
    # As it draws, so at times between the size that it was told and the picture.
    for _ in range(40):
        user32.ShowWindow(program.window, 6)
        time.sleep(0.02)
        user32.ShowWindow(program.window, 9)
        time.sleep(0.02)
    if program.process.poll() is not None:
        fail(f"the triangle ended as it was minimized, and said {program.rest()}")
    shows("after it was minimized", wanted=(width - 100, height - 100))
    program.post(WM_CLOSE)
    said = program.wait()
    check(said == [], f"the triangle says {said}")


def screen_of(x, y, width, height):
    """The rows of what the screen shows, of 4 bytes a pixel: blue, green, red and one more."""
    screen = user32.GetDC(None)
    memory = gdi32.CreateCompatibleDC(screen)
    bitmap = gdi32.CreateCompatibleBitmap(screen, width, height)
    gdi32.SelectObject(memory, bitmap)
    check(gdi32.BitBlt(memory, 0, 0, width, height, screen, x, y, 0xCC0020), "the screen is not read")
    info = (w.DWORD * 10)(40, width, -height & 0xFFFFFFFF, 1 | 32 << 16)
    rows = ctypes.create_string_buffer(width * height * 4)
    gdi32.GetDIBits(memory, bitmap, 0, height, rows, info, 0)
    gdi32.DeleteDC(memory)
    gdi32.DeleteObject(bitmap)
    user32.ReleaseDC(None, screen)
    return [rows.raw[at * width * 4 : (at + 1) * width * 4] for at in range(height)]


# As long as all of it may take. Then it says where it stands still.
WHOLE_S = 420
WM_CLOSE = 0x10
WM_INPUTLANGCHANGEREQUEST = 0x50
CF_UNICODETEXT = 13
SPI_GETDRAGFULLWINDOWS = 0x26
SPI_SETDRAGFULLWINDOWS = 0x25

user32.LoadKeyboardLayoutW.restype = ctypes.c_ssize_t
user32.GetKeyboardLayout.restype = ctypes.c_ssize_t
user32.UnloadKeyboardLayout.argtypes = [w.HKL]
user32.LoadCursorW.restype = w.HANDLE
user32.LoadCursorW.argtypes = [w.HANDLE, w.LPCWSTR]
user32.MonitorFromWindow.restype = ctypes.c_size_t
user32.GetMonitorInfoW.argtypes = [ctypes.c_size_t, ctypes.c_void_p]
user32.CreateWindowExW.restype = w.HWND
user32.OpenClipboard.argtypes = [w.HWND]
user32.GetClipboardData.restype = w.HANDLE
user32.SetClipboardData.argtypes = [w.UINT, w.HANDLE]
kernel32.GlobalAlloc.restype = w.HANDLE
kernel32.GlobalAlloc.argtypes = [w.UINT, ctypes.c_size_t]
kernel32.GlobalLock.restype = w.LPVOID
kernel32.GlobalLock.argtypes = [w.HANDLE]
kernel32.GlobalUnlock.argtypes = [w.HANDLE]


def play_events(program):
    layouts = Layouts()
    try:
        play_start(program)
        play_keyboard(program, layouts)
        play_pointer(program)
        play_touch(program)
        play_clipboard(program)
        play_files(program)
        play_state(program)
        with WholeWindows():
            play_resizing(program)
    finally:
        layouts.end()


PAD_BUTTONS = ("South", "East", "West", "North", "Up", "Down", "Left", "Right", "LeftShoulder", "RightShoulder", "LeftStick",
               "RightStick", "Back", "Start")


def play_pads(program):
    """A gamepad that GameInput makes, which `events` moves itself, as no other process can."""
    play_start(program, "Gamepads true")
    function_key(program, 1, True)
    told = program.line(POINTER)
    check(told is not None and told.startswith("PadPlugged 1 "), f"told {told!r} of a gamepad that came")
    function_key(program, 1, False)
    # Each button alone, so the one before is let go of with it. All of them come at once, and none is missed.
    said = []
    for before, button in zip((None, *PAD_BUTTONS), PAD_BUTTONS):
        said += [f"PadPressed 1 {before} false"] if before else []
        said += [f"PadPressed 1 {button} true"]
    press(program, 2, *said)
    press(program, 3, "PadPressed 1 Start false", "PadMoved 1 LeftX -1.0", "PadMoved 1 LeftY 1.0", "PadMoved 1 RightX 0.125",
          "PadMoved 1 RightY -0.125", "PadMoved 1 LeftTrigger 0.5", "PadMoved 1 RightTrigger 0.25")
    press(program, 4, "PadUnplugged 1")
    program.expect_quiet()
    program.end()


def play_composing(program):
    """Text of a method of input, which `events` has one of its own for, as Windows tells of any."""
    play_start(program)
    # The program has nothing that is written in yet.
    function_key(program, 1, True)
    told = program.line(POINTER)
    check(told is not None and told.startswith("the text is refused: "), f"told {told!r} of a text for nobody")
    function_key(program, 1, False)
    press(program, 7)
    press(program, 1, "Composing にほん Some(Caret(start: 9, end: 9))")
    press(program, 2, "Composing 日本 Some(Caret(start: 3, end: 3))")
    press(program, 3, "Composing  None", "Text 日本")
    press(program, 4, "Composing a😀 Some(Caret(start: 5, end: 5))")
    press(program, 5, "Composing  None")
    press(program, 1, "Composing にほん Some(Caret(start: 9, end: 9))")
    # What is composed is given up with the place that it was for. A password is typed by the keys alone.
    press(program, 13, "Composing  None")
    function_key(program, 1, True)
    told = program.line(POINTER)
    check(told is not None and told.startswith("the text is refused: "), f"told {told!r} of a text for a password")
    function_key(program, 1, False)
    press(program, 7)
    press(program, 1, "Composing にほん Some(Caret(start: 9, end: 9))")
    press(program, 8, "Composing  None")
    program.expect_quiet()
    program.end()


def run(script, *command):
    program = Program(*command)
    try:
        script(program)
    finally:
        # Where it failed between the two.
        send(mouse(4))
        program.process.kill()


def play(events, triangle, folder, without):
    """`triangle` is `None` where nothing can draw it."""
    if "layers" not in without:
        os.environ["VK_INSTANCE_LAYERS"] = "VK_LAYER_KHRONOS_validation"
    has_pads = "pads" not in without
    if has_pads:
        # It is read as the program first asks for GameInput.
        os.environ["GAMEINPUT_AUTOMATION_ENABLE"] = "1"
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    faulthandler.dump_traceback_later(WHOLE_S, exit=True)
    # In pixels, as the programs are.
    user32.SetProcessDpiAwarenessContext(w.HANDLE(-4))
    if triangle:
        with WholeWindows():
            run(play_triangle, triangle)
        print("the triangle is as large as its window")
    run(play_events, events, "--shown")
    with tempfile.TemporaryDirectory() as files:
        files = pathlib.Path(files).resolve()
        for name in ("one é.ini", "two.ini"):
            (files / name).touch()
        (files / "sub").mkdir()
        run(lambda program: play_dialogs(program, files), events, "--shown", "--dialogs", str(files))
    run(play_composing, events, "--shown", "--composes")
    if has_pads:
        run(play_pads, events, "--shown", "--pads")
    print("each event is told")
