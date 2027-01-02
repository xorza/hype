# Open issues

- **Many wrong calls in one body take time by their square to check**, in both compilers. Of `fn held<T: Held>(a: T, of: T.Of, b: T)`, 8,000 calls `held(1, 2, 3_i32)`, in each of which `2` has no type, take `hype` 4.8 s and `bootstrap-c` 2.4 s, and the same calls with `2_u64` under 0.1 s. In `bootstrap-c` the time is in `settle_numbers` of `sema/check/inference.c`.
- **`DESIGN.md` says that what the compiler knows by name "is this list", and the list has nothing of `hype.gpu`**, 37 of whose items are `@lang`: 37 of the 128 there are. Its section on markers says the same of `core` and `std` alone.
- **`DESIGN.md` says that a marker which the compiler knows is written in lower case and any other with a capital**, and the compiler knows `@Compute`, `@VertexStage`, `@FragmentStage`, `@MeshStage`, `@TaskStage`, `@Flat` and `@NoPerspective`.
- **`library/std/src/intrinsics.hype` says that `fault_entry` and `signal_return` give 0 in a program that the bootstrap builds**, and the bootstrap writes code for both on both processors.

## Decide

- **Should `hype bench --against` time each side with its functions in several orders?** It times one executable of each, and [where code lies](research/2027-01-02-placement.md) alone makes a small loop take up to twice as long on AMD's processors. So it may tell of a change that is none, or hide one.
  - **As it is, and its help says so** (recommended for now): a bench of a package is mostly of larger code, which moves by 1 to 2%. `tests/timing` does it for the compiler's own work.
  - **A new order for each of its turns**, as Go's [`bent`](https://github.com/golang/benchmarks/blob/master/cmd/bent/configs/configurations-random.toml) does. Ten links in place of one, and `--against` takes a folder of executables or the older source.
  - **One stated order as a public option**, as Go's [`-randlayout`](https://github.com/golang/go/blob/master/src/cmd/link/internal/ld/data.go): who doubts a result asks for another. It leaves the work to who knows of the matter.
- **What should make the gate of a machine shorter?** It is held by the processor alone, and [what takes its time](research/2027-01-02-gate.md) is known. The three can be had together.
  - **Keep what is read of the library between processes** (recommended first): to read and declare sources is 30% of the processor time of the programs, mostly the library anew in each. How much of it a kept form saves is not measured, and both compilers would need one.
  - **Test the optimized build of the bootstrap on a machine, and TinyCC's in CI alone**: some 13% less. It gives up that [TinyCC's build is judged before a push](../compiler/c/AGENTS.md#verification).
  - **Start the checks of the whole workspace earlier**: 12 s of 199 at the most, as the last of them ends alone, on one thread.
