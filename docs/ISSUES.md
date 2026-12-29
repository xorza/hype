# Open issues

- **On Windows the harness once could not take away the `build/` of a case that had just run.** In `suites::of_hype::run`, `fs::remove_dir_all` of `shared_ways` gave "Access is denied" (error 5) in a run of `cargo gate-self`, with the other 274 cases right.
  Three runs of that test alone after it, 825 cases, passed. Of a file that is only open, or about to go, Rust's standard library gets another error, so this one is most likely of a file that some program still had mapped: the case's executable, whose process had ended.
  For Windows gives it where a file has [a mapped view](https://learn.microsoft.com/windows-hardware/drivers/ddi/ntddk/ns-ntddk-_file_disposition_information_ex), and Go's tests have met [the same](https://github.com/golang/go/issues/50051). Which program that was, the system or one that looks for viruses, is not known.

- **The window sometimes stays open after leaving full screen and requesting minimization.** On the Apple [CI runner](https://github.com/xorza/hype/actions/runs/52451917203),
  `play_screen` found the 640 by 480 Events window out of full screen and still unminimized after ten seconds.

- **The folder picker once returned the parent of the folder shown.** In `play_dialogs` on the [Apple CI runner](https://github.com/xorza/hype/actions/runs/52459522089),
  the panel showed the test folder `files` and `FilesChosen` reported its parent when the test accepted it.
