# What each self-hosting test costs (2026-12-25)

At `df3b2d67`, on 32 logical processors with nothing else running. `cargo gate-self` passed its 65 tests in 51.8 s and 1,206 CPU
seconds. The [day before](2026-12-24-self-hosting.md) it took 88.83 s on 16.

Each test was then run alone, by a copy of the harness that is given a compiler in Hype built before, so none waits for its build:

| Test | CPU time | Elapsed |
| --- | ---: | ---: |
| `a_changed_package_is_checked_as_the_one_in_rust_checks_it` | 260.5 s | 8.52 s |
| `a_program_gives_what_its_case_says` | 191.3 s | 6.86 s |
| `no_text_of_a_file_ends_the_server` | 156.7 s | 5.31 s |
| `programs_made_at_random_do_the_same` | 83.2 s | 2.82 s |
| `a_package_is_checked_as_the_one_in_rust_checks_it` | 27.4 s | 4.28 s |
| `a_changed_file_that_parses_keeps_what_it_says` | 16.9 s | 1.09 s |
| `the_packages_of_the_repository_pass_their_tests` | 15.1 s | 4.44 s |

- The first four are about 87% of the CPU time of all 65, without the build of the compiler.
- `a_changed_file_that_parses_keeps_what_it_says` was told to run for over 60 seconds the day before. That was the wait for the compiler, for a
  processor and for the disk.
