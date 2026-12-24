# Open issues

## 2026-12-24 · fa15fc67

### The self-hosting tests can take over a minute

`cargo gate-self` took 97.38 seconds alongside the C gate and
[88.83 seconds on master alone](research/2026-12-24-self-hosting.md).
`a_changed_file_that_parses_keeps_what_it_says` and
`a_changed_package_is_checked_as_the_one_in_rust_checks_it` each ran for over 60 seconds.
