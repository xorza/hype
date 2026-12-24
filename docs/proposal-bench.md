# `hype bench`

A bench is written as a test is, times a closure, and is compared with an older build. Facts and sources are
[here](research/2026-12-24-c-musl-paths-case-bench.md#benches).

```
bench "a key is found" fn(heap: Heap, bench: &mut Bench) {
    let map = filled(heap, 1000)
    bench.run(|| map.get(&bench.hidden(7)))
}
```

```
$ cp build/x86_64-linux/app.bench old.bench
$ hype bench --against old.bench
world.map: a key is found      12.4 ns   was 15.1 ns   -17.9%
world.map: a map is filled      8.31 µs  was  8.29 µs  no change that shows
```

## Decided one by one

- **The body prepares, and `bench.run(|| …)` is what is timed.** What the closure gives counts as used, so the work stays. As Rust's
  [`Bencher::iter`](https://doc.rust-lang.org/nightly/unstable-book/library-features/test.html), Criterion and MoonBit. Refused: the whole body, by
  which what is prepared is timed; a loop, as Go's `b.Loop()`, for which the compiler needs a rule about that loop. Cost: one more parameter in each
  bench.
- **`--against <executable>` runs an older build and this one in turns.** Refused: numbers kept from the last run, as Criterion's, by which a warm
  processor reads as a slower program; no comparison, by which people read noise. Cost: the older executable is kept by whoever wants it.
- **A function under a marker is refused**, as for a test.

## Mine, to be refused

- **What a bench takes and uses is what a test may, and a `&mut Bench`**, of `std`. It calls `run` once: twice, or not at all, is a panic, as a name
  has one number.
- **`bench.hidden(x)` is `x`, of which the compiler knows nothing**, so an argument that is a constant is not computed beforehand. It serves benches
  alone: no safety may rest on it.
- **The number is the median of the runs, and beside it the least where the two differ by more than 5%**, a sign that the machine was busy. Refused:
  the mean, which another program moves; the least alone, which hides a bench that varies by itself.
- **A run is as many calls as take a millisecond, and there are as many runs as a second holds**, after a tenth of a second not counted. So a call of
  a nanosecond is timed, and a suite takes a second a bench.
- **A change is told where the Mann-Whitney test finds one at 1 in 1,000**, and is else "no change that shows", with ten turns of each build, as
  [benchstat](https://pkg.go.dev/golang.org/x/perf/cmd/benchstat) asks for. At its 1 in 20, a suite of 40 benches reports two changes that are none.
- **One bench at a time, each in a process of its own.** `--only <text>` picks some, as for a test.
- **`hype check` checks a bench, `hype test` does not run it, and no program holds it.** `bench` in a condition is whether they are built, as `test`
  is.
- **The executable is `build/<target>/<name>.bench`**, whose arguments name the bench and the runs, so an older one is asked the same way.
- **Memory is not counted**, until someone wants it.

It is built in the Hype compiler alone. The compiler's own benches move to it where they fit.

## Batches

1. The item, the condition, `Bench`, `hidden`, and the numbers.
2. `--against`.
