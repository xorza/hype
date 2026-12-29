# Open issues

- **The folder picker once returned the parent of the folder shown.** In `play_dialogs` on the [Apple CI runner](https://github.com/xorza/hype/actions/runs/52459522089),
  the panel showed the test folder `files` and `FilesChosen` reported its parent when the test accepted it.

- **The test of the triangle on a Mac asks a program for its state that has ended.** `play_triangle` of `library/window/tests/mac_desktop.py` fails with "the program ended with 0 before ('state',), and said []" on a Mac with Metal 4, in each of five runs, with the library before and after the last change of it.
  Without the test the triangle runs on. CI leaves this test out, as its Macs have no such GPU.

- **`hype test` panics where the manifest gives the package a wrong name.** With `Package(name: "counted")`, which has no owner, it ends with "src/destination.hype:36:51: panic: its manifest has no error", from `of_tests`. `hype check` and `hype build` show the error of the name.

- **A build that fetches a release beside seven others fails now and then on Windows.** In `builds_at_once_fetch_a_release_side_by_side` on the [CI runner](https://github.com/xorza/hype/actions/runs/52613387369),
  one of the eight runs of `hype check` ended with status 1 and not 0. The test does not show what the run said.
