# The time and the memory of a check of the compiler

A check of `compiler/hype/driver` on one core of a laptop, x86-64 Linux, on 2026-12-27.

| `hype` | Instructions | Peak |
| --- | --- | --- |
| each body with its tables of lists, copied and interned again for an instance | 30.47 · 10⁹ | 500 MiB |
| operands and cases in plain lists, an instance written over a copy of them | 30.13 · 10⁹ | 476 MiB |
| each finished body copied to lists of its size | 30.38 · 10⁹ | 417 MiB |
| the impls of a trait found by what their type is outermost | 27.75 · 10⁹ | 418 MiB |

With 262,144 instances, `fn g[T](x: &T)` that calls itself with two structs of `T` is refused with 1,025 MiB in use, and with
1,048,576 it was with 4,807.

| `bootstrap-c`, a release build | Time |
| --- | --- |
| instances in lists, the program's data laid out for each constant | 27.4 s |
| instances found by hash, the data laid out once | 1.7 s |
