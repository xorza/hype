"""A pseudo-console of Windows with a program at it, by `CreatePseudoConsole`."""

import ctypes
import subprocess
import threading
from ctypes import wintypes

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

ATTRIBUTE_PSEUDOCONSOLE = 0x20016
CREATE_UNICODE_ENVIRONMENT = 0x400
EXTENDED_STARTUPINFO_PRESENT = 0x80000
STARTF_USESTDHANDLES = 0x100
WAIT_TIMEOUT = 0x102


class Coord(ctypes.Structure):
    _fields_ = [("columns", ctypes.c_short), ("rows", ctypes.c_short)]


class StartupInfo(ctypes.Structure):
    _fields_ = [
        ("size", wintypes.DWORD),
        ("reserved", wintypes.LPWSTR),
        ("desktop", wintypes.LPWSTR),
        ("title", wintypes.LPWSTR),
        ("place", wintypes.DWORD * 7),
        ("flags", wintypes.DWORD),
        ("show", wintypes.WORD),
        ("more_size", wintypes.WORD),
        ("more", ctypes.c_void_p),
        ("streams", wintypes.HANDLE * 3),
        ("attributes", ctypes.c_void_p),
    ]


class ProcessInformation(ctypes.Structure):
    _fields_ = [
        ("process", wintypes.HANDLE),
        ("thread", wintypes.HANDLE),
        ("process_id", wintypes.DWORD),
        ("thread_id", wintypes.DWORD),
    ]


kernel32.CreatePseudoConsole.argtypes = [Coord, wintypes.HANDLE, wintypes.HANDLE, wintypes.DWORD, ctypes.POINTER(ctypes.c_void_p)]
kernel32.CreatePseudoConsole.restype = ctypes.c_long
kernel32.ResizePseudoConsole.argtypes = [ctypes.c_void_p, Coord]
kernel32.ResizePseudoConsole.restype = ctypes.c_long
kernel32.ClosePseudoConsole.argtypes = [ctypes.c_void_p]
kernel32.ClosePseudoConsole.restype = None
kernel32.UpdateProcThreadAttribute.argtypes = [
    ctypes.c_void_p,
    wintypes.DWORD,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_void_p,
]


def sure(is_done):
    if not is_done:
        raise ctypes.WinError(ctypes.get_last_error())


def new_pipe():
    ends = wintypes.HANDLE(), wintypes.HANDLE()
    sure(kernel32.CreatePipe(ctypes.byref(ends[0]), ctypes.byref(ends[1]), None, 0))
    return ends


class Terminal:
    def __init__(self, command, environment):
        typed, self.hand = new_pipe()
        self.side, shown = new_pipe()
        self.console = ctypes.c_void_p()
        if kernel32.CreatePseudoConsole(Coord(80, 24), typed, shown, 0, ctypes.byref(self.console)) != 0:
            raise SystemExit("failed: the system has no pseudo-console")
        size = ctypes.c_size_t()
        kernel32.InitializeProcThreadAttributeList(None, 1, 0, ctypes.byref(size))
        self.attributes = ctypes.create_string_buffer(size.value)
        sure(kernel32.InitializeProcThreadAttributeList(self.attributes, 1, 0, ctypes.byref(size)))
        sure(kernel32.UpdateProcThreadAttribute(self.attributes, 0, ATTRIBUTE_PSEUDOCONSOLE, self.console, 8, None, None))
        start = StartupInfo(size=ctypes.sizeof(StartupInfo), attributes=ctypes.addressof(self.attributes))
        # Without it the program is given the streams of this one, where they are files.
        start.flags = STARTF_USESTDHANDLES
        self.program = ProcessInformation()
        line = ctypes.create_unicode_buffer(subprocess.list2cmdline(command))
        variables = ctypes.create_unicode_buffer("".join(f"{name}={value}\0" for name, value in environment.items()))
        flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT
        sure(kernel32.CreateProcessW(None, line, None, None, False, flags, variables, None, ctypes.byref(start), ctypes.byref(self.program)))
        for handle in (typed, shown, self.program.thread):
            kernel32.CloseHandle(handle)
        self.sent = b""
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self):
        room = ctypes.create_string_buffer(65536)
        count = wintypes.DWORD()
        while kernel32.ReadFile(self.side, room, len(room), ctypes.byref(count), None):
            self.sent += room.raw[: count.value]

    def type(self, text):
        written = wintypes.DWORD()
        given = text.encode()
        sure(kernel32.WriteFile(self.hand, given, len(given), ctypes.byref(written), None))

    def resize(self, columns, rows):
        if kernel32.ResizePseudoConsole(self.console, Coord(columns, rows)) != 0:
            raise SystemExit("failed: the console keeps its size")

    def wait(self, for_s):
        if kernel32.WaitForSingleObject(self.program.process, int(for_s * 1000)) == WAIT_TIMEOUT:
            raise SystemExit(f"failed: the program does not end, and the console shows {self.shown()!r}")
        status = wintypes.DWORD()
        sure(kernel32.GetExitCodeProcess(self.program.process, ctypes.byref(status)))
        # It writes what is left to show before it ends.
        kernel32.ClosePseudoConsole(self.console)
        self.reader.join(for_s)
        return status.value

    def is_as_it_was(self):
        """The modes are of the console, which is gone with its program."""
        return True

    def shown(self):
        return self.sent.decode(errors="replace")
