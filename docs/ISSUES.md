# Open issues

## 2026-12-24 · fa15fc67

### The self-hosting tests can take over a minute

With the C gate running alongside it, `cargo gate-self` took 97.38 seconds.
`a_changed_file_that_parses_keeps_what_it_says` and
`a_changed_package_is_checked_as_the_one_in_rust_checks_it` each ran for over 60 seconds.
