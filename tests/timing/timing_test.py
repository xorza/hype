#!/usr/bin/env python3
"""What `timing.py` makes of the times that it is given."""

import math
import unittest

import timing


class Told(unittest.TestCase):
    def test_the_quantiles_are_those_of_the_tables(self):
        # Student's t at 0.975, as any table has it.
        for freedom, value in ((3, 3.182), (5, 2.571), (11, 2.201), (22, 2.074), (1000, 1.962)):
            self.assertAlmostEqual(timing.quantile(freedom), value, delta=0.03)

    def test_a_change_is_the_difference_of_the_means(self):
        # Means 2 and 5. Each side has a variance of 1, so 1 / 3 of its mean, and together 4 degrees of freedom.
        mean, half = timing.change([([1.0, 2.0, 3.0], [4.0, 5.0, 6.0])])
        self.assertEqual(mean, 3.0)
        self.assertAlmostEqual(half, timing.quantile(4) * math.sqrt(2 / 3))

    def test_programs_together_are_as_sure_as_their_number_makes_them(self):
        pair = ([1.0, 2.0, 3.0], [4.0, 5.0, 6.0])
        same = ([1.0, 2.0, 3.0], [1.0, 2.0, 3.0])
        mean, half = timing.change([pair, same])
        self.assertEqual(mean, 1.5)
        # Four variances of 1 / 3, and 8 degrees of freedom.
        self.assertAlmostEqual(half, timing.quantile(8) * math.sqrt(4 / 3) / 2)

    def test_times_that_never_differ_leave_no_doubt(self):
        self.assertEqual(timing.change([([1.0, 1.0], [2.0, 2.0])]), (1.0, 0.0))

    def test_a_line_is_in_percent(self):
        # 0.9 of the time, and a fiftieth more or less of that: 0.9 / 1.02 and 0.9 * 1.02.
        line = timing.told("fib", (math.log(0.9), math.log(1.02)))
        self.assertEqual(line.split(), ["fib", "-10.00%", "from", "-11.76", "to", "-8.20"])

    def test_a_bench_says_behind_a_zero_byte_what_it_found(self):
        self.assertEqual(timing.lines_of_bench("a print\n\0fib: fib of 25\n\0words: w\n"), ["fib: fib of 25", "words: w"])


if __name__ == "__main__":
    unittest.main()
