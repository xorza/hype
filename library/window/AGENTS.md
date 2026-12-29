# `hype.window`

Windows and what a person does to them. `Desktop.run` calls the program with a `Session`, and `Session.run` tells it of each `Event`.
[`examples/triangle`](../../examples/triangle/src/main.hype) is a whole program. The desktops are Wayland, Windows 11 and macOS 26.

`windows.hype` is what each system does for a session, a trait, and `system.hype` alone tells the systems apart. What they have in common
stands beside the two: `pace.hype`, when a window is drawn, `news.hype`, what its program is still to be told of it, `mouse.hype`, what the
pointer is over, `pads.hype`, what of a gamepad is news, `main_keys.hype`, the numbers of the first keys, and `utf16.hype`, places in a text that a system counts in units of 16 bits. `linux/desktop.hype`
has the connection and the loop, `linux/toplevel.hype` one window by its objects, and `linux/shape.hype`, which asks the system for
nothing, how large it is and when it is drawn. `linux/seat.hype` has what a person has at hand, a file for each device, `linux/data_device.hype` what comes from other
programs, by the clipboard and as they drag it, and
`linux/layout.hype` what the keys of their layout give, by libxkbcommon. `linux/bus/` speaks D-Bus and knows nothing of windows, and `linux/portal.hype` asks the desktop by it. `linux/title_bar.hype` is the title bar where the program
has to draw it, and `linux/bar_look.hype` its picture and what is where on it.

`win32/win32_windows.hype` has the window function and the loop, and `win32/frame.hype` one window. A file stands beside them for each thing that a
person has at hand, and `win32/clock.hype` says when the screen takes the next picture.

`macos/mac_windows.hype` has the loop, `macos/view.hype` the methods that AppKit calls, and `macos/session_state.hype` what both work on. `macos/frame.hype` is one
window, and a file stands beside them for each thing that a person has at hand.

- **Wayland, Windows 11 and macOS 26, and nothing older.** Refused: X11 and Windows 10.
- **The library runs the loop and calls the program**, so a window is drawn while it is resized. Refused: the program asks for events, by which it stands still on
  Windows and macOS until the button is up; the windows on a thread of the library's, which macOS has only as the first one, where `main` runs.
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
- **Files are dropped on a window that says `takes_files` alone**, so elsewhere the pointer shows that nothing will happen. Their paths come with the drop.
  Refused: at the first sight of them, as Wayland's come through a pipe and are not there yet.
- **They are copied and never moved**: the program reads them, and whoever gave them keeps them. Where only another thing is allowed, nothing is told.
- **A path that is no UTF-8, or of a file that is not on this machine, is left out**, as a path is a `Str` everywhere. Where none is left, `FilesLeft` is told, so each
  `FilesOver` has an end.
- **To drag something out of a window waits** for a program.
- **Gamepads are in this package**, so a program waits for one thing. Refused: a package of their own, as [gilrs](https://gitlab.com/gilrs-project/gilrs) beside winit, a second loop to wait for.
- **They are told of once `Session.listen_to_pads` was called**, as this opens devices, and on Windows a library that is no part of it and may send data on its use. Refused: from the start, by
  which a program for texts does so too.
- **A button is told by its place**, as the [kernel](https://docs.kernel.org/input/gamepad.html) and SDL have it: A is at the south on an Xbox's and at the east on a Nintendo's.
- **By events, as keys are.** Refused: a state that is asked for, beside them or alone, by which a press shorter than a picture is lost.
- **Only while a window of the program has the keys**, on every system. At `Focused` a program takes each button to be up and each axis to be at 0, and is told where an axis is
  elsewhere. A button that is down by then is told of once it is pressed anew. `pads.hype` decides it from how a gamepad stands, which is all that a system says.
- **Nothing is taken off a stick near its middle.** How much is the game's.
- **Rumble, lights, motion and the buttons at the back wait** for a program.
- **On Linux gamepads come from the kernel, by evdev**, and `inotify` tells what is plugged in, as Wayland has nothing for them. `pad_layout.hype` goes by the kernel's rules, and by what older drivers do as SDL
  knows it: but for Sony's and Nintendo's they say North of the button of an Xbox's X, which is at the west. Refused for now: [SDL's list](https://github.com/mdqinc/SDL_GameControllerDB) of 1,600 gamepads that say their
  buttons in another order. Cost: an old or a cheap one is told of with its buttons in another order, or not at all.
- **Files are picked in the system's own dialog, asked for by a call and answered by an event**, as the clipboard is, and an answer comes always: with no path where the person closed it or the system has no dialog. Refused: a call
  that waits, by which the window behind the dialog is not drawn; an event that says why there is no path, as a program does the same for each.
- **One for a window at a time, which it stands before.** A second is a panic, as a person who has the first before them cannot have asked for it.
- **A kind of dialog has what it alone needs**, as `Save` has a name. A filter is a help and no promise, so a program looks at what it opens. `Save` gives the path as the system does, which may have put the filter's extension after the name:
  the system asked the person about a file of that path, and not of one that a program makes of it.
- **There is no box with a message.** Linux has none for programs, and one that the program draws is the same everywhere.
- **Dialogs on Linux are the desktop's, by the [portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.FileChooser.html)**, over a D-Bus of our own that has what the portal takes. Refused: libdbus, one more library to have at hand; GTK, which brings its
  own loop. `Session.has` asks the desktop the first time and waits for it, 2 seconds at the most, as a desktop may have to start who shows them. An older portal than of version 3 cannot ask for a folder and counts as none.
- **Nothing is told to those who read a screen aloud.** The user's choice: not now. It comes with a library for what is in a window, of which this one knows nothing.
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

- **`tests/window.py` builds `examples/triangle` and `events` and has them played with, by a module for each system.** `compositor.py` is a compositor of Wayland with no screen, which resizes the triangle as it draws, and reads each picture, and compares what `events` prints of what it is told. It speaks the protocol itself, as a real one tells nobody which picture was for which size.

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
- **Gamepads come by [GameInput](https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-faq), of version 4.** The user's choice. It knows Xbox's, DualSense, Switch Pro
  and Steam's. Refused: XInput, which is part of Windows and knows Xbox's kind alone, four at most. It is opened by the rules of [Microsoft's own loader](https://www.nuget.org/packages/Microsoft.GameInput):
  the newest of what Windows has, what Microsoft's installer brought and what lies beside the program. Where that is older than 4, `Feature.Gamepads` is not there. So a program that wants
  gamepads everywhere brings `GameInputRedist.dll`, 1.3 MB, or its installer, and whoever gives it out takes on Microsoft's terms, by which it may send data on its use. This
  repository does not hold it, and CI [fetches it](../../tests/AGENTS.md) for its test.
- **GameInput calls on threads of its own, where no more is done than to post a message.** Refused: its dispatcher, whose handle the loop that resizes a window does not wait for.
- **What the keys of a layout give is read once, when it is taken**, at each of its levels, as to ask Windows for a character after a dead key
  loses the accent. What is typed comes from `WM_CHAR`, by which Windows puts the characters together itself.
- **Text is composed by `imm32`**, which each method of input answers to. Refused for now: the Text Services Framework, some thirty interfaces of
  COM, whose gain is that a method of input reads the text around the caret. So `TextArea.around` says nothing here, and there is no
  `DeleteAround`.
- **The clipboard is tried again for half a second** where another program has it open, by a timer. A line ends there by `\r\n` and in the program by
  `\n`.
- **Files are dropped by [`IDropTarget`](https://learn.microsoft.com/en-us/windows/win32/api/oleidl/nn-oleidl-idroptarget)**, an object of COM of the library's own, for which the first window that takes files has the
  thread call `OleInitialize`. Refused: `WM_DROPFILES`, which says nothing before the drop. It is counted, as Windows may let go of it after the window is closed.
- **Dialogs are [`IFileDialog`](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ifiledialog)**, which holds the thread until the person is done, so the loop shows it once the program is done with the event it asked in, and tells the program from within
  as it does while a window is resized. Refused: a thread for each, as SDL has, which has to be ended with its window from another one. Cost: of two windows' dialogs, the first that is closed is told once the second is too.
- **`tests/desktop.py` does as a person does**, by `SendInput`, on a real desktop, as Windows tells nobody else what is on the screen: it types, points, touches, resizes
  and minimizes, and reads the screen. It takes the keys and the pointer of whoever sits there for half a minute. Two
  things can't be done from outside and are tests of the package: another scale, and where the caret of a method of input is.

- **For gamepads `tests/events` makes a gamepad by
  [`IGameInputAutomation`](https://www.nuget.org/packages/Microsoft.GameInput) and moves it**, as GameInput takes a gamepad of tests in the process that listens alone.
- **Text is composed by a method of input within `events` too**, `text_hand.hype`, which writes by the
  [Text Services Framework](https://learn.microsoft.com/en-us/windows/win32/tsf/text-services-framework) under a class of its own, so Windows tells the window of it as of any. Refused: one of
  Microsoft's, which is turned on for the whole account, and whose words change with its dictionary.
- **What Windows lacks for this CI fetches, each held to a hash**, in `.github/actions/library`. Mesa's `lavapipe` is of [`mesa-dist-win`](https://github.com/pal1000/mesa-dist-win), with Khronos' loader from [LunarG](https://vulkan.lunarg.com/doc/sdk/latest/windows/runtime_installer.html).
  The user's choice. Its builds are one person's and not Mesa's, and [wgpu's CI](https://github.com/gfx-rs/wgpu/blob/trunk/.github/actions/install-mesa/action.yml) draws by them too. Refused:
  [`build-mesa`](https://github.com/mmozeiko/build-mesa), which is smaller and which no large project was found to use; `events` alone, by which nothing holds Vulkan's half of Windows.
- **The driver is named in the registry**, as the loader
  [reads no variable](https://github.com/KhronosGroup/Vulkan-Loader/blob/main/docs/LoaderInterfaceArchitecture.md#elevated-privilege-caveats) of a program with an administrator's rights, which those of CI have.
- **`GameInputRedist.dll` is from Microsoft's package**, 6 MB a run and on Microsoft's terms. The user's choice. Refused: a real gamepad by hand, which holds one change and not the next.

## macOS

- **The loop is this library's, by [`nextEventMatchingMask:`](https://developer.apple.com/documentation/appkit/nsapplication/nextevent(matching:until:inmode:dequeue:))
  and `sendEvent:`**, as [SDL](https://github.com/libsdl-org/SDL/blob/main/src/video/cocoa/SDL_cocoaevents.m) has it, so `Session.run` comes back and may run again.
  Refused: `[NSApp run]`, which ends once for a program, and ends the program with it where the person chooses Quit.
- **The program is told from within AppKit's own loops too**, of an edge that is held as of a menu that is open, by an observer of the run loop that is called before
  the thread waits, in the common modes. A program that ends its loop there has the person let go of the edge or the menu, as those loops wait on
  otherwise.
- **No reference to the session is held over a call that may have AppKit call the view**, as on Windows. The session is behind a pointer for that.
- **A new size is drawn as AppKit asks for it, by `updateLayer`, and its picture is presented [with the
  transaction](https://developer.apple.com/documentation/quartzcore/cametallayer/presentswithtransaction) that resizes the window**, so the two are seen together. Any other
  picture is presented by itself, as the transaction costs a wait for the GPU.
- **The pace is a [`CADisplayLink` of the view](https://developer.apple.com/documentation/appkit/nsview/displaylink(target:selector:))**, which follows the window from
  screen to screen, and is paused while nobody waits to draw. On a screen that is off it never ticks, and nothing is drawn. Refused: `CVDisplayLink`, which
  Apple gave up and which calls from a thread of its own.
- **A window is ordered to the front with its first picture**, so it is never seen empty, and the first one brings the program before the others.
- **Fullscreen is the system's own, on a space of its own**, which takes it a moment. What the program asks of the window meanwhile is done once it is there. A window
  that is fullscreen already stays on its monitor.
- **A window is asked to be minimized until AppKit says that it will be, every 50 ms for 3 s at most**, as AppKit passes over it in silence for a moment after it was fullscreen, and says some 12 ms after the call that it takes it. Refused: to ask once the button for it is on, by which a call that is passed over all the same leaves the window open.
- **Quit, in the menu and in the Dock, and the end of the person's session are the close of each window**, which is up to the program. So a person who logs out is told by the
  system that the program goes on, until it ends.
- **The program has the least menu that a Mac's program has**: Hide, Hide Others, Show All and Quit, whose keys the program is not told of. It stays as it is beside those of the program.
- **`macos/menu_bar.hype` shows a program's own menus, on macOS alone**, and a program calls it within `comptime if target.os == Os.Macos`. The user's choice. Elsewhere to name it is an error, as `DESIGN.md` has it of
  [what a condition holds](../../docs/DESIGN.md#code-under-a-condition). Refused: a call that does nothing on the others, with a `Feature`, by which a program seems to have a menu there; Windows' own menus too, while a
  program for Linux draws its own; menus that this package draws, which take fonts. `Event.MenuChosen` is there everywhere, as a variant takes no condition.
- **A key that a menu shows is told as a key and never as a choice**, so a program has one place for its shortcuts. Where it has no window that has the keys, it is the choice.
- **Each other key is the program's, by `performKeyEquivalent:`**, which AppKit asks first. macOS 26 keeps Control and Tab to itself where only `keyDown:` is there, and 27
  does not. Refused: a list of the keys to save so, as [Qt](https://code.qt.io/cgit/qt/qtbase.git/tree/src/plugins/platforms/cocoa/qnsview_keys.mm) has it.
- **Keys go to a method of input only while there is a text area**, and a password goes to none. Elsewhere the library turns them into characters by
  [`UCKeyTranslate`](https://developer.apple.com/documentation/coreservices/1390584-uckeytranslate), so a held key repeats, and offers no accents, in a game. A key that
  a method of input took is not told.
- **Option chooses characters, and types them**, and is told as Alt all the same.
- **An `NSTextInputClient` is asked for the text around the caret**, so there is `DeleteAround` here, by which the accents of a held key take the place of its letter.
- **Reading the clipboard may have the system ask the person**, where another program wrote it. The program stands still until they answer, and is told None where they refuse.
- **A cursor that a Mac lacks is the arrow.** Refused: those that AppKit has and does not declare, as
  [winit](https://github.com/rust-windowing/winit) takes them.
- **Files are dropped by the view's own [`NSDraggingDestination`](https://developer.apple.com/documentation/appkit/nsdraggingdestination)**, and AppKit tells no view of them that did not ask.
- **Gamepads come by [`GCController`](https://developer.apple.com/documentation/gamecontroller/gccontroller)**, which calls on the first thread. It says nothing to a program that is not at the front, so each is
  read anew as a window gets the keys.
- **A dialog is a sheet before its window**, by [`beginSheetModalForWindow:`](https://developer.apple.com/documentation/appkit/nssavepanel/beginsheetmodal(for:completionhandler:)), so the loop goes on as ever. It has no title, so what is asked for stands in it as a message, and no place to pick a
  filter, so it takes the files of all of them.
- **There is no touch**, as no Mac has a screen that is touched.
- **`tests/mac_desktop.py` gives the program its events from inside**, by `mac_hand.m`, a library that is loaded into it, as macOS lets nobody post them from outside without the
  person's leave. It reads the window as the system shows it, or, on a screen that is off, the picture that was presented. It needs no screen where `--without screen` says so, and on a lit one, as those of CI have,
  it counts the ticks of the pace too. In CI it has no triangle either.
