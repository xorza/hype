# Editors

Editor support for `.hype` files, for the `.ast` and `.err` expectations of the parser corpus,
and for the `.hir`, `.mir` and `.err` ones of `sema`: four tree-sitter grammars and the
Zed extension that colors with them, and a VS Code extension of TextMate grammars.

- **`tree-sitter-hype`** — the grammar of a `.hype` file, a source file or a manifest.
- **`tree-sitter-hype-ast`** — the tree `Ast.dump` writes, under the diagnostics of an `.err`
  file, whose quoted source lines it hands to the first grammar; a checker's `.err` file holds
  the diagnostics alone.
- **`tree-sitter-hype-hir`** — the typed bodies `Hir.dump` writes, with a `test/` file of
  the forms no compiler test prints yet.
- **`tree-sitter-hype-mir`** — the bodies `Program.dump_mir` writes, with a `test/` file of
  the forms no compiler test prints yet.
- **`dump_rules.js`** — what the last two grammars share: a type and a path, which both dumps
  write alike.
- **`zed`** — the extension: the four languages, their queries, and the crate that starts `hype lsp`.
- **`zed-icons`** — a second Zed extension: an icon theme that adds the icon of `.hype` files to
  Zed's default icons.
- **`vscode`** — the same four languages for VS Code: a manifest, a TextMate grammar each, and
  the brackets and comments of `.hype` files, and their icon.
- **`check_grammars.py`** — every grammar here against the compiler's test files, with
  `textmate.py`, which reads a TextMate grammar as VS Code does.

Decisions:

- **In this repository, beside the compiler**, as Slint keeps `editors/tree-sitter-slint` and
  `editors/zed`, so a change of syntax and of its grammar is one commit. Zed's extension registry
  takes an extension from a subfolder (`path` in its `extensions.toml`), and a grammar too
  (`path` in `[grammars.*]`). Refused: repositories of their own, as Gleam's, which split each
  change of syntax across two.
- **The grammar follows the compiler's tree**: a rule per `Node` of `node.hype`, its name in snake
  case, its fields under theirs. `check_grammars.py` holds it there: the tree of every case in
  `tests/` with an `.ast` file is printed as `Ast.dump` prints one and
  compared byte for byte. It runs by hand after a change to the syntax or to a grammar, as CI has
  no tree-sitter CLI. Refused: a grammar of tokens alone, which drifts from nothing but cannot
  give an outline or tell a type from a value by its place.
- **The generated parser is committed**: Zed compiles `src/parser.c` and `src/scanner.c` at the
  pinned commit and never runs `tree-sitter generate`. `tree-sitter generate --js-runtime native`
  writes them with the CLI's own JavaScript engine, without Node. The CLI is the version
  `check_grammars.py` names, as each writes its own C.
- **The scanner is C**, the one language Zed compiles a grammar's code from. It reads the two
  tokens the compiler tells apart by looking past the next one, the line end that closes a
  statement and the comma that goes on a function type's `uses` list, and the parts of a text of
  several lines, which ends at a line as far in as the one that opens it.
- **`extension.toml` pins the commit of the grammars' last change**, which Zed fetches from GitHub:
  a change to a grammar is pushed, then the pin moves to its commit. Until it does, Zed refuses a language
  whose queries name a new node, so `check_grammars.py` fails on a pin that is not pushed or whose parsers
  are not `HEAD`'s, and on a query that its grammar does not hold.
- **Zed starts the server, VS Code does not yet.** Zed asks an extension's Rust code for the command, so `zed` has a
  crate on [`zed_extension_api`](https://docs.rs/zed_extension_api), the one dependency of the repository, apart
  from the package of the tests, which has none. It takes the `hype` of the settings, `lsp.hype.binary.path`, or of the project's path.
  Refused: a `hype` that the extension fetches, until a release has one.
- **`semantic_token_rules.json` says what Zed's own rules leave out**: a constant is a `variable` that is
  `readonly`, the protocol's word, where Zed's rule looks for `constant`, and a variant has the color the
  grammar gives it. Where a rule of a person's settings speaks of the same, it wins.
- **CI does not build Zed's crate**, as it takes Rust's `wasm32-wasip2` target and nothing here depends on it:
  `cargo clippy` in its folder checks it on any machine.
- **VS Code colors from TextMate grammars**, the one way an extension adds a language's colors
  there ([syntax highlight guide](https://code.visualstudio.com/api/language-extensions/syntax-highlight-guide)),
  and what nearly every language extension ships. They read tokens alone: a name is told by its
  spelling and the token beside it. Exact colors are the semantic tokens of `hype lsp`, which it does
  not start yet. Refused: tree-sitter compiled to wasm inside an
  extension of code, a dependency on `web-tree-sitter` and a build of its own.
- **The extension holds no code and no dependency**: a manifest and JSON, loaded as they are.
  Its `engines.vscode` is a release known to hold every contribution it uses: no release note
  dates `autoCloseBefore`, so an older floor would be a guess.
- **`check_grammars.py` holds the TextMate grammars to the tree-sitter one**: each token the
  tree-sitter grammar finds in the corpus must carry the scope its kind expects. `textmate.py`
  tokenizes as `vscode-textmate` does, with Python's `re` for Oniguruma, so a pattern keeps to
  the syntax both read alike. Refused: `vscode-tmgrammar-test`, an npm dependency and Node.
- **A `.hype` file has the logo as its icon in VS Code**, the language's
  [default icon](https://code.visualstudio.com/api/extension-guides/file-icon-theme#language-default-icons),
  shown under a file icon theme that has none of its own for it. A package holds its own files, so it is
  a copy, and on a light theme a darker green, as the logo's fades on white; `check_grammars.py` holds
  both to `assets/logo.svg`.
- **Zed gives a language's extension no place for an icon**, so `zed-icons` is an extension of its
  own: only an icon theme maps a suffix to one, and the registry takes an icon theme extension that
  provides [nothing else](https://zed.dev/docs/extensions/publishing/prerequisites). What the theme
  does not map keeps Zed's default icon. It is a dark theme and a light one, each the logo in
  a muted green, as its lime outshines Zed's gray icons beside it, and `check_grammars.py` holds
  both to `assets/logo.svg`. Refused: an icon for
  `.err`, a suffix other projects use too.
