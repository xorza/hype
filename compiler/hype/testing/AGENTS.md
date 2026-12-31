# Tests and benches run

It is given executables that [the driver](../driver/AGENTS.md) built, with the tests that each has, starts them, looks for the least case that fails, and says what came of it.

## `hype test`

The tests of the packages it is given are compiled into one executable a package, for the machine it runs on, and it prints a line a test. What a test is, is [`DESIGN.md`](../../../docs/DESIGN.md#tests-and-benches)'s.

- What a test writes is hidden, and printed under its name where it fails, as Cargo does.
- As many tests run at once as the machine has processors, or as `--jobs <count>` says where that is less, and are reported in the order they are declared: 1 is for tests that share a file or a port.
  - Cost: two tests that write one file fail now and then, and tests that mostly wait gain nothing from more jobs than processors.
- **A test is named by its module and its text, and in a run of several packages printed after its package's name**, `mona.app/world.map: a row is read`. The executable is asked by the first alone, which its numbers come from too, so a failure in the workspace is the same one in the package alone.
- `--only <text>` runs the tests whose name, as it is printed, `world.map: a row is read`, holds the text. A text no name holds is an error, as a misspelled one would pass; a package with no tests is none.
- Each runs in a process of its own, as [nextest](https://nexte.st/docs/design/why-process-per-test/)'s, in the package's folder, so its output, its status and its crash are its own.
  - Cost: 3 ms a test on Windows.
- **A failure of a test with `@cases` is made smaller, by the numbers it was made of and not by its type**: a run of them is left out or one is lowered, and the case runs again, until nothing less that is tried fails, as in [Hypothesis](https://hypothesis.works/articles/compositional-shrinking/). The line names the case, `failed at case 4 of 100`, and under it stands what the smallest one wrote, its values first. [Five wrong rules](../../../docs/research/2026-12-25-addresses-tests-editor-debug.md#tests-by-properties) end at the least value in 34 to 299 tries, none of them twice.
  - Cost: one that passes finds nothing smaller to say of a hand-picked value.
- **All the cases of a test run in one process, and the one that failed is found by halving them.** Which it is no process tells.
  - Cost: the cases run once more at most.
- **A try is a process that is handed its numbers as its input**, so a crash and a full stack are made smaller too. Two failures are the same where the process ends alike, by one status or signal, and where that is a panic's or an error's, at the place it prints.
- **Tries run once all the tests have**, one test after another in the order they are declared, 16 at once at most and no more than `--jobs`. Of those the first in order that fails counts, not the first to end, so the end is the same on every machine. One that the system does not start ends the search, unless one before it fails, as it may be the first itself. A test that uses an effect beside `Random` has one at a time, as two would share a file or a port.
  - Cost: what follows a failure in the list is printed after its search.
- **A failure is told with what it wrote also where no more is found of it**: the system may start none of the runs that look for the case, and says why under it.
- **A try ends after ten times what the case alone takes, a second at least, and is then taken to pass.** The least numbers end no loop that waits for another one, so one such try would take the time of all. The failure says that one was stopped.
  - Cost: a smaller one that fails after a longer time is not found.
- **The tries of a run take 10 seconds at most, all the failures together, and one that is cut off says so.**
- **A test with no `@cases` is printed as it was found**, though its `Random` repeats. So is a case that asks `Random` for more than 4,095 numbers itself and fails for one past them, which are what an input has room for, and it says so; and one that does not fail each time.
- **`--seed <number>` begins the numbers of every test elsewhere, and a failure names it; `--times <count>` runs that many times the cases each test states.** Nothing is kept in a file: the numbers are the same, so a run repeats the failure, and what is worth keeping is written as a test with the value in it.
- The status is 0 where every test passed and 1 where one failed.
- No test is stopped for its time; one that runs for 60 s is named, once.
- The executable is `build/<target>/<name>.test`, in the folder where the package's program goes, by the whole name of the package, `mona.app.test`, and its first argument is the name of the test to run, so a debugger is given the same. By the name alone it runs every case, by `<seed> <first> <end>` after it those cases of a seed, and by `numbers` one case of its input's. No executable is named with a `.`, so no program is written over.
  - Cost: a test that reads `Env.args()` finds these there.

## `hype bench`

The benches of a package are compiled into one executable, as its tests are, and it prints a line a bench. What a bench is, is [`DESIGN.md`](../../../docs/DESIGN.md#tests-and-benches)'s, and what others do is in [the research](../../../docs/research/2026-12-24-c-musl-paths-case-bench.md#benches). `--only` is as for a test, and there is no `--jobs`: one runs at a time.

```text
world.map: a key is found     3.61 ns ±3%     0 allocations     was  4.40 ns ±2%     0 allocations     -18.0%
world.map: a map is filled    1.49 us ±2%     12 allocations    was  1.49 us ±1%     12 allocations    no change that shows
```

- **A bench is ten turns, each a process of its own**: a tenth of a second not counted, then a tenth of runs, 1,000 at most, each of as many calls as take a millisecond. So it takes 2 s, and 4 with `--against`. One that runs for 60 s is named, as a test is.
- **A turn counts as one number, its median**, and what is printed is the median of the ten.
- **Each number has its spread, `±1%`**: the median of ten lies between the second and the ninth 98 times in 100, and the farther of the two is told, rounded up. As [benchstat](https://pkg.go.dev/golang.org/x/perf/cmd/benchstat), so one sees whether "no change that shows" says much.
  - Cost: a wider table.
- **Beside the time stands how many blocks a call asked the heap for**, more room for one counted too, by a counter that `std`'s heap has in this build alone.
  - Cost: a bench that allocates takes a little longer than the program does.
- **`--against <executable>` runs an older build and this one in turns**, as old, new, new, old, so what grows warm in between is of both.
  - Cost: the older executable is kept by whoever wants it.
- **A change is told where the Mann-Whitney test of ten turns against ten finds one at 1 in 1,000**, and is else "no change that shows". benchstat asks for ten at least. At its 1 in 20, a suite of 40 benches tells two changes that are none.
- **`--against` is of one package**, and several that have benches are an error that names them.
- **A bench that the older build has not is printed with `new`, and those only it has are named in a line at the end**, so a renamed one is both.
- **The closure is hidden from the compiler**, so it is called through its table, and nothing of it is computed once for all calls. That call and the end of what it returns are in the time, 1 ns on a high-end laptop processor.
- **`Bench` reads the system's clock itself**, so no bench declares `Clock` for it, and one with a clock of its own is timed right.
- The executable is `build/<target>/<name>.bench`. Its one argument is a bench's name, and with none it prints its names. Those and what a turn found are lines that start with a zero byte, so what a bench prints is no part of them. One that ends without such a line has failed: it has timed nothing.
- The status is 1 where a bench failed, and 0 else, where one is slower too.
