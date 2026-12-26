# The folders a program keeps things in

`std.folder`: where a program's settings, data, state and cache lie. The facts are [here](research/2026-12-26-sqlite-watch-folders-archives.md#a-programs-folders).

## Why

Each program that keeps something looks up the same variables, and gets the edges wrong: one that is empty, one that is no absolute path, a home folder that is not set. The compiler has this for its cache.

## What it looks like

```
let settings = join(heap, Folder.Config.of(heap, "hype")?.as_str(), "settings.json")
```

## The library

```
@derive(Copy, Eq)
export enum Folder {
    /// What a person sets, and would copy to another machine.
    Config,
    /// What the program made and cannot make again.
    Data,
    /// What it remembers between runs and may lose: history, a window's place, a log.
    State,
    /// What it can make again.
    Cache,
}
impl Folder {
    /// The path of `program`'s own. Nothing is made there.
    export fn of(self: Self, heap: Heap, program: &Str) -> Result[String, FolderError] uses Env
}
export enum FolderError { NotSet(variable: &Str), NotUtf8(variable: &Str) }
```

| | Linux, `hype` below | macOS, below `~/Library` | Windows |
|---|---|---|---|
| `Config` | `$XDG_CONFIG_HOME`, `~/.config` | `Application Support/hype/config` | `%APPDATA%\hype\config` |
| `Data` | `$XDG_DATA_HOME`, `~/.local/share` | `Application Support/hype/data` | `%LOCALAPPDATA%\hype\data` |
| `State` | `$XDG_STATE_HOME`, `~/.local/state` | `Application Support/hype/state` | `%LOCALAPPDATA%\hype\state` |
| `Cache` | `$XDG_CACHE_HOME`, `~/.cache` | `Caches/hype` | `%LOCALAPPDATA%\hype\cache` |

## Decided

- **An enum with one function**, as the four are a closed set and are asked one way. Refused: a struct with all four paths, which fails for a variable that the program does not need.
- **macOS has Apple's places**, as Go's `UserConfigDir` and Rust's `directories` have, so an app with windows is where a person and a backup look for it, and the cache is in none of the backups. Refused: Linux' places there too, as uv and `etcetera` have them; a word by which each program picks. Cost: who works
  in a terminal finds settings further away than in `~/.config`.
- **The XDG variables count on Linux alone.** Refused: to take them on a Mac where they are set, as `platformdirs` does, by which a program finds its settings or does not by how it was started: one that is opened from the Dock has none of a shell's variables.
- **Where a system has one place for several, each has a folder of its own below the program's**, or a file of the settings and one of the data could have one name. On Windows `Config` alone may follow the person to another machine.
- **A path that is not absolute counts as not set**, as the specification has it, and so does an empty one. Go gives an error for the first.
- **A missing `HOME` is an error that names it.** Refused: the system's list of users, which needs a C library on Linux; the folder the program runs in, a guess.
- **Nothing is made**: a program that only looks for settings leaves no empty folder behind. `Fs.make_folders` stands before the first write.
- **`program` is one name of a folder**, and one with a separator in it is a panic, as it stands in the source. Refused: an organization and a qualifier beside it, as `directories` asks for, which two of three systems do not use.
- **Left out until a program needs one**: the folder for sockets, `$XDG_RUNTIME_DIR`, which macOS and Windows have none of; those of the whole machine; pictures, downloads and the like.

## The plan

1. **`Folder`.** Tests by an `Env` that is set, for each system's rule on its own machine: each variable set, empty, relative and missing, and `HOME` missing.
2. **The compiler's cache goes by it**, with `HYPE_CACHE` before it as now. On macOS it stays where it is. On Windows it moves from `hype` to `hype\cache`, and the old one stays until somebody removes it.
