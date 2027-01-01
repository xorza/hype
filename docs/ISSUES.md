# Open issues

- **Many wrong calls in one body take time by their square to check**, in both compilers. Of `fn held<T: Held>(a: T, of: T.Of, b: T)`, 8,000 calls `held(1, 2, 3_i32)`, in each of which `2` has no type, take `hype` 4.8 s and `bootstrap-c` 2.4 s, and the same calls with `2_u64` under 0.1 s. In `bootstrap-c` the time is in `settle_numbers` of `sema/check/inference.c`.
- **`bootstrap-c` checks a body with many loops over owned values in time by its square.** 1,000 of `for i in [1, 2_i32].iter().map(|x| *x)` in one body take it 1.4 s and 4,000 take 50 s, where `hype` takes 0.23 s. The time is in `propagate` of `sema/mir/moves.c`, which goes through the blocks of the function for each value that has a drop.
