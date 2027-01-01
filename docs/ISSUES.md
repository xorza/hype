# Open issues

- **A `Session.listen_to_pads` that found no memory and is called again tells of gamepads twice on Linux, and never of some on macOS.** On Linux the gamepads found before the failure are let go of, and stay in the list of `pads.hype`. On macOS the second call does nothing, and those that were not reached stay untold.

- **A pool of Wayland stays where the list of title bar pictures finds no memory.** In `linux/canvas.hype` of `hype.window` a new sheet, with its pool, is made before `sheets.push`, whose `?` lets go of it with no `destroy`.
