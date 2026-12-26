# `hype.archive`

Files in one file, in safe code.

`entry.hype` is what an archive says of a file, whatever its format. `tar_reader.hype` reads a tar and `tar_writer.hype` writes one, by `tar/head.hype`, the 512 bytes before each file, and `tar/extended.hype`, what is said before those.

- **One package for all formats**, as `Entry` is of each. It is not a part of `hype.compress`: that is bytes to bytes, and most of what is decided here is what a hostile name may do.
- **All of it goes from memory to memory.** `TarReader` takes what comes piece by piece, so an archive of any size is read.
- **What two programs would read as two archives is an error**, where one of them would have to be right. By such, a program that checks an archive and one that unpacks it [see other files](../../docs/research/2026-12-26-sqlite-watch-folders-archives.md#archives). Refused: to read what can be read, as most do.
- **A name is UTF-8.** Another one is an error, as the file does not say in which coding it is.
- **Of the rights, only whether it is a program is kept**, and the time. Owners, `setuid` and what others may write are not.
- **What is written is the same bytes each time**: the time is 1980-01-01 unless the program states one, as a zip has none before, and there is no name of a user. Refused: the clock, by which no build is made twice alike.

## tar

- **`ustar`, `pax`, GNU's long names and what was before them are read.** A file of which only parts are there, a device and what one program alone knows are `Unsupported`.
- **A file's name and size are said by one function**, `TarReader.entry`, by what was said last before its head, and all else asks it. [CVE-2025-62518](https://nvd.nist.gov/vuln/detail/CVE-2025-62518) was a size taken from the head while another one was stated before it.
- **What is an error though many take it**: the same thing said twice of one file by two heads, a folder or a link that has a size, a name by GNU with a zero in it or none behind it, one block of zeros and then a file, something other than zeros behind the end, and no end.
- **GNU's head has no second part of a name**, where it has times. Python takes them for one, `tar` and `bsdtar` do not.
- **What is written is `pax`, to the byte what Python writes**, with lines before a head only where it has no room: a name past 100 bytes or with other letters than ASCII, a size or a time past 33 bits, and a part of a second. Refused: a long name in the two parts that `ustar` has, a second way that says no more; no lines of who made it.
- **It is held to files of GNU tar, `bsdtar` and Python**, in each of their ways, and to files put together by hand, by `test_data/tar.py`.
