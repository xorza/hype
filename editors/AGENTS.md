# Editors

Editor support for `.hype` and `.hon` files: a tree-sitter grammar and the Zed extension that colors with it, and a VS Code
extension of a TextMate grammar.

- **`tree-sitter-hype`** — the grammar of a `.hype` file and of a `.hon` one.
- **`zed`** — the extension: the language, its queries, and the crate that starts `hype lsp`.
- **`zed-icons`** — a second Zed extension: an icon theme that adds the icon of both files to
  Zed's default icons.
- **`vscode`** — the language for VS Code: a manifest, a TextMate grammar, the brackets and
  comments of both files, and their icon.
- **`check_grammars.py`** — both grammars against the compiler's test files, with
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
- **A `.hon` file has the grammar and the language of a `.hype` one**, whose tree holds one value in place of items, as the extensions for Zig have
  `.zig` and `.zon`, [Zed's](https://github.com/zed-extensions/zig/blob/main/languages/zig/config.toml) and [VS Code's](https://github.com/ziglang/vscode-zig/blob/master/package.json). Its values are expressions of Hype, so they are colored so. Refused: a grammar of its own, a second copy of what a text and a number are. Cost: a file
  of the one kind with what only the other may hold has no error from the grammar; `hype lsp` tells it.
- **The dumps of the compiler's tests, `.ast`, `.hir`, `.mir` and `.err`, have no grammar**, and are read as plain text. Refused: the
  three that there were, which followed no compiler and read none of the real dumps of a large program, for a file that a person who works on the compiler reads now and then.
- **Each part of a rule that may be left out, and that something follows, is a hidden rule of its own**, as `_fn_type_params` is: the generator takes each way
  through a rule for a production, so parts beside one another multiply the states. Four of them brought the parser from 10,617 states and 17.9 MB of C to 4,989 and 8.1.
  `tree-sitter generate --report-states-for-rule -` names the rules with the most.
- **The generated parser is committed**: Zed compiles `src/parser.c` and `src/scanner.c` at the
  pinned commit and never runs `tree-sitter generate`. `tree-sitter generate --js-runtime native`
  writes them with the CLI's own JavaScript engine, without Node. The CLI is the version
  `check_grammars.py` names, as each writes its own C.
- **The scanner is C**, the one language Zed compiles a grammar's code from. It reads the
  tokens the compiler tells apart by looking past the next one, the line end that closes a
  statement and the `<` that opens a list of types, and the parts of a text of
  several lines, which ends at a line as far in as the one that opens it.
- **`extension.toml` pins the commit of the grammar's last change**, which Zed fetches from GitHub:
  a change to it is pushed, then the pin moves to its commit. Until it does, Zed refuses a language
  whose queries name a new node, so `check_grammars.py` fails on a pin that is not pushed or whose parser
  is not `HEAD`'s, and on a query that the grammar does not hold.
- **Zed starts the server, VS Code does not yet.** Zed asks an extension's Rust code for the command, so `zed` has a
  crate on [`zed_extension_api`](https://docs.rs/zed_extension_api), the one dependency of the repository, apart
  from the package of the tests, which has none. It takes the `hype` of the project's path. One that the
  settings name is started by Zed itself, with the words that stand there and no other:
  `"lsp": {"hype": {"binary": {"path": "…", "arguments": ["lsp"]}}}`.
  Refused: a `hype` that the extension fetches, as none is there to download.
- **`semantic_token_rules.json` says what Zed's own rules leave out**: a constant is a `variable` that is
  `readonly`, the protocol's word, where Zed's rule looks for `constant`, and a variant has the color the
  grammar gives it. Where a rule of a person's settings speaks of the same, it wins.
- **CI does not build Zed's crate**, as it takes Rust's `wasm32-wasip2` target and nothing here depends on it:
  `cargo clippy` in its folder checks it on any machine.
- **VS Code colors from a TextMate grammar**, the one way an extension adds a language's colors
  there ([syntax highlight guide](https://code.visualstudio.com/api/language-extensions/syntax-highlight-guide)),
  and what nearly every language extension ships. It reads tokens alone: a name is told by its
  spelling and the token beside it. Exact colors are the semantic tokens of `hype lsp`, which it does
  not start yet. Refused: tree-sitter compiled to wasm inside an
  extension of code, a dependency on `web-tree-sitter` and a build of its own.
- **Every plain name in VS Code is `variable.other`**, a field before its `:` too, as in [Rust's grammar](https://github.com/microsoft/vscode/blob/main/extensions/rust/syntaxes/rust.tmLanguage.json),
  so the fields of a `.hon` file have a color. Refused: a scope of a property there, as tokens alone do not tell a field from a parameter.
- **The extension holds no code and no dependency**: a manifest and JSON, loaded as they are.
- **`check_grammars.py` holds the TextMate grammar to the tree-sitter one**: each token the
  tree-sitter grammar finds in the corpus must carry the scope its kind expects. `textmate.py`
  tokenizes as `vscode-textmate` does, with Python's `re` for Oniguruma, so a pattern keeps to
  the syntax both read alike. Refused: `vscode-tmgrammar-test`, an npm dependency and Node.
- **A `.hype` and a `.hon` file have the logo as their icon in VS Code**, the language's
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
