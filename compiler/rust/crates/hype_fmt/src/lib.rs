//! The one style of Hype source text. A tree is walked once into a flat list of text, possible
//! line ends and groups, which one pass prints in lines of 100 columns.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod formatter;
mod gap;
mod layout;
mod printer;
mod same;

use alloc::string::String;

use hype_syntax::Ast;

use crate::formatter::Formatter;
use crate::printer::Printer;

/// `text`, a source file or a manifest whose tree is `ast`, in the one style. The tree has no
/// error.
///
/// The result is parsed again and has the same tree and the same comments, but for neighbouring
/// `use` lines and derives, which name the same in another order and grouping. A difference is a bug here, and
/// panics: no caller is given a text that says something else.
pub fn format(ast: &Ast, text: &str) -> String {
    assert!(ast.errors().is_empty(), "a text with an error has no style");
    let layout = Formatter::run(ast, text);
    let formatted = Printer::print(text, &layout);
    same::assert_same(ast, text, &formatted);
    formatted
}
