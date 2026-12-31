# `hype.archive`

Files in one file, in safe code.

- **One package for all formats**, as `Entry` is of each. It is not a part of `hype.compress`: that is bytes to bytes, and most of what is decided here is what a hostile name may do.
- **All of it but `extract` and `Extractor` goes from memory to memory.** Those two have the effect `Fs`, which a program allows by `allow_effects: (Fs: ["hype.archive"])` in its manifest. `TarReader` takes what comes piece by piece, so a tar of any size is read. A zip is read from its end, so it is in memory as a whole, and a file of it is unpacked by pieces where it is asked for by `Zip.file`.
- **A `TarWriter` gives what it has by `take`**, and a file goes in by `begin` and `write`, so a tar of any size is written too. Its size is said first, as the head has it.
  - Refused: a place to write to that the writer is given, which would need an effect, or a function of the program that is called back.
- **`ZipWriter.add` gives an error for what comes of the data**: a name twice, a name or a link that is too long, and an entry that is the same as another, as a tar may have them all. A name that `Entry` does not allow is a mistake of the program.
- **What two programs would read as two archives is an error**, where one of them would have to be right. By such, a program that checks an archive and one that unpacks it [see other files](../../docs/research/2026-12-26-sqlite-watch-folders-archives.md#archives).
- **A name, and where a link leads, is UTF-8 of one byte or more with no zero**, made by `text_of` alone. Another one is an error, as the file does not say in which coding it is.
- **Of the rights, only whether it is a program is kept**, and the time. Owners, `setuid` and what others may write are not.
- **What is written is the same bytes each time**: the time is 1980-01-01 unless the program states one, as a zip has none before, and there is no name of a user.
  - Refused: the clock, by which no build is made twice alike.

- **It is held to the other programs both ways**, by trees of made names in `tests/compare.py`, which CI runs, and by a test that changes the samples and writes again what is still read.

## tar

- **A `TarReader` that failed stays failed**: behind an error the next bytes may be those of a file, and are never read as a head.
- **`ustar`, `pax`, GNU's long names and what was before them are read.** A file of which only parts are there, a device and what one program alone knows are `Unsupported`.
- **A file's name and size are said by one function**, `TarReader.entry`, by what was said last before its head, and all else asks it. [CVE-2025-62518](https://nvd.nist.gov/vuln/detail/CVE-2025-62518) was a size taken from the head while another one was stated before it.
- **What is an error though many take it**: the same thing said twice of one file by two heads, a folder or a link that has a size, a name by GNU with a zero in it or none behind it, one block of zeros and then a file, something other than zeros behind the end, and no end.
- **GNU's head has no second part of a name**, where it has times.
- **What is written is `pax`, to the byte what Python writes**, with lines before a head only where it has no room: a name past 100 bytes or with other letters than ASCII, a size or a time past 33 bits, and a part of a second.
- **It is held to files of GNU tar, `bsdtar` and Python**, in each of their ways, and to files put together by hand, by `scripts/tar.py`.

## zip

By the [format of PKWARE](https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT).

- **The directory at the end is the truth, and the rest is held to it as the zip is opened**: each head has the same name, method, sizes and sum, no two files overlap, no name stands twice, and nothing stands before, between or behind. So [who reads it from the front](https://blog.pypi.org/posts/2025-08-07-wheel-archive-confusion-attacks/) sees the same files, and [a bomb of files that overlap](https://www.bamsoftware.com/hacks/zipbomb/) is none.
  - Cost: a zip with a program before it, as one that unpacks itself, one with zeros behind it, as `bsdtar` writes to a pipe, and an Android package with a signature between are refused.
- **A stored file with its sizes behind it holds no other sizes that fit it.** Who reads from the front, as `bsdtar` from a pipe, ends at the first that do, and takes the rest for files that are not listed.
  - Refused: to refuse every stored file with its sizes behind it, which some programs write.
- **`open` takes `files_max`**, as each entry may be a link, whose text is unpacked to give it.
- **A file is named by where it is in the directory**, `zip.read(heap, nth, bytes_max)`, and `find` gives that of a name.
- **The last bytes of a file by pieces come once its sum is right**, so whoever writes them as they come never has a whole file that is wrong. `extract` does so.
- **Stored, Deflate and zstd are read.** Another method, a password and a zip in several parts are `Unsupported`, for the whole zip, so that nobody unpacks half of one. xz, which a zip may have too, waits for one that has it.
- **A name without the mark that it is UTF-8 is taken for it where it can be.** Else the one that Info-ZIP has beside it counts. Where that one differs from a first name that can be read, the file has two names, which is an error.
- **A time is that of Unix, then that of Windows, and then that of a clock**, which is taken for UTC, as the format does not say where the clock was.
- **What is written has the time of Unix beside that of a clock**, so it comes back to the second, and stands in eight bytes only where four have no room. A file that packing makes no shorter is stored.
- **It is held to zips of Python, `bsdtar` and `git`**, and to ones put together by hand, by `scripts/zip.py`.

## extract

- **The first bytes tell what it is**: a zip, or a tar as it is or in gzip, zstd or xz. Anything else is `UnknownFormat`, a single packed file too, as it has no name.
- **The folder is empty or not there yet.** So nothing in it leads elsewhere, and no file is written over another: each is made new, and a name that comes twice, or two that the disk sees no difference between, are `NameTaken`. Who adds to a folder unpacks beside it and moves.
- **A name is judged by its text alone, and nothing is mended but a `.`**: an absolute one, one with `..`, and on Windows one with a `:` or a `\`, [a device's](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file) and one with a dot or a space at its end are `BadName`.
  - Refused: to strip the `/`, as `tar` does; to ask the system where a path leads, by which Python [let files out](https://nvd.nist.gov/vuln/detail/CVE-2025-4517) once the path was too long for it.
- **Links are made last, each has to end inside, and the folder that one is in is made before any.** `..` stands only at the start of what it says and leads no higher than the folder, as behind the name of another link it would be another folder than the text says. So nothing is written through a link, and the system goes where the text says.
  - Cost: of [1,400 packages of a Linux system](../../docs/research/2026-12-26-compression-measured.md#extract) 50 have an absolute link and are refused.
- **On Windows a link to a link comes after that one**, as the system has one kind for a file and another for a folder. Where it does not let the program make one, the error names it.
- **An entry that is the same as an earlier one is a copy of it**, and counts to the limits.
- **`files_max` and `bytes_max` have no default**, as `bytes_max` of `unpack`. The folders that only a name says count too, 2,000 of which have room in one, and of a tar what stands between its files: else one of nothing but heads has no end. A zip says before the first file how much it is.
- **A window of 128 MiB**, as the tool `zstd` takes unless it is told otherwise, since releases are packed at the highest levels.
- **`Extractor.add` takes itself and gives itself back**, so none is used after an error and no file is left open. Whoever forgets `end`, which makes the links and tells that something is missing, is told by the compiler, as it is must-close.
  - Refused: `add` on a `&mut`, by which a `defer extractor.close()` hides that `end` was not called.
- **After an error the folder holds what came before it.**
  - Refused: to take it away, which deletes in a folder that the program named.
- **Folders have no time**, as each file that is put in one changes it.
