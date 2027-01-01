# Files that become part of a program

`embed_bytes` and `embed_text` of `core.embed` give what a file of the package holds, read as the program is compiled. The files lie in the package's folder `assets/`.

```
use core.embed.{embed_bytes, embed_text}

comptime HELP = embed_text<"help.txt">()                  // assets/help.txt

fn icon() -> &[u8] { embed_bytes<"icons/logo.png">() }    // the program's data: no file is read as it runs
```

## Why

Data that a program needs is written as Hype source by a script: the compiled shaders of `library/gpu/tests/numbers` are 74 KB of numbers, held a second time beside what they are made of, until [`gpu fn`](gpu-fn.md) writes them. Pictures, fonts, help texts and the data of tests are no better off. A file read as the program runs has to be found and can be missing.

## Decided

- **They are in `core`**, though few programs need them, as a program without `std` has pictures too, and two signatures with no body cost a build nothing.
- **Two functions, `fn embed_bytes<PATH: &Str>() -> &[u8]` and `fn embed_text<PATH: &Str>() -> &Str`**, called anywhere. Each gives data of the program, as `&NAME` of a `comptime` binding does. A path that is a variable is an error, by the rule of each argument in `< >`.
  - Refused: `include_bytes`, as [Rust](https://doc.rust-lang.org/std/macro.include_bytes.html) has it, which reads as code taken in, where [Go](https://pkg.go.dev/embed) and [Zig](https://ziglang.org/documentation/0.17.1/#embedFile) say "embed".
- **The files are those of `assets/`, beside `src/`, and a path starts there**, with a `/` between names on every system.
  - Refused: a path from the source file on, as Rust and Zig have it, which breaks as the source moves, and by which only a read of all the code tells which files are the package's.
- **The hash of a repository covers each `assets/` that lies beside a manifest**, by the rules for `.hype` files: no link, no name that starts with a `.` or that some system does not hold. So does what the cache keeps of it. The hash's form keeps its name, `h2:`, as a repository with no `assets/` has the hash that it had.
  - So [`DESIGN.md`](../DESIGN.md#packages) gives up a part of what it refuses, "every file, by which a changed picture is another package": one in `assets/` is in the program, and every other still counts for nothing.
  - Cost: a file in `assets/` that nothing embeds counts too, and so does that of a neighbour in the repository, as its source does now.
- **A file that git ignores is there like any other**, as [a module is](../DESIGN.md), and one that is to stand aside gets a `.` before its name.
- **Both are `@intrinsic` functions with an ordinary signature**, by [`DESIGN.md`](../DESIGN.md#implementation), "The compiler treats no name in its own way", as no Hype can read a file of the package.
- **`embed_text` holds the file to UTF-8**, and an error shows the place of the first byte that is none. A file that is not there is an error at the path, in a branch for another system too. The bytes are the file's, with no line end changed.
- **The path is of the package in whose source the call stands**, so a library embeds its own files and no others'.
- **A file is written into the program once**, however many calls name it, and not at all where no code that is reached does. One holds 256 MiB at most.
- **It may be read by comptime code**, `comptime TABLE = parsed(embed_text<"table.csv">())`, under the limits of any. No effect is asked for, as the files are the package's as its source is: compiling still touches nothing else on the machine.
- **The [compiler's cache](../../compiler/hype/driver/AGENTS.md#what-the-compiler-made) counts `assets/` among a package's files**, so a changed picture is a changed package.
- **What `std` has in its `assets/` both compilers hold beside its text**, as no folder of it is there where a program is built. `library_files`, by which a compiler reads the text it holds, gets a neighbour, `library_assets() -> &[(path: &Str, bytes: &[u8])]`. It is built with the first such file, the table of the [time zones](time-zones.md).
- **Bytes stand at any address.** Data that is read as larger numbers, as SPIR-V is, is put together by the program.
  - Refused: a function for each number.

## The plan

1. **The two functions, in both compilers**, for a package in a folder. Tests: a text and bytes, exact; an empty file; one that is missing, that is no UTF-8, that is a link, that lies outside by `..`; a variable as the path; one file by two calls, once in the program; a call in comptime code; a library's file and the program's of one name.
2. **The hash, the fetch and the key of the compiler's cache take `assets/` along**, and each hash written in the repository of one that has them is made anew. Tests: a changed, an added and a renamed file, one outside `assets/`, and a fetched package that embeds.
3. **The editor**: a path is completed, goes to its file, and is told of as the file is added or removed.
4. **`DESIGN.md` has the rules**, under "Data known at compile time" and at the hash, and this file is deleted.
