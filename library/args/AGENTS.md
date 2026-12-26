# `hype.args`

A command line, read into a struct that the program declares, with its help and its errors. `hype` itself goes by it, in
[`command.hype`](../../compiler/hype/driver/src/command.hype), so the bootstrap builds it and it uses only what the bootstrap knows.

`Args` and `Commands` are derived, and alone see a program's types. They give the rest a `Shape`, by which `line.hype` tells which argument is
which and `help.hype` writes the help, once for every program. `flaw.hype` finds, as a program is compiled, what no line could fill.

- **The help stands in a marker, and what a field is where it is not given is the field's own default**, `@Arg(help: "...") jobs: u32 = 4`, as in Swift's
  [ArgumentParser](https://github.com/apple/swift-argument-parser). So `Test()` in a test and a command line leave out the same, and the help prints it. Refused: a marker
  for the default too, a second one beside the field's; the doc comment as the help, as clap, by which who edits a comment changes what a program prints.
- **A declared type and no builder.** clap has both, and [advises the first](https://docs.rs/clap/latest/clap/_faq/). Refused until a program knows its options only as it runs.
- **How often a field stands is its type's**: `bool` a flag, `T` once, `Option[T]` at most once, `Vec[T]` any number. As clap. Refused: a marker for it, which could disagree with the
  type.
- **One trait of a value, `Value`**, that also says how often its field stands. Refused: a second one of a field, by which `Option[T]` and `T` need two derives and two bounds.
- **A command is a variant that holds one struct, or nothing**, so a function takes a `&Test`. Refused: the options as the variant's own fields, which have no type to name.
- **A struct with a `Sub` has no `Place`**, as a word would be either. Its options stand before and after the command, and one of the same name below it wins.
- **A text is a `String`.** A `&Str` of the command line cannot be given [through a trait](../../docs/research/2026-12-26-args-math-images-desktop.md#what-reflection-reads-today).
- **The library never ends the program**: it gives a `Stop`, and `main` returns what `tell` says, so each `defer` runs and a test reads the text. Refused: an exit within `parse`, as clap's.
  The status is a `u8`, as that of `main`: 2 for a wrong line, and 1 where nothing could be printed.
- **A name is the field's, with `-` for `_`, and a command's is the variant's in small letters**, `DryRun` as `dry-run`, so what is read in the code is what is typed. `Arg.name` is for a name
  that no field or variant can have, as `fmt`, which is the language's.
- **`--name value`, `--name=value`, `-j 8`, `-j8`, `-abc` of flags, and `--` before what is no option.** Options stand anywhere. A lone `-` is a value. What follows `--` goes to the `Rest`, where
  a struct has one, and else to its places.
- **A value that starts with `-` and is no number is given by `=`**, so `--only --verbose` is an error and no search for `--verbose`.
- **An option given twice is an error, and so is a part of a name.** Refused: the last one counts, as GNU's, by which a script hides a mistake; abbreviations, which an option added later
  [breaks](https://clig.dev/#subcommands).
- **The nearest name is told where at most two letters differ, and no more than one in three, and is never run.**
- **`--help`, `-h`, `--version` and `help <command>` are the library's**, and win over any error beside them. A field or a command of such a name is an error as the program is compiled.
- **The help is as wide as the terminal, up to 100 columns**, as a longer line is hard to read, and 80 where there is none. Titles are bold and underlined and what is typed is bold, as
  [clap's](https://docs.rs/clap/latest/clap/builder/struct.Styles.html) are, so it is read in any theme. `parse`, which has no effect, lays it out as for a file. What a program adds to it, `About.more`, is printed as it stands.
- **An error is one line and where to read more**, not the whole help, which hides it. It names the command that was understood where it was met.
- **Each type is named by its module, `use args.arg.Arg`**, as a name has one home.
- **Left out until a program needs one**: completions for shells, variables of the environment, a command that may be left out, options that exclude each other, which a program tells of by
  `UsageError.Other`.
