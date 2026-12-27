# What searches and elementary functions of `core` take, 2026-12-27

One thread on a high-end laptop processor of x86-64, by the benches of `std.bench`: `hype bench library/std --only <text>`.

## Searches

100,000 values of 64 bytes, each found once by its number, in no order.

| | for each |
| --- | --- |
| `Map` | 9.5 ns |
| `OrderedMap` | 82 ns |
| `SlotMap`, by id | 2.9 ns |

## Elementary functions

The mean of 1,000 numbers of a range, in no order, less the 1.6 ns that the loop and the call take by themselves. The ranges are in `bench/floats.hype`.

| | `f32` | `f64` |
| --- | --- | --- |
| `exp` | 5.9 ns | 13 ns |
| `ln`, `log2`, `log10` | 5.4 to 6.8 ns | 29 ns |
| `pow` | 16 ns | 48 ns |
| `sin`, `cos`, `tan` | 6.0 to 7.1 ns | 24 to 33 ns |
| `asin`, `acos` | 6.2 to 6.4 ns | 54 to 56 ns |
| `atan`, `atan2` | 7.1 to 8.0 ns | 50 to 65 ns |

An `f64` whose first step cannot tell which way it rounds goes through the second. Of a million numbers evenly over the same ranges, each timed three
times and the least taken:

| | how many | each |
| --- | --- | --- |
| `exp`, `ln`, `log2`, `log10` | 34 to 46 | 5.7 to 7.7 µs |
| `pow` | 155 | 12 to 13 µs |
| the others | 34 to 58 | 15 to 17 µs |
