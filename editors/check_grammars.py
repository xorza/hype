"""The grammars against the compiler, run by hand after a change to either.

- Each generated parser is what `tree-sitter generate` writes from its `grammar.js` today, as Zed
  compiles the committed one.
- The word lists that copy the compiler's are its lists: the keywords of `token.rs` in
  `grammar.js` and `src/scanner.c`, and the kinds of `node.rs` with no field in the tree grammar.
- Each `<case>.hype` of `crates/hyperion_syntax/tests` with a `<case>.ast` beside it is parsed by
  `tree-sitter-hyperion`, its tree printed as `Ast::dump` prints one, and compared with the
  `.ast` file byte for byte. The kinds and the order of their fields are read from `node.rs`.
- Each `.ast` and `.err` file there is parsed by `tree-sitter-hyperion-ast` without an error.

It needs the tree-sitter CLI on the path, and runs from any folder.
"""

import filecmp
import json
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

UNARY = {
    ("-",): "Neg",
    ("!",): "Not",
    ("dyn",): "Dyn",
    ("*",): "Deref",
    ("*", "mut"): "DerefMut",
    ("&",): "Ref",
    ("&", "mut"): "RefMut",
}
BINARY = {
    "*": "Mul", "/": "Div", "%": "Rem", "+": "Add", "-": "Sub", "<<": "Shl", ">>": "Shr",
    "&": "BitAnd", "^": "BitXor", "|": "BitOr", "==": "Eq", "!=": "Ne", "<": "Lt", "<=": "Le",
    ">": "Gt", ">=": "Ge", "&&": "And", "||": "Or", "..": "Range", "..=": "RangeInclusive",
    "=": "Assign", "+=": "AddAssign", "-=": "SubAssign", "*=": "MulAssign", "/=": "DivAssign",
    "%=": "RemAssign", "&=": "BitAndAssign", "|=": "BitOrAssign", "^=": "BitXorAssign",
    "<<=": "ShlAssign", ">>=": "ShrAssign",
}


def node_table(node_rs: str) -> dict[str, list[tuple[str, str]]]:
    """Kind -> [(field, type)], from the `nodes! { ... }` invocation."""
    body = node_rs[node_rs.index("\nnodes! {") :]
    body = re.sub(r"//[^\n]*", "", body)
    table = {}
    for name, fields in re.findall(r"\b([A-Z][A-Za-z]*)\s*(?:\{([^}]*)\})?\s*,", body):
        table[name] = [
            (field.strip(), ty.strip())
            for field, ty in (part.split(":", 1) for part in fields.split(",") if part.strip())
        ]
    assert "File" in table, "node.rs declares File"
    assert "Error" in table, "node.rs declares Error, the last kind"
    return table


def quoted(text: str, start: str, end: str) -> set[str]:
    """The double-quoted strings between the first `start` and the `end` after it."""
    at = text.index(start)
    return set(re.findall(r'"([^"]*)"', text[at : text.index(end, at)]))


def camel(snake: str) -> str:
    return "".join(part.capitalize() for part in snake.split("_"))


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

    def dump(self, el, indent: int, label: str | None):
        kind = self.root_kind if el.tag == "file" else camel(el.tag)
        fields = self.table[kind]
        children = {}
        for child in el:
            if child.get("field") is not None:
                children.setdefault(child.get("field"), []).append(child)
        known = {name for name, _ in fields}
        assert set(children) <= known, f"{kind}: fields {set(children) - known} are not in node.rs"
        tokens = self.tokens(el)

        line = "  " * indent + (f"{label}: " if label else "") + kind
        for name, ty in fields:
            if ty in ("TokenId", "Option<TokenId>"):
                if name in children:
                    (token,) = children[name]
                    line += f" {name}={self.slice(token)}"
                else:
                    assert ty.startswith("Option"), f"{kind}.{name} is missing"
            elif ty == "Visibility":
                line += f" {name}={'Public' if 'pub' in tokens else 'Private'}"
            elif ty == "Linkage":
                line += f" {name}={'Extern' if 'extern' in tokens else 'Own'}"
            elif ty == "Mutability":
                line += f" {name}={'Mutable' if 'mut' in tokens else 'Shared'}"
            elif ty == "Capture":
                line += f" {name}={'ByValue' if 'move' in tokens else 'ByRef'}"
            elif ty == "UnaryOp":
                line += f" {name}={UNARY[tuple(tokens)]}"
            elif ty == "BinaryOp":
                (op,) = tokens
                line += f" {name}={BINARY[op]}"
            else:
                assert ty in ("NodeId", "Option<NodeId>", "NodeList"), f"{kind}.{name}: {ty}"
        if not fields and kind != "Unit":
            line += " " + self.slice(el)
        self.out.append(line)

        for name, ty in fields:
            nodes = children.get(name, [])
            if ty in ("NodeId", "Option<NodeId>"):
                assert len(nodes) <= 1, f"{kind}.{name} holds one node"
                if nodes:
                    self.dump(nodes[0], indent + 1, name)
                else:
                    assert ty.startswith("Option"), f"{kind}.{name} is missing"
            elif ty == "NodeList" and nodes:
                self.out.append("  " * (indent + 1) + name + ":")
                for node in nodes:
                    self.dump(node, indent + 2, None)


def tree_sitter(*args: str, cwd: Path | None = None) -> str:
    """The CLI's output. A warning fails the check, as an error does."""
    run = subprocess.run(["tree-sitter", *args], cwd=cwd, capture_output=True, text=True)
    assert run.returncode == 0, f"tree-sitter {args} failed:\n{run.stderr}"
    assert not run.stderr, f"tree-sitter {args} warned:\n{run.stderr}"
    return run.stdout


def parse(config: Path, *args: str) -> str:
    """The tree of a file, by the grammar of `config`'s folders whose file types hold its own."""
    out = tree_sitter("parse", "--config-path", str(config), *args)
    assert out.strip(), f"tree-sitter parse printed nothing for {args}"
    return out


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


def check_word_lists(editors: Path, syntax: Path, table) -> int:
    token_rs = (syntax / "src/token.rs").read_text()
    words = quoted(token_rs, "fn of_word", "_ => Self::Ident")
    assert "fn" in words and "_" in words, "of_word was read"
    source_grammar = (editors / "tree-sitter-hyperion/grammar.js").read_text()
    scanner = (editors / "tree-sitter-hyperion/src/scanner.c").read_text()
    tree_grammar = (editors / "tree-sitter-hyperion-ast/grammar.js").read_text()
    lists = {
        "grammar.js KEYWORDS": (quoted(source_grammar, "const KEYWORDS", "];"), words - {"_"}),
        "scanner.c NOT_NAMES": (quoted(scanner, "NOT_NAMES[]", "};"), words),
        "tree grammar LEAF_KINDS": (
            quoted(tree_grammar, "const LEAF_KINDS", "];"),
            {kind for kind, fields in table.items() if not fields},
        ),
    }
    failed = 0
    for name, (got, want) in lists.items():
        if got != want:
            failed += 1
            print(f"FAIL  {name}: missing {sorted(want - got)}, extra {sorted(got - want)}")
    print(f"word lists: {len(lists) - failed} of {len(lists)} match the compiler's")
    return failed


def check_source_grammar(config: Path, syntax: Path, table) -> int:
    cases = sorted(p for p in syntax.glob("tests/*/*.hype") if p.with_suffix(".ast").exists())
    assert cases, "no case found"
    failed = 0
    for case in cases:
        xml = parse(config, "-x", str(case))
        tree = ET.fromstring(xml).find("source/file")
        root_kind = "Manifest" if case.parent.name == "manifest" else "File"
        dumper = Dumper(table, case.read_bytes(), root_kind)
        try:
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
        except (AssertionError, KeyError, ValueError) as error:
            failed += 1
            print(f"FAIL  {case.relative_to(syntax)}: {error}")
    print(f"tree-sitter-hyperion: {len(cases) - failed} of {len(cases)} trees match the compiler's")
    return failed


def check_ast_grammar(config: Path, syntax: Path) -> int:
    files = sorted(p for p in syntax.glob("tests/*/*") if p.suffix in (".ast", ".err"))
    assert files, "no file found"
    failed = 0
    for path in files:
        tree = parse(config, str(path))
        assert tree.startswith("(file"), f"no tree for {path}"
        if "ERROR" in tree or "MISSING" in tree:
            failed += 1
            print(f"FAIL  {path.relative_to(syntax)}: the tree holds an ERROR or a MISSING node")
    print(f"tree-sitter-hyperion-ast: {len(files) - failed} of {len(files)} files parse")
    return failed


def main():
    editors = Path(__file__).resolve().parent
    syntax = editors.parent / "crates/hyperion_syntax"
    source, tree = editors / "tree-sitter-hyperion", editors / "tree-sitter-hyperion-ast"
    table = node_table((syntax / "src/node.rs").read_text())
    failed = check_generated(source) + check_generated(tree)
    failed += check_word_lists(editors, syntax, table)
    # The CLI finds a grammar in the folders its configuration names, and warns where there is none.
    with tempfile.TemporaryDirectory() as folder:
        config = Path(folder) / "config.json"
        config.write_text(json.dumps({"parser-directories": [str(editors)]}))
        failed += check_source_grammar(config, syntax, table)
        failed += check_ast_grammar(config, syntax)
    sys.exit(1 if failed else 0)


main()
