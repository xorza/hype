# What `hype.window` lacks

The system's dialogs for files. The facts are [here](research/2026-12-26-args-math-images-desktop.md).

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

## Left out

- **Accessibility.** The user's choice: not now.

## The plan

Each ends with its cases in `tests/window` on the three systems, and what is decided goes to `library/window/AGENTS.md`.

4. **D-Bus and dialogs.** `linux/bus/` with its own tests by bytes, and a portal of the test's own on a bus of its own. Then Windows and macOS.
