# Open issues

- **`Fs.remove_all` leaves folders open where a list finds no memory.** `Removal.list` in `platform/remove_tree.hype` of `std` ends by a `?` as it keeps a name, and the folders of the levels it is in, 32 at most, are never closed.

- **`Watch.start` leaves the watch going where memory fails after it began.** `start` in `watch.hype` of `std` has the number from `Watches.start`, and `tree.ask` ends it by a `?`, as does the copy of the path that the `Watch` is to hold. Nobody has the number then, so nothing ends the watch.

- **The search for gamepads on Linux leaves `/dev/input` open where one finds no memory.** In `find_all` of `hype.window`, `linux/pad_devices.hype`, the `?` after `find` leaves before `closedir`.

- **A text for the clipboard of Windows keeps its memory where that can't be locked.** In `give` of `hype.window`, `win32/clipboard.hype`, a `GlobalLock` that fails returns with no `GlobalFree`.

- **A GPU's device stays open where its driver finds no memory.** `open` in `system.hype` of `hype.gpu` opens the device and then asks for the `Box` that holds its driver, on each system.

- **An instance or a device of Vulkan stays open where one of its functions is missing.** In `vulkan/opening.hype` of `hype.gpu`, `open` and `open_on` each make one and then load its functions, and the `?` of that leaves with nothing destroyed.

- **A compiled compute pipeline of Metal is never released where its record finds no memory.** `new_compute_pipeline` in `metal/metal_pipeline.hype` of `hype.gpu` has the pipeline before it asks for the memory of its `MetalPipeline`.
