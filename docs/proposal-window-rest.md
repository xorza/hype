# What `hype.window` lacks

The menu bar of macOS, and the system's dialogs for files. Each is of its own, and the plan has them in the order they are worth taking. The facts are [here](research/2026-12-26-args-math-images-desktop.md).

What [`AGENTS.md`](../library/window/AGENTS.md) decides holds for all: the program is told by an `Event`, asks by a call that does not wait, and `Session.has` says what a desktop lacks, where the call does nothing.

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

3. **The menu bar of macOS.** `mac_desktop.py` chooses an item from inside, and a case of `tests/check` names the module with no condition.
4. **D-Bus and dialogs.** `linux/bus/` with its own tests by bytes, and a portal of the test's own on a bus of its own. Then Windows and macOS.
