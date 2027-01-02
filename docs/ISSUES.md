# Open issues

- **Many wrong calls in one body take time by their square to check**, in both compilers. Of `fn held<T: Held>(a: T, of: T.Of, b: T)`, 8,000 calls `held(1, 2, 3_i32)`, in each of which `2` has no type, take `hype` 4.8 s and `bootstrap-c` 2.4 s, and the same calls with `2_u64` under 0.1 s. In `bootstrap-c` the time is in `settle_numbers` of `sema/check/inference.c`.
- **`DESIGN.md` says that what the compiler knows by name "is this list", and the list has nothing of `hype.gpu`**, 37 of whose items are `@lang`: 37 of the 128 there are. Its section on markers says the same of `core` and `std` alone.
- **`DESIGN.md` says that a marker which the compiler knows is written in lower case and any other with a capital**, and the compiler knows `@Compute`, `@VertexStage`, `@FragmentStage`, `@MeshStage`, `@TaskStage`, `@Flat` and `@NoPerspective`.
- **`library/std/src/intrinsics.hype` says that `fault_entry` and `signal_return` give 0 in a program that the bootstrap builds**, and the bootstrap writes code for both on both processors.
