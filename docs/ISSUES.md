# Open issues

## 2026-12-24 · dcd1be2c

Laid out as above.

### What an `async` body holds takes memory by its square

`mir/held.hype` has a bit for each local of the body at each block.

## 2026-12-24 · 5b008635

### A tuple field can read a variable that an earlier field moved

The Rust bootstrap accepts `let t = (z: a.move(), a: a)` for `let a = 1_u8`.
Its MIR reads `a` for the second field before moving it for the first.
