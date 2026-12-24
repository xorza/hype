# Tasks in an order made by chance

A test runs its tasks in a small world of its own: one thread, an order that chance picks and that repeats, a clock that jumps to the next timer when
all wait, and a network in memory. So a server is tested in a hundred orders in the time it takes to start, and an hour's timeout takes none. How
others do it, and a trial, are [here](research/2026-12-25-addresses-tests-editor-debug.md#tasks-in-an-order-made-by-chance).

```
test "a request that is late is asked for once more" fn(heap: Heap, late: Late)
        uses Random, Tasks {
    let world = World.new(heap, Weather(delay_max: Duration(ns: 20_000_000_000), cuts: 1))
    with Clock = world.clock() {
        with Net = world.net() {
            world.run(async || {
                Tasks.join(async || serve(late).await(), async || ask_twice(heap).await()).await()
            })
        }
    }
}
```

The names are to be settled as it is built. That a closure waits by `Tasks` and reads the world's clock so is checked by the compiler as it is.

## Decided one by one

- **With a network**: connections between the test's own tasks, which arrive late, in pieces, or are cut. HTTP/2 and TLS are where the order matters,
  and no clock that jumps can wait for a real socket. As turmoil. Refused: tasks and the clock alone, as Go's `synctest`, by which each test of a
  server writes a `Net`. Cost: a second implementation of `Net`.

## Mine, to be refused

- **All chance is `Random`'s**, drawn by the loop in `world.run`: which of the tasks that are ready goes on, how late what is sent arrives, and where
  it is cut in two. So there is no second seed: `with Random = SeededRandom.new(7)` repeats a run, and a [test that takes a
  value](proposal-property-tests.md) runs a hundred orders and makes one that fails smaller. Refused: a seed of the world's own, and a schedule
  printed to be run again, as Shuttle's.
- **A zero is the first task in line, with nothing late and nothing cut**, so a smaller failure is nearer to what a real run does.
- **`world.run` is a plain function that ends when its closure does**, and a test that calls it is no `async fn`. It has a `Scheduler` of its own with
  one worker, and whatever waits goes through the task it is in, `Tasks`, `Channel` and all. So `Tasks` needs no other implementation.
- **The tasks change over only where one waits**, and at the 128th operation in a row, as ever. A race between two atomic operations is not found.
  Refused: every order in turn, as Loom, whose number grows past any test's time.
- **The clock goes on only when no task is ready**, straight to the first timer. `Clock.now()` starts at 0 and `Clock.time()` at 2000-01-01, as Go's.
- **`Tasks.blocking` runs its closure where it stands**, as another thread would bring an order that nobody picks. It takes no time.
- **A socket of the system that waits in a world is a panic that says to put `world.net()` in the place.** Refused: a wait for it, by which the clock
  would stand still or jump past what comes.
- **Where all wait and no timer is set, it panics as a program does.** It names how many tasks wait.
- **`World` is in `std.tasks`, for a program as for a test**: a game may run its rules so. Refused: tests alone, a mark for no gain.
- **The network carries TCP, UDP and Unix sockets, with names that the test gives.** What is sent on one connection stays in order, and UDP may be
  lost or come twice. How often, `Weather` says, whose default is late and in pieces and never cut.

Cost: the scheduler has a second loop beside its worker's, over the same queues and timers.

## Batches

1. The scheduler takes its time from one place, and the loop of one worker. A test that finds all 120 orders of five tasks, and one with an hour's
   sleep. After [tests by properties](proposal-property-tests.md), which it draws from.
2. TCP and names in memory, with what is late, in pieces and cut. `net/pretended.hype` goes, whose tests move over to it.
3. UDP and Unix sockets, and the tests of `std.tasks` that wait in real time move over. `library/AGENTS.md` takes the decisions over.
