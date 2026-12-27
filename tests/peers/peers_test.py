#!/usr/bin/env python3
"""Holds `peers.py` to what the scripts rest on, with no network and nothing to build."""

import contextlib
import http.server
import io
import pathlib
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import peers


class Arguments(unittest.TestCase):
    def test_paths_are_whole_and_the_folder_is_there(self):
        with tempfile.TemporaryDirectory() as root, contextlib.chdir(root):
            given = peers.Arguments("").given(["hype", "a/b"])
            here = pathlib.Path.cwd().resolve()
            self.assertEqual((given.hype, given.folder, given.without), (here / "hype", here / "a/b", []))
            self.assertTrue(given.folder.is_dir())

    def test_each_part_that_is_lacked_is_named(self):
        with tempfile.TemporaryDirectory() as root:
            for text, lacked in [("gpu,nginx", ["gpu", "nginx"]), ("rays", ["rays"]), ("", [])]:
                self.assertEqual(peers.Arguments("").given(["hype", root, "--without", text]).without, lacked)
            for text in ["sound", "gpu,", "gpu nginx"]:
                with self.subTest(text), self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                    peers.Arguments("").given(["hype", root, "--without", text])


class Files(http.server.BaseHTTPRequestHandler):
    """`/whole` is there, `/cut` ends before it is whole, `/later` is there the third time, and nothing else is."""

    asked = []

    def do_GET(self):
        self.asked.append(self.path)
        if self.path == "/cut":
            self.answer(200, b"half", length=8)
        elif self.path == "/whole" or self.path == "/later" and self.asked.count("/later") == 3:
            self.answer(200, b"all of it", length=9)
        else:
            self.answer(503 if self.path == "/later" else 404, b"", length=0)

    def answer(self, status, body, length):
        self.send_response(status)
        self.send_header("content-length", str(length))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


class Fetched(unittest.TestCase):
    def setUp(self):
        Files.asked.clear()
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Files)
        threading.Thread(target=server.serve_forever, args=[0.01], daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.at = f"http://127.0.0.1:{server.server_port}"
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = pathlib.Path(folder.name) / "in/file"

    def fetch(self, name):
        peers.fetch(f"{self.at}/{name}", self.path, pause_seconds=0)

    def assert_nothing_kept(self):
        self.assertEqual(list(self.path.parent.iterdir()), [])

    def test_a_file_is_asked_for_once(self):
        self.fetch("whole")
        self.fetch("whole")
        self.assertEqual(self.path.read_text(), "all of it")
        self.assertEqual(Files.asked, ["/whole"])

    def test_one_that_is_not_there_is_named(self):
        with self.assertRaises(SystemExit) as ended:
            self.fetch("none")
        # A text is told on the way out, and the status is 1.
        self.assertTrue(ended.exception.code.startswith(f"{self.at}/none: "), ended.exception.code)
        self.assertEqual(Files.asked, ["/none"])
        self.assert_nothing_kept()

    def test_one_that_is_cut_short_is_not_kept(self):
        with self.assertRaises(SystemExit):
            self.fetch("cut")
        self.assertEqual(Files.asked, ["/cut"] * peers.TRIES)
        self.assert_nothing_kept()

    def test_one_that_is_there_later_is_had(self):
        self.fetch("later")
        self.assertEqual(self.path.read_text(), "all of it")
        self.assertEqual(Files.asked, ["/later"] * 3)


    def test_a_commit_is_had_by_the_paths_that_are_kept(self):
        self.path.parent.mkdir()
        made = self.path.with_name("made")
        for name in ["kept/file", "left/file"]:
            (made / name).parent.mkdir(parents=True)
            (made / name).write_text(name)
        git = ["git", "-C", made, "-c", "user.name=a", "-c", "user.email=a", "-c", "commit.gpgsign=false"]
        for words in [["init", "--quiet"], ["add", "."], ["commit", "--quiet", "--message=a"]]:
            subprocess.run([*git, *words], check=True)
        commit = subprocess.run([*git, "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
        with self.assertRaises(SystemExit) as ended:
            peers.fetch_commit(str(made), "0" * 40, ["/kept/"], self.path, pause_seconds=0)
        self.assertTrue(ended.exception.code.startswith(f"{made} {'0' * 40}: "), ended.exception.code)
        self.assertEqual(list(self.path.parent.iterdir()), [made])
        peers.fetch_commit(str(made), commit, ["/kept/"], self.path)
        self.assertEqual(sorted(path.name for path in self.path.iterdir()), [".git", "kept"])
        self.assertEqual((self.path / "kept/file").read_text(), "kept/file")

    def test_one_that_takes_too_long_is_given_up(self):
        with mock.patch.object(peers, "TRY_SECONDS", 0.05), mock.patch.object(peers, "TRIES", 2):
            with self.assertRaises(SystemExit) as ended:
                peers.tried(python("import time; time.sleep(60)"), "a file", 0)
        self.assertEqual(ended.exception.code, "a file: nothing whole in 0.05 s")


def python(text):
    return [sys.executable, "-S", "-c", text]


def is_there(process):
    """Whether it runs. One that ended and nobody has asked for stays in the table, as where nothing collects orphans."""
    try:
        state = pathlib.Path(f"/proc/{process}/stat").read_text().rsplit(")", 1)[1].split()[0]
    except (FileNotFoundError, ProcessLookupError):
        return False
    return state not in "ZX"


def is_gone(process):
    """Whether it ends soon: one that is killed is there until the system comes to it."""
    until = time.monotonic() + 10
    while is_there(process) and time.monotonic() < until:
        time.sleep(0.01)
    return not is_there(process)


class Programs(unittest.TestCase):
    def test_all_that_is_given_and_said_goes_over(self):
        # More than a pipe holds, each way at once.
        text = "a line\n" * 100_000
        copy = "import sys\nfor line in sys.stdin: print(line, end=''); print(line, end='', file=sys.stderr)"
        self.assertEqual(peers.run(python(copy), text), peers.Ended(0, text, text))
        self.assertEqual(peers.run(python("raise SystemExit(3)"), text), peers.Ended(3, "", ""))

    def test_a_server_says_its_port(self):
        for line in ["4433", "ACCEPT 127.0.0.1:4433"]:
            serves = f"import time; print('waits'); print('{line}', flush=True); time.sleep(60)"
            with peers.Program(python(serves), says_port=True) as server:
                self.assertEqual(server.port, "4433")
                self.assertEqual(server.stopped(), peers.Ended(-15, "waits\n", ""))

    def test_a_server_with_no_port_is_ended(self):
        with mock.patch.object(peers, "PORT_SECONDS", 0.2):
            with peers.Program(python("import time; time.sleep(60)"), says_port=True) as server:
                self.assertIsNone(server.port)
                self.assertEqual(server.ended(), peers.Ended(None, "", ""))
        with peers.Program(python("import sys; sys.exit('no such file')"), says_port=True) as server:
            self.assertIsNone(server.port)
            self.assertEqual(server.ended(), peers.Ended(1, "", "no such file\n"))

    def test_one_that_does_not_end_is_told_with_what_it_said(self):
        with mock.patch.object(peers, "TIMEOUT_SECONDS", 0.2):
            ended = peers.run(python("import time; print('so far', flush=True); time.sleep(60)"))
        self.assertEqual(ended, peers.Ended(None, "so far\n", ""))
        self.assertEqual(str(ended), "it did not end, 'so far\\n', ''")

    def test_nothing_is_left_of_one_and_of_what_it_started(self):
        starts = "import subprocess, time; print(subprocess.Popen(['sleep', '60']).pid, flush=True); time.sleep(60)"
        with peers.Program(python(starts), says_port=True) as server:
            child = int(server.port)
            self.assertTrue(is_there(child))
        for process in [server.process.pid, child]:
            self.assertTrue(is_gone(process))


class Wrongs(unittest.TestCase):
    def test_all_of_each_is_written_and_the_first_few_are_told(self):
        with tempfile.TemporaryDirectory() as name:
            folder = pathlib.Path(name)
            told = io.StringIO()
            with contextlib.redirect_stdout(told), peers.Wrong(folder) as wrong:
                for number in range(12):
                    wrong.add(f"{number}\n{'x' * 500}")
            self.assertEqual(wrong.count, 12)
            path = folder / "wrong.txt"
            self.assertEqual(path.read_text(), "".join(f"{number}\n{'x' * 500}\n" for number in range(12)))
            shown = "".join(f"{number}\n{'x' * 400}\n" for number in range(10))
            self.assertEqual(told.getvalue(), f"{shown}all 12 that are wrong are in {path}\n")
            with peers.Wrong(folder) as wrong:
                pass
            self.assertFalse(path.exists())


if __name__ == "__main__":
    unittest.main()
