#!/usr/bin/env python3
"""Holds the functions of `core`'s floats to MPFR: each gives the exact result, rounded once.

    library/core/tests/elementary.py <hype> <folder> [--seed <n>] [--rounds <n>] [--only <function>] [--each] [--jobs <n>]

`<hype>` is the compiler and `<folder>` where what is built and fetched is kept. Each function of each type is asked of `<n>` numbers of each kind, and of as many
of CORE-MATH's lists of the hardest. `--each` asks one of an `f32` of the 2^32 there are, which takes some ten minutes of one processor a function.
It needs curl, the network and `libmpfr`, which GCC needs too.
"""

import argparse
import array
import ctypes
import ctypes.util
import dataclasses
import math
import pathlib
import random
import struct
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers

# INRIA's own server turns most who ask away. This copy is of those who write Principia, who follow it.
CORE_MATH = "mockingbirdnest/core-math/5dd63f1ba80eb17488e0e43558269a4c61d1aca9"

OF_ONE = ["exp", "ln", "log2", "log10", "sin", "cos", "tan", "asin", "acos", "atan"]
OF_TWO = ["pow", "atan2", "remainder"]
# What it is called elsewhere, where that is another name.
IN_MPFR = {"ln": "log", "remainder": "fmod"}
IN_CORE_MATH = {"ln": "log"}
PIECE = 1 << 24


@dataclasses.dataclass(frozen=True)
class Kind:
    """A type of floats, by the bits of its fraction and of its exponent."""

    name: str
    code: str
    fraction: int
    exponent: int

    @property
    def bits(self):
        return 1 + self.exponent + self.fraction

    @property
    def largest(self):
        """The exponent of the largest."""
        return (1 << self.exponent - 1) - 1

    @property
    def smallest(self):
        """The exponent of the smallest above zero."""
        return 1 - self.largest - self.fraction


F16, F32, F64 = Kind("f16", "e", 10, 5), Kind("f32", "f", 23, 8), Kind("f64", "d", 52, 11)
KINDS = [F16, F32, F64]


class Number(ctypes.Structure):
    _fields_ = [("precision", ctypes.c_long), ("sign", ctypes.c_int), ("exponent", ctypes.c_long), ("limbs", ctypes.c_void_p)]


class Mpfr:
    """Computes in a type, each result the nearest and of two as near the even one."""

    def __init__(self, kind, function):
        library = ctypes.CDLL(ctypes.util.find_library("mpfr") or "libmpfr.so.6")
        number = ctypes.POINTER(Number)
        for name, given in [("init2", [number, ctypes.c_long]), ("set_emin", [ctypes.c_long]), ("set_emax", [ctypes.c_long])]:
            getattr(library, f"mpfr_{name}").argtypes = given
        self.set = library.mpfr_set_d
        self.set.argtypes = [number, ctypes.c_double, ctypes.c_int]
        self.get = library.mpfr_get_d
        self.get.argtypes, self.get.restype = [number, ctypes.c_int], ctypes.c_double
        self.subnormal = library.mpfr_subnormalize
        self.subnormal.argtypes = [number, ctypes.c_int, ctypes.c_int]
        self.compute = getattr(library, f"mpfr_{IN_MPFR.get(function, function)}")
        operands = 2 if function in OF_TWO else 1
        self.compute.argtypes = [number] * (1 + operands) + [ctypes.c_int]
        self.numbers = [Number() for _ in range(1 + operands)]
        for one in self.numbers:
            library.mpfr_init2(one, kind.fraction + 1)
        # MPFR has a number from a half to one, times the power.
        assert library.mpfr_set_emin(kind.smallest + 1) == 0
        assert library.mpfr_set_emax(kind.largest + 1) == 0

    def of(self, words):
        """The results for numbers that lie one after another, or two by two."""
        references = [ctypes.byref(one) for one in self.numbers]
        result = references[0]
        set_, get, subnormal, compute = self.set, self.get, self.subnormal, self.compute
        results = []
        if len(references) == 2:
            for x in words:
                set_(references[1], x, 0)
                subnormal(result, compute(result, references[1], 0), 0)
                results.append(get(result, 0))
        else:
            pairs = iter(words)
            for x, y in zip(pairs, pairs):
                set_(references[1], x, 0)
                set_(references[2], y, 0)
                subnormal(result, compute(result, references[1], references[2], 0), 0)
                results.append(get(result, 0))
        return results


def floats_of(kind, bits):
    size = kind.bits // 8
    whole = b"".join(each.to_bytes(size, "little") for each in bits)
    return struct.unpack(f"<{len(bits)}{kind.code}", whole)


def bits_of(kind, values):
    size = kind.bits // 8
    whole = struct.pack(f"<{len(values)}{kind.code}", *values)
    return [int.from_bytes(whole[at:at + size], "little") for at in range(0, len(whole), size)]


class Made:
    """Numbers of a type, by their bits."""

    def __init__(self, kind, function, seed):
        self.kind = kind
        self.random = random.Random(f"{seed}:{kind.name}:{function}")

    def bits(self, value):
        """Of the nearest there is."""
        try:
            return bits_of(self.kind, [value])[0]
        except OverflowError:
            return bits_of(self.kind, [math.copysign(math.inf, value)])[0]

    def any(self):
        return self.random.getrandbits(self.kind.bits)

    def size(self, low, high):
        """One of either sign from `2^low` to `2^high`, each power as likely."""
        value = math.ldexp(1 + self.random.random(), self.random.randint(low, high - 1))
        return self.bits(self.random.choice([value, -value]))

    def between(self, low, high):
        return self.bits(self.random.uniform(low, high))

    def beside(self, value, most):
        """One at most `most` floats beside `value`."""
        return max(self.bits(value) + self.random.randint(-most, most), 0)

    def whole(self, bits):
        return self.random.getrandbits(bits) | 1

    def of_one(self, function):
        """A maker for each kind of number that a function of one takes."""
        kind, fraction = self.kind, self.kind.fraction
        most = min(kind.largest, 1000)
        makers = [self.any, lambda: self.size(-fraction - 8, min(fraction, 12))]
        if function == "exp":
            makers += [
                lambda: self.between((kind.smallest - 2) * math.log(2), (1 - kind.largest) * math.log(2)),
                lambda: self.between((kind.largest - 1) * math.log(2), (kind.largest + 1.1) * math.log(2)),
            ]
        elif function in ["ln", "log2", "log10"]:
            makers += [
                lambda: self.beside(1.0, 1 << self.random.randint(1, fraction)),
                lambda: self.beside(math.ldexp(1.0, self.random.randint(-most, most)), 4),
                lambda: self.beside(10.0 ** self.random.randint(-4, min(int(kind.largest * math.log10(2)), 22)), 2),
            ]
        elif function in ["sin", "cos", "tan"]:
            makers += [
                lambda: self.beside(math.pi / 2 * self.random.getrandbits(self.random.randint(1, min(fraction, 40))), 2),
                lambda: self.size(0, kind.largest),
            ]
        elif function in ["asin", "acos"]:
            makers += [lambda: self.beside(1.0, 1 << self.random.randint(1, fraction)), lambda: self.between(-1, 1)]
        return makers

    def of_two(self, function):
        """A maker for each kind of pair."""
        kind, fraction, some = self.kind, self.kind.fraction, self.random
        half = fraction // 2
        makers = [
            lambda: (self.any(), self.any()),
            lambda: (self.size(-8, 8) & ~(1 << kind.bits - 1), self.size(-4, 5)),
        ]
        if function == "pow":
            makers += [
                lambda: self.power_at(some.uniform(kind.smallest - 1, 2 - kind.largest)),
                lambda: self.power_at(some.uniform(kind.largest - 1, kind.largest + 1.1)),
                # Exact, or in the middle between two.
                lambda: (self.bits(some.choice([1, -1]) * self.whole(half + 1)), self.bits(some.choice([2.0, 3.0, 4.0, 0.5, 1.5, -1.0]))),
                lambda: (self.beside(1.0, 1 << some.randint(1, fraction)), self.size(0, min(fraction, 40))),
            ]
        elif function == "atan2":
            makers += [
                lambda: (self.size(-fraction - 8, 1), self.size(-1, 2)),
                # The quotient is in the middle between two that are subnormal, or beside that.
                lambda: self.flat_pair(self.whole(some.randint(1, half)), self.whole(some.randint(1, half))),
                # As it is just below the first that is not subnormal.
                lambda: self.flat_pair((2 << fraction) - self.whole(2), 1),
            ]
        else:
            makers += [
                lambda: (self.size(-kind.largest + 1, kind.largest), self.size(-kind.largest + 1, kind.largest)),
                lambda: (some.getrandbits(kind.bits - 1), some.getrandbits(fraction)),
                lambda: (self.bits(self.whole(half) * self.whole(half)), self.bits(self.whole(some.randint(1, half)))),
            ]
        return makers

    def power_at(self, exponent):
        """A pair whose power is about `2^exponent`."""
        x = math.ldexp(1 + self.random.random(), self.random.randint(-8, 8))
        return self.bits(x), self.bits(exponent / math.log2(x)) if x != 1 else 0

    def flat_pair(self, quotient, by):
        """A pair whose quotient is `quotient` halves of the smallest above zero, or beside that. `quotient * by` is a float."""
        kind, some = self.kind, self.random
        up = some.randint(1, kind.largest - by.bit_length())
        y = math.ldexp(quotient * by, up + kind.smallest - 1)
        return self.bits(y) + some.choice([-1, 0, 0, 1]), self.bits(math.ldexp(by, up))


def hardest(kind, function, folder, count, made):
    """Those that CORE-MATH lists, `count` of them."""
    if kind == F16 or kind == F32 and function not in ["atan2", "pow"] or function == "remainder":
        return []
    name = IN_CORE_MATH.get(function, function)
    file = f"{name}{'f' if kind == F32 else ''}.wc"
    path = folder / f"fetched/{file}"
    said = (line.partition("#")[0].strip() for line in path.read_text().splitlines())
    # A line of `acos.wc` says that it had duplicates.
    lines = [line for line in said if line and "duplicates" not in line]
    if len(lines) > count:
        lines = made.random.sample(lines, count)
    # One of the NaNs is written `snan`.
    read = lambda word: math.nan if "nan" in word else float.fromhex(word)
    return [bits for line in lines for bits in bits_of(kind, [read(word) for word in line.split(",")])]


def fetch_hardest(folder):
    for function in [*OF_ONE, "atan2", "pow"]:
        name = IN_CORE_MATH.get(function, function)
        for bits, file in [(64, name), (32, f"{name}f")]:
            if bits == 64 or function in ["atan2", "pow"]:
                url = f"https://raw.githubusercontent.com/{CORE_MATH}/src/binary{bits}/{name}/{file}.wc"
                peers.fetch(url, folder / f"fetched/{file}.wc")


def asked_of(kind, function, folder, seed, rounds):
    """The bits of all that a function is asked."""
    made = Made(kind, function, seed)
    if kind == F16 and function in OF_ONE:
        return range(1 << 16)
    if function in OF_ONE:
        asked = [make() for make in made.of_one(function) for _ in range(rounds)]
    else:
        asked = [bits for make in made.of_two(function) for _ in range(rounds) for bits in make()]
    return asked + hardest(kind, function, folder, rounds, made)


def results_of(program, kind, function, asked):
    given = array.array("Q", asked)
    if sys.byteorder == "big":
        given.byteswap()
    ran = subprocess.run([program, kind.name, function], input=given.tobytes(), stdout=subprocess.PIPE, check=True)
    results = array.array("Q", ran.stdout)
    if sys.byteorder == "big":
        results.byteswap()
    return results


def compared(program, kind, function, asked):
    """How many were asked, and a line for each that is wrong."""
    operands = 2 if function in OF_TWO else 1
    results = results_of(program, kind, function, asked)
    count = len(asked) // operands
    assert len(results) == count, f"{len(results)} results of {count} {function} of {kind.name}"
    given = floats_of(kind, asked)
    right = Mpfr(kind, function).of(given)
    wrong = []
    for at, (result, exact) in enumerate(zip(floats_of(kind, results), right)):
        is_same = result == exact and (result != 0 or math.copysign(1, result) == math.copysign(1, exact))
        if not is_same and (result == result or exact == exact):
            of = ", ".join(each.hex() for each in given[at * operands:(at + 1) * operands])
            wrong.append(f"{function} of {kind.name} {of}: {result.hex()}, not {exact.hex()}")
    return count, wrong


def one_of_all(program, folder, seed, rounds, kind, function):
    return compared(program, kind, function, asked_of(kind, function, folder, seed, rounds))


def one_piece(program, function, first):
    """Those of an `f32` from the bits `first` on. What the program cannot tell itself is asked of MPFR."""
    ran = subprocess.run([program, "each", function, str(first), str(PIECE)], stdout=subprocess.PIPE, check=True)
    return PIECE, compared(program, F32, function, array.array("Q", ran.stdout))[1]


def main():
    given = argparse.ArgumentParser()
    given.add_argument("hype", type=pathlib.Path)
    given.add_argument("folder", type=pathlib.Path)
    given.add_argument("--seed", default="1")
    given.add_argument("--rounds", type=int, default=200_000)
    given.add_argument("--only", choices=[*OF_ONE, *OF_TWO])
    given.add_argument("--each", action="store_true")
    given.add_argument("--jobs", type=int)
    args = given.parse_args()
    args.folder.mkdir(parents=True, exist_ok=True)
    program = args.folder.resolve() / "elementary"
    peers.build(args.hype, HERE / "elementary", program)
    functions = [args.only] if args.only else [*OF_ONE, *OF_TWO]
    with ProcessPoolExecutor(args.jobs) as pool, peers.Wrong(args.folder) as wrong:
        if args.each:
            asked = [
                (f"{function} of f32", pool.submit(one_piece, program, function, first))
                for function in functions
                if function in OF_ONE
                for first in range(0, 1 << 32, PIECE)
            ]
        else:
            fetch_hardest(args.folder)
            asked = [
                (f"{function} of {kind.name}", pool.submit(one_of_all, program, args.folder, args.seed, args.rounds, kind, function))
                for function in functions
                for kind in KINDS
            ]
        counts = {}
        for name, one in asked:
            count, found = one.result()
            counts[name] = counts.get(name, 0) + count
            for text in found:
                wrong.add(text)
        for name, count in counts.items():
            print(f"{name}: {count}")
    sys.exit(1 if wrong.count else 0)


if __name__ == "__main__":
    main()
