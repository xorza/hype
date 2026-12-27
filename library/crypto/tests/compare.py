#!/usr/bin/env python3
"""Holds `hype.crypto` to Go's `crypto`, on made inputs, and to Wycheproof's vectors.

    library/crypto/tests/compare.py <hype> <folder> [--seed <n>] [--rounds <n>]

`<hype>` is the compiler and `<folder>` where what is built and fetched is kept. It needs Go, curl and the network.
"""

import argparse
import pathlib
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers
import vectors


def hold(what, requests, answers, rights, places, wrong):
    before = wrong.count
    for request, answer, right, place in zip(requests, answers, rights, places):
        if not right(answer):
            wrong.add(f"{place}\n    {request}\n    gives {answer}")
    print(f"{what}: {len(requests)} asked, {wrong.count - before} wrong")
    assert requests, what


def asked_of_go(seed, rounds, folder):
    asked, answered = folder / "go.txt", folder / "answers.txt"
    subprocess.run(["go", "run", ".", seed, rounds, asked, answered], cwd=HERE / "compare/peer", check=True)
    requests, answers = (path.read_text().split("\n")[:-1] for path in (asked, answered))
    rights = [vectors.is_bytes(answer) for answer in answers]
    places = [f"line {number}, where Go gives {answer}" for number, answer in enumerate(answers, 1)]
    return asked, requests, rights, places


def asked_by_wycheproof(folder):
    asked = folder / "wycheproof.txt"
    requests, rights, places = zip(*vectors.all_requests(folder / "fetched"))
    asked.write_text("".join(f"{request}\n" for request in requests))
    return asked, requests, rights, places


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    arguments.add_argument("--seed", default="1")
    arguments.add_argument("--rounds", default="500")
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    program = folder / "ours"
    peers.build(given.hype, HERE / "compare/ours", program)

    with ThreadPoolExecutor() as pool:
        of_go = pool.submit(asked_of_go, given.seed, given.rounds, folder)
        of_wycheproof = pool.submit(asked_by_wycheproof, folder)
        both = [("Go", *of_go.result()), ("Wycheproof", *of_wycheproof.result())]
        answers = [pool.submit(peers.answers_of, program, asked) for _, asked, *_ in both]
        with peers.Wrong(folder) as wrong:
            for (what, _, requests, rights, places), answer in zip(both, answers):
                hold(what, requests, answer.result(), rights, places, wrong)
    sys.exit(wrong.count != 0)


if __name__ == "__main__":
    main()
