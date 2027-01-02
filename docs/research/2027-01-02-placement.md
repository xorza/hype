# What the place of code does to its time, 2027-01-02

For the [roadmap of generated code](../codegen-roadmap.md). Measured at `95f9ff4ed` on a high-end Intel laptop processor, held to one of its performance cores, an AMD laptop processor and an Apple one, each with another system. It is why [`tests/timing`](../../tests/AGENTS.md) builds each program in many orders.

## What others do

- **Changing the order of a program's object files** changed what `-O3` is worth over `-O2` [from 0.92 to 1.10](https://doi.org/10.1145/1508244.1508275) for one benchmark of SPEC, and made programs up to [57% slower](https://people.cs.umass.edu/~emery/pubs/stabilizer-asplos13.pdf). Both papers conclude that a result is a mean over many orders.
- **Stabilizer moves code, stack and heap while a program runs**, every half second, so that one run is such a mean. It costs 6.7% at the median and holds to its own compiler and system.
- **Go's linker puts the functions in a random order by a seed**, [`-randlayout`](https://github.com/golang/go/blob/master/src/cmd/link/internal/ld/data.go), and its [`bent`](https://github.com/golang/benchmarks/blob/master/cmd/bent/configs/configurations-random.toml) builds each benchmark anew for each run, with another seed.
- **LLVM's linker has two options**, [`--shuffle-sections` and `--randomize-section-padding`](https://github.com/llvm/llvm-project/blob/main/lld/docs/ld.lld.1). The second keeps the order and puts padding before one section in 16.
- **BOLT may get a tool that gives the functions of two programs [the same places](https://github.com/llvm/llvm-project/issues/148042)**, for who finds many builds tedious. That compares two programs at one place, which may be a bad one for either.

An order by a seed is all that Hype needs: every function begins at a multiple of 16 bytes, so a new order moves it within a line of the cache and among the pages as well.

## What the place alone changes

12 random orders of the same functions. Each program ran 5 times in each, a check of the compiler 3 or 4 times, in random turns. A bench counts as the median of its tenth of a second. In percent, the spread as one standard deviation:

| | Of a run, Intel | Of a place, Intel | Of a place, AMD | Of a place, Apple |
|---|---:|---:|---:|---:|
| Check of the compiler | 0.1 | 0.3 | 0.4 | 0.0 |
| Sum of bytes | 1.2 | 0.4 | **31** | 0.0 |
| A log to `text` | 0.7 | 0.0 | **13** | 0.6 |
| Sieve | 0.8 | 0.0 | **9.1** | **2.9** |
| Product of matrices | 0.5 | 0.1 | **7.9** | 0.1 |
| Hash of words | 1.3 | 0.8 | **4.0** | 0.0 |
| A log from JSON | 0.9 | 0.0 | 1.8 | 0.3 |
| Heap sort | 0.7 | 0.0 | 1.5 | 0.3 |
| The 13 others, the most of any | 4.0 | 0.6 | 1.2 | 1.2 |

- **A place is good or bad, with little between.** On AMD the sum of bytes takes either 1.00 or 2.00 times as long, a log to `text` once in 12 orders 1.60 times, the matrices twice 1.23 times and the sieve four times 1.21 times. On Apple the sieve takes 1.11 times as long in one order of 12.
- **That is how earlier numbers came about.** One order in nine made [a loop of matrices 27% slower](2026-12-29-branches.md) on Apple.
- **So the Intel machine hides what the others show**, and a change that is measured on it alone may cost others much.
- **On AMD it is where the loop begins within 64 bytes that decides**, and the same in all 12 orders:

| Begins at | Sum of bytes, a loop of 24 bytes | Sieve, a loop of 30 bytes |
|---:|---:|---:|
| 0 | 1.00 | 1.00 to 1.01 |
| 16 | 1.00 | 1.01 |
| 32 | 1.00 | **1.21** |
| 48, so it lies on two lines | **2.00** | **1.22** |

- **A loop that could lie on one line and lies on two pays for it**, as that processor keeps what it decoded by lines of 64 bytes. Why the sieve is slow at 32 too is not known.
- **Loops begin at multiples of 16 bytes**, so each of these places is as likely as another. At multiples of 64 both loops would be at their best, which was not tried.

## How many orders a result needs

By the spreads above, the half width of the interval that holds the true change 95 times in 100, with one run of each order:

| Orders on each side | Check of the compiler, Intel | Mean of the ten kernels, Intel | The same, AMD |
|---|---:|---:|---:|
| 1 | 0.8% | 0.8% | 9.4% |
| 6 | 0.3% | 0.3% | 3.8% |
| 12 | 0.2% | 0.2% | 2.7% |
| 24 | 0.2% | 0.2% | 1.9% |

- **Time is as good as a count of cycles** where the programs take turns: a run of a bench spreads by 1.2% in ns and by 1.3% in cycles on Intel. So one clock serves all systems.
- **The mean of each kind is told with its interval**, and not by a limit for all, as the machines differ so much.

## The tool held to itself

One compiler given as both, with 12 orders each and the fastest of two runs of each, so that the true change is none:

| | Intel | AMD | Apple |
|---|---:|---:|---:|
| Check of the compiler | −0.3 to +0.2% | −0.5 to +0.5% | −0.2 to +0.1% |
| The ten kernels together | −0.5 to +0.9% | −1.6 to +4.1% | −0.9 to +1.6% |
| The benches of the library together | −0.5 to +0.1% | −1.2 to +0.5% | −0.1 to +0.1% |

- **Every interval holds zero**, as it has to. Apple's two lower ones are of the mean of the two runs.
- **The fastest run counts, and not the mean**: two of 24 single checks on AMD took 6% longer than the rest, and made the interval of the check four times as wide.

## What can go wrong

An order that is wrong would be seen at once, as a call would go elsewhere: the program of the ten kernels built in another order has to print the same. The same seed has to give the same bytes, and none the bytes of before.
