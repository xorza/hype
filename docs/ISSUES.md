# Open issues

## 2026-12-24 · 5b008635

### A tuple field can read a variable that an earlier field moved

The Rust bootstrap accepts `let t = (z: a.move(), a: a)` for `let a = 1_u8`.
Its MIR reads `a` for the second field before moving it for the first.
