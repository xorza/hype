# Open issues

- **`hype check` takes 1.0 s to declare a batch of 64 changed copies of `err_cycles`, and the C compiler 0.01 s.** Seen in the batches of `changed::mutants`, with the stage `declare` holding all of the difference. 64 copies of the case as it is written take 0.05 s, so it hangs on one of the changes; which one is not known.
- **`running::a_line_is_written_for_a_program` fails on both Ubuntu machines of CI, in every lane that runs it.** The program that it starts ends with 101 and not 0, at `running/mod.rs:215`. It passes on a Linux desktop. Seen first in the [run](https://github.com/xorza/hype/actions/runs/52314986972) of `87f61ae5`.
- **`cargo gate-lint` fails on Windows, as the variant `No` of `Ended` in `tests/harness/tests/hype/running/mod.rs` is never constructed there.** Seen first in the same run.
