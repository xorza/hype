# Arguments of a command line

A package `hype.args`: a program declares a struct, and gets it filled from its command line, with the help and the errors. The facts are [here](research/2026-12-26-args-math-images-desktop.md).

## Why

`hype` itself has [725 lines](../compiler/hype/driver/src/command.hype) for this: an enum of commands, a struct of all their options, a text of the help beside them, and a loop that knows each name again. An option is
written in four places, and nothing holds the help to what is parsed. The other programs here index `Env.args()` by hand.

## What it looks like

```
use args.{About, Arg, Args, Commands, Place}

@derive(Args)
struct Test {
    @Place @Arg(help: "The package's folder: the current one where none is named") package: Option[String],
    @Arg(help: "How many run at once", short: 'j', value: "count") jobs: u32 = 4,
    @Arg(help: "The tests to run: those whose name holds the text", value: "text") only: Vec[String],
    @Arg(help: "Print each as it starts") verbose: bool,
}

@derive(Commands)
enum Command {
    @Arg(help: "Run a package's tests") Test(of: Test),
    @Arg(help: "Report every error in a package") Check(of: Check),
}

fn main(heap: Heap) -> i32
        uses Env, Out {
    let command = Command.from_env(heap, &About(name: "hype", version: "0.1.0", says: "A compiler")) catch stop {
        return stop.tell()
    }
    match command { .Test(test) => ..., .Check(check) => ... }
}
```

```text
$ hype test --job 8
error: no option `--job`: `--jobs` is one
for more: hype test --help
```

## The library

```
/// What the help says of a field or a command.
export struct Arg { export help: &Str, export short: Option[char] = None, export value: &Str = "value" }
/// A field that is told by its place and not by its name. A `Vec` takes all that are left, and is the last.
export struct Place { }
/// A field that is a command, with the options of the struct it is in beside its own.
export struct Sub { }
export struct About { export name: &Str, export version: &Str, export says: &Str }

/// Of a struct. `Commands`, of an enum whose variants each hold one `Args`, or nothing, has the same two.
export trait Args {
    export fn from_env(heap: Heap, about: &About) -> Result[Self, Stop] uses Env
    export fn parse(heap: Heap, about: &About, args: &[&Str]) -> Result[Self, Stop]
}

/// What one argument says: numbers, `String`, `char`, and an enum with no fields by the names of its variants, by `@derive(Value)`.
export trait Value { fn read(heap: Heap, text: &Str) -> Option[Self] }
/// How often a field may be given, by its type: `bool`, `T`, `Option[T]`, `Vec[T]`.
export trait Field { ... }

/// Why there is nothing to run.
export enum Stop { Help(String), Version(String), Wrong(UsageError) }
impl Stop {
    /// Prints it, an error to the standard error, and gives what `main` returns: 0, or 2 for an error.
    export fn tell(self: &Self) -> i32 uses Out
}
@non_exhaustive
export enum UsageError { NoCommand, UnknownCommand(...), UnknownOption(...), NoValue(...), WrongValue(...), Missing(...), Repeated(...), OneTooMany(...), NotUtf8(...), Other(String) }
```

## Decided

- **The help stands in a marker, and what an option is where it is not given is the field's own default**, `@Arg(help: "...") jobs: u32 = 4`. The user's choice, and as Swift's [ArgumentParser](https://github.com/apple/swift-argument-parser). So `Test(...)` in a test and a command line
  leave out the same, and the help prints it. Refused: a marker for the default too, `@Fallback(value: 4_u32)`, which works today and is a second default beside the field's; the doc comment as the help, as clap, by which who edits a comment changes what a program prints.
- **For it reflection tells of a field `f.has_default`, and `f.default`, which is an error where there is none**, as `f.has(X)` and `f.attr(X)` do of a marker. `f.default` is a `comptime` value of the field's type. `DESIGN.md` says now that reflection does not tell it.
- **A declared type and no builder.** clap has both, [advises the first](https://docs.rs/clap/latest/clap/_faq/), and keeps the second for what is known as the program runs. Refused until a program needs that.
- **How often an option stands is its type's**: `bool` a flag, `T` once, `Option[T]` at most once, `Vec[T]` any number. As clap. Refused: a marker for it, which could disagree with the type.
- **A command is a variant that holds a struct.** Refused: the options as the variant's own fields, for which there is no struct of slots to fill, as [tried](research/2026-12-26-args-math-images-desktop.md#what-reflection-reads-today). A gain: a function takes a
  `&Test`.
- **A text is a `String`.** A `&Str` of the command line cannot be given through a trait, as the same trial shows.
- **The library never ends the program**: it gives a `Stop`, and `main` returns what `tell` says, so each `defer` runs and a test reads the text. Refused: an exit within `parse`, as clap's.
- **A name is the field's, with `-` for `_`, and a command's is the variant's in small letters**, `DryRun` as `dry-run`. No other can be given, so what is read in the code is what is typed.
- **`--name value`, `--name=value`, `-j 8`, `-j8`, `-abc` of flags, and `--` before what is no option.** Options stand anywhere, before and after a command. A lone `-` is a value.
- **A value that starts with `-` and is no number is given by `=`**, so `--only --verbose` is an error and no search for `--verbose`.
- **An option given twice is an error, and so is a part of a name.** Refused: the last one counts, as GNU's, by which a script hides a mistake; abbreviations, which an option added later [breaks](https://clig.dev/#subcommands).
- **The nearest name is told where at most two letters differ, and never run.**
- **`--help`, `-h`, `--version` and `help <command>` are the library's**, and win over any error beside them. A field of such a name or letter, two of one, a `Vec` place before another place, and an `Arg` left out are errors as the program is compiled.
- **The help is wrapped at 80 columns and has no color**, as `std` does not know a terminal's width until [`Terminal`](proposal-terminal.md) is there: then at the terminal's, up to 100, and with color.
- **An error is one line and where to read more**, not the whole help, which hides it.
- **Left out until a program needs one**: completions for shells, variables of the environment, options that exclude each other, which a program tells of by `UsageError.Other`.

## The plan

1. **`f.has_default` and `f.default`**, in both compilers and `DESIGN.md`, with cases in `tests/run` and `tests/check`.
2. **One struct**: `Arg`, `Place`, `Value`, `Field`, `Args`, `Stop`, the errors. Tests by tables of command lines, each with what it gives or its exact error.
3. **Commands**, and options above a command. The checks as the program is compiled, each a case in `tests/check`.
4. **Help**, held to its exact text, and the nearest name.
5. **`hype` itself goes by it**, `command.hype` with its `USAGE` and `Arguments` gone, and so do `examples/echo` and the programs of `tests/`. If `hype` cannot say something so, the library is wrong and is mended first.
