"""The grammars against the compiler, run by hand after a change to either.

- Each generated parser is what `tree-sitter generate` writes from its `grammar.js` today, as Zed
  compiles the committed one.
- Each query of the Zed extension compiles against its grammar, as Zed refuses a language of which
  one does not.
- The commit `zed/extension.toml` pins holds the parsers of `HEAD`, as Zed compiles those of the
  pin, and is pushed, as Zed fetches it. A parser not committed yet is only told of, as no pin can
  name it.
- No index of a parser's field map is past what its C type holds.
- The word lists that copy the compiler's are its lists: the keywords of `token.hype` in
  `grammar.js`, the kinds of `node.hype` with no field in the tree grammar, and the operators of
  `sema` in the HIR queries.
- Each `<case>.hype` of `tests` with a `<case>.ast` beside it is parsed by
  `tree-sitter-hype`, its tree printed as `Ast.dump` prints one, and compared with the
  `.ast` file byte for byte. The kinds and the order of their fields are read from `node.hype`.
- Every other Hype file of the repository, the library and the compiler among them, is parsed by it
  without an error.
- Each `.ast` and `.err` file there is parsed by `tree-sitter-hype-ast` without an error, each
  `.hir` file of `tests` and of
  `tree-sitter-hype-hir/test` by `tree-sitter-hype-hir`, and each `.mir` file by
  `tree-sitter-hype-mir` alike.
- The VS Code grammars give each token tree-sitter finds in those files the scope its kind
  expects, read by `textmate.py` as VS Code reads them, and every keyword a keyword's scope.

It needs the tree-sitter CLI of `CLI_VERSION` on the path, and runs from any folder.
"""

import filecmp
import functools
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
import xml.etree.ElementTree as ET
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path

VISIBILITY = {"export": "Exported", "parent": "Parent", "pub": "Package", None: "Private"}
UNARY = {
    ("-",): "Neg",
    ("!",): "Not",
    ("*",): "Deref",
    ("*", "mut"): "DerefMut",
    ("&",): "Ref",
    ("&", "mut"): "RefMut",
}
BINARY = {
    "*": "Mul", "/": "Div", "%": "Rem", "+": "Add", "-": "Sub", "<<": "Shl", ">>": "Shr",
    "&": "BitAnd", "^": "BitXor", "|": "BitOr", "==": "Eq", "!=": "Ne", "<": "Lt", "<=": "Le",
    ">": "Gt", ">=": "Ge", "&&": "And", "||": "Or",
    "=": "Assign", "+=": "AddAssign", "-=": "SubAssign", "*=": "MulAssign", "/=": "DivAssign",
    "%=": "RemAssign", "&=": "BitAndAssign", "|=": "BitOrAssign", "^=": "BitXorAssign",
    "<<=": "ShlAssign", ">>=": "ShrAssign",
}


def between(text: str, start: str, end: str) -> str:
    """What stands between the first `start` and the `end` after it, without its comments."""
    at = text.index(start) + len(start)
    return re.sub(r"//[^\n]*", "", text[at : text.index(end, at)])


def node_table(source: str) -> dict[str, list[tuple[str, str]]]:
    """Kind -> [(field, type)], from the variants of `Node`, each by the name its dump has."""
    arms = re.findall(r'"(\w+)" => "(\w+)"', between(source, "\nfn label(", "\n}"))
    assert arms, "label gives names of the dump"
    label = dict(arms)
    table = {}
    variants = between(source, "\nexport enum Node {", "\n}")
    for name, fields in re.findall(r"\b([A-Z][A-Za-z]*)\s*(?:\(([^)]*)\))?\s*,", variants):
        parts = (part.split(":", 1) for part in fields.split(",") if part.strip())
        table[label.get(name, name)] = [
            (label.get(field.strip(), field.strip()), ty.strip()) for field, ty in parts
        ]
    assert "File" in table, "node.hype declares File"
    assert "Error" in table, "node.hype declares Error, the last kind"
    return table


def quoted(text: str, start: str, end: str) -> set[str]:
    """The double-quoted strings between the first `start` and the `end` after it."""
    at = text.index(start)
    return set(re.findall(r'"([^"]*)"', text[at : text.index(end, at)]))


def camel(snake: str) -> str:
    return "".join(part.capitalize() for part in snake.split("_"))


# Where a pattern stands in another, or in a statement.
PATTERN_FIELDS = {
    ("Let", "pattern"),
    ("Paren", "inner"),
    ("Tuple", "fields"),
    ("Call", "args"),
    ("Labeled", "value"),
    ("Binary", "lhs"),
    ("Binary", "rhs"),
}


class Dumper:
    def __init__(self, table, text: bytes, root_kind: str):
        self.table = table
        self.lines = text.split(b"\n")
        self.root_kind = root_kind
        self.out = []

    def slice(self, el) -> str:
        srow, scol, erow, ecol = (int(el.get(k)) for k in ("srow", "scol", "erow", "ecol"))
        assert srow == erow, "a token is on one line"
        return self.lines[srow][scol:ecol].decode()

    @staticmethod
    def tokens(el) -> list[str]:
        """The anonymous tokens directly under `el`."""
        text = (el.text or "") + "".join(child.tail or "" for child in el)
        return text.split()

    @staticmethod
    def word_before(el, child) -> str | None:
        """The anonymous token right before `child`, a child of `el`."""
        before = el.text
        for sibling in el:
            if sibling is child:
                return ((before or "").split() or [None])[-1]
            before = sibling.tail
        raise AssertionError("a child of `el`")

    @classmethod
    def word_of(cls, kind: str, field: str, el, child, around: str | None) -> str | None:
        """The `let` or `mut` that the names of `child` have, a child of `el` under `field`."""
        if (kind, field) not in PATTERN_FIELDS:
            return None
        before = cls.word_before(el, child)
        return before if before in ("let", "mut") else around

    def dump(self, el, indent: int, label: str | None, word: str | None = None):
        """Writes `el`. `word` is the `let` or `mut` before the brackets of a pattern around it."""
        kind = self.root_kind if el.tag == "file" else camel(el.tag)
        fields = self.table[kind]
        children = {}
        for child in el:
            if child.get("field") is not None:
                children.setdefault(child.get("field"), []).append(child)
        known = {name for name, _ in fields}
        assert set(children) <= known, f"{kind}: fields {set(children) - known} are not in node.hype"
        tokens = self.tokens(el)
        # The compiler has a name under a `mut` before its brackets as one with its own.
        if kind == "Name" and word == "mut":
            named = f"{label}: " if label else ""
            self.out.append("  " * indent + f"{named}MutBind name={self.slice(el)}")
            return

        line = "  " * indent + (f"{label}: " if label else "") + kind
        for name, ty in fields:
            if ty in ("TokenId", "Option[TokenId]"):
                if name in children:
                    (token,) = children[name]
                    line += f" {name}={self.slice(token)}"
                else:
                    assert ty.startswith("Option"), f"{kind}.{name} is missing"
            elif ty == "Visibility":
                level = next((word for word in ("export", "parent", "pub") if word in tokens), None)
                line += f" {name}={VISIBILITY[level]}"
            elif ty == "TestKind":
                line += f" {name}={tokens[0].capitalize()}"
            elif ty == "Asyncness":
                line += f" {name}={'Async' if 'async' in tokens else 'Plain'}"
            elif ty == "EffectForm":
                (form,) = tokens or ["plain"]
                line += f" {name}={form.capitalize()}"
            elif ty == "Safety":
                line += f" {name}={'Unsafe' if 'unsafe' in tokens else 'Safe'}"
            elif ty == "Linkage":
                line += f" {name}={'Extern' if 'extern' in tokens else 'Own'}"
            elif ty == "Mutability":
                line += f" {name}={'Mutable' if 'mut' in tokens else 'Shared'}"
            elif ty == "Capture":
                line += f" {name}={'ByValue' if 'move' in tokens else 'ByRef'}"
            elif ty == "UnaryOp":
                line += f" {name}={UNARY[tuple(tokens)]}"
            elif ty == "RangeLimits":
                line += f" {name}={'Closed' if '..=' in tokens else 'HalfOpen'}"
            elif ty == "BinaryOp":
                (op,) = tokens
                line += f" {name}={BINARY[op]}"
            else:
                assert ty in ("NodeId", "Option[NodeId]", "NodeList"), f"{kind}.{name}: {ty}"
        if not fields and kind not in ("Unit", "LineEnd"):
            line += " " + self.slice(el)
        self.out.append(line)

        for name, ty in fields:
            nodes = children.get(name, [])
            # `x:` alone, whose value the compiler has at the token of the name.
            if kind in ("Labeled", "FieldValue") and name == "value" and not nodes:
                nodes = children["name"]
            if ty in ("NodeId", "Option[NodeId]"):
                assert len(nodes) <= 1, f"{kind}.{name} holds one node"
                if nodes:
                    self.dump(nodes[0], indent + 1, name, self.word_of(kind, name, el, nodes[0], word))
                else:
                    assert ty.startswith("Option"), f"{kind}.{name} is missing"
            elif ty == "NodeList" and nodes:
                self.out.append("  " * (indent + 1) + name + ":")
                for node in nodes:
                    self.dump(node, indent + 2, None, self.word_of(kind, name, el, node, word))


def tree_sitter(*args: str, cwd: Path | None = None) -> str:
    """The CLI's output. A warning fails the check, as an error does."""
    run = subprocess.run(["tree-sitter", *args], cwd=cwd, capture_output=True, text=True)
    assert run.returncode == 0, f"tree-sitter {args} failed:\n{run.stderr}"
    assert not run.stderr, f"tree-sitter {args} warned:\n{run.stderr}"
    return run.stdout


def parse(config: Path, *args: str) -> str:
    """The tree of a file, by the grammar of `config`'s folders whose file types hold its own. The
    CLI exits with 1 on a tree that holds an error, for its caller to report."""
    command = ["tree-sitter", "parse", "--config-path", str(config), *args]
    run = subprocess.run(command, capture_output=True, text=True)
    assert not run.stderr, f"{command} warned:\n{run.stderr}"
    assert run.stdout.strip(), f"{command} printed nothing"
    broken = "ERROR" in run.stdout or "MISSING" in run.stdout
    assert run.returncode == (1 if broken else 0), f"{command} exited with {run.returncode}"
    return run.stdout


# What `TSMapSlice` of `parser.h` holds.
FIELD_MAP_INDEX_MAX = 2**16 - 1


def check_field_map(grammar: Path) -> int:
    """`tree-sitter generate` writes a field map of any length, and says nothing of an index past
    what the parser's C type holds, by which a node gets the fields of another."""
    parser = (grammar / "src/parser.c").read_text()
    table = re.search(r"ts_field_map_slices\[[^=]*= \{(.*?)\n\};", parser, re.S)
    assert table, f"{grammar.name} has no field map"
    greatest = max(int(index) for index in re.findall(r"\.index = (\d+)", table[1]))
    if greatest > FIELD_MAP_INDEX_MAX:
        print(f"FAIL  {grammar.name}: a field map index of {greatest} is over {FIELD_MAP_INDEX_MAX}")
        return 1
    return 0


# The CLI the committed parsers are from: another writes other C from the same grammar. A new one is
# taken by generating all four anew with it.
CLI_VERSION = "0.27.3"


def check_cli_version() -> int:
    version = tree_sitter("--version").split()[1]
    if version != CLI_VERSION:
        print(f"FAIL  tree-sitter is {version}, and the parsers are generated by {CLI_VERSION}")
        return 1
    return 0


def check_generated(grammar: Path) -> int:
    with tempfile.TemporaryDirectory() as out:
        tree_sitter("generate", "--js-runtime", "native", "-o", out, "grammar.js", cwd=grammar)
        names = ["grammar.json", "node-types.json", "parser.c"]
        names += [f"tree_sitter/{p.name}" for p in (Path(out) / "tree_sitter").iterdir()]
        stale = [n for n in names if not filecmp.cmp(Path(out) / n, grammar / "src" / n, False)]
    for name in stale:
        print(f"FAIL  {grammar.name}/src/{name} is not what its grammar.js generates")
    print(f"{grammar.name}: {len(names) - len(stale)} of {len(names)} generated files current")
    return len(stale)


def is_pushed(root: Path, commit: str) -> bool:
    """Whether a branch of a remote holds `commit`, as of the last fetch or push."""
    command = ["git", "for-each-ref", "--contains", commit, "refs/remotes"]
    run = subprocess.run(command, cwd=root, capture_output=True, text=True)
    assert run.returncode == 0, f"{command} failed:\n{run.stderr}"
    return bool(run.stdout)


def sources_differ(root: Path, sources: str, *commits: str) -> bool:
    """Whether `sources` differs between two commits, or between one and the working tree."""
    command = ["git", "diff", "--quiet", *commits, "--", sources]
    run = subprocess.run(command, cwd=root, capture_output=True, text=True)
    assert run.returncode in (0, 1), f"{command} failed:\n{run.stderr}"
    return run.returncode == 1


def check_pins(editors: Path, root: Path, names: list[str]) -> int:
    manifest = tomllib.loads((editors / "zed/extension.toml").read_text())
    pins = {pin["path"]: pin["rev"] for pin in manifest["grammars"].values()}
    # `git diff` finds no difference in a path that does not exist.
    want = {f"{editors.name}/{name}" for name in names}
    assert pins.keys() == want, f"extension.toml pins {sorted(pins)}, not {sorted(want)}"
    failed = 0
    for path, rev in pins.items():
        sources = f"{path}/src"
        wrong = []
        if not is_pushed(root, rev):
            wrong.append("which is not pushed")
        if sources_differ(root, sources, rev, "HEAD"):
            wrong.append("whose parser is not HEAD's")
        if wrong:
            failed += 1
            print(f"FAIL  zed/extension.toml pins {path} to {rev[:7]}, {' and '.join(wrong)}")
        if sources_differ(root, sources, "HEAD"):
            print(f"note: {sources} is not committed: push its commit, then pin it")
    print(f"zed/extension.toml: {len(pins) - failed} of {len(pins)} pins current")
    return failed


def compiler_words(syntax: Path) -> set[str]:
    """The words `TokenKind.of_word` takes for no name: the keywords and `_`."""
    words = quoted((syntax / "src/token.hype").read_text(), "fn of_word", "_ => TokenKind.Ident")
    assert "fn" in words and "_" in words, "of_word was read"
    return words


def compiler_operators(sema: Path) -> list[str]:
    """The variants of `BinOp`, `UnOp` and `LogicOp`, which `Hir.dump` writes as kinds."""
    found = []
    files = [("value/bin_op.hype", "BinOp"), ("value/un_op.hype", "UnOp"), ("hir.hype", "LogicOp")]
    for file, enum in files:
        text = (sema / "src" / file).read_text()
        found += re.findall(r"\b[A-Z]\w*", between(text, f"enum {enum} {{", "}"))
    assert "Add" in found and "Neg" in found and "And" in found, "the operators were read"
    return found


# Those of the names below that stand for a value.
VARIANTS = {"Some", "None", "Ok", "Err"}


def builtin_names(sema: Path) -> set[str]:
    """The names that need no `use`, but for `Self`, which is a keyword's color to a reader."""
    names = quoted((sema / "src/program/builtin.hype").read_text(), "comptime NAMES", "\n]")
    assert VARIANTS < names and "Self" in names, "the names were read"
    return names - {"Self"}


def colored_names(patterns: list[str], names: set[str]) -> set[str]:
    """Those of `names` that one of the patterns takes, and each word that a pattern spells out."""
    assert patterns, "a pattern of names"
    taken = {name for name in names if any(re.fullmatch(pattern, name) for pattern in patterns)}
    return taken.union(*(re.findall(r"(?<=[(|:])[A-Za-z]\w+(?=[|)])", it) for it in patterns))


def zed_names(editors: Path, names: set[str]) -> set[str]:
    queries = (editors / "zed/languages/hype/highlights.scm").read_text()
    patterns = re.findall(r'#match\? @type\.builtin "([^"]*)"', queries)
    for listed in re.findall(r"#any-of\? @(?:type\.builtin|variant) ([^)]*)\)", queries):
        patterns.append(f"({'|'.join(re.findall(r'"([^"]*)"', listed))})")
    return colored_names(patterns, names)


def textmate_names(editors: Path, names: set[str]) -> set[str]:
    grammar = json.loads((editors / TEXTMATE_SOURCE).read_text())
    kinds = ("support.type.", "support.constant.")
    rules = grammar["repository"]["name"]["patterns"]
    return colored_names([it["match"] for it in rules if it["name"].startswith(kinds)], names)


def leaf_kinds(table) -> set[str]:
    return {kind for kind, fields in table.items() if not fields}


def textmate_keywords(editors: Path) -> set[str]:
    grammar = json.loads((editors / TEXTMATE_SOURCE).read_text())
    words = set()
    for rule in grammar["repository"]["keyword"]["patterns"]:
        found = re.fullmatch(r"\\b(?:\(\?:([\w|]+)\)|(\w+))\\b", rule["match"])
        assert found, f"a keyword rule of one word or a group of them: {rule['match']}"
        words |= set((found[1] or found[2]).split("|"))
    return words


def check_word_lists(editors: Path, corpus: "Corpus", table) -> int:
    words = compiler_words(corpus.syntax)
    operators = set(compiler_operators(corpus.sema))
    hir_queries = (editors / "zed/languages/hype-hir/highlights.scm").read_text()
    hir_line = json.loads((editors / TEXTMATE_HIR).read_text())["repository"]["expression"]["begin"]
    source_grammar = (editors / "tree-sitter-hype/grammar.js").read_text()
    tree_grammar = (editors / "tree-sitter-hype-ast/grammar.js").read_text()
    names = builtin_names(corpus.sema)
    lists = {
        "Zed names that need no `use`": (zed_names(editors, names), names),
        "TextMate names that need no `use`": (textmate_names(editors, names), names),
        "grammar.js KEYWORDS": (quoted(source_grammar, "const KEYWORDS", "];"), words - {"_"}),
        "tree grammar LEAF_KINDS": (
            quoted(tree_grammar, "const LEAF_KINDS", "];"),
            leaf_kinds(table),
        ),
        # `self` is a name to the compiler, and a keyword's color to a reader.
        "TextMate grammar keywords": (textmate_keywords(editors), words | {"self"}),
        "Zed HIR operators": (quoted(hir_queries, "#any-of? @operator", "))"), operators),
        "TextMate HIR operators": (
            set(re.search(r"\(((?:[A-Z][A-Za-z]*\|){9,}[A-Z][A-Za-z]*)\)", hir_line)[1].split("|")),
            operators,
        ),
        "TextMate tree grammar leaf rules": (
            set(re.findall(r"\(([A-Z][A-Za-z]*)\)\(\?: ", (editors / TEXTMATE_TREE).read_text())),
            leaf_kinds(table),
        ),
    }
    failed = 0
    for name, (got, want) in lists.items():
        if got != want:
            failed += 1
            print(f"FAIL  {name}: missing {sorted(want - got)}, extra {sorted(got - want)}")
    print(f"word lists: {len(lists) - failed} of {len(lists)} match the compiler's")
    return failed


def check_source_grammar(config: Path, root: Path, cases: list[Path], table) -> int:
    failed = 0
    for case in cases:
        xml = parse(config, "-x", str(case))
        root_kind = "Manifest" if case.parent.name == "manifest" else "File"
        dumper = Dumper(table, case.read_bytes(), root_kind)
        try:
            tree = ET.fromstring(xml).find("source/file")
            if tree.find(".//ERROR") is not None or "MISSING" in xml:
                raise AssertionError("the tree holds an ERROR or a MISSING node")
            dumper.dump(tree, 0, None)
            got = "\n".join(dumper.out) + "\n"
            want = case.with_suffix(".ast").read_text()
            if got != want:
                got_lines, want_lines = got.split("\n"), want.split("\n")
                at = next(
                    (i for i, (g, w) in enumerate(zip(got_lines, want_lines)) if g != w),
                    min(len(got_lines), len(want_lines)),
                )
                raise AssertionError(
                    f"line {at + 1}:\n  grammar:  {got_lines[at:at + 3]}\n"
                    f"  compiler: {want_lines[at:at + 3]}"
                )
        except (AssertionError, KeyError, ValueError, ET.ParseError) as error:
            failed += 1
            print(f"FAIL  {case.relative_to(root)}: {error}")
    print(f"tree-sitter-hype: {len(cases) - failed} of {len(cases)} trees match the compiler's")
    return failed


def check_parses(config: Path, root: Path, grammar: str, files: list[Path]) -> int:
    failed = 0
    for path in files:
        tree = parse(config, str(path))
        assert tree.startswith("(file"), f"no tree for {path}"
        if "ERROR" in tree or "MISSING" in tree:
            failed += 1
            print(f"FAIL  {path.relative_to(root)}: the tree holds an ERROR or a MISSING node")
    print(f"{grammar}: {len(files) - failed} of {len(files)} files parse")
    return failed


def check_zed_queries(config: Path, editors: Path, corpus: "Corpus") -> int:
    languages = editors / "zed/languages"
    # The CLI takes a query's grammar from a file to run it on.
    samples = {
        "hype": corpus.cases[0],
        "hype-ast": corpus.trees[0],
        "hype-hir": corpus.hirs[0],
        "hype-mir": corpus.mirs[0],
    }
    found = {path.name for path in languages.iterdir() if path.is_dir()}
    assert found == samples.keys(), f"the languages of the Zed extension are {sorted(found)}"
    queries = sorted(languages.glob("*/*.scm"))
    failed = 0
    for query in queries:
        sample = samples[query.parent.name]
        try:
            tree_sitter("query", "--config-path", str(config), str(query), str(sample))
        except AssertionError as error:
            failed += 1
            print(f"FAIL  {query.relative_to(editors)}: {error}")
    print(f"zed/languages: {len(queries) - failed} of {len(queries)} queries compile")
    return failed


TEXTMATE_SOURCE = "vscode/syntaxes/hype.tmLanguage.json"
TEXTMATE_TREE = "vscode/syntaxes/hype-ast.tmLanguage.json"
TEXTMATE_HIR = "vscode/syntaxes/hype-hir.tmLanguage.json"
TEXTMATE_MIR = "vscode/syntaxes/hype-mir.tmLanguage.json"

# What the TextMate grammars must give the tokens tree-sitter finds, as queries: a capture `pNN.x`
# expects scope `x` on each of its characters, the lowest `NN` on a character the one checked; a
# capture `all.x` expects `x` beside it. A TextMate rule tells names apart by spelling and by the
# token before or after, so a name none of these place is not checked.
SOURCE_EXPECTATIONS = r"""
(comment) @p00.comment.line.double-slash
(doc) @p00.comment.line.documentation
(escape) @p00.constant.character.escape
(fmt_spec) @p01.constant.other.placeholder
(subst "${" @p01.punctuation.section.interpolation "}" @p01.punctuation.section.interpolation)
(subst value: (_) @all.meta.embedded.line)
(str_text) @p02.string.quoted
(str "\"" @p02.punctuation.definition.string)
(char) @p02.string.quoted.single
(int) @p02.constant.numeric.integer
(float) @p02.constant.numeric.float
(attribute "@" @p03.punctuation.definition.attribute)
(attribute value: (name) @p03.entity.other.attribute-name)
(attribute value: (call callee: (name) @p03.entity.other.attribute-name))
(when "@" @p03.punctuation.definition.attribute)
(when "when" @p03.entity.other.attribute-name)
(file "module" @p03.keyword.other)
(fn name: (name) @p03.entity.name.function)
(struct name: (name) @p03.entity.name.type)
(enum name: (name) @p03.entity.name.type)
(trait name: (name) @p03.entity.name.type)
(effect name: (name) @p03.entity.name.type)
(test "test" @p03.storage.type.function)
(assoc_type "type" @p03.storage.type)
(assoc_type name: (name) @p03.entity.name.type)
(comptime_let name: (name) @p03.variable.other.constant)
(value_param name: (name) @p03.variable.other.constant)
(call callee: (name) @p04.entity.name.function (#match? @p04.entity.name.function "^[a-z_]"))
(call
  callee: (field
    name: (name) @p04.entity.name.function.method
    (#match? @p04.entity.name.function.method "^[a-z_]")))
(field name: (name) @p05.variable.other.property (#match? @p05.variable.other.property "^[a-z_]"))
(field "." @p05.punctuation.accessor)
((name) @p06.support.type
  (#match? @p06.support.type
    "^([iu]([1-9]|[1-5][0-9]|6[0-4])|BUILTIN_TYPES)$"
  ))
((name) @p06.support.constant (#any-of? @p06.support.constant VARIANTS))
((name) @p07.variable.other.constant (#match? @p07.variable.other.constant "^[A-Z][A-Z0-9_]+$"))
((name) @p08.entity.name.type (#match? @p08.entity.name.type "^[A-Z]"))
((name) @p08.variable.language.self (#eq? @p08.variable.language.self "self"))
(wildcard) @p08.variable.language.wildcard
(catch "_" @p08.variable.language.wildcard)
[(true) (false)] @p08.constant.language.boolean
[(break) (continue)] @p08.keyword.control
["await" "catch" "else" "fail" "for" "if" "in" "is" "loop" "match" "return" "while"] @p08.keyword.control
"fn" @p08.storage.type.function
["struct" "enum" "trait" "effect" "impl"] @p08.storage.type
["let" "mut" "comptime" "export" "pub" "parent" "async" "extern" "unsafe" "move" "dyn"] @p08.storage.modifier
["use" "uses" "with" "defer"] @p08.keyword.other
(fn "from" @p08.keyword.other)
(fn_type "from" @p08.keyword.other)
(inner "inner" @p08.keyword.other)
(static) @p08.keyword.other
(binary op: _ @p09.keyword.operator)
(unary op: _ @p09.keyword.operator)
(try "?" @p09.keyword.operator)
["->" "=>" (ellipsis) (rest)] @p09.keyword.operator
"""

TREE_EXPECTATIONS = r"""
((kind) @p01.invalid.illegal (#eq? @p01.invalid.illegal "Error"))
(kind) @p02.entity.name.type
(list name: (field) @p01.variable.other.property)
(node label: (field) @p01.variable.other.property)
(attribute name: (field) @p01.entity.other.attribute-name)
(attribute value: (value) @p01.constant.other)
((node kind: (kind) @_kind text: (text) @p01.constant.numeric) (#any-of? @_kind "Int" "Float"))
((node kind: (kind) @_kind text: (text) @p01.string.unquoted) (#any-of? @_kind "StrText" "Char"))
((node kind: (kind) @_kind text: (text) @p01.comment.line.documentation) (#eq? @_kind "Doc"))
((node kind: (kind) @_kind text: (text) @p01.constant.language.boolean)
  (#any-of? @_kind "True" "False"))
((node kind: (kind) @_kind text: (text) @p01.keyword.control) (#any-of? @_kind "Break" "Continue"))
((node kind: (kind) @_kind text: (text) @p01.keyword.other) (#eq? @_kind "Static"))
((node kind: (kind) @_kind text: (text) @p01.variable.other) (#eq? @_kind "Name"))
((node kind: (kind) @_kind text: (text) @p01.variable.language.wildcard) (#eq? @_kind "Wildcard"))
((node kind: (kind) @_kind text: (text) @p01.keyword.operator) (#eq? @_kind "Rest"))
(location) @p01.markup.underline.link
(severity) @p01.keyword.other.severity
(carets) @p01.keyword.operator.caret
(source) @all.meta.embedded.line.hype
"""

HIR_EXPECTATIONS = r"""
((path module: (name) @p01.entity.name.type) (#match? @p01.entity.name.type "^[A-Z]"))
(path module: (name) @p02.entity.name.namespace)
(path name: (name) @p01.entity.name.function)
(path "." @p01.punctuation.accessor)
(param name: (name) @p01.variable.parameter)
((type) @p01.support.type
  (#match? @p01.support.type
    "^([iu]([1-9]|[1-5][0-9]|6[0-4])|[iu]size|f16|f32|f64|bool|char|Str|Never|\\(\\)|\\{(integer|float|error)\\})$"
  ))
(type) @p02.entity.name.type
(label) @p01.variable.other.property
((kind) @p01.keyword.operator (#any-of? @p01.keyword.operator OPERATORS))
(kind) @p02.keyword.other
(op) @p01.keyword.operator
(expr binding: (name) @p01.variable.other)
(expr declares: (name) @p01.entity.name.variable)
(capture name: (name) @p01.variable.other)
(expr variant: (name) @p01.variable.other.enummember)
(expr owner: (name) @p01.entity.name.type)
(expr callee: (name) @p01.entity.name.function)
(expr field: (name) @p01.variable.other.property)
(int) @p01.constant.numeric.integer
(float) @p01.constant.numeric.float
[(true) (false)] @p01.constant.language.boolean
(unit) @p01.constant.language.unit
(string) @p01.string.quoted.double
(char) @p01.string.quoted.single
["async" "extern" "mut"] @p01.storage.modifier
"&" @p01.keyword.operator
(package) @p01.entity.name.namespace
(record_field name: (field) @p01.variable.other.property)
"dyn" @p01.storage.modifier
"*" @p01.keyword.operator
"""

MIR_EXPECTATIONS = r"""
((path module: (name) @p01.entity.name.type) (#match? @p01.entity.name.type "^[A-Z]"))
(path module: (name) @p02.entity.name.namespace)
(path name: (name) @p01.entity.name.function)
(path "." @p01.punctuation.accessor)
[(label) (block_id)] @p01.entity.name.label
(local_id) @p01.variable.other.local
(local name: (name) @p01.entity.name.variable)
((type) @p01.support.type
  (#match? @p01.support.type
    "^([iu]([1-9]|[1-5][0-9]|6[0-4])|[iu]size|f16|f32|f64|bool|char|Str|Never|\\(\\))$"
  ))
(type) @p02.entity.name.type
(op) @p01.keyword.operator
(field) @p01.variable.other.property
(variant) @p01.variable.other.enummember
(place "." @p01.punctuation.accessor)
[(int) (case_value)] @p01.constant.numeric.integer
(float) @p01.constant.numeric.float
[(true) (false)] @p01.constant.language.boolean
(unit) @p01.constant.language.unit
(string) @p01.string.quoted.double
(char) @p01.string.quoted.single
["goto" "switch" "else" "call" "await" "drop" "assert" (return)] @p01.keyword.control
["StorageLive" "StorageDead" "Deinit" "slot" "const"] @p01.keyword.other
["move" "mut" "async" "extern"] @p01.storage.modifier
(function_address "fn" @p01.keyword.other)
"&" @p01.keyword.operator
(package) @p01.entity.name.namespace
"dyn" @p01.storage.modifier
"*" @p01.keyword.operator
"""

CAPTURE = re.compile(
    r"capture: (?:\d+ - )?(p\d\d|all)\.([\w.-]+), start: \((\d+), (\d+)\), end: \((\d+), (\d+)\)"
)


def expectations(config: Path, query: str, path: Path, text: str) -> list[list[list[str]]]:
    """Per line, per character, the scopes tree-sitter's captures expect on it."""
    with tempfile.NamedTemporaryFile("w", suffix=".scm") as file:
        file.write(query)
        file.flush()
        out = tree_sitter("query", "--config-path", str(config), file.name, str(path))
    # With the `\r` that a line may end with, as a capture may take it.
    lines = text.split("\n")
    # Byte columns to character indices: a capture is reported in bytes.
    columns = [
        {len(line[:i].encode()): i for i in range(len(line) + 1)} for line in lines
    ]
    best = [[None] * len(line) for line in lines]
    every = [[[] for _ in line] for line in lines]
    for layer, scope, srow, scol, erow, ecol in CAPTURE.findall(out):
        srow, scol, erow, ecol = int(srow), int(scol), int(erow), int(ecol)
        for row in range(srow, erow + 1):
            start = columns[row][scol] if row == srow else 0
            end = columns[row][ecol] if row == erow else len(lines[row])
            for at in range(start, end):
                if layer == "all":
                    every[row][at].append(scope)
                elif best[row][at] is None or layer < best[row][at][0]:
                    best[row][at] = (layer, scope)
    return [
        [([best_at[1]] if best_at else []) + every_at for best_at, every_at in zip(*rows)]
        for rows in zip(best, every)
    ]


def has_scope(stack: tuple, scope: str) -> bool:
    return any(s == scope or s.startswith(scope + ".") for s in stack)


def check_textmate_file(registry, config, query, scope_name, path, root):
    """What is scoped otherwise than the captures expect, and how many characters were checked."""
    raw = path.read_bytes().decode()
    expected = expectations(config, query, path, raw)
    # VS Code reads no `\r` of a line's end.
    text = raw.replace("\r\n", "\n")
    tokens = registry.tokenize(scope_name, text)
    wrong = []
    for row, line in enumerate(text.split("\n")):
        for at, char in enumerate(line):
            for scope in expected[row][at]:
                if not has_scope(tokens[row][at], scope):
                    wrong.append(
                        f"{path.relative_to(root)}:{row + 1}:{at + 1}:"
                        f" `{char}` in `{line.strip()}`"
                        f" lacks {scope}, has {tokens[row][at][1:]}"
                    )
    checked = sum(len(at) for row in expected for at in row)
    return wrong, checked


def check_tokenizer(registry_type) -> int:
    """`textmate.py` against the rules of `vscode-textmate` the VS Code grammars rest on."""
    one = {
        "scopeName": "source.one",
        "patterns": [
            {"match": "b", "name": "B"},
            {"match": "a", "name": "A"},
            {"match": "c", "name": "C1"},
            {"match": "cd", "name": "C2"},
            {"match": "(e(f))", "captures": {"1": {"name": "OUT"}, "2": {"name": "IN"}}},
            {
                "begin": "<",
                "end": ">",
                "name": "TAG",
                "contentName": "BODY",
                "patterns": [{"match": ">", "name": "NOT_END"}, {"include": "$self"}],
            },
            {"begin": "(x+)", "end": "\\1y", "name": "RUN"},
            {
                "match": "(\\[.*)\\]",
                "captures": {
                    "1": {
                        "name": "PART",
                        "patterns": [{"begin": "\\[", "end": "\\]", "name": "OPEN"}],
                    }
                },
            },
        ],
    }
    two = {"scopeName": "source.two", "patterns": [{"include": "source.one"}]}
    cases = [
        # The earliest match, whatever its place in the list.
        ("source.one", "ab", [[("A",), ("B",)]]),
        # Of two that start together, the first listed, though the other is longer.
        ("source.one", "cd", [[("C1",), ()]]),
        # A capture inside another is in both, the enclosing one outermost.
        ("source.one", "ef", [[("OUT",), ("OUT", "IN")]]),
        # A rule's end before its patterns; its name on its delimiters, its content name inside;
        # its patterns across lines, and itself among them.
        (
            "source.one",
            "<a\n<b>>",
            [
                [("TAG",), ("TAG", "BODY", "A")],
                [
                    ("TAG", "BODY", "TAG"),
                    ("TAG", "BODY", "TAG", "BODY", "B"),
                    ("TAG", "BODY", "TAG"),
                    ("TAG",),
                ],
            ],
        ),
        # An end that repeats what the begin took.
        ("source.one", "xxbxyxxyb", [[("RUN",)] * 8 + [("B",)]]),
        # A capture's patterns see nothing past it, and what they leave open ends with it.
        ("source.one", "[a]b", [[("PART", "OPEN")] * 2 + [(), ("B",)]]),
        # Another grammar's rules, through its scope name.
        ("source.two", "a", [[("A",)]]),
    ]
    with tempfile.TemporaryDirectory() as folder:
        paths = []
        for grammar in (one, two):
            path = Path(folder) / f"{grammar['scopeName']}.json"
            path.write_text(json.dumps(grammar))
            paths.append(path)
        registry = registry_type(paths)
    failed = 0
    for scope_name, text, want in cases:
        got = [[stack[1:] for stack in line] for line in registry.tokenize(scope_name, text)]
        if got != want:
            failed += 1
            print(f"FAIL  textmate.py reads {text!r} as {got}, not {want}")
    print(f"textmate.py: {len(cases) - failed} of {len(cases)} cases read as VS Code reads them")
    return failed


def check_textmate(config: Path, editors: Path, corpus: "Corpus", registry_type) -> int:
    grammars = [TEXTMATE_SOURCE, TEXTMATE_TREE, TEXTMATE_HIR, TEXTMATE_MIR]
    registry = registry_type([editors / grammar for grammar in grammars])
    operators = " ".join(f'"{op}"' for op in compiler_operators(corpus.sema))
    words = sorted(compiler_words(corpus.syntax))
    of_source = SOURCE_EXPECTATIONS.replace(
        "BUILTIN_TYPES", "|".join(sorted(builtin_names(corpus.sema) - VARIANTS))
    ).replace("VARIANTS", " ".join(f'"{it}"' for it in sorted(VARIANTS)))
    # A line each, as a declaration's name after `fn` or `struct` is read as a name.
    failed = 0
    kinds = ("keyword", "storage", "constant.language", "variable.language")
    for word, scopes in zip(words, registry.tokenize("source.hype", "\n".join(words))):
        if not all(any(has_scope(stack, kind) for kind in kinds) for stack in scopes):
            failed += 1
            print(f"FAIL  the TextMate grammar reads `{word}` as no keyword: {scopes[0][1:]}")

    files = 0
    checked = 0
    for paths, query, scope_name in [
        (corpus.cases, of_source, "source.hype"),
        (corpus.trees, TREE_EXPECTATIONS, "text.hype.ast"),
        (corpus.hirs, HIR_EXPECTATIONS.replace("OPERATORS", operators), "source.hype.hir"),
        (corpus.mirs, MIR_EXPECTATIONS, "source.hype.mir"),
    ]:
        # The slow part: a process a core.
        check = functools.partial(
            check_textmate_file, registry, config, query, scope_name, root=corpus.root
        )
        with ProcessPoolExecutor() as pool:
            checks = list(pool.map(check, paths))
        for wrong, count in checks:
            files += 1
            checked += count
            if wrong:
                failed += 1
                print(f"FAIL  {len(wrong)} characters, the first: {wrong[0]}")
    assert checked > 1000, f"the queries expected scopes on only {checked} characters"
    total = files + len(words)
    print(f"TextMate grammars: {total - failed} of {total} files and keywords scoped as expected")
    return failed


def check_icons(editors: Path, root: Path) -> int:
    """The editors' icons against the logo: the same shape, in the colors of each editor."""
    logo = (root / "assets/logo.svg").read_text()
    assert logo.count("#D9FC15") == 1, "the logo has not its one color"
    canvas = 'viewBox="-100 -100 200 200" width="512" height="512"'
    assert logo.count(canvas) == 1, "the logo has not its one canvas"
    # Zed's own file icons keep a margin.
    zed = logo.replace(canvas, 'viewBox="-116 -116 232 232" width="32" height="32"')
    failed = 0
    for folder, shape, dark, light in (
        ("vscode", logo, "#D9FC15", "#6B7F00"),
        ("zed-icons", zed, "#A8B36B", "#7A8450"),
    ):
        for theme, color in (("dark", dark), ("light", light)):
            path = editors / f"{folder}/icons/hype-{theme}.svg"
            if path.read_text() != shape.replace("#D9FC15", color):
                print(f"{path.relative_to(root)}: is not the logo")
                failed += 1
    return failed


class Corpus:
    """The compiler's test files the grammars are held to."""

    def __init__(self, root: Path):
        self.root = root
        self.syntax = root / "compiler/hype/syntax"
        self.sema = root / "compiler/hype/sema"
        self.tests = root / "tests"
        cases = self.tests.glob("*/*.hype")
        self.cases = sorted(p for p in cases if p.with_suffix(".ast").exists())
        # The other files of `tests` hold several each, or errors.
        folders = ["compiler/hype", "examples", "library", "tests/packages"]
        self.sources = [root / "workspace.hype"]
        for folder in folders:
            found = sorted((root / folder).rglob("*.hype"))
            assert found, f"no Hype file in {folder}"
            # One package is wrong by its text.
            self.sources += [p for p in found if "tests/packages/errors" not in p.as_posix()]
        self.trees = sorted(p for p in self.tests.glob("*/*") if p.suffix in (".ast", ".err"))
        # A grammar's own cases hold the forms no compiler test prints yet.
        self.hirs = self.dumps("hir")
        self.mirs = self.dumps("mir")
        assert self.cases, "no case found"
        assert self.trees, "no tree found"

    def dumps(self, suffix: str) -> list[Path]:
        found = sorted(self.tests.glob(f"*/*.{suffix}"))
        assert found, f"no .{suffix} file found"
        grammar = self.root / f"editors/tree-sitter-hype-{suffix}"
        own = sorted((grammar / "test").glob(f"*.{suffix}"))
        assert own, f"no .{suffix} file of the grammar's own"
        return found + own


def main():
    # No `__pycache__` is left in the repository by the import of `textmate.py`.
    sys.dont_write_bytecode = True
    from textmate import Registry

    editors = Path(__file__).resolve().parent
    corpus = Corpus(editors.parent)
    table = node_table((corpus.syntax / "src/node.hype").read_text())
    grammars = [f"tree-sitter-hype{suffix}" for suffix in ("", "-ast", "-hir", "-mir")]
    # The slowest check, beside all the others.
    pool = ThreadPoolExecutor()
    generated = [pool.submit(check_generated, editors / name) for name in grammars]
    failed = check_cli_version()
    failed += check_word_lists(editors, corpus, table)
    failed += check_icons(editors, corpus.root)
    failed += check_pins(editors, corpus.root, grammars)
    failed += sum(check_field_map(editors / name) for name in grammars)
    # The CLI finds a grammar in the folders its configuration names, and warns where there is none.
    with tempfile.TemporaryDirectory() as folder:
        config = Path(folder) / "config.json"
        config.write_text(json.dumps({"parser-directories": [str(editors)]}))
        # Each grammar compiled anew: the CLI's shared cache keeps a parser by its grammar's name,
        # and one compiled from another checkout's newer sources would stand in for this one's.
        os.environ["TREE_SITTER_LIBDIR"] = folder
        failed += check_source_grammar(config, corpus.root, corpus.cases, table)
        failed += check_parses(config, corpus.root, "tree-sitter-hype", corpus.sources)
        failed += check_parses(config, corpus.root, "tree-sitter-hype-ast", corpus.trees)
        failed += check_parses(config, corpus.root, "tree-sitter-hype-hir", corpus.hirs)
        failed += check_parses(config, corpus.root, "tree-sitter-hype-mir", corpus.mirs)
        failed += check_zed_queries(config, editors, corpus)
        failed += check_tokenizer(Registry)
        failed += check_textmate(config, editors, corpus, Registry)
    failed += sum(check.result() for check in generated)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
