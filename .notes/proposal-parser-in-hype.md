# The lexer and the parser in Hype

The first real program: `hype_syntax` written in Hype, held to `tests/syntax/` and `tests/manifest/`. It shows
what the language lacks, and how fast its programs are. Facts are in
[`research/`](research/2026-12-22-fmt-port-debug-info.md).

```
$ hype run compiler -- tests/syntax/blocks.hype
File
...
```

## Decisions

- **It is the first code of the compiler in Hype**, the package `compiler/` that [`AGENTS.md`](../AGENTS.md)
  plans. Refused: an example, thrown away when the port starts.
- **The design is the Rust one**: the same modules, the same flat columns, the same names, so a change is carried
  from one to the other by reading. Refused: a design of its own, where a different tree has two possible
  causes.
- **What Rust writes with macros, Hype writes with reflection**: one trait goes through `Self.variants` and
  `v.fields` to store a node, read it back and print it. Refused: a generated file, a second source of the
  node list.
- **The program prints what the expected file holds**: the tree, or the errors and then the tree. So
  `hype_source`'s diagnostics and the table of character widths are carried over too. Refused: the trees alone,
  which leaves every `.err` case out. `--manifest` reads the file as a manifest.
- **`width/table.py` writes the table for both languages** from the same input.
- **A Rust test builds it once and runs it on each case**, on every lane of CI. The two parsers are compared on
  every other `.hype` file of the repository too, which needs no expected file. Refused: the interpreter for
  these runs, whose own cases are `tests/run/`.
- **What is decided and not built is built first; what the language refuses is written another way.** No
  guard, no range pattern and no `while let` is added for this. A gap that needs a new rule goes to the user.
- **A library function is added where the port uses it twice**, with its test: likely `Vec`'s `last`,
  `last_mut`, `truncate` and `extend`.

## Plan

Each batch ends green, its lines of `DESIGN.md` and of the `AGENTS.md` files with it.

- [ ] **2. The package and its lexer**: ids, tokens, literals, escapes, blocks of text. `@test`s with the cases
  of `lexer/tests.rs`. The gate runs `hype test compiler`.
- [ ] **3. The nodes and the tree**: storage by reflection, and the dump. Tests: each kind of field written and
  read back.
- [ ] **4. The parser**: items, types, statements, expressions, recovery, the limit on nesting, manifests.
- [ ] **5. The diagnostics**: lines, columns, widths, underlines, in the order the Rust test sorts them.
- [ ] **6. The suites**: the test that builds the program and runs both suites, then the comparison over the
  whole repository, its own source included.
- [ ] **7. The measurement**: time and memory on the repository's Hype code, beside the Rust parser's in a release
  build. It goes to `research/`, and decides whether the optimizing backend moves up in the roadmap.

Done when both suites pass on every lane.

## Declined

- **`&vec[a..b]`**: its `Index[Range[usize]]` gives a `[T]`, and `DESIGN.md` marks a type parameter and a trait
  `@unsized`, not an associated type. That is a rule for the user to take. `&vec.as_slice()[a..b]` is the same.
- **A `comptime` array that holds text**: nothing in the parser needs one, now that a text is matched. It would
  be copied to the stack at each use, its addresses filled in one by one.

## Risks

- **More gaps will show than the ones found.** Each is logged or built as it comes; batches 2 to 4 grow by them.
- **Two parsers have to change together from then on.** The suites fail until both have a new form: that is
  their purpose, and a cost for each change of syntax.
- **With no optimizing backend it may be slow.** The suites are small; the comparison over the repository is
  timed first, and cut to a share of the files if it takes over a second.
