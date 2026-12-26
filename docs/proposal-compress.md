# Compression and archives

Two packages. `hype.compress` makes bytes of bytes: it is `hype.deflate` under another name, with `zstd` and `xz` beside what is there. `hype.archive` has names, folders and links: `zip`, `tar` and what unpacks either into a folder. The facts are [here](research/2026-12-26-sqlite-watch-folders-archives.md#archives).

## Why

Releases come as `.tar.gz`, `.tar.xz`, `.tar.zst` and `.zip`; `hype` is to be downloaded so itself. A server and a browser speak zstd, which unpacks more than twice as fast as gzip. Each reader of archives has had holes by which a file lands outside the folder.

## What it looks like

```
// Whatever it is, by its first bytes.
extract(heap, &bytes, work.path(), ExtractLimits(files_max: 10_000, bytes_max: 1 << 30))?

let zip = Zip.open(heap, &bytes)?
for entry in zip.entries() { Out.print("${entry.name}  ${entry.size}") }
let page = zip.read(heap, &zip.entries()[0], 1 << 20)?      // in memory, and nothing on the disk

let packed = zstd.pack(heap, &bytes, Effort.Default)
let bytes = zstd.unpack(heap, &packed, 1 << 30)?
let source = xz.unpack(heap, &release, 1 << 30)?

mut out = TarWriter.new(heap)
out.add(&Entry(name: "hype/bin/hype", is_program: true), &program)
let release = zstd.pack(heap, out.end().as_slice(), Effort.Best)
```

## The library

```
// hype.compress: of all three
export enum Effort { Fast, Default, Best }
export enum UnpackError { Malformed(at: u64), WrongChecksum, CutShort, TooLarge, WindowTooLarge(bytes: u64), Unsupported }
export struct Step { read: usize, bytes: &[u8], is_done: bool }
export struct Crc32 { … }  export struct Adler32 { … }     // as they are

// hype.compress, `deflate`: `Format` and `Unpacker` of `hype.deflate`, as they are

// hype.compress, `zstd`
export fn unpack(heap: Heap, bytes: &[u8], bytes_max: usize) -> Result[Vec[u8], UnpackError]
export fn pack(heap: Heap, bytes: &[u8], effort: Effort) -> Vec[u8]
export struct Unpacker { … }        // new(heap, window_max), step(input) -> Step

// hype.compress, `xz`: `unpack` and `Unpacker` as those of `zstd`, and no `pack`

// hype.archive
export struct Entry { name: String, kind: EntryKind = .File, is_program: bool = false, modified: Time = …, size: u64 = 0 }
export enum EntryKind { File, Folder, Link(to: String), SameAs(name: String) }
export struct Zip { … }             // open(heap, bytes), entries(), read(heap, entry, bytes_max)
export struct ZipWriter { … }       // new(heap, method), add(entry, bytes), end() -> Vec[u8]
export struct TarReader { … }       // new(heap), step(input) -> TarStep: read, and an Entry, bytes of it, or the end
export struct TarWriter { … }       // new(heap), add(entry, bytes), end() -> Vec[u8]
export struct Extractor { … }       // of a tar that comes in pieces: new(heap, folder, limits), add(bytes), end()
export struct ExtractLimits { files_max: usize, bytes_max: u64, window_max: usize = 128 MiB }
export fn extract(heap: Heap, bytes: &[u8], folder: &Str, limits: ExtractLimits) -> Result[(), ArchiveError] uses Fs
```

## Decided

**One package of compression**

- **`hype.deflate` becomes `hype.compress`, and each algorithm is a module of it**, as Python has them in [`compression`](https://docs.python.org/3.14/library/compression.html) since 3.14 and .NET in [`System.IO.Compression`](https://learn.microsoft.com/dotnet/api/system.io.compression). So `Effort`, `Step` and
  `UnpackError` exist once, and who looks for compression finds all there is. Refused: a package for each, by which the three types stand twice or in a third package. Cost: `hype.http`, `hype.image` and a test name another module, and a program that names the package has all of it checked.
- **It is named `compress`**, as Go's [folder of them](https://pkg.go.dev/compress) is, as each line that names a module of it is shorter so. Refused: `compression`, as Python's.
- **Archives stay a package of their own.** Compression is bytes to bytes and has no effect. An archive writes files, and most of what is decided of it is what a hostile name may do.
- **No format that stands for every algorithm**, as `Format.Zstd` beside `Format.Zlib`. A PNG would then have the code of zstd and xz in its program, as `Format` is told apart where it runs. Who does not know which it is until then, `extract` and a client of http, picks among those that it takes.
- **All of it goes from memory to memory.** `unpack` and `pack` take a slice, an `Unpacker` takes pieces, and so do `Zip`, `TarReader` and the two writers. `extract` and `Extractor` alone have the effect `Fs`.
- **`UnpackError` has two more cases**, a window that is larger than the program lets it be, with how large, and what a file may ask for and we do not have. Deflate gives neither. Refused: an enum for each algorithm, which who takes several has to join again.
- **A window bounds an `Unpacker` and not `unpack`**, whose history is what it gives, which `bytes_max` bounds. An `Unpacker` takes no more memory than it has unpacked, whatever window the file states.
- **Left out until a program needs it**: Brotli, by which only an older browser is served better now that [all three engines read zstd](https://webkit.org/blog/17798/webkit-features-for-safari-26-3/), for [122,784 bytes](https://chromium.googlesource.com/chromium/src/+/524f39aaebe8cae07b34925fca8a981e93432d92/third_party/brotli/dec/dictionary.h) of words in each program that reads it;
  LZ4 and Snappy, near which zstd's least effort is; bzip2, which few pack with today; packing piece by piece.

**zstd**

- **It is written in Hype, with no `unsafe`**, from the RFC, as Deflate was. Refused: a binding to `libzstd`, which Windows and macOS do not have, and by which a program for Linux is no longer one file for every Linux.
- **It is to unpack at half of `libzstd`'s speed or more**, some 0.75 GB/s here and faster than zlib. A result below that is measured and shown before the next item.
- **The program says how large a window may be**, and the documentation names 8 MiB, which the RFC has every reader take. `hype.http` takes that. `extract` takes 128 MiB, as the tool `zstd` does, since releases are packed at the highest levels.
- **Three efforts**, near the levels 1, 3 and 9 in size. Refused: 22 numbers. The search of level 19, a third smaller here at a hundredth of the speed, waits for a program.
- **Checksums are checked, frames that stand one after another are all read, and one that needs a dictionary is an error.** Dictionaries wait for a program.

**xz**

- **It is unpacked and not packed.** [Zig](https://ziglang.org/download/) gives its releases for Linux and macOS as `.tar.xz` alone, and [Node](https://nodejs.org/dist/latest-v24.x/) beside `.tar.gz`, so `extract` has to read it. What a program packs itself is better packed by zstd, which unpacks many times as fast. Refused: to leave it out, as Go and .NET do.
- **Of its filters, LZMA2 alone**, which is what `xz` packs by unless told otherwise. Those for the code of a processor and `delta` are `Unsupported`, and so is the older `.lzma`.
- **CRC-32 and CRC-64 are checked, and SHA-256 is `Unsupported`.** The [format](https://tukaani.org/xz/xz-file-format.txt) has a reader know CRC-32 and leaves the rest open; CRC-64 is what `xz` writes. Refused: to unpack and not check, which it allows with a warning that nobody would read; `hype.crypto` as a dependency of each program that reads a PNG.
- **Streams that stand one after another are read, with the zeros between them, and the index at the end is held to the blocks.**
- **It is to unpack at half of `liblzma`'s speed or more.** A result below that is measured and shown before the next item.

**Archives**

- **One package for both formats**, as `extract` and `Entry` are of both.
- **`extract` tells by the first bytes** whether it is a zip, or a tar as it is, or one in gzip, zstd or xz. Anything else is an error, a single packed file too, as it has no name.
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
- **`files_max` and `bytes_max` have no default**, as `bytes_max` of `unpack`. What a file says of its size is checked against what comes.
- **What is written is the same bytes each time**: the time is 1980-01-01 unless the program states one, and there is no name of a user. Refused: the clock, by which no build is made twice alike.
- **Zip is read from memory**, and files past 4 GiB in it are read and written. Refused until a program needs it: a zip read from the disk, for which `File` would read at a place.
- **Encrypted zips are an error**, and so is each method but stored, Deflate and zstd. A zip may have xz too, which is refused until one is met.

## The plan

1. **`hype.deflate` is moved**: `library/compress`, `format.hype` as `deflate.hype` with its parts in a folder beside it, and `Effort`, `Step`, `UnpackError`, `Crc32` and `Adler32` each in a file of the package. A commit of its own, with no change in what it does.
2. **zstd unpacks**: held to `libzstd`'s own sample files and to what Python's `compression.zstd` packs at each level from sizes of 0 to 2 MiB, each file cut and changed at every place, and measured. The two cases of `UnpackError` come with it.
3. **`hype.http` asks for zstd** beside gzip, with the window that RFC 9659 allows. `Packing.Gzip` becomes `Packing.Any`, as a program that wants less traffic does not care by which. Cost: up to 8 MiB for an answer that is open, where gzip takes 300 KiB.
4. **zstd packs**, read back by our own reader and by Python's; sizes held to levels 1, 3 and 9.
5. **xz unpacks**: held to the sample files of XZ Utils, the bad ones among them, and to what Python's `lzma` packs at each preset, cut and changed as those of zstd, and measured.
6. **Tar**, read and written: files of GNU tar, `bsdtar` and Python; the file of CVE-2025-62518; every head changed at every byte.
7. **Zip**, read and written: files of Python's `zipfile` and Info-ZIP's; the bomb; the cases that PyPI refuses; more than 65,535 files, and sizes past 4 GiB by a head alone.
8. **`extract`**, with two private operations of `Fs`, for a link and for a file's time. Tests: a tar in each of the four ways, a window past the limit, each way out that Python's CVEs of 2025 took, and names that differ only by case on a disk that sees no difference.
