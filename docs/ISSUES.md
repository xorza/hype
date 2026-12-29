# Open issues

- **The window sometimes stays open after leaving full screen and requesting minimization.** On the Apple [CI runner](https://github.com/xorza/hype/actions/runs/52451917203),
  `play_screen` found the 640 by 480 Events window out of full screen and still unminimized after ten seconds.

- **The folder picker once returned the parent of the folder shown.** In `play_dialogs` on the [Apple CI runner](https://github.com/xorza/hype/actions/runs/52459522089),
  the panel showed the test folder `files` and `FilesChosen` reported its parent when the test accepted it.
