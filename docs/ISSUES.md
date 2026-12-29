# Open issues

- **A build that fetches a release beside seven others fails now and then on Windows.** In `builds_at_once_fetch_a_release_side_by_side` on the [CI runner](https://github.com/xorza/hype/actions/runs/52613387369),
  one of the eight runs of `hype check` ended with status 1 and not 0, and the log does not have what it said.
  On a desktop of 16 threads with Windows 11, 2,440 such runs, eight or 32 at a time, all ended with 0, and of 110,562 moves by eight threads to one path, files and
  folders, none was refused.
