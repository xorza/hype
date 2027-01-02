#!/usr/bin/env python3
"""What a change of the compiler does to the time of the code that it makes, whatever the place of that code.

Each of the two compilers builds the same programs several times, each time with the functions in another order, and all of these run in random turns. What is told is the mean over the orders, and the interval that holds the true change 95 times in 100.
"""

import argparse
import ctypes
import json
import math
import os
import pathlib
import random
import re
import shutil
import statistics
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
SUFFIX = ".exe" if os.name == "nt" else ""
DRIVER = "compiler/hype/driver"

# By package, the benches that count: all, or those of the names here.
KERNELS = {"tests/kernels": None}
LIBRARY = {
    "library/image": ["a PNG is read", "a JPEG is read"],
    "library/compress": ["1 MB of a log is packed", "1 MB of a log is unpacked"],
    "library/serial": ["10,000 lines of a log from JSON", "10,000 lines of a log to `text`"],
    "library/linear": ["1000 places by a matrix"],
    "library/crypto": ["P-256 by a point"],
}
CHECK = "a check of the compiler"


def quantile(freedom):
    """How many standard errors from the mean 95 values in 100 of Student's t lie, by the first terms of its expansion about the normal one: right to 0.03 from 3 degrees on."""
    z = statistics.NormalDist().inv_cdf(0.975)
    first = (z**3 + z) / 4
    second = (5 * z**5 + 16 * z**3 + 3 * z) / 96
    third = (3 * z**7 + 19 * z**5 + 17 * z**3 - 15 * z) / 384
    return z + first / freedom + second / freedom**2 + third / freedom**3


def change(pairs):
    """The mean change of some programs and the half width of its interval, both as logarithms. A pair holds the logarithms of the times of one program, one an order, by the older compiler and by the newer. By Welch, as the two may spread differently."""
    parts = [statistics.variance(times) / len(times) for pair in pairs for times in pair]
    freedoms = [len(times) - 1 for pair in pairs for times in pair]
    mean = statistics.mean(statistics.mean(newer) - statistics.mean(older) for older, newer in pairs)
    if not any(parts):
        return mean, 0.0
    freedom = sum(parts) ** 2 / sum(part**2 / of for part, of in zip(parts, freedoms))
    return mean, quantile(freedom) * math.sqrt(sum(parts)) / len(pairs)


def told(name, found):
    """A line of the table: `found` in percent."""
    mean, half = found
    percent = [100 * math.expm1(at) for at in (mean - half, mean, mean + half)]
    return f"{name[:52]:54}{percent[1]:+7.2f}%  from {percent[0]:+.2f} to {percent[2]:+.2f}"


def fast_core():
    """One of the processors of the highest clock, and not the first, which the system's own work goes to. `None` where the system does not say."""
    clocks = {}
    for cpu in pathlib.Path("/sys/devices/system/cpu").glob("cpu[0-9]*"):
        clock = cpu / "cpufreq/cpuinfo_max_freq"
        if clock.exists():
            clocks[int(cpu.name[3:])] = int(clock.read_text())
    fastest = [cpu for cpu, clock in clocks.items() if clock == max(clocks.values())]
    return max(fastest, default=None)


def started(command):
    """`command` as it is started: on one core where the system can hold it there."""
    core = fast_core() if sys.platform == "linux" else None
    return ["taskset", "-c", str(core), *command] if core is not None else command


def output(command, **options):
    done = subprocess.run(started(command), capture_output=True, encoding="utf-8", cwd=ROOT, **options)
    if done.returncode:
        sys.exit(f"{command} ended with {done.returncode}:\n{done.stdout}{done.stderr}")
    return done


def lines_of_bench(text):
    """What a bench executable says of itself stands behind a zero byte."""
    return [line[1:] for line in text.split("\n") if line.startswith("\0")]


def call_ns(executable, bench):
    """What a call took in one turn of a bench."""
    return float(lines_of_bench(output([executable, bench]).stdout)[0].split()[0])


def cycles(command, env):
    """The processor's cycles that a program took from its start to its end."""
    if sys.platform == "linux":
        said = output(["perf", "stat", "-x;", "-e", "cycles:u", *command], env=dict(env, LC_ALL="C")).stderr
        return next(float(line.split(";")[0]) for line in said.split("\n") if re.match(r"\d+;", line))
    if sys.platform == "darwin":
        said = output(["/usr/bin/time", "-l", *command], env=env).stderr
        return float(re.search(r"(\d+)  cycles elapsed", said)[1])
    child = subprocess.Popen(command, stdout=subprocess.DEVNULL, cwd=ROOT, env=env)
    if child.wait():
        sys.exit(f"{command} ended with {child.returncode}")
    taken = ctypes.c_ulonglong()
    handle = ctypes.c_void_p(int(child._handle))
    assert ctypes.windll.kernel32.QueryProcessCycleTime(handle, ctypes.byref(taken))
    return float(taken.value)


class Build:
    """What one compiler made with the functions in one order."""

    def __init__(self, compiler, order, folder, packages, with_driver):
        self.folder = folder
        folder.mkdir(parents=True, exist_ok=True)
        for package in packages:
            written = ROOT / "build"
            for old in written.glob("*/*.bench*"):
                shutil.rmtree(old) if old.is_dir() else old.unlink()
            subprocess.run([compiler, "bench", package, "--placement", str(order)], cwd=ROOT, check=True)
            (made,) = written.glob("*/*.bench" + SUFFIX)
            shutil.move(made, self.executable(package))
        if with_driver:
            driver = self.executable(DRIVER)
            subprocess.run([compiler, "build", DRIVER, "--placement", str(order), "--output", driver], cwd=ROOT, check=True)
            # Its debug file is several times as large, and there are as many as orders.
            for beside in folder.iterdir():
                if beside.name.startswith(DRIVER.replace("/", ".")) and beside != driver:
                    shutil.rmtree(beside) if beside.is_dir() else beside.unlink()

    def executable(self, package):
        return self.folder / (package.replace("/", ".") + SUFFIX)

    def benches(self, package, wanted):
        """Those of the package that count, by the names that the executable has for them, a module's before each."""
        names = lines_of_bench(output([self.executable(package)]).stdout)
        found = [name for name in names if wanted is None or name.split(": ", 1)[1] in wanted]
        assert found and (wanted is None or len(found) >= len(wanted)), f"{package} has other benches: {names}"
        return found

    def time(self, program):
        package, bench = program
        if package != DRIVER:
            return call_ns(self.executable(package), bench)
        nothing = self.folder / "nothing"
        shutil.rmtree(nothing, ignore_errors=True)
        return cycles([self.executable(DRIVER), "check", DRIVER], dict(os.environ, HYPE_CACHE=str(nothing)))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("older", type=pathlib.Path, help="the compiler before the change")
    parser.add_argument("newer", type=pathlib.Path, help="the compiler with it")
    parser.add_argument("folder", type=pathlib.Path, help="where what is built is kept, which is emptied")
    parser.add_argument("--orders", type=int, default=12, help="how many orders of the functions each builds: 12")
    parser.add_argument("--rounds", type=int, default=2, help="how often each of these runs, of which the fastest counts: 2")
    parser.add_argument("--only", choices=["check", "kernels", "library"], action="append", help="what is timed: all three where none is named")
    given = parser.parse_args()
    if given.orders < 4:
        parser.error("fewer than 4 orders say nothing of how much they differ")
    folder = given.folder.resolve()
    shutil.rmtree(folder, ignore_errors=True)
    kinds = given.only or ["check", "kernels", "library"]
    packages = {**(KERNELS if "kernels" in kinds else {}), **(LIBRARY if "library" in kinds else {})}

    sides = []
    for side, compiler in enumerate([given.older.resolve(), given.newer.resolve()]):
        # No order is of both, or one that suits one program would be told as the compiler's.
        orders = range(1 + side * given.orders, 1 + (side + 1) * given.orders)
        sides.append([Build(compiler, order, folder / f"{side}.{order}", packages, "check" in kinds) for order in orders])

    programs = [(package, bench) for package, wanted in packages.items() for bench in sides[0][0].benches(package, wanted)]
    if "check" in kinds:
        programs.append((DRIVER, CHECK))
    turns = [(program, side, nth) for program in programs for side in (0, 1) for nth in range(given.orders)] * given.rounds
    random.Random(1).shuffle(turns)
    times = {program: [[[] for _ in range(given.orders)] for _ in (0, 1)] for program in programs}
    for program, side, nth in turns:
        times[program][side][nth].append(math.log(sides[side][nth].time(program)))
    (folder / "times.json").write_text(json.dumps([{"program": program, "logs": times[program]} for program in programs]))

    # What else the machine does only adds to a time.
    fastest = {program: [[min(order) for order in side] for side in times[program]] for program in programs}
    for program in programs:
        print(told(program[1], change([fastest[program]])))
    for kind, of in (("the ten kernels together", KERNELS), ("the benches of the library together", LIBRARY)):
        pairs = [fastest[program] for program in programs if program[0] in of]
        if pairs:
            print(told(kind, change(pairs)))


if __name__ == "__main__":
    main()
