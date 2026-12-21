use alloc::vec::Vec;

use hype_collections::{Id, IndexMap};
use hype_source::FileId;
use hype_syntax::{TokenId, TokenKind, Tokens};

use crate::program::def::DefId;
use crate::program::package::{PackageId, PathId, Symbol};
use crate::program::reported::Reported;

pub type ModuleId = Id<Module>;

/// One source file of a package.
#[derive(Debug)]
pub struct Module {
    pub(crate) package: PackageId,
    pub(crate) path: PathId,
    pub(crate) file: FileId,
    /// What the file declares, each under its name.
    pub(crate) items: IndexMap<Symbol, DefId>,
    /// What its `use` lines bring in, each under the last name of its path. No name is in
    /// both maps.
    pub(crate) imports: IndexMap<Symbol, Import>,
}

/// One `use` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Import {
    pub(crate) target: Result<Entity, Reported>,
    /// The last name of its path.
    pub(crate) name: TokenId,
}

/// What a name a module declares stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entity {
    Module(ModuleId),
    Def(DefId),
}

impl Module {
    /// Whether `text` is written as a name is: what a `use` writes for a part of a module's
    /// path. A keyword and `_` are none.
    pub(crate) fn is_name(text: &str) -> bool {
        let mut errors = Vec::new();
        let tokens = Tokens::lex(text, &mut errors);
        let first = tokens.ids().next().expect("the closing `Eof`");
        tokens.get(first).kind == TokenKind::Ident && tokens.text(text, first) == text
    }

    /// The folder of a package that holds its modules' files.
    pub const FOLDER: &str = "src";
    /// The extension of a module's file.
    pub const EXTENSION: &str = "hype";

    pub const fn file(&self) -> FileId {
        self.file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_word_and_no_keyword() {
        for name in ["a", "_private", "__", "Map", "world2", "a_b9", "Self"] {
            assert!(Module::is_name(name), "{name}");
        }
        // Nothing, `_` and keywords; a digit first; what is more than a word, before it, in
        // it or after it; a letter no name is written with.
        let none = [
            "", "_", "fn", "uses", "true", "2d", "my-file", "a b", " a", "a ", "a\n", "a.b", "é",
            "e\u{301}",
        ];
        for name in none {
            assert!(!Module::is_name(name), "{name:?}");
        }
    }
}
