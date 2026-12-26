# `hype.window`

Windows and what a person does to them. `Desktop.run` calls the program with a `Session`, and `Session.run` tells it of each `Event`.
[`examples/triangle`](../../examples/triangle/src/main.hype) is a whole program. Wayland and Windows are there; on macOS `Desktop.run`
gives `NotSupported`, until it has its part of the [proposal](../../docs/proposal-windows-and-gpu.md).

`windows.hype` is what each system does for a session, a trait, and `system.hype` alone tells the systems apart. What they have in common
stands beside the two: `pace.hype`, when a window is drawn, and `main_keys.hype`, the numbers of the first keys. `linux/desktop.hype`
has the connection and the loop, `linux/toplevel.hype` one window by its objects, and `linux/shape.hype`, which asks the system for
nothing, how large it is and when it is drawn. `linux/seat.hype` has what a person has at hand, a file for each device, and
`linux/layout.hype` what the keys of their layout give, by libxkbcommon. `linux/title_bar.hype` is the title bar where the program
has to draw it, and `linux/bar_look.hype` its picture and what is where on it.

`win32/win32_windows.hype` has the window function and the loop, and `win32/frame.hype` one window. A file stands beside them for each thing that a
person has at hand, and `win32/clock.hype` says when the screen takes the next picture.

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
- **A key and what it types are two events**, `Key` and `Text`. A character may take several keys, or a method of input and none, so a
  program that takes text from keys is wrong for much of the world. Refused: the text as a field of the key, as winit has it, beside an
  event for the method of input, by which a program that knows one of the two seems to work.
- **A key is told in three ways**: `key` by the layout, `shortcut` by the layout with nothing held, or where that has no Latin letter by
  the person's first that has, and `code` by its place. So Ctrl+C is one key on a Cyrillic layout, and WASD is one place on a French one.
- **What is held repeats by the program's own clock**, as Wayland has it, once at a time however late: a program that was busy does not
  type a row of them. A dead key does not repeat, nor go into a character twice.
- **Keys that are down as a window loses them are not told to go up**, as no system says it. A program forgets them at `Focused`.
- **A wheel says notches and a touchpad says points**, and neither is turned into the other: how far a notch goes is the program's to say.
- **The clipboard is asked and answers by an event.** Its text comes from another program, which may take its time or never answer. Refused:
  a call that waits, by which a program that hangs stops this one, as
  [SDL's](https://github.com/libsdl-org/SDL/blob/main/src/video/wayland/SDL_waylanddatamanager.c) does for up to 5 seconds; a thread for it, as
  [`smithay-clipboard`](https://github.com/Smithay/smithay-clipboard) has, where `poll` waits for a pipe as well as for the compositor.
- **Cursors are the system's own, by [`cursor-shape`](https://wayland.app/protocols/cursor-shape-v1)**, which every compositor in the
  [table](../../docs/research/2026-12-26-windows-and-gpu.md#wayland) has. Refused: to load the person's theme where one lacks it.
- **`Session.has` says what a desktop lacks, and a call for it does nothing**, so a program asks only where it shows something else instead.
- **One seat is taken, the first**, and none before version 5 of 2015, whose events have no frames.
- **A monitor is a number, and `Session.monitors` says what each is now.** `MonitorsChanged` says only that something of them changed, so a
  program that keeps the list reads it anew. Refused: an event for each monitor, by which a program has to put the list together itself.
- **Fullscreen is the desktop's own, on a monitor or on the one it picks**, and changes no monitor's mode, which Wayland has no request for.
- **What the person or the desktop did to a window is read by `Window.state`**, and `set_maximized` and the others only ask: the desktop has
  the last word, and says it with the next size.
- **A window has a title bar everywhere.** GNOME [draws none](https://gitlab.gnome.org/GNOME/mutter/-/issues/217) for a program, so there this
  package does, with the edges to resize by. The size of a window is without it, so a program sees no difference. It is there too
  where a desktop that can draw one says that the program is to. Refused:
  [libdecor](https://gitlab.freedesktop.org/libdecor/libdecor), a library more to have at hand, whose plugin brings GTK into the program;
  a bar that each program draws itself, by which a first window on GNOME can be neither moved nor closed.
- **The bar is a subsurface in shared memory**, painted by the processor when its size or its look changed and not at each picture. It is seen
  together with the picture of the program that it is for, by one commit.
- **The bar has no title in it, and it is dark.** Letters take a rasterizer and the person's fonts, and which of dark and light the person has
  is told by D-Bus alone; [`sctk-adwaita`](https://github.com/PolyMeilex/sctk-adwaita), whose measures these are close to, brings libraries for
  both. The title is where the desktop lists its windows.

## Windows

- **The program is told from within Windows' own loops too.** While the person moves or resizes a window, or has its menu open, Windows waits for
  them and calls only the window function. What is told there goes to the program at once, so a window is drawn as it is resized. What the
  program itself does calls that function as well, and is told once the program is done with the event it has. Refused: a thread for the windows,
  which AppKit does not take; a timer that draws, by which a new size is drawn late.
- **No reference to the session is held over a call to Windows that may call the window function.** The session is behind a pointer for that.
- **The pace is a timer set to the compositor's next picture**, by
  [`DwmGetCompositionTimingInfo`](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmgetcompositiontiminginfo) and a
  timer of high resolution, which the loop waits for together with messages. Refused: `DwmFlush`, which keeps the thread from the messages; the
  swapchain's own wait, by which a window that draws nothing has no pace. Cost: it is the pace of the primary monitor, whichever a window is on.
- **A window is cloaked until its first picture**, so it is never seen empty, as on Wayland. It has the keys by then, and not the pointer.
- **What another thread raises is a message to a window that nobody sees**, as the loop that resizes a window takes nothing but messages.
- **AltGr is no Alt and no Control.** Windows says that both are held. The Control that comes with it is told apart by the time of its message, as
  [GLFW](https://github.com/glfw/glfw/blob/master/src/win32_window.c) does.
- **What the keys of a layout give is read once, when it is taken**, at each of its levels, as to ask Windows for a character after a dead key
  loses the accent. What is typed comes from `WM_CHAR`, by which Windows puts the characters together itself.
- **Text is composed by `imm32`**, which each method of input answers to. Refused for now: the Text Services Framework, some thirty interfaces of
  COM, whose gain is that a method of input reads the text around the caret. So `TextArea.around` says nothing here, and there is no
  `DeleteAround`.
- **The clipboard is tried again for half a second** where another program has it open, by a timer. A line ends there by `\r\n` and in the program by
  `\n`.
- **`tests/window/desktop.py` does as a person does**, by `SendInput`, on a real desktop, as Windows tells nobody else what is on the screen. Two
  things can't be done from outside and are tests of the package: another scale, and where the caret of a method of input is.
