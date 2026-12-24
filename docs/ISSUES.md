# Open issues

## 2026-12-24 · dcd1be2c

Laid out as above.

### The check of a long `match` and of many closures takes time by its square

A `match` of a `&Str` with 8,000 and 16,000 literals takes `bootstrap` 1.3 and 6 s, and one function that gives 8,000 closures as arguments
takes `hype` 2.1 s, where 4,000 take 0.7 s. Each closure's lowering goes over every binding of the function around it. The machine is a
16-thread x86-64 desktop.

### What an `async` body holds takes memory by its square

`mir/held.hype` has a bit for each local of the body at each block.

## 2026-12-24 · 5b008635

### A tuple field can read a variable that an earlier field moved

The Rust bootstrap accepts `let t = (z: a.move(), a: a)` for `let a = 1_u8`.
Its MIR reads `a` for the second field before moving it for the first.
