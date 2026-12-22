# Open issues

- Two runs of `hype_driver`'s tests at the same time from one checkout fail: both write the same folders
  under `CARGO_TARGET_TMPDIR`, and each removes the other's.
