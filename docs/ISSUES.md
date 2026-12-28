# Open issues

- **`running::a_line_is_written_for_a_program` fails on both Ubuntu machines of CI, in every lane that runs it.** The program that it starts ends with 101 and not 0, at `running/mod.rs:215`. It passes on a Linux desktop. Seen first in the [run](https://github.com/xorza/hype/actions/runs/52314986972) of `87f61ae5`.
- **`cargo gate-lint` fails on Windows, as the variant `No` of `Ended` in `tests/harness/tests/hype/running/mod.rs` is never constructed there.** Seen first in the same run.
