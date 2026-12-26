# `hype.window`

Windows and what a person does to them. `Desktop.run` calls the program with a `Session`, and `Session.run` tells it of each `Event`.
[`examples/triangle`](../../examples/triangle/src/main.hype) is a whole program. Wayland is there; on macOS and Windows `Desktop.run`
gives `NotSupported`, until each has its part of the [proposal](../../docs/proposal-windows-and-gpu.md).

`windows.hype` is what each system does for a session, a trait, and `system.hype` alone tells the systems apart. `linux/desktop.hype`
has the connection and the loop, `linux/toplevel.hype` one window by its objects, and `linux/shape.hype`, which asks the system for
nothing, how large it is and when it is drawn.

- **Two calls, `Desktop.run` for what is there and `Session.run` for the loop**: windows and what is drawn to them are opened between the
  two and closed after the loop, by `defer`. Refused: one that has the loop too and keeps what the program opened in a value it hands from
  event to event, by which a `@must_close` value has no block to be closed in.
- **`Desktop`'s operation is `&mut Self`**, so no thread and no task but the first uses it, as AppKit asks. All else goes through the
  `&mut Session`.
- **What is presented carries the answer to a size.** At a `Redraw` the compositor was sent `ack_configure`, the size in points and the
  wish for the next frame, none of which holds before the next `commit`, and that is the driver's, with the picture. So a picture and the
  size it is for are never seen apart. As xdg-shell [asks](https://wayland.app/protocols/xdg-shell#xdg_surface:request:ack_configure).
- **A redraw waits for `wl_surface.frame`, but not after a new size.** The compositor says when it wants a picture, and says nothing to a
  window that nobody sees, so such a window draws nothing. After a new size it waits for the program, and is given a picture at once. Nor does
  it say anything of a window that never had a picture, which is therefore told to draw whenever it asks.
- **Who presents says so, by `Surface.presented`**, as the driver commits the surface itself. A `Redraw` that brought no picture is committed
  here, so the answer to a size goes out all the same.
- **A `Window` is the number of one**, and the session has the rest: a program holds a window while an event has the session.
- **A `Surface` outlives the window that gave it**, by a count of who holds it. A swapchain that ends after its window would else call
  libwayland with an object that is gone. The count is no `Atomic`, as neither leaves the first thread.
