# Open issues

- `PoolThread.work` in `library/std/src/tasks/pool.hype` and `Lookup.work` in `library/std/src/net/names/system.hype` write through their
  `self: &Self`, which `DESIGN.md` leaves to the allocator, `Mutex` and `Atomic` alone.
