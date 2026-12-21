# Editors

Editor support for `.hype` files, and for the `.ast` and `.err` expectations of the parser
corpus: two tree-sitter grammars and the Zed extension that colors with them.

- **`tree-sitter-hyperion`** — the grammar of a `.hype` file, a source file or a manifest.
- **`tree-sitter-hyperion-ast`** — the tree `Ast::dump` writes, under the diagnostics of an `.err`
  file, whose quoted source lines it hands to the first grammar.
- **`zed`** — the extension: the two languages, and their queries.

Decisions:

- **In this repository, beside the compiler**, as Slint keeps `editors/tree-sitter-slint` and
  `editors/zed`, so a change of syntax and of its grammar is one commit. Zed's extension registry
  takes an extension from a subfolder (`path` in its `extensions.toml`), and a grammar too
  (`path` in `[grammars.*]`). Refused: repositories of their own, as Gleam's, which split each
  change of syntax across two.
- **The grammar follows the compiler's tree**: a rule per `Node` of `node.rs`, its name in snake
  case, its fields under theirs. `check_grammars.py` holds it there: the tree of every case in
  `crates/hyperion_syntax/tests` with an `.ast` file is printed as `Ast::dump` prints one and
  compared byte for byte. It runs by hand after a change to the syntax or to a grammar, as CI has
  no tree-sitter CLI. Refused: a grammar of tokens alone, which drifts from nothing but cannot
  give an outline or tell a type from a value by its place.
- **The generated parser is committed**: Zed compiles `src/parser.c` and `src/scanner.c` at the
  pinned commit and never runs `tree-sitter generate`. `tree-sitter generate --js-runtime native`
  writes them with the CLI's own JavaScript engine, without Node.
- **The scanner is C**, the one language Zed compiles a grammar's code from. It reads the two
  tokens the compiler tells apart by looking past the next one: the line end that closes a
  statement, and the comma that goes on a `uses` list.
- **`extension.toml` pins the commit of the grammars' last change**, which Zed fetches from GitHub:
  a change to a grammar is pushed, then the pin moves to its commit.
