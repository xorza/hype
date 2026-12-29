# Open issues

- **The folder picker once returned the parent of the folder shown.** In `play_dialogs` on the [Apple CI runner](https://github.com/xorza/hype/actions/runs/52459522089),
  the panel showed the test folder `files` and `FilesChosen` reported its parent when the test accepted it.
  It was one of the 25 runs there that came to the dialogs. On a Mac with macOS 27.3 none of 209 such dialogs did so, three to six programs at a time among them.

- **A build that fetches a release beside seven others fails now and then on Windows.** In `builds_at_once_fetch_a_release_side_by_side` on the [CI runner](https://github.com/xorza/hype/actions/runs/52613387369),
  one of the eight runs of `hype check` ended with status 1 and not 0, and the log does not have what it said.
  On a desktop of 16 threads with Windows 11, 2,440 such runs, eight or 32 at a time, all ended with 0, and of 110,562 moves by eight threads to one path, files and
  folders, none was refused.
