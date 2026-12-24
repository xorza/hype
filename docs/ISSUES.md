# Open issues

## 2026-12-24 · fa15fc67

### The self-hosting tests can take over a minute

With the C gate running alongside it, `cargo gate-self` took 97.38 seconds.
`a_changed_file_that_parses_keeps_what_it_says` and
`a_changed_package_is_checked_as_the_one_in_rust_checks_it` each ran for over 60 seconds.

## 2026-12-24 · 5b008635

### A tuple field can read a variable that an earlier field moved

The Rust bootstrap accepts `let t = (z: a.move(), a: a)` for `let a = 1_u8`.
Its MIR reads `a` for the second field before moving it for the first.
