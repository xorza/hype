# What `hype.window` lacks

Files dropped on a window, gamepads, the menu bar of macOS, and the system's dialogs for files. Each is of its own, and the plan has them in the order they are worth taking. The facts are [here](research/2026-12-26-args-math-images-desktop.md).

What [`AGENTS.md`](../library/window/AGENTS.md) decides holds for all: the program is told by an `Event`, asks by a call that does not wait, and `Session.has` says what a desktop lacks, where the call does nothing.

## Files dropped

```
struct WindowOptions { ..., export takes_files: bool = false }
enum Event { ...,
    /// Files are held over the window, at a place where they may be dropped.
    FilesOver(window: WindowId, place: Place),
    /// They left it, or were dropped elsewhere.
    FilesLeft(window: WindowId),
    FilesDropped(window: WindowId, place: Place, paths: Vec[String]),
}
```

- **Only a window that says so takes files**, so elsewhere the pointer shows that nothing will happen.
- **The paths come with the drop alone.** Refused: at the first sight of them, as Wayland's come through a pipe and are not there yet.
- **They are copied and never moved**: the program reads them, and whoever gave them keeps them.
- **A path that is not UTF-8 is left out**, as a path is a `Str` everywhere. Where none is left, `FilesLeft` is told.
- **By `wl_data_device`, which the clipboard has already, by `IDropTarget`, and by `NSDraggingDestination`.** Refused on Windows: `WM_DROPFILES`, which says nothing before the drop. It makes an object of COM of our own, the first, and `OleInitialize` on the first thread.
- **Dragging out of a window waits** for a program.

## Gamepads

```
enum Feature { ..., Gamepads }
enum Event { ...,
    PadPlugged(pad: PadId, name: String), PadUnplugged(pad: PadId),
    PadPressed(pad: PadId, button: PadButton, is_down: bool),
    PadMoved(pad: PadId, axis: PadAxis, to: f32),
}
export enum PadButton { South, East, West, North, Up, Down, Left, Right, LeftShoulder, RightShoulder, LeftStick, RightStick, Back, Start, Guide }
/// A stick goes from -1 to 1, right and up, and a trigger from 0 to 1.
export enum PadAxis { LeftX, LeftY, RightX, RightY, LeftTrigger, RightTrigger }
```

- **They are in this package**, so a program waits for one thing. Refused: one of their own, as [gilrs](https://gitlab.com/gilrs-project/gilrs) beside winit, a second loop to wait for.
- **A button is told by its place**, as the [kernel](https://github.com/torvalds/linux/blob/master/Documentation/input/gamepad.rst) and SDL have it: A is at the south on an Xbox's and at the east on a Nintendo's.
- **By events, as keys are.** Refused: a state that is asked for, beside them or alone, by which a press shorter than a picture is lost.
- **Only while a window of the program has the keys**, on every system, as GameInput has it unless told. At `Focused` a program forgets what was down, as with keys.
- **Nothing is taken off a stick near its middle.** How much is the game's, and the documentation says that a stick at rest is not at 0.
- **Linux by evdev**, for what follows the kernel's rules, and `inotify` for what is plugged in. **macOS by `GCController`.** On both, a pad with a driver of the system's is right with no list of ours.
- **Windows by [GameInput](https://learn.microsoft.com/en-us/gaming/gdk/docs/features/common/input/overviews/input-faq), of version 4.** The user's choice. It knows Xbox's, DualSense, Switch Pro and Steam's, and sticks and triggers come in the numbers above. Refused: XInput, which is part of Windows and knows Xbox's kind alone, four at most.
- **It is opened as the program runs, by the rules of [Microsoft's own loader](https://www.nuget.org/packages/Microsoft.GameInput)**: the newest of what the system has and what lies beside the program. Where there is none of version 4, `Feature.Gamepads` is not there and no pad is told of. A program that wants them everywhere brings
  `GameInputRedist.dll`, 1.3 MB, or its installer. Cost: a game for Windows is then two files, and whoever gives out the DLL takes on Microsoft's terms, among them that it may send data on its use. So this repository does not hold it, and the package's documentation says all this.
- **Its declarations are written from the header, which is under the MIT license** since 3.5, with its notice.
- **Refused for now: [SDL's list](https://github.com/mdqinc/SDL_GameControllerDB)** of 1,600 pads that say their buttons in another order. Cost: an old or a cheap one is not told of on Linux, rather than told wrong.
- **Rumble, lights and motion wait** for a program.

## Dialogs for files

```
export struct FileDialog { export kind: FileDialogKind, export title: &Str = "", export filters: &[FileFilter] = &[], export folder: &Str = "", export name: &Str = "" }
export enum FileDialogKind { Open, OpenMany, Save, Folder }
export struct FileFilter { export name: &Str, export extensions: &[&Str] }
impl Window { export fn ask_files(self: &Self, session: &mut Session, dialog: &FileDialog) }
enum Event { ..., /// No path where the person closed it.
    FilesChosen(window: WindowId, paths: Vec[String]) }
enum Feature { ..., FileDialogs }
```

- **Asked by a call and answered by an event**, as the clipboard is. SDL answers later on every system too.
- **One for a window at a time**, which holds the window meanwhile. A second is a panic, as the person cannot have asked for it.
- **A filter is a help and no promise**, as the portal says: the program looks at what it opens.
- **Linux by the portal, over a D-Bus of our own** in `linux/bus/`: the socket, its greeting, and the ten kinds of values that are used. Refused: libdbus, one more library to have at hand; GTK, which brings its own loop.
- **Windows by `IFileDialog`**, whose loop the window function already tells the program from. **macOS as a sheet**, by a block, which the program lays out by its [ABI](https://clang.llvm.org/docs/Block-ABI-Apple.html).
- **No box with a message**: Linux has none for programs, and one drawn by the program is the same everywhere.

## The menu bar of macOS

```
//! macos/menu_bar.hype
@when(target.os == Os.Macos) module

export struct Menu { export title: &Str, export items: &[MenuItem] }
export enum MenuItem { Choice(id: u32, title: &Str, key: Option[MenuKey], is_checked: bool, is_enabled: bool), Line, Under(menu: Menu) }
export struct MenuKey { export key: char, export has_shift: bool = false, export has_option: bool = false }
/// The menus after the program's own, which stays as it is, in the place of those that were there.
export fn set(session: &mut Session, menus: &[Menu])

enum Event { ..., /// A choice of `macos.menu_bar`. No other system tells it.
    MenuChosen(id: u32) }
```

- **It is there on macOS alone, in `macos/`, and a program calls it within `comptime if target.os == Os.Macos`.** The user's choice. Elsewhere to name it is an error, as `DESIGN.md` has it of [what a condition holds](DESIGN.md#code-under-a-condition). Refused: a call that does nothing on the others, with a
  `Feature`, by which a program seems to have a menu there; Windows' own menus too, while a program for Linux draws its own; menus that this package draws, which take fonts. Cost: a program tells the systems apart itself, in this one place.
- **`MenuChosen` is a variant everywhere**, as a variant takes no condition.
- **A key that is written in the menu is told as a key and never as a choice**, as the window asks for each key [before the menu does](../library/window/AGENTS.md#macos), so a program has one code for its shortcuts.
- **A choice is a method that goes to the view, or to the application where there is no window**, with the `id` as the item's tag. So nothing of it is in the trait `Windows`.

## Left out

- **Accessibility.** The user's choice: not now.

## The plan

Each ends with its cases in `tests/window` on the three systems, and what is decided goes to `library/window/AGENTS.md`.

1. **Files dropped.** The compositor of `tests/window` gets a source that drags, `desktop.py` one by `DoDragDrop`, and `mac_desktop.py` calls the view's methods from inside, as it does for the rest.
2. **Gamepads.** On Linux a test makes one by `uinput`, where the machine lets it, and what turns events into `Event`s is a test of the package that needs none. On Windows one is made by GameInput's `IGameInputAutomation`, of 4.1. macOS is tried by hand with a real one.
3. **The menu bar of macOS.** `mac_desktop.py` chooses an item from inside, and a case of `tests/check` names the module with no condition.
4. **D-Bus and dialogs.** `linux/bus/` with its own tests by bytes, and a portal of the test's own on a bus of its own. Then Windows and macOS.
