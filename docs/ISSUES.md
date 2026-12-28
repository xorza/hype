# Open issues

- **`hype check` takes 1.0 s to declare a batch of 64 changed copies of `err_cycles`, and the C compiler 0.01 s.** Seen in the batches of `changed::mutants`, with the stage `declare` holding all of the difference. 64 copies of the case as it is written take 0.05 s, so it hangs on one of the changes; which one is not known.
