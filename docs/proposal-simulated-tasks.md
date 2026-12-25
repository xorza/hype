# Tasks in an order made by chance

A test runs its tasks in a small world of its own: one thread, an order that chance picks and that repeats, a clock that jumps to the next timer when
all wait, and a network in memory. So a server is tested in a hundred orders in the time it takes to start, and an hour's timeout takes none. How
others do it, and a trial, are [here](research/2026-12-25-addresses-tests-editor-debug.md#tasks-in-an-order-made-by-chance).

```
@cases(100)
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
  it is cut in two. So there is no second seed: a test [repeats](proposal-property-tests.md) as it is, and one under `@cases(100)` runs a hundred
  orders and has one that fails made smaller. Nothing is drawn where one task alone is ready. A turn draws two numbers at most and what is sent three,
  so the 4,096 that a case has by chance are enough for a thousand of each, and after them all goes in line. Refused: a seed of the world's own, and a
  schedule printed to be run again, as Shuttle's.
- **A zero is the first task in line, with nothing late and nothing cut**, so a smaller failure is nearer to what a real run does. It rests on
  `Random.below` giving 0 for a zero, which [tests by properties](proposal-property-tests.md) change it to.
- **`world.run` is a plain function that ends when its closure does**, and a test that calls it is no `async fn`. It has a `Scheduler` of its own with
  one worker, and whatever waits goes through the task it is in, `Tasks`, `Channel` and all. So `Tasks` needs no other implementation. It gives what
  its closure gives, which need not be `Send`. A second `run` goes on with the same clock and network, and one inside another of the same world is a
  panic. The scheduler lies in memory of `heap`, has no poller and no signals, and all goes back with the world.
- **The tasks change over where one waits, and at an operation that chance picks**: a turn has 128 operations, halved 0 to 7 times by chance, and a
  zero is 128 as ever. So a task that reads, sends where there is room, and writes is parted there too. A race between two atomic operations is not
  found. Refused: every order in turn, as Loom, whose number grows past any test's time.
- **The clock goes on only when no task is ready**, straight to the first timer. `Clock.now()` starts at 0, and `Clock.time()` at 2000-01-01, as Go's.
  A test that needs another day sleeps until then, which takes no time.
- **`Tasks.blocking` runs its closure where it stands**, as another thread would bring an order that nobody picks. It takes no time, and ends the
  task's turn, so others go between as they do beside a thread.
- **Each `async` operation of the system's `Net` in a world is a panic that says to put `world.net()` in the place**, whether it would wait or not, as
  that is the system's to say. So is a wait for `Signals`. A socket of a world that is waited for outside its `run` is one too. Refused: a wait for
  it, by which the clock would stand still or jump past what comes.
- **A run repeats as far as what it asks does**: `Fs`, `Env`, `Threads`, a child and the input are the system's in a world too.
- **Where all wait and no timer is set, it panics as a program does.** It names how many tasks wait.
- **`World` is in `std.tasks`, for a program as for a test**: a game may run its rules so. Refused: tests alone, a mark for no gain.
- **The network carries TCP, UDP and Unix sockets.** What is sent on one connection stays in order, and UDP may be lost or come twice. How often,
  `Weather` says, whose default is late and in pieces and never cut. `cuts` is the most in one run, and one that is cut gives `Reset` at both ends.
- **A world is one machine that has every address.** `world.name("db", &[ip])` gives a name its addresses, any other is `NameNotFound`, and where
  nobody listens it is `Refused`. A path is taken while its listener is open, and makes no file. What `keep_alive` asks for changes nothing.
- **A connection holds 64 KiB each way that nobody has read, and then `write` waits**, so two ends that both write and never read are found. A
  listener holds 4,096 connections, and past that one is `Refused`. A `UdpSocket` holds 64 messages, and the next is lost.

Cost: the scheduler has a second loop beside its worker's, over the same queues and timers. One who forgets `with Clock` reads the real clock, and
nothing says so. A task that never waits, or is always ready, holds the clock still, so a `timeout` around it never ends.

## Batches

1. The scheduler takes its time from one place, and the loop of one worker. A test that finds all 120 orders of five tasks, and one with an hour's
   sleep. After [tests by properties](proposal-property-tests.md), which it draws from.
2. TCP and names in memory, in a file of `net/`, with what is late, in pieces and cut. The tests of `net/pretended.hype` run in a world, which takes
   their waits away. The file stays, as it says in which order addresses are tried.
3. UDP and Unix sockets. The cases of `tests/run/` stay, as they hold the real scheduler. `library/AGENTS.md` takes the decisions over, and loses "a
   test of a timeout waits in real time".
