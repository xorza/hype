# Open issues

- **On Windows the harness once could not take away the `build/` of a case that had just run.** In `suites::of_hype::run`, `fs::remove_dir_all` of `shared_ways` gave "Access is denied" (error 5) in a run of `cargo gate-self`, with the other 274 cases right.
  Three runs of that test alone after it, 825 cases, passed. What held the file is not known.
