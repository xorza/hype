use alloc::string::String;
use alloc::vec::Vec;

use hype_collections::index;
use hype_syntax::{Ast, Node, NodeId, TokenId, TokenKind as T};

use crate::formatter::Formatter;
use crate::layout::{GroupKind, Op};

/// What a `use` names: the names of the path before the last dot, and those after it.
#[derive(Debug)]
pub(crate) struct UsedNames {
    module: Vec<TokenId>,
    names: Vec<TokenId>,
}

/// A `use` of a run of them.
#[derive(Debug)]
pub(super) struct UseLine {
    pub(super) names: UsedNames,
    /// As it is written in the text.
    pub(super) ops: Vec<Op>,
    /// The comment after it.
    pub(super) trailing: Vec<Op>,
}

impl UseLine {
    /// Whether it stays a line of its own: a comment is of what it stands beside.
    fn is_alone(&self) -> bool {
        !self.trailing.is_empty() || self.is_commented()
    }

    /// Whether a comment is in it, which keeps the order of its names and its braces.
    fn is_commented(&self) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, Op::Comment(_) | Op::Trailing(_)))
    }
}

impl UsedNames {
    /// What `item` names, where it is a `use`.
    pub(crate) fn of(ast: &Ast, item: NodeId) -> Option<Self> {
        let Node::Use { path, names } = ast.node(item) else {
            return None;
        };
        let (first, last) = ast.token_range(path);
        let tokens = ast.tokens();
        let mut module: Vec<TokenId> = tokens
            .ids()
            .skip(index::to_usize(first.index()))
            .take_while(|id| id.index() <= last.index())
            .filter(|&id| tokens.get(id).kind == T::Ident)
            .collect();
        let names = if names.is_empty() {
            module.pop().into_iter().collect()
        } else {
            let names = ast.list(names).iter();
            names.map(|&name| ast.token_range(name).0).collect()
        };
        Some(Self { module, names })
    }

    /// The whole path of each name.
    pub(crate) fn paths(&self, ast: &Ast, text: &str) -> Vec<String> {
        let names = self.names.iter();
        names.map(|&name| self.path(name, ast, text)).collect()
    }

    fn path(&self, name: TokenId, ast: &Ast, text: &str) -> String {
        let mut path = self.module_text(ast, text);
        path.push_str(ast.tokens().text(text, name));
        path
    }

    /// The names of the module, a dot after each.
    fn module_text(&self, ast: &Ast, text: &str) -> String {
        let names = self.module.iter();
        names
            .flat_map(|&name| [ast.tokens().text(text, name), "."])
            .collect()
    }
}

impl Formatter<'_> {
    /// Neighbouring `use` lines: those of one module are one, and they and the names in each are
    /// in order.
    pub(super) fn use_run(&mut self, run: Vec<UseLine>) {
        let (ast, text) = (self.ast, self.text);
        let (mut lines, mut plain): (Vec<UseLine>, Vec<UseLine>) =
            run.into_iter().partition(UseLine::is_alone);
        plain.sort_by_cached_key(|line| line.names.module_text(ast, text));
        for line in plain {
            let module = line.names.module_text(ast, text);
            match lines.last_mut() {
                // What is in no module has no path to stand after.
                Some(last)
                    if !module.is_empty()
                        && !last.is_alone()
                        && last.names.module_text(ast, text) == module =>
                {
                    last.names.names.extend(line.names.names);
                }
                _ => lines.push(line),
            }
        }
        for line in &mut lines {
            if !line.is_commented() {
                let names = &mut line.names.names;
                names.sort_by_key(|&name| ast.tokens().text(text, name));
            }
        }
        lines.sort_by_cached_key(|line| line.names.path(line.names.names[0], ast, text));
        for (nth, line) in lines.into_iter().enumerate() {
            if nth > 0 {
                self.layout.push(Op::Hard { is_blank: false });
            }
            if line.is_commented() {
                for op in line.ops {
                    self.layout.push(op);
                }
            } else {
                self.used_names(&line.names);
            }
            for op in line.trailing {
                self.layout.push(op);
            }
        }
    }

    /// A `use` with no comment in it: in braces where it names more than one.
    fn used_names(&mut self, UsedNames { module, names }: &UsedNames) {
        let tokens = self.ast.tokens();
        let text = |name: TokenId| Op::Text(tokens.span(self.text, name));
        self.layout.push(Op::Fixed("use"));
        self.layout.push(Op::Space);
        for &name in module {
            self.layout.push(text(name));
            self.layout.push(Op::Fixed("."));
        }
        if let &[name] = names.as_slice() {
            self.layout.push(text(name));
            return;
        }
        self.layout.push(Op::Fixed("{"));
        let group = self.layout.open(GroupKind::Whole);
        self.layout.push(Op::Indent(1));
        let line = Op::Line {
            is_spaced: false,
            is_blank: false,
        };
        self.layout.push(line);
        for (nth, &name) in names.iter().enumerate() {
            if nth > 0 {
                self.layout.push(Op::Fixed(","));
                self.layout.push(Op::Fill);
            }
            self.layout.push(text(name));
        }
        self.layout.push(Op::IfBroken(","));
        self.layout.push(Op::Dedent(1));
        self.layout.push(line);
        self.layout.close(group, None);
        self.layout.push(Op::Fixed("}"));
    }
}
