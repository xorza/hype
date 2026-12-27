"""What the scripts in the `tests/` of the library's packages do alike: they are asked, fetch, build, make certificates, and run programs that speak with each other."""

import argparse
import dataclasses
import os
import pathlib
import queue
import shutil
import signal
import subprocess
import threading
import time

TRIES = 5
TRY_SECONDS = 120
PORT_SECONDS = 30
# Above the 60 s after which `hype.tls` and `hype.http` give up by themselves and say why.
TIMEOUT_SECONDS = 90
SHOWN_MAX = 10

# What some machines lack. A script holds everything that it can, but for these where `--without` names them.
PARTS = ["gpu", "layers", "nginx", "pads", "rays", "screen"]

KEYS = {
    "p256": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"],
    "p384": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-384"],
    "p521": ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-521"],
    "rsa": ["-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"],
    "short-rsa": ["-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:1024"],
    "ed25519": ["-algorithm", "ED25519"],
}


def parts(text):
    """The list that `--without` is given. An empty one is of a machine that lacks nothing."""
    lacked = text.split(",") if text else []
    for part in lacked:
        if part not in PARTS:
            raise argparse.ArgumentTypeError(f"{part!r} is none of {', '.join(PARTS)}")
    return lacked


class Arguments(argparse.ArgumentParser):
    """Those of every script: `<hype> <folder> [--without <part>,<part>]`. A script passes over a part that it has no use for, so one line names all that a machine lacks."""

    def __init__(self, about):
        super().__init__(description=about, formatter_class=argparse.RawDescriptionHelpFormatter)
        self.add_argument("hype", type=pathlib.Path, help="the compiler")
        self.add_argument("folder", type=pathlib.Path, help="where what is built and fetched is kept")
        self.add_argument("--without", type=parts, default=[], help=f"what this machine lacks, of {', '.join(PARTS)}")

    def given(self, words=None):
        """What the script is given. The paths are whole, and the folder is there."""
        given = self.parse_args(words)
        given.hype, given.folder = given.hype.resolve(), given.folder.resolve()
        given.folder.mkdir(parents=True, exist_ok=True)
        return given


def fetch(url, path, pause_seconds=1):
    """Has the file of `url` at `path`, whole or not there. It asks nobody where it is there already."""
    if path.exists():
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(f"{path.name}.part")
    command = ["curl", "--fail", "--silent", "--show-error", "--location", "--write-out", "%{http_code}", "--output", part, url]
    try:
        tried(command, url, pause_seconds, lambda ran: ran.stdout == "404")
        part.replace(path)
    finally:
        part.unlink(missing_ok=True)


def fetch_commit(url, commit, kept, path, pause_seconds=1):
    """Has the files of `commit` of the repository `url` at `path`, of the paths `kept` alone, as `fetch` does."""
    if path.exists():
        return
    part = path.with_name(f"{path.name}.part")
    shutil.rmtree(part, ignore_errors=True)
    part.mkdir(parents=True)
    git = ["git", "-C", part, "-c", "advice.detachedHead=false"]
    subprocess.run([*git, "init", "--quiet", "--initial-branch", "main"], check=True)
    subprocess.run([*git, "sparse-checkout", "set", "--no-cone", *kept], check=True)
    try:
        tried([*git, "fetch", "--quiet", "--depth=1", url, commit], f"{url} {commit}", pause_seconds)
        subprocess.run([*git, "checkout", "--quiet", "FETCH_HEAD"], check=True)
        part.replace(path)
    finally:
        shutil.rmtree(part, ignore_errors=True)


def tried(command, what, pause_seconds, is_final=lambda ran: False):
    """Runs what asks the network until it has what it asks for, or ends the script with the name of that."""
    for number in range(TRIES):
        try:
            ran = subprocess.run(command, capture_output=True, text=True, timeout=TRY_SECONDS)
        except subprocess.TimeoutExpired:
            said = f"nothing whole in {TRY_SECONDS} s"
        else:
            if ran.returncode == 0:
                return
            said = ran.stderr.strip()
            if is_final(ran):
                break
        # GitHub turns some of many away for a while.
        time.sleep(pause_seconds * 2**number)
    raise SystemExit(f"{what}: {said}")


def build(hype, package, output):
    """Gives the path of the executable, which Windows runs by its ending alone."""
    if os.name == "nt":
        output = output.with_name(f"{output.name}.exe")
    subprocess.run([hype, "build", package, "--output", output], check=True)
    return output


def answers_of(program, requests):
    """A line for each line of the file `requests`."""
    with requests.open() as lines:
        ran = subprocess.run([program], stdin=lines, stdout=subprocess.PIPE, text=True, check=True)
    answers = ran.stdout.split("\n")[:-1]
    asked = requests.read_text().count("\n")
    assert len(answers) == asked, f"{len(answers)} answers to {asked} lines"
    return answers


def openssl(*words):
    subprocess.run(["openssl", *map(str, words)], check=True, capture_output=True)


def make_key(path, kind):
    openssl("genpkey", *KEYS[kind], "-out", path)


def make_authority(path, key):
    """A certificate of the name of the file that signs others, by `key`."""
    of_ca = ["-subj", f"/CN={path.name}", "-addext", "basicConstraints=critical,CA:TRUE"]
    openssl("req", "-x509", "-new", "-key", key, "-days", "30", *of_ca, "-out", path)


def make_certificate(path, key, authority, authority_key, names, *options):
    """One of `names`, as `DNS:example.com`, for `key`. `options` say how it is signed, and when it holds if not the next 30 days."""
    request, extensions = (path.with_name(f"{path.name}-{part}") for part in ["request", "extensions"])
    extensions.write_text(f"subjectAltName = {names}\n")
    openssl("req", "-new", "-key", key, "-subj", f"/CN={path.name}", "-out", request)
    held = [] if "-not_after" in options else ["-days", "30"]
    by = ["-CA", authority, "-CAkey", authority_key, "-extfile", extensions]
    openssl("x509", "-req", "-in", request, *by, *held, *options, "-out", path)


@dataclasses.dataclass(frozen=True)
class Ended:
    """How a program ended and all that it said. The status is `None` where it did not end by itself."""

    status: int | None
    output: str
    errors: str

    def __str__(self):
        status = "it did not end" if self.status is None else f"status {self.status}"
        return f"{status}, {self.output[-400:]!r}, {self.errors[-400:]!r}"


class Program:
    """A program that runs no longer than its `with`, nor does one that it started."""

    def __init__(self, command, text="", says_port=False, env=None):
        """One that is a server says the port it listens on in a line of its own, which is no part of its output. `port` is `None` where it said none in time, and then it is ended."""
        self.process = subprocess.Popen(
            [str(word) for word in command],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            text=True,
            errors="replace",
            start_new_session=True,
        )
        self.ports = queue.Queue()
        self.output, self.errors = [], []
        self.threads = [
            threading.Thread(target=self._write, args=[text], daemon=True),
            threading.Thread(target=self._read_output, args=[says_port], daemon=True),
            threading.Thread(target=self._read_errors, daemon=True),
        ]
        for thread in self.threads:
            thread.start()
        self.port = None
        if says_port:
            try:
                self.port = self.ports.get(timeout=PORT_SECONDS)
            except queue.Empty:
                self._kill()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if self.process.poll() is None:
            self._kill()
        self._read_all()

    def _write(self, text):
        try:
            with self.process.stdin as given:
                given.write(text)
        except BrokenPipeError:
            # It ended before it read all, and says itself how.
            pass

    def _read_output(self, says_port):
        with self.process.stdout as said:
            for line in said:
                # As OpenSSL says it, and as the others do.
                port = line.strip().removeprefix("ACCEPT 127.0.0.1:")
                if says_port and port.isdecimal():
                    self.ports.put(port)
                    says_port = False
                else:
                    self.output.append(line)
        self.ports.put(None)

    def _read_errors(self):
        with self.process.stderr as said:
            for line in said:
                self.errors.append(line)

    def _kill(self):
        try:
            os.killpg(self.process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass

    def _read_all(self):
        self.process.wait()
        for thread in self.threads:
            thread.join(timeout=5)
            if thread.is_alive():
                # One that it started has the stream still.
                self._kill()
                thread.join()

    def ended(self):
        """Waits for its end, and ends it where that takes too long."""
        is_late = False
        try:
            self.process.wait(timeout=TIMEOUT_SECONDS)
        except subprocess.TimeoutExpired:
            is_late = True
            self._kill()
        self._read_all()
        # A signal that no script sent is a status too.
        is_killed = is_late or self.process.returncode == -signal.SIGKILL
        status = None if is_killed else self.process.returncode
        return Ended(status, "".join(self.output), "".join(self.errors))

    def stopped(self):
        """Asks it to end."""
        self.process.terminate()
        return self.ended()


def run(command, text="", env=None):
    with Program(command, text, env=env) as program:
        return program.ended()


class Wrong:
    """What went wrong: the first few as they are found, cut where they are long, and all of each in `wrong.txt`."""

    def __init__(self, folder):
        self.path = folder / "wrong.txt"
        self.count = 0

    def __enter__(self):
        self.file = self.path.open("w")
        return self

    def __exit__(self, *_):
        self.file.close()
        if self.count:
            print(f"all {self.count} that are wrong are in {self.path}")
        else:
            self.path.unlink()

    def add(self, text):
        self.count += 1
        self.file.write(f"{text}\n")
        if self.count <= SHOWN_MAX:
            print("\n".join(line[:400] for line in text.split("\n")))
