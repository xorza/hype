#!/usr/bin/env python3
"""Holds `hype.crypto` to Go's `crypto`, on made inputs, and to Wycheproof's vectors.

    tests/crypto/compare.py <hype> <folder> [--seed <n>] [--rounds <n>]

`<hype>` is the compiler and `<folder>` where what is built and fetched is kept. It needs Go, curl and the network.
"""

import argparse
import pathlib
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

import vectors

HERE = pathlib.Path(__file__).resolve().parent
SHOWN_MAX = 10


def answers_of(harness, requests):
    text = "".join(request + "\n" for request in requests)
    ran = subprocess.run([harness], input=text, stdout=subprocess.PIPE, text=True, check=True)
    answers = ran.stdout.split("\n")[:-1]
    assert len(answers) == len(requests), f"{len(answers)} answers to {len(requests)} requests"
    return answers


def held(what, requests, answers, rights, places):
    """How many of the answers are wrong."""
    wrong = 0
    for request, answer, right, place in zip(requests, answers, rights, places):
        if not right(answer):
            wrong += 1
            if wrong <= SHOWN_MAX:
                print(f"{place}\n    {request[:400]}\n    gives {answer[:400]}")
    print(f"{what}: {len(requests)} asked, {wrong} wrong")
    assert requests, what
    return wrong


def asked_of_go(seed, rounds, folder):
    asked, answered = folder / "requests.txt", folder / "answers.txt"
    subprocess.run(["go", "run", ".", seed, rounds, asked, answered], cwd=HERE / "peer", check=True)
    requests, answers = (path.read_text().split("\n")[:-1] for path in (asked, answered))
    rights = [vectors.is_bytes(answer) for answer in answers]
    places = [f"line {number}, where Go gives {answer[:400]}" for number, answer in enumerate(answers, 1)]
    return requests, rights, places


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    arguments.add_argument("--seed", default="1")
    arguments.add_argument("--rounds", default="500")
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    harness = folder / "harness"
    subprocess.run([given.hype.resolve(), "build", HERE / "harness", "--output", harness], check=True)

    with ThreadPoolExecutor() as pool:
        of_go = pool.submit(asked_of_go, given.seed, given.rounds, folder)
        of_wycheproof = pool.submit(lambda: list(zip(*vectors.all_requests(folder / "wycheproof"))))
        both = [("Go", *of_go.result()), ("Wycheproof", *of_wycheproof.result())]
        answers = [pool.submit(answers_of, harness, requests) for _, requests, _, _ in both]
        wrong = 0
        for (what, requests, rights, places), answer in zip(both, answers):
            wrong += held(what, requests, answer.result(), rights, places)
    sys.exit(wrong != 0)


if __name__ == "__main__":
    main()
