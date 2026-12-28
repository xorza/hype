# Open issues

- **On Windows the harness once could not take away the `build/` of a case that had just run.** In `suites::of_hype::run`, `fs::remove_dir_all` of `shared_ways` gave "Access is denied" (error 5) in a run of `cargo gate-self`, with the other 274 cases right.
  Three runs of that test alone after it, 825 cases, passed. What held the file is not known.
- **The test "what takes the place of a file that comes and goes is made" of `library/std/src/fs/replace_tests.hype` failed once**, in a `hype test` of the workspace under `strace`, which makes each system call slow: "3 times, first: no such file or folder". It has not failed in the gate. The cause is not known.
