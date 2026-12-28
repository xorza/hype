//! The blocks of code of `docs/DESIGN.md`, which both parsers read, so no example is of a language that was.

use std::fs;
use std::process::Command;
use std::sync::LazyLock;

use harness::repository;

use crate::SCRATCH;
use crate::compiler::COMPILER;
use crate::run::{ended, printed};
use crate::texts::{Text, facts, trees};

const DESIGN: &str = "docs/DESIGN.md";

/// What stands in a block, each line at the place that it has in the document.
#[derive(Debug, PartialEq, Eq)]
enum Piece {
    Manifest(String),
    /// The items, or the statements in a function of their own.
    Module(String),
}

/// The pieces of each block of `document` but of those marked `text`, with the line of its fence.
fn pieces(document: &str) -> Vec<(usize, Piece)> {
    let mut found = Vec::new();
    let mut lines = document.lines().enumerate();
    while let Some((index, line)) = lines.next() {
        let Some(mark) = line.strip_prefix("```") else {
            continue;
        };
        let block: Vec<&str> = lines
            .by_ref()
            .map(|(_, line)| line)
            .take_while(|line| *line != "```")
            .collect();
        match mark {
            "text" => {}
            "" => found.extend(pieces_of_block(index, &block).map(|piece| (index + 1, piece))),
            _ => panic!("{}: a fence is marked `{mark}`", index + 1),
        }
    }
    found
}

/// Those of the block whose fence stands behind `above` lines.
fn pieces_of_block(above: usize, block: &[&str]) -> impl Iterator<Item = Piece> {
    let is_manifest = block.iter().any(|line| {
        ["name", "members", "dependencies", "options"]
            .iter()
            .any(|field| {
                line.strip_prefix(field)
                    .is_some_and(|rest| rest.starts_with(" ="))
            })
    });
    let mut items = "\n".repeat(above + 1);
    let mut statements = "\n".repeat(above) + "fn example() {\n";
    let (no_items, no_statements) = (items.len(), statements.len());
    let mut is_item = true;
    for line in block {
        if starts_piece(line) {
            is_item = starts_item(line);
        }
        let line = line.replace("{ ... }", "{ }");
        let (its, other) = if is_item {
            (&mut items, &mut statements)
        } else {
            (&mut statements, &mut items)
        };
        its.push_str(&line);
        its.push('\n');
        other.push('\n');
    }
    let holds = |text: &str, start: usize| !text[start..].trim().is_empty();
    let has_items = holds(&items, no_items);
    let has_statements = holds(&statements, no_statements);
    if is_manifest {
        let text = "\n".repeat(above + 1) + &block.join("\n") + "\n";
        return vec![Piece::Manifest(text)].into_iter();
    }
    statements.push_str("}\n");
    [(has_items, items), (has_statements, statements)]
        .into_iter()
        .filter_map(|(is_there, text)| is_there.then_some(Piece::Module(text)))
        .collect::<Vec<_>>()
        .into_iter()
}

/// Whether `line` does not go on with what stands above it.
fn starts_piece(line: &str) -> bool {
    !line.is_empty() && !line.starts_with([' ', '/', ')', ']', '}', '"'])
}

fn starts_item(line: &str) -> bool {
    const WORDS: [&str; 15] = [
        "async", "bench", "comptime", "effect", "enum", "export", "extern", "fn", "impl", "local",
        "pub", "struct", "test", "trait", "use",
    ];
    let word = |text: &'_ str| -> usize {
        text.find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(text.len())
    };
    let (first, rest) = line.split_at(word(line));
    let rest = rest.trim_start();
    match first {
        // An `if`, a `for` or a `match` of a body.
        "comptime" => !["if", "for", "match"].contains(&&rest[..word(rest)]),
        "unsafe" => rest.starts_with("extern") || rest.starts_with("fn"),
        _ => line.starts_with('@') || WORDS.contains(&first),
    }
}

fn as_texts(pieces: &[(usize, Piece)]) -> Vec<Text<'_>> {
    pieces
        .iter()
        .map(|(_, piece)| {
            let (text, is_manifest) = match piece {
                Piece::Manifest(text) => (text, true),
                Piece::Module(text) => (text, false),
            };
            Text {
                path: DESIGN,
                text,
                is_manifest,
            }
        })
        .collect()
}

/// The lines of the fences of the blocks that do not parse.
fn wrong(pieces: &[(usize, Piece)]) -> Vec<usize> {
    let facts = facts(&as_texts(pieces));
    pieces
        .iter()
        .zip(facts)
        .filter(|(_, facts)| !facts.parses)
        .map(|((line, _), _)| *line)
        .collect()
}

static PIECES: LazyLock<Vec<(usize, Piece)>> =
    LazyLock::new(|| pieces(&fs::read_to_string(repository().join(DESIGN)).unwrap()));

#[test]
fn a_block_of_a_document_is_code_or_a_manifest() {
    let document = "\
# Title

```text
no code
```

```
name = \"mona.game\"
```

```
struct Pair { a: i64 }     // one
fn sum(pair: &Pair) -> i64 { ... }

let pair = Pair(a: 1)
comptime if IS_WIDE {
    sum(&pair)
}
comptime IS_WIDE = true
```

```
let = 1
```
";
    let above = |count: usize| "\n".repeat(count);
    let found = pieces(document);
    assert_eq!(
        found,
        [
            (7, Piece::Manifest(above(7) + "name = \"mona.game\"\n")),
            (
                11,
                Piece::Module(
                    above(11)
                        + "struct Pair { a: i64 }     // one\nfn sum(pair: &Pair) -> i64 { }\n\n\n\n\n\n\
                           comptime IS_WIDE = true\n"
                )
            ),
            (
                11,
                Piece::Module(
                    above(10)
                        + "fn example() {\n\n\n\nlet pair = Pair(a: 1)\ncomptime if IS_WIDE {\n    \
                           sum(&pair)\n}\n\n}\n"
                )
            ),
            (
                22,
                Piece::Module(above(21) + "fn example() {\nlet = 1\n}\n")
            ),
        ]
    );
    assert_eq!(wrong(&found), [22]);
}

#[test]
fn the_examples_of_the_design_parse() {
    let texts = as_texts(&PIECES);
    let errors: String = trees(&texts)
        .iter()
        .filter(|tree| tree.starts_with(DESIGN))
        .map(|tree| tree.split("\n\n").next().unwrap().to_owned() + "\n")
        .collect();
    assert_eq!(wrong(&PIECES), [0_usize; 0], "{errors}");
    let mut fences: Vec<usize> = PIECES.iter().map(|(line, _)| *line).collect();
    fences.dedup();
    assert!(fences.len() > 50, "{}", fences.len());
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_examples_of_the_design_are_parsed_as_the_bootstrap_parses_them() {
    let names: Vec<String> = (0..PIECES.len()).map(|nth| format!("{nth}.hype")).collect();
    let texts: Vec<Text<'_>> = as_texts(&PIECES)
        .into_iter()
        .zip(&names)
        .map(|(text, path)| Text { path, ..text })
        .collect();
    let files: Vec<(&str, &[u8])> = texts
        .iter()
        .map(|text| (text.path, text.text.as_bytes()))
        .collect();
    let folder = SCRATCH.folder("self/design", &files);
    for is_manifest in [false, true] {
        let texts: Vec<Text<'_>> = texts
            .iter()
            .filter(|text| text.is_manifest == is_manifest)
            .copied()
            .collect();
        let mut command = Command::new(&*COMPILER);
        command
            .arg("syntax")
            .args(is_manifest.then_some("--manifest"))
            .args(texts.iter().map(|text| text.path));
        assert_eq!(
            ended(&mut command, &folder),
            printed(&trees(&texts).concat())
        );
    }
}
