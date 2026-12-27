"""A pseudo-terminal of Linux and macOS with a program at it."""

import fcntl
import os
import pty
import select
import signal
import struct
import termios
import threading
import time


class Terminal:
    def __init__(self, command, input=None, term="xterm-256color"):
        environment = {name: value for name, value in os.environ.items() if name not in ("NO_COLOR", "FORCE_COLOR", "COLORTERM")}
        environment["TERM"] = term
        self.side, other = pty.openpty()
        self.kept = os.dup(other)
        self.resize(80, 24)
        self.before = termios.tcgetattr(self.kept)
        self.process = os.fork()
        if self.process == 0:
            os.setsid()
            fcntl.ioctl(other, termios.TIOCSCTTY, 0)
            for stream in range(3):
                os.dup2(other, stream)
            if input is not None:
                os.dup2(os.open(input, os.O_RDONLY), 0)
            # A shell starts what it leaves in the background with one ignored, and a program keeps that.
            for stop in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM):
                signal.signal(stop, signal.SIG_DFL)
            os.closerange(3, 64)
            os.execve(command[0], command, environment)
        os.close(other)
        # The kernel of macOS takes the terminal away as the program ends, and a read then waits though there was something.
        os.set_blocking(self.side, False)
        self.sent = b""
        self.is_over = threading.Event()
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self):
        while True:
            was_over = self.is_over.is_set()
            select.select([self.side], [], [], 0.05)
            try:
                more = os.read(self.side, 65536)
            except BlockingIOError:
                # Whoever looks for the end asks once nothing is left.
                if was_over:
                    return
                time.sleep(0.001)
                continue
            except OSError:
                return
            if not more:
                return
            self.sent += more

    def type(self, text):
        os.write(self.side, text.encode())

    def resize(self, columns, rows):
        fcntl.ioctl(self.side, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))

    def hang_up(self):
        self.is_over.set()
        self.reader.join()
        # In the other order macOS waits in the last close of the program's end for somebody to read what was written there.
        os.close(self.side)
        os.close(self.kept)

    def wait(self, for_s):
        """The status it ended with, below zero that of a signal."""
        until = time.monotonic() + for_s
        while time.monotonic() < until:
            process, status = os.waitpid(self.process, os.WNOHANG)
            if process != 0:
                self.is_over.set()
                self.reader.join()
                return os.waitstatus_to_exitcode(status)
            time.sleep(0.002)
        raise SystemExit(f"failed: the program does not end, and the terminal shows {self.shown()!r}")

    def is_as_it_was(self):
        return termios.tcgetattr(self.side) == self.before

    def shown(self):
        return self.sent.decode()
