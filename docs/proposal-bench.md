# `hype bench`

A bench is written as a test is, times a closure, and is compared with an older build. Facts and sources are
[here](research/2026-12-24-c-musl-paths-case-bench.md#benches).

```
bench "a key is found" fn(heap: Heap, bench: Bench) {
    let map = filled(heap, 1000)
    bench.run(|| map.get(&hidden(7)))
}
```

```
$ cp build/x86_64-linux/mona.app.bench old.bench
$ hype bench --against old.bench
world.map: a key is found      12.4 ns ±1%   0 allocations   was 15.1 ns ±2%   0 allocations   -17.9%
world.map: a map is filled      8.31 us ±3%  9 allocations   was  8.29 us ±2%  9 allocations   no change that shows
```

## Decided one by one

- **The body prepares, and `bench.run(|| …)` is what is timed.** What the closure gives counts as used, so the work stays. As Rust's
  [`Bencher::iter`](https://doc.rust-lang.org/nightly/unstable-book/library-features/test.html) and Criterion. MoonBit takes a closure too, and a
  call, [`keep`](https://docs.moonbitlang.com/en/latest/language/benchmarks.html), for what stays. Refused: the whole body, by which what is prepared
  is timed; a loop, as Go's `b.Loop()`, for which the compiler needs a rule about that loop. Cost: one more parameter in each bench.
- **`bench.run_on(|| made(heap), |list| list.sort())` makes an input for each call**, 1,000 at most before a run, and gives it as a `&mut`. Neither
  making nor ending them is timed. As Criterion's and [Divan's](https://docs.rs/divan/latest/divan/struct.Bencher.html). Refused: the clock stopped
  and started, as Go's, two readings a call; nothing, by which a list is sorted once and then found sorted. Cost: a second function, and memory.
- **Each number has its spread**, `±1%`: the median of ten lies between the second and the ninth 98 times in 100, and the farther of the two is told,
  in whole percents rounded up, with one digit below 1%. As [benchstat](https://pkg.go.dev/golang.org/x/perf/cmd/benchstat). So one sees whether "no
  change that shows" says much. Refused: the largest change that is not ruled out, one number where none is found. Cost: a wider table.
- **Beside the time stands how many allocations a call made**, a request for more room counted too, by a counter in the heap that `hype bench` builds
  with. Where calls differ it has one digit after its point. Refused: an option, as Go's `-benchmem`, by which who does not ask does not see it. Cost:
  a bench that allocates takes a little longer than the program does.
- **`--against <executable>` runs an older build and this one in turns.** Refused: numbers kept from the last run, as Criterion's, by which a warm
  processor reads as a slower program; no comparison, by which people read noise. Cost: the older executable is kept by whoever wants it.
- **A function under a marker is refused**, as for a test.

## Mine, to be refused

- **What a bench takes and uses is what `main` may, and a `Bench`**, of `std.bench`. No made values, as a [test](proposal-property-tests.md) has: one
  name would have the times of many inputs. `run` and `run_on` take the `Bench` itself, so a second call does not compile, and a bench that ends
  without one has failed. Refused: a `&mut Bench`, which the closure could not use too.
- **`run` reads the system's clock itself**, so no bench declares `Clock` for it, and one with a clock of its own in the place is timed right.
- **`hidden(x)` of `std.bench` is `x`, of which the compiler knows nothing**, so an argument that is a constant is not computed beforehand. It serves
  benches alone: no safety may rest on it.
- **The closure is itself hidden from the compiler**, so it is called through its table and nothing of it is computed once for all calls. That call,
  and the end of what the closure gives, are in the time. Refused: the call's time taken away, which can give less than nothing.
- **What is timed does not wait**, as nothing waits in a plain closure. An `async` bench may prepare.
- **A bench is ten turns, each a process of its own**: a tenth of a second not counted, then a tenth of runs, each of as many calls as take a
  millisecond, one at least. So it takes 2 s, and 4 s with `--against`, whose builds take turns as old, new, new, old. A bench that runs for 60 s is
  named, as a test is. One bench runs at a time, so there is no `--jobs`. `--only <text>` picks some, as for a test.
- **A turn counts as one number, its median**, and what is printed is the median of the ten. Refused: the mean, which another program moves; the least
  alone, which hides a bench that varies by itself; every run as a number, by which what differs between two processes reads as a change.
- **A change is told where the Mann-Whitney test of ten turns against ten finds one at 1 in 1,000**, and is else "no change that shows".
  [benchstat](https://pkg.go.dev/golang.org/x/perf/cmd/benchstat) asks for ten at least. At its 1 in 20, a suite of 40 benches reports two changes
  that are none. Cost: a function that only moved in the executable may be told as changed, as it did change its time.
- **A time has three digits that count, `0.254 ns`, `8.31 us`**, in the units of `Duration`. A change has one digit after its point, and more where it
  would else read as zero.
- **`--against` names one executable, so one package**: where several have benches it is an error that names them. The path is from the folder the
  command was given. The file that this build writes is an error, told before it is built.
- **A bench that the older build has not is printed with `new`**, and those only it has are named in one line at the end. So a renamed one is both.
- **The status is 1 where a bench failed**, and 0 else, a slower one too.
- **`hype check` checks a bench, `hype test` does not run it, and no program holds it.** `bench` in a condition is whether they are built, as `test`
  is. In a build one of the two holds at most, so a helper of both is under `@when(test || bench)`.
- **The executable is `build/<target>/<name>.bench`**, by the package's whole name. Its one argument is a bench's name, and with none it prints its
  names. A turn's median and its allocations go to the standard output, on a line that starts with a zero byte. One that prints no such line is an
  error that says to build it again.
- **How many bytes were asked for is not told**, until someone wants it.

The compiler in Rust reads a `bench` and leaves it out, as it does a file with `async`, and knows the names that `std.bench` declares. There `hidden`
does nothing. So `core`, `std` and the compiler may have benches.

## Batches

1. The item and the condition in both parsers, `fmt`, `ide` and the grammars of `editors/`, with cases in `tests/syntax/`.
2. `std.bench` and the turns, with the median, the spread, the allocations, the rounding and the report held to exact values.
3. `--against`, the test held to a table of exact chances.
4. `DESIGN.md` and the driver's `AGENTS.md` take the rules over.
