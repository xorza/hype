"""Drags something over a window of another program on Windows, as a person would, by `DoDragDrop` of `ole32.dll`."""

import ctypes
import ctypes.wintypes as w
import queue
import threading
import time

from spoken import PATIENCE_S, QUIET_S, check, fail

ole32 = ctypes.WinDLL("ole32")
shell32 = ctypes.WinDLL("shell32")
user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

CF_UNICODETEXT, CF_HDROP = 13, 15
COPY = 1
S_OK, DROPPED, CANCELLED, OWN_CURSORS = 0, 0x40100, 0x40101, 0x40102

HRESULT = ctypes.c_long
ASK = ctypes.WINFUNCTYPE(HRESULT, ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p))
HOLD = ctypes.WINFUNCTYPE(w.ULONG, ctypes.c_void_p)
GOES_ON = ctypes.WINFUNCTYPE(HRESULT, ctypes.c_void_p, w.BOOL, w.DWORD)
FEEDBACK = ctypes.WINFUNCTYPE(HRESULT, ctypes.c_void_p, w.DWORD)


class Format(ctypes.Structure):
    _fields_ = [("format", w.WORD), ("device", ctypes.c_void_p), ("aspect", w.DWORD), ("index", w.LONG), ("medium", w.DWORD)]


class Medium(ctypes.Structure):
    _fields_ = [("medium", w.DWORD), ("memory", ctypes.c_void_p), ("owner", ctypes.c_void_p)]


kernel32.GlobalAlloc.restype = ctypes.c_void_p
kernel32.GlobalAlloc.argtypes = [w.UINT, ctypes.c_size_t]
kernel32.GlobalLock.restype = ctypes.c_void_p
kernel32.GlobalLock.argtypes = [ctypes.c_void_p]
kernel32.GlobalUnlock.argtypes = [ctypes.c_void_p]
ole32.DoDragDrop.argtypes = [ctypes.c_void_p, ctypes.c_void_p, w.DWORD, ctypes.POINTER(w.DWORD)]
shell32.SHCreateDataObject.argtypes = [ctypes.c_void_p, w.UINT, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p]
user32.CreateWindowExW.restype = w.HWND
user32.DestroyWindow.argtypes = [w.HWND]


def method(of, nth, result, *takes):
    """One of the functions of an object of COM, by its place in the table."""
    table = ctypes.cast(of, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p)))[0]
    return lambda *given: ctypes.WINFUNCTYPE(result, ctypes.c_void_p, *takes)(table[nth])(of, *given)


def data_object(kind, content):
    """The system's own, with `content` as one kind."""
    of = ctypes.c_void_p()
    # `IDataObject`, 0000010e-0000-0000-c000-000000000046.
    name = (ctypes.c_ubyte * 16)(0x0E, 1, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46)
    check(shell32.SHCreateDataObject(None, 0, None, None, name, ctypes.byref(of)) == S_OK, "there is no data object")
    memory = kernel32.GlobalAlloc(2, len(content))
    ctypes.memmove(kernel32.GlobalLock(memory), content, len(content))
    kernel32.GlobalUnlock(memory)
    set_data = method(of, 7, HRESULT, ctypes.c_void_p, ctypes.c_void_p, w.BOOL)
    result = set_data(ctypes.byref(Format(kind, None, 1, -1, 1)), ctypes.byref(Medium(1, memory, None)), True)
    check(result == S_OK, f"the data object takes nothing: {result:#x}")
    return of


def files(*paths):
    """As the Explorer gives them: a `DROPFILES` and the names, a zero after each and one more."""
    head = ctypes.string_at(ctypes.byref((w.DWORD * 5)(20, 0, 0, 0, 1)), 20)
    names = "".join(f"{path}\0" for path in paths) + "\0"
    return data_object(CF_HDROP, head + names.encode("utf-16-le", "surrogatepass"))


def words(text):
    return data_object(CF_UNICODETEXT, f"{text}\0".encode("utf-16-le"))


class Drag:
    """Holds the button from a window of its own on, goes to each place once the program has said what it is to say of the one before, and
    then lets go or gives up.

    A thread of its own does that: `DoDragDrop` promises to ask how to go on where a button or a key changes, and at no other time."""

    def __init__(self, program, move, button, but):
        self.program, self.move, self.button, self.but = program, move, button, but
        self.has_begun, self.gives_up, self.wrong = threading.Event(), False, None
        # Kept, as what COM calls is no reference to Python.
        self.functions = (
            ASK(self.ask), HOLD(lambda _: 1), HOLD(lambda _: 1), GOES_ON(self.goes_on), FEEDBACK(self.feedback)
        )
        self.table = (ctypes.c_void_p * 5)(*(ctypes.cast(it, ctypes.c_void_p) for it in self.functions))
        self.source = (ctypes.c_void_p * 1)(ctypes.addressof(self.table))

    def ask(self, this, _name, given):
        # Whatever it is asked to be, it is no more than an `IDropSource`, as which nobody asks for another.
        given[0] = this
        return S_OK

    def goes_on(self, _this, is_given_up, keys):
        self.has_begun.set()
        if is_given_up or self.gives_up:
            return CANCELLED
        return S_OK if keys & 1 else DROPPED

    def feedback(self, _this, _effect):
        self.has_begun.set()
        return OWN_CURSORS

    def go(self, steps, is_dropped):
        """Goes to each place, and lets go of the button at the end, whatever became of it."""
        until, nth = time.monotonic() + PATIENCE_S, 0
        while not self.has_begun.wait(0.05) and not self.wrong:
            nth += 1
            self.move(20 + nth % 2, 20)
            if time.monotonic() > until:
                self.wrong = "the drag does not begin"
        for place, wanted in steps:
            if self.wrong:
                break
            self.move(*place)
            self.wrong = self.wrong_of(wanted)
        self.gives_up = self.wrong is not None or not is_dropped
        self.button(False)

    def wrong_of(self, wanted):
        """What is wrong with what the program says next, if anything."""
        until = time.monotonic() + (PATIENCE_S if wanted else QUIET_S)
        while True:
            try:
                told = self.program.lines.get(timeout=max(0, until - time.monotonic()))
            except queue.Empty:
                return f"nothing is told where {wanted!r} was to be" if wanted else None
            if not told.startswith(self.but):
                return None if told == wanted else f"told {told!r} and not {wanted!r}"

    def run(self, data, steps, is_dropped):
        """`steps` are places on the screen, each with what the program says of it or None. Gives what it did with what was dropped."""
        self.has_begun, self.gives_up, self.wrong = threading.Event(), False, None
        check(ole32.OleInitialize(None) in (0, 1), "there is no OLE")
        # It does not take the keys, is above all others, and is told of the button.
        window = user32.CreateWindowExW(0x08000088, "STATIC", "", 0x90000100, 0, 0, 40, 40, None, None, None, None)
        check(window, "there is no window to drag from")
        try:
            self.move(20, 20)
            self.button(True)
            message, until = w.MSG(), time.monotonic() + PATIENCE_S
            while message.message != 0x201:
                check(time.monotonic() < until, "the button is not told")
                if user32.PeekMessageW(ctypes.byref(message), None, 0, 0, 1):
                    user32.DispatchMessageW(ctypes.byref(message))
            person = threading.Thread(target=self.go, args=(steps, is_dropped), daemon=True)
            person.start()
            done = w.DWORD()
            result = ole32.DoDragDrop(data, self.source, COPY, ctypes.byref(done))
            person.join()
        finally:
            self.button(False)
            user32.DestroyWindow(window)
            method(data, 2, w.ULONG)()
            ole32.OleUninitialize()
        if self.wrong:
            fail(self.wrong)
        check(result == (DROPPED if is_dropped else CANCELLED), f"the drag ended with {result:#x}")
        return done.value
