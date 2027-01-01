# Open issues

- **A text for the clipboard of Windows keeps its memory where that can't be locked.** In `give` of `hype.window`, `win32/clipboard.hype`, a `GlobalLock` that fails returns with no `GlobalFree`.

- **A GPU's device stays open where its driver finds no memory.** `open` in `system.hype` of `hype.gpu` opens the device and then asks for the `Box` that holds its driver, on each system.

- **An instance or a device of Vulkan stays open where one of its functions is missing.** In `vulkan/opening.hype` of `hype.gpu`, `open` and `open_on` each make one and then load its functions, and the `?` of that leaves with nothing destroyed.

- **A compiled compute pipeline of Metal is never released where its record finds no memory.** `new_compute_pipeline` in `metal/metal_pipeline.hype` of `hype.gpu` has the pipeline before it asks for the memory of its `MetalPipeline`.

- **A `Session.listen_to_pads` that found no memory and is called again tells of gamepads twice on Linux, and never of some on macOS.** On Linux the gamepads found before the failure are let go of, and stay in the list of `pads.hype`. On macOS the second call does nothing, and those that were not reached stay untold.

- **A pool of Wayland stays where the list of title bar pictures finds no memory.** In `linux/canvas.hype` of `hype.window` a new sheet, with its pool, is made before `sheets.push`, whose `?` lets go of it with no `destroy`.
