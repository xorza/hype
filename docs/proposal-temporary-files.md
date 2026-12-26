# Temporary folders, and files that are replaced whole

`TempFolder` and `Fs.replace`, both in `std`. The facts are [here](research/2026-12-26-sqlite-watch-folders-archives.md#temporary-files).

## Why

A test, an installer or a program that calls another needs a place for files that nobody else sees and that goes away. A program that saves settings needs a power cut to leave the old file or the new one.
The compiler has both, privately, in `whole_file.hype`: its folder has a name that can be guessed, and nothing is flushed.

## What it looks like

```
let work = TempFolder.new(heap)?
defer work.close()
let list = join(heap, work.path(), "files.txt")

Fs.replace(heap, "settings.json", |file| file.write(text.as_bytes()))?
```

## The library

```
// std.temp
@must_close
export struct TempFolder { path: String, fs: &dyn Fs }
impl TempFolder {
    /// In the system's folder for such.
    export fn new(heap: Heap) -> Result[TempFolder, IoError] from Fs uses Env, Fs, Random
    export fn new_in(heap: Heap, folder: &Str) -> Result[TempFolder, IoError] from Fs uses Fs, Random
    export fn path(self: &Self) -> &Str
    /// Leaves it there, to be looked at, and gives its path.
    export fn keep(self: Self) -> String
    export fn close(self: Self)
}

// of `Fs`
/// Has `path` be what `write` writes, all of it or, where that or anything after it fails, what it was.
export fn replace[E: From[IoError]](heap: Heap, path: &Str, write: &mut fn(&File) -> Result[(), E]) -> Result[(), E]
    uses Fs, Random
```

`Fs` gains three private operations: to make a file that is not there yet, to make a folder for its owner alone, and to flush a file.

## Decided

- **A folder is the one temporary thing**, and a file is a file in it. The folder is its owner's alone, so names inside need not be guessed-proof and another program can be handed them. Refused: a temporary file of its own, as each library has too, by which there are two types,
  four questions of who removes it, and a path in a folder that all users share.
- **It is made for its owner alone, by a name with 80 bits of `Random`**, and a name that is taken is passed over, 100 times at most. A `Random` that can be guessed costs nothing but tries, as a folder that is there is never taken for ours.
- **`close` removes all of it and gives no error**, as `File.close`, so `defer` stands alone. Cost: on Windows a file that is still open stays, unseen.
- **A panic or a kill leaves it there**, as nothing is unwound. The system's cleaner takes it days later. Refused: a list of what to remove, kept for a signal, which is global state and helps against no kill.
- **It is for hours, not weeks**: the same cleaner may take a file that is still used. The documentation says so.
- **`TMPDIR`, then `/tmp`**; on macOS the user's own folder where the variable is missing; on Windows `GetTempPath2W`, and `GetTempPathW` where the system lacks it.
- **`replace` takes a closure**, and whether it gives an error says whether the file is replaced. Refused: a `NewFile` with `commit` and `close`, of which a `defer` can call only the one that throws the work away; a second function that takes bytes.
- **It flushes the file before the move.** That is 0.7 ms here against 0.03, and without it a power cut may leave an empty file. On macOS it asks for a barrier, `F_BARRIERFSYNC`, as the order alone matters. Refused: to flush the folder too, by which the *new* file is certain to be there; that is a database's need.
- **The new file has the old one's mode, and a link stays a link**: what it leads to is replaced. So a script stays one that can be run, and settings that are linked from elsewhere stay linked. On Windows the new file has the rights of its folder, and other names of the old file keep the old text on every system.
- **Left out**: a file with no name, `O_TMPFILE`, which is of use once a file is read back from a place in it; a buffer that moves to the disk when it grows.

## The plan

1. **The three operations of `Fs`** on each system, with the fakes of the repository. Tests: a file that is there is `AlreadyExists` and unchanged; a folder of mode 0700 under a `umask` of 0.
2. **`TempFolder`.** Tests with a `SeededRandom`: the exact name; a name that is taken, then the next; 100 taken; `keep`; a link in it whose target survives `close`; each variable set, empty and missing.
3. **`Fs.replace`.** Tests: an error of the closure leaves the old text and nothing beside it; a mode of 0755 and of 0600; a link; a folder in the place; 400 files from 8 threads.
4. **The compiler goes by it** for what people write: the manifest, the pins, formatted files. Its cache, which is held to hashes, keeps a move with no flush. The tests' own `build/…` folders go by `TempFolder` where they are not read afterwards.
