# Open issues

- **`hype check` takes 1.0 s to declare a batch of 64 changed copies of `err_cycles`, and the C compiler 0.01 s.** Seen in the batches of `changed::mutants`, with the stage `declare` holding all of the difference. 64 copies of the case as it is written take 0.05 s, so it hangs on one of the changes; which one is not known.

## Decide

- **How does the build that starts at the bootstrap get shorter?** It ends the gate, at 104 s, 16 s after every other test ([measured](research/2026-12-28-gate.md#less-asked-of-each-case)). The C compiler builds `hype`, and that one, whose code is not optimized, builds it again: 42 s alone and 86 in the gate, so work taken from other tests hardly shortens the gate any more.
  - **The C compiler reads and writes a place in the frame directly** (my pick), and not through a register that it first loads with the address. Every program it builds gets faster. By how much is not known: a trial has to show it. Cost: one more rule in the backend of the compiler that is to be simple to trust.
  - **The bodies of `hype` are checked by several threads.** It would make every build faster too. Cost: a redesign, which `compiler/hype/AGENTS.md` refuses today, as each body adds types and instances that the next one reads.
  - **It stays.** Cost: the gate does not get below about 100 s on this kind of machine.
