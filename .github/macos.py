#!/usr/bin/env python3
"""Starts `macos.yml` and says how it ended, which the job `macos` of `ci.yml` is then judged by.

`start <branch>` has it run on the commit and by the compiler of this run, and gives its number as the output `run`.
`wait <run>` ends when it does. Where GitHub had no machine for it, that is a warning.

Both ask GitHub by `gh`, with the token in `GH_TOKEN`, and have no limit of their own but that of the job.
"""

import argparse
import enum
import json
import os
import subprocess
import sys
import time

PAUSE_S = 30


class Verdict(enum.Enum):
    PASSED = enum.auto()
    NO_MACHINE = enum.auto()
    FAILED = enum.auto()


def verdict_of(jobs):
    """Of the jobs of a run that ended, as GitHub gives them. A job that waits for a machine in vain is `cancelled`, as is one that is stopped, but has none and did nothing."""
    if len(jobs) != 1:
        return Verdict.FAILED
    [job] = jobs
    if job["conclusion"] == "success":
        return Verdict.PASSED
    if job["conclusion"] == "cancelled" and not job["runner_id"] and not job["steps"]:
        return Verdict.NO_MACHINE
    return Verdict.FAILED


def asked(path, body=None):
    command = ["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/actions/{path}"]
    given = None
    if body is not None:
        command += ["--method", "POST", "--input", "-"]
        given = json.dumps(body)
    run = subprocess.run(command, input=given, stdout=subprocess.PIPE, text=True, check=True)
    return json.loads(run.stdout)


def start(branch):
    inputs = {"commit": os.environ["GITHUB_SHA"], "run": os.environ["GITHUB_RUN_ID"]}
    started = asked("workflows/macos.yml/dispatches", {"ref": branch, "inputs": inputs, "return_run_details": True})
    print(started["html_url"])
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        output.write(f"run={started['workflow_run_id']}\n")


def ended(number):
    """The run once it has ended, and its jobs. What GitHub does not answer is asked again."""
    while True:
        try:
            run = asked(f"runs/{number}")
            if run["status"] == "completed":
                return run, asked(f"runs/{number}/jobs")["jobs"]
        except subprocess.CalledProcessError as error:
            print(f"asked again in {PAUSE_S} s: {error}", flush=True)
        time.sleep(PAUSE_S)


def wait(number):
    """The status to end with."""
    run, jobs = ended(number)
    match verdict_of(jobs):
        case Verdict.PASSED:
            print(f"passed: {run['html_url']}")
            return 0
        case Verdict.NO_MACHINE:
            print(f"::warning::not tested on macOS, as GitHub had no machine: {run['html_url']}")
            return 0
        case Verdict.FAILED:
            print(f"::error::failed on macOS: {run['html_url']}")
            return 1


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("start").add_argument("branch")
    commands.add_parser("wait").add_argument("run", type=int)
    given = parser.parse_args()
    if given.command == "start":
        start(given.branch)
    else:
        sys.exit(wait(given.run))


if __name__ == "__main__":
    main()
