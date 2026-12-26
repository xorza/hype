# zstd, zip and tar

Two packages: `hype.zstd`, and `hype.archive` with `zip`, `tar` and what unpacks either into a folder. The facts are [here](research/2026-12-26-sqlite-watch-folders-archives.md#archives).

## Why

Releases come as `.tar.gz`, `.tar.zst` and `.zip`; `hype` is to be downloaded so itself. A server and a browser speak zstd, which unpacks more than twice as fast as gzip. Each reader of archives has had holes by which a file lands outside the folder.

## What it looks like

```
// Whatever it is, by its first bytes.
extract(heap, &bytes, work.path(), ExtractLimits(files_max: 10_000, bytes_max: 1 << 30))?

let zip = Zip.open(heap, &bytes)?
for entry in zip.entries() { Out.print("${entry.name}  ${entry.size}") }
let page = zip.read(heap, &zip.entries()[0], 1 << 20)?

mut out = TarWriter.new(heap)
out.add(&Entry(name: "hype/bin/hype", is_program: true), &program)
let packed = zstd.pack(heap, out.end().as_slice(), Effort.Best)
```

## The library

```
// hype.zstd, as `hype.deflate` is
export fn unpack(heap: Heap, bytes: &[u8], bytes_max: usize) -> Result[Vec[u8], UnpackError]
export fn pack(heap: Heap, bytes: &[u8], effort: Effort) -> Vec[u8]
export struct Unpacker { … }        // new(heap, window_max), step(input) -> Step

// hype.archive
export struct Entry { name: String, kind: EntryKind = .File, is_program: bool = false, modified: Time = …, size: u64 = 0 }
export enum EntryKind { File, Folder, Link(to: String), SameAs(name: String) }
export struct Zip { … }             // open(heap, bytes), entries(), read(heap, entry, bytes_max)
export struct ZipWriter { … }       // new(heap, method), add(entry, bytes), end() -> Vec[u8]
export struct TarReader { … }       // new(heap), step(input) -> TarStep: read, and an Entry, bytes of it, or the end
export struct TarWriter { … }       // new(heap), add(entry, bytes), end() -> Vec[u8]
export struct Extractor { … }       // of a tar that comes in pieces: new(heap, folder, limits), add(bytes), end()
export fn extract(heap: Heap, bytes: &[u8], folder: &Str, limits: ExtractLimits) -> Result[(), ArchiveError] uses Fs
```

## Decided

**zstd**

- **It is written in Hype, with no `unsafe`**, from the RFC, as `hype.deflate` was. Refused: a binding to `libzstd`, which Windows and macOS do not have, and by which a program for Linux is no longer one file for every Linux.
- **It is to unpack at half of `libzstd`'s speed or more**, some 0.75 GB/s here and faster than zlib. A result below that is measured and shown before the next item.
- **A window of 8 MiB at most unless the program says more**, as the RFC advises. Files that were packed with `--long` or at the highest levels ask for more, and the error says how much.
- **Three efforts**, near the levels 1, 3 and 9 in size. Refused: 22 numbers. The search of level 19, a third smaller here at a hundredth of the speed, waits for a program.
- **Checksums are checked, frames that stand one after another are all read, and one that needs a dictionary is an error.** Dictionaries wait for a program.

**Archives**

- **One package for both formats**, as `extract` and `Entry` are of both. `hype.zstd` stands alone, as `hype.http` needs it without them.
- **The directory at the end of a zip is the truth, and the rest is held to it before anything is read**: each head has the same name, method and sizes, no two files overlap, no name stands twice, nothing stands before, between or after. Else it is an error. Refused: to read what can be read, by which two programs see two archives. Cost: a zip
  with a program before it, as one that unpacks itself, is refused.
- **A tar's size and name are those of its last extended head, everywhere**: one function gives them, and all else asks it. Read are `ustar`, `pax` and GNU's long names. Sparse files and devices are an error.
- **A name is UTF-8**, by zip's mark, or by itself where the mark is missing. Another one is an error. Refused: the code pages of old systems, of which the file does not say which.
- **`extract` takes a folder that is empty or not there yet.** So nothing in it can lead elsewhere, and no file is written over another: each is made new. Who wants to add to a folder extracts beside it and moves. Refused: to open each part of each path from the one before, as Go's `Root`, a set of operations that every
  fake of `Fs` would need.
- **Links are made last, and each has to end inside**: `..` stands only at its start and leads no higher than the folder. So nothing is ever written through one, and what the text says is where the system goes, as no `..` follows a name that may be a link. Where Windows does not let the program make one, it is an error that names it.
- **An entry that is the same as an earlier one is a copy of it**, and counts to the limits.
- **A name that leads out is an error, and nothing is mended**: an absolute one, one with `..`, on Windows also one with a `:`, a `\`, a name of a device, or a dot or a space at its end. Refused: to strip the `/`, as tar does.
- **Of the rights, only whether it is a program is kept**, and the time. Owners, `setuid` and what others may write are not.
- **`files_max` and `bytes_max` have no default**, as `bytes_max` of `hype.deflate`. What a file says of its size is checked against what comes.
- **What is written is the same bytes each time**: the time is 1980-01-01 unless the program states one, and there is no name of a user. Refused: the clock, by which no build is made twice alike.
- **Zip is read from memory**, and files past 4 GiB in it are read and written. Refused until a program needs it: a zip read from the disk, for which `File` would read at a place.
- **Encrypted zips are an error**, and so is each method but stored, Deflate and zstd.

## The plan

1. **`hype.zstd` unpacks**: held to `libzstd`'s own sample files and to what Python's `compression.zstd` packs at each level from sizes of 0 to 2 MiB, each file cut and changed at every place, and measured.
2. **`hype.http` asks for zstd** beside gzip, with the window that RFC 9659 allows.
3. **`hype.zstd` packs**, read back by our own reader and by Python's; sizes held to levels 1, 3 and 9.
4. **Tar**, read and written: files of GNU tar, `bsdtar` and Python; the file of CVE-2025-62518; every head changed at every byte.
5. **Zip**, read and written: files of Python's `zipfile` and Info-ZIP's; the bomb; the cases that PyPI refuses; more than 65,535 files, and sizes past 4 GiB by a head alone.
6. **`extract`**, with two private operations of `Fs`, for a link and for a file's time. Tests: each way out that Python's CVEs of 2025 took, and names that differ only by case on a disk that sees no difference.
