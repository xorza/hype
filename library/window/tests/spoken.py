"""A program that a test runs, and what it says."""

import queue
import subprocess
import threading

# As long as a loaded machine may take to do any one thing.
PATIENCE_S = 10
# As long as nothing more is said, for it to be all.
QUIET_S = 0.3

NOTHING = "Modifiers(has_shift: false, has_ctrl: false, has_alt: false, has_super: false)"
SHIFT = NOTHING.replace("has_shift: false", "has_shift: true")
CONTROL = NOTHING.replace("has_ctrl: false", "has_ctrl: true")
ALT = NOTHING.replace("has_alt: false", "has_alt: true")
LOGO = NOTHING.replace("has_super: false", "has_super: true")


def fail(what):
    raise SystemExit(f"failed: {what}")


def check(is_so, what):
    if not is_so:
        fail(what)


def line(state, key, shortcut, code, held=NOTHING):
    """What `events` says of a key."""
    return f"Key {state} {key} {shortcut} {code} {held}"


class Spoken:
    def __init__(self, *command, **options):
        self.process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **options)
        self.lines = queue.Queue()
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self):
        for line in self.process.stdout:
            told = line.decode().rstrip("\r\n")
            if not self.of_system(told):
                self.lines.put(told)

    def of_system(self, told):
        """Whether the system wrote `told` among the program's own lines, and it says nothing of the program."""
        return False

    def rest(self):
        said = []
        try:
            while True:
                said.append(self.lines.get(timeout=QUIET_S))
        except queue.Empty:
            return said

    def line(self, but=(), wanted=None):
        """The next one that is `wanted` or starts with none of `but`, and none where nothing more is said."""
        try:
            while (told := self.lines.get(timeout=PATIENCE_S)) != wanted and told.startswith(but):
                pass
            return told
        except queue.Empty:
            return None

    def expect(self, *lines, but=()):
        """The next lines are these, where any that start with one of `but` may stand between them."""
        for line in lines:
            told = self.line(but, line)
            if told != line:
                fail(f"told {told!r} and not {line!r}, before {self.rest()}")

    def start(self, but):
        """What it says as it starts, but what starts with one of `but`. Its other threads take their time on a machine that is busy: one
        of them wakes it in any case, and has it draw once more."""
        said = []
        while "Woken" not in said or said[-1] != "Redraw":
            said.append(self.line(but))
            check(said[-1] is not None, f"told {said} as it started")
        return said + [told for told in self.rest() if not told.startswith(but)]

    def expect_quiet(self):
        said = self.rest()
        check(said == [], f"told {said}, where nothing was done")

    def wait(self):
        """Waits for its end, and gives what it said that nobody read."""
        code = self.process.wait(PATIENCE_S)
        self.reader.join(PATIENCE_S)
        said = self.rest()
        check(code == 0, f"the program ended with {code}, and said {said}")
        return said
