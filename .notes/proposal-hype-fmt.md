# `hype fmt`

Writes a package's files in the one style. [`DESIGN.md`](../DESIGN.md) has its core: no options, four spaces a
level, 100 columns, a list on one line where it fits, else an item a line with a comma after the last. Facts and
sources are in [`research/`](research/2026-12-22-fmt-port-debug-info.md).

```
$ hype fmt
src/world/map.hype
$ hype fmt --check
src/world/map.hype
1 file is not formatted
```

## Decisions

### The style

- **The formatter breaks the lines, whatever the author's breaks were.** Refused: breaks left to the author, as
  gofmt, where two layouts of one program pass; a last comma that keeps a list broken, as Zig's and Black's, a
  comma that means something.
- **A block stays on one line only where it is a value**: one expression, no statement, no comment, and the line
  fits, as rustfmt. The body of a function, of a loop and of an `if` that is a statement always breaks; an empty
  one is `{ }`. Refused: any block of one statement that fits, by which a body moves when it gains a second; the
  author's own break, two layouts of one program. Cost: `fn len(self: &Self) -> usize { self.len }` takes three
  lines, as do up to 540 blocks here.
- **An `if` is a value where something takes what it gives**: an operand, an argument, what follows `=`, `=>` or
  `return`, and the last expression of a block where it has an `else`.
- **`match` arms, and the members of an `impl` or a `trait`, take a line each**, as rustfmt. The fields of a
  struct and the variants of an enum are lists, so they stay on one line where they fit.
- **Neighbouring `use` lines are sorted; a blank line or a comment starts a new run**, as rustfmt. Refused: the
  order left alone; one sorted block for a file, which takes the author's groups.
- **One blank line between items or statements stays, more become one, and those at a block's ends go**, as
  Prettier. It is the one thing taken from the author's layout: where a thought ends is in no token. Refused:
  none kept; a line put between every two items.
- **The outermost list that does not fit breaks first, then the next inside it.** It is linear, and its result
  can be told by hand. Refused: a search for the best breaks, as Dart's.
- **A last argument that ends in a block keeps the call on its line**, as rustfmt: `each(|p| {`.
- **A long chain of calls breaks before every `.`, a long sum after every operator of its level.** The language
  leaves no choice for the second: a line that starts with an operator starts a statement.
- **A comment is never rewrapped, and one inside a list breaks it.** What does not fit after every break, as a
  long text, stays over 100 columns.

### The command

- **`hype fmt` writes the changed files of the package and names them.** `package.hype` and `src` are its files;
  dependencies are not touched.
- **`--check` writes nothing, names the files and ends with status 1**, for CI.
- **`--stdin` formats what it reads to the output**, for editors, which hold text that is not saved. Refused: a
  file as the argument, which stands where a package does.
- **A file with a syntax error is left as it is and its errors are printed**; the others are formatted, and the
  status is 1. Refused: a guess at a tree the parser had to mend.
- **Each result is parsed again before it is written, and must have the same tokens**, but for a list's last
  comma and the order of `use` lines, as Black checks its trees. A difference is a bug of the formatter, and
  stops it with the file untouched.

### How it is built

- **A crate of its own, `hype_fmt`, over `Ast`, `Tokens` and the text.** It takes `hype_syntax` alone, and gives
  text back.
- **Comments are found in the text between two tokens**, as `zig fmt` does. Refused: comments as tokens, which
  each function of the parser would step over.
- **It writes a flat list of text, possible breaks and groups, and one pass prints it.** Refused: measuring the
  tree again at each level, whose cost grows with depth.

## Plan

Each batch ends green, its lines of `DESIGN.md` and of the `AGENTS.md` files with it.

- [ ] **1. The printer**: text, breaks, groups and levels to lines of 100 columns. Tests: a group of exactly 100
  columns and one of 101; one group in another; wide characters.
- [ ] **2. Items and types**: every node outside a body, with comments, documentation, blank lines and `use`
  runs. A suite `tests/fmt/`, a `.hype` beside the `.fmt` it becomes.
- [ ] **3. Statements and expressions**: blocks, `match`, closures, chains, operators, `comptime` in lists.
- [ ] **4. The sweep**: every `.hype` file of the repository that parses keeps its tokens and its comments, and a
  second format changes nothing. The same over the corpus's mutations that still parse.
- [ ] **5. The command**, `--check` and `--stdin`. Tests in `hype_driver`: a changed file, an unchanged one that
  is not written, a syntax error beside a good file, a dependency left alone.
- [ ] **6. The repository's own code**: `library`, `tests/run` and `tests/packages` are formatted, and the gate
  checks them. The other suites keep their layout, which is what they test. The places in `.out` files move
  with the lines, and are blessed and read.

Done when CI checks `library` on every lane.

## Risks

- **Batch 6 is a large diff with no change of meaning**, so it is a commit of its own.
- **About 80 kinds of node each need a rule.** The sweep finds a lost token, not an ugly line; batches 2 and 3
  are read by eye.
