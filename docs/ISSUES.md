# Open issues

- **A test of `cargo gate-self` that runs an executable another test has just written may fail by "Text file busy"**, the `unwrap` of
  `ended` in `tests/hype/run.rs`: a process that a third test starts holds the file open for writing until it runs its own program.
