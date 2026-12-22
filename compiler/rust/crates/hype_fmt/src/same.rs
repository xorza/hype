use alloc::string::String;
use alloc::vec::Vec;

use hype_collections::index;
use hype_syntax::{Ast, Node, NodeId, TokenKind};

use crate::formatter::used_names::UsedNames;
use crate::gap::Gap;

/// Holds `formatted` to say what `text` does, whose tree is `ast`.
pub(crate) fn assert_same(ast: &Ast, text: &str, formatted: &str) {
    let again = if matches!(ast.node(ast.root()), Node::Manifest { .. }) {
        Ast::parse_manifest(formatted)
    } else {
        Ast::parse(formatted)
    };
    assert!(
        again.errors().is_empty(),
        "the formatted text has errors: {:?}\n{formatted}",
        again.errors()
    );
    let (before, after) = (parts(ast, text), parts(&again, formatted));
    for (before, after) in before.iter().zip(&after) {
        assert!(
            before == after,
            "the formatted text has another tree:\n{before}\n{after}\n{formatted}"
        );
    }
    assert_eq!(before.len(), after.len(), "{formatted}");
    assert_eq!(comments(ast, text), comments(&again, formatted));
}

/// The trees of a file's items, or of a manifest's lines. A run of neighbouring `use` lines is the
/// paths they name, in one order, and one of derives is one.
fn parts(ast: &Ast, text: &str) -> Vec<String> {
    let dump = |id: NodeId| {
        let mut dump = String::new();
        ast.dump(text, id, &mut dump);
        with_joined_derives(&dump)
    };
    let (docs, items) = match ast.node(ast.root()) {
        Node::File { docs, items } => (ast.list(docs), ast.list(items)),
        Node::Manifest { entries } => (&[][..], ast.list(entries)),
        _ => unreachable!("a root is a file or a manifest"),
    };
    let mut parts: Vec<String> = docs.iter().map(|&doc| dump(doc)).collect();
    let mut run_start = parts.len();
    for &item in items {
        if let Some(names) = UsedNames::of(ast, item) {
            parts.extend(names.paths(ast, text));
        } else {
            parts[run_start..].sort_unstable();
            parts.push(dump(item));
            run_start = parts.len();
        }
    }
    parts[run_start..].sort_unstable();
    parts
}

/// A tree whose neighbouring derives are one, of their traits in one order.
fn with_joined_derives(dump: &str) -> String {
    let lines: Vec<&str> = dump.split_inclusive('\n').collect();
    let mut joined = String::with_capacity(dump.len());
    let mut at = 0;
    while at < lines.len() {
        let Some(derive) = Derived::at(&lines[at..]) else {
            joined.push_str(lines[at]);
            at += 1;
            continue;
        };
        joined.extend(lines[at..at + DERIVE.len()].iter().copied());
        let mut traits: Vec<String> = Vec::new();
        let mut next = Some(derive);
        while let Some(Derived { len, depth }) = next {
            for &line in &lines[at + DERIVE.len()..at + len] {
                if depth_of(line) == depth {
                    traits.push(String::new());
                }
                traits
                    .last_mut()
                    .expect("a derive's first trait is at its depth")
                    .push_str(line);
            }
            at += len;
            next = Derived::at(&lines[at..]).filter(|next| next.depth == depth);
        }
        traits.sort_unstable();
        joined.extend(traits);
    }
    joined
}

/// The lines of a derive's tree above its traits.
const DERIVE: [&str; 4] = ["Attribute", "value: Call", "callee: Name derive", "args:"];

/// A derive among the lines of a tree.
struct Derived {
    /// How many lines it has.
    len: usize,
    /// How far in its traits are.
    depth: usize,
}

impl Derived {
    /// The derive `lines` start with.
    fn at(lines: &[&str]) -> Option<Self> {
        let head = lines.get(..DERIVE.len())?;
        if !head.iter().zip(DERIVE).all(|(line, is)| line.trim() == is) {
            return None;
        }
        let traits = &lines[DERIVE.len()..];
        let depth = depth_of(head[DERIVE.len() - 1]) + 2;
        let ended = traits.iter().position(|line| depth_of(line) < depth);
        let len = DERIVE.len() + ended.unwrap_or(traits.len());
        Some(Self { len, depth })
    }
}

fn depth_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Every comment, in one order.
fn comments<'t>(ast: &Ast, text: &'t str) -> Vec<&'t str> {
    let tokens = ast.tokens();
    let mut comments = Vec::new();
    let mut gap = Gap::default();
    let mut end = 0;
    for id in tokens.ids() {
        if tokens.get(id).kind == TokenKind::Newline {
            continue;
        }
        let at = tokens.span(text, id);
        gap.read(text, end, index::to_usize(at.start()));
        while let Some(comment) = gap.take() {
            let at = index::to_usize(comment.at.start())..index::to_usize(comment.at.end());
            comments.push(&text[at]);
        }
        end = index::to_usize(at.end());
    }
    comments.sort_unstable();
    comments
}

#[cfg(test)]
mod tests {
    use std::panic;
    use std::prelude::v1::*;

    use super::*;

    fn is_same(before: &str, after: &str) -> bool {
        let ast = Ast::parse(before);
        panic::catch_unwind(|| assert_same(&ast, before, after)).is_ok()
    }

    #[test]
    fn only_the_layout_and_the_order_of_uses_may_differ() {
        let before = "use b // b\nuse a\nfn f() { g(1, 2) } // f";
        assert!(is_same(before, before));
        assert!(is_same(
            before,
            "use a\nuse b // b\n\nfn f() {\n    g(\n1, 2,)\n} // f\n"
        ));
        // A value, a name, an argument, an item, a `use` moved past an item, a comment lost, one
        // written twice, and an error.
        for after in [
            "use b // b\nuse a\nfn f() { g(1, 3) } // f",
            "use b // b\nuse a\nfn f() { h(1, 2) } // f",
            "use b // b\nuse a\nfn f() { g(1) } // f",
            "use b // b\nuse a // f",
            "use b // b\nfn f() { g(1, 2) } // f\nuse a",
            "use b\nuse a\nfn f() { g(1, 2) } // f",
            "use b // b\nuse a // b\nfn f() { g(1, 2) } // f",
            "use b // b\nuse a\nfn f() { g(1, 2 } // f",
        ] {
            assert!(!is_same(before, after), "{after}");
        }
    }
}
