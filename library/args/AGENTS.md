# `hype.args`

A command line, read into a struct that the program declares, with its help and its errors. `hype` itself goes by it, in [`command.hype`](../../compiler/hype/driver/src/command.hype).

`Args` is derived, and alone sees a program's types.

- **The help stands in a marker, and what a field is where it is not given is the field's own default**, `@Arg(help: "...") jobs: u32 = 4`, as in Swift's [ArgumentParser](https://github.com/apple/swift-argument-parser). So `Test()` in a test and a command line leave out the same, and the help prints it.
- **A declared type and no builder.** clap has both, and [advises the first](https://docs.rs/clap/latest/clap/_faq/).
- **How often a field stands is its type's**: `bool` a flag, `T` once, `Option<T>` at most once, `Vec<T>` any number.
- **One trait of a value, `Value`**, that also says how often its field stands.
- **The one trait is of a struct, whose fields are options, and of an enum, whose variants are commands**, as [serde](https://serde.rs/derive.html) has one of both. A command is a variant that holds one type with `Args`, or nothing, so a function takes a `&Test`, and commands of commands are an enum in an enum.
  - Refused: a trait of each, as clap's [`Parser` and `Subcommand`](https://docs.rs/clap/latest/clap/_derive/index.html), whose six functions were the same.
- **A struct with a `Sub` has no `Place`**, as a word would be either, and no `Rest`, as what follows `--` is the command's. Its options stand before and after the command, and one of the same name below it wins.
- **A text is a `String`.** A `&Str` of the command line cannot be given [through a trait](../../docs/research/2026-12-26-args-math-images-desktop.md#what-reflection-reads-today).
- **The library never ends the program**: it gives a `Stop`, and `main` returns what `tell` says, so each `defer` runs and a test reads the text. The status is a `u8`, as that of `main`: 2 for a wrong line, and 1 where nothing could be printed.
- **A name is the field's, with `-` for `_`, and a command's is the variant's in small letters**, `DryRun` as `dry-run`, so what is read in the code is what is typed. `Arg.name` is for a name that no field or variant can have, as `fmt`, which is the language's.
- **`--name value`, `--name=value`, `-j 8`, `-j8`, `-abc` of flags, and `--` before what is no option.** Options stand anywhere. A lone `-` is a value. What follows `--` goes to the `Rest`, where a struct has one, and else to its places.
- **A value that starts with `-` and is no number is given by `=`**, so `--only --verbose` is an error and no search for `--verbose`.
- **An option given twice is an error, and so is a part of a name.**
  - Refused: the last one counts, as GNU's, by which a script hides a mistake.
- **The nearest name is told where at most two letters differ, and no more than one in three, and is never run.**
- **`--help`, `-h`, `--version` and `help <command>` are the library's**, and win over any error beside them. An `h` behind a letter that nobody has is no `-h`, as it may be that one's value. A field or a command of such a name is an error as the program is compiled.
- **The help is as wide as the terminal, up to 100 columns**, as a longer line is hard to read, and 80 where there is none. Titles are bold and underlined and what is typed is bold, as [clap's](https://docs.rs/clap/latest/clap/builder/struct.Styles.html) are, so it is read in any theme. `parse`, which has no effect, lays it out as for a file.
- **An error is one line and where to read more**, not the whole help, which hides it. It names the command that was understood where it was met.
- **Left out until a program needs one**: completions for shells, variables of the environment, a command that may be left out, options that exclude each other, which a program tells of by `UsageError.Other`.
