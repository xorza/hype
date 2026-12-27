#!/usr/bin/env python3
"""Holds `macos.py` to what GitHub answers, with no network."""

import contextlib
import io
import os
import pathlib
import subprocess
import tempfile
import unittest
from unittest import mock

import macos

# As GitHub gave them, but for what is not read.
RAN = {"status": "completed", "conclusion": "success", "runner_id": 1000036069, "steps": [{"conclusion": "success"}]}
NO_MACHINE = {"status": "completed", "conclusion": "cancelled", "runner_id": 0, "steps": []}
ADDRESS = "https://github.com/o/r/actions/runs/7"


class VerdictOf(unittest.TestCase):
    def test_one_job_that_had_no_machine_is_apart_from_one_that_was_stopped(self):
        for jobs, verdict in [
            ([RAN], macos.Verdict.PASSED),
            ([NO_MACHINE], macos.Verdict.NO_MACHINE),
            ([NO_MACHINE | {"runner_id": None}], macos.Verdict.NO_MACHINE),
            ([RAN | {"conclusion": "failure"}], macos.Verdict.FAILED),
            ([RAN | {"conclusion": "cancelled"}], macos.Verdict.FAILED),
            ([NO_MACHINE | {"runner_id": 5}], macos.Verdict.FAILED),
            ([NO_MACHINE | {"steps": [{"conclusion": "cancelled"}]}], macos.Verdict.FAILED),
            ([NO_MACHINE | {"conclusion": "failure"}], macos.Verdict.FAILED),
            ([], macos.Verdict.FAILED),
            ([RAN, RAN], macos.Verdict.FAILED),
        ]:
            with self.subTest(jobs=jobs):
                self.assertIs(macos.verdict_of(jobs), verdict)


class Asked(unittest.TestCase):
    def test_what_is_sent_is_sent_as_json_and_the_answer_is_read(self):
        address = "repos/o/r/actions/runs/7"
        for body, more, text in [
            (None, [], None),
            ({"ref": "b"}, ["--method", "POST", "--input", "-"], '{"ref": "b"}'),
        ]:
            ran = subprocess.CompletedProcess([], 0, stdout='{"status": "queued"}')
            with (
                self.subTest(body=body),
                mock.patch.dict(os.environ, {"GITHUB_REPOSITORY": "o/r"}),
                mock.patch.object(macos.subprocess, "run", return_value=ran) as run,
            ):
                self.assertEqual(macos.asked("runs/7", body), {"status": "queued"})
                run.assert_called_once_with(["gh", "api", address, *more], input=text, stdout=subprocess.PIPE, text=True, check=True)


class Wait(unittest.TestCase):
    def waited(self, answers):
        """The status, what was said, what was asked for, and how often it paused."""
        said = io.StringIO()
        with (
            mock.patch.object(macos, "asked", side_effect=answers) as asked,
            mock.patch.object(macos.time, "sleep") as sleep,
            contextlib.redirect_stdout(said),
        ):
            status = macos.wait(7)
        return status, said.getvalue().splitlines(), [call.args[0] for call in asked.call_args_list], sleep.call_count

    def test_it_asks_until_the_run_has_ended(self):
        over = {"status": "completed", "html_url": ADDRESS}
        answers = [{"status": "queued"}, subprocess.CalledProcessError(1, "gh"), {"status": "in_progress"}, over, {"jobs": [RAN]}]
        status, said, asked, pauses = self.waited(answers)
        self.assertEqual((status, said[-1], pauses), (0, f"passed: {ADDRESS}", 3))
        self.assertEqual(asked, ["runs/7"] * 4 + ["runs/7/jobs"])

    def test_a_missing_machine_is_a_warning_and_a_failure_fails(self):
        over = {"status": "completed", "html_url": ADDRESS}
        for job, expected in [
            (NO_MACHINE, (0, [f"::warning::not tested on macOS, as GitHub had no machine: {ADDRESS}"])),
            (RAN | {"conclusion": "failure"}, (1, [f"::error::failed on macOS: {ADDRESS}"])),
        ]:
            with self.subTest(job=job):
                self.assertEqual(self.waited([over, {"jobs": [job]}])[:2], expected)


class Start(unittest.TestCase):
    def test_it_names_the_commit_and_the_run_and_gives_the_number(self):
        with tempfile.TemporaryDirectory() as folder:
            output = pathlib.Path(folder, "output")
            environment = {"GITHUB_SHA": "c0", "GITHUB_RUN_ID": "5", "GITHUB_OUTPUT": str(output)}
            started = {"workflow_run_id": 7, "html_url": ADDRESS}
            with (
                mock.patch.dict(os.environ, environment),
                mock.patch.object(macos, "asked", return_value=started) as asked,
                contextlib.redirect_stdout(io.StringIO()),
            ):
                macos.start("b")
            self.assertEqual(output.read_text(encoding="utf-8"), "run=7\n")
        body = {"ref": "b", "inputs": {"commit": "c0", "run": "5"}, "return_run_details": True}
        asked.assert_called_once_with("workflows/macos.yml/dispatches", body)


if __name__ == "__main__":
    unittest.main()
