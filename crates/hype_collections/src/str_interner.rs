use alloc::string::String;
use core::ops::Index;

use crate::fx_hasher;
use crate::id::Id;
use crate::id_table::IdTable;
use crate::runs::Runs;

/// Each distinct string once, all of them in one `String`: equal strings get one id.
#[derive(Debug, Default)]
pub struct StrInterner {
    text: String,
    runs: Runs,
    index: IdTable,
}

impl StrInterner {
    pub const fn new() -> Self {
        Self {
            text: String::new(),
            runs: Runs::new(),
            index: IdTable::new(),
        }
    }

    /// The count of distinct strings.
    pub fn len(&self) -> u32 {
        self.runs.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// The id of `text`, where it is interned.
    pub fn get(&self, text: &str) -> Option<Id<str>> {
        self.find(fx_hasher::hash(text), text)
    }

    pub fn intern(&mut self, text: &str) -> Id<str> {
        let hash = fx_hasher::hash(text);
        if let Some(id) = self.find(hash, text) {
            return id;
        }
        self.text.push_str(text);
        let index = self.runs.push(self.text.len());
        let (all, runs) = (&self.text, &self.runs);
        self.index.insert(hash, index, |index| {
            fx_hasher::hash(&all[runs.range(index)])
        });
        Id::new(index)
    }

    fn find(&self, hash: u64, text: &str) -> Option<Id<str>> {
        let (all, runs) = (&self.text, &self.runs);
        self.index
            .find(hash, |index| all[runs.range(index)] == *text)
            .map(Id::new)
    }
}

impl Index<Id<str>> for StrInterner {
    type Output = str;

    fn index(&self, id: Id<str>) -> &str {
        &self.text[self.runs.range(id.index())]
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;

    #[test]
    fn equal_strings_are_one_id() {
        let mut interner = StrInterner::new();
        assert!(interner.is_empty());

        let ab = interner.intern("ab");
        let empty = interner.intern("");
        let a = interner.intern("a");
        let wide = interner.intern("aé");
        assert_eq!(
            [ab.index(), empty.index(), a.index(), wide.index()],
            [0, 1, 2, 3]
        );

        assert_eq!(interner.get("ab"), Some(ab));
        assert_eq!(interner.get("b"), None);
        assert_eq!(interner.len(), 4);
        assert_eq!(interner.intern("ab"), ab);
        assert_eq!(interner.intern(""), empty);
        assert_eq!(interner.intern("a"), a);
        assert_eq!(interner.len(), 4);

        assert_eq!(&interner[ab], "ab");
        assert_eq!(&interner[empty], "");
        assert_eq!(&interner[a], "a");
        assert_eq!(&interner[wide], "aé");
        assert_eq!(interner.text, "abaaé");
    }

    #[test]
    fn ids_stay_across_growth() {
        let mut interner = StrInterner::new();
        let names: Vec<String> = (0..500).map(|n| std::format!("name{n}")).collect();
        let ids: Vec<_> = names.iter().map(|name| interner.intern(name)).collect();
        for (name, &id) in names.iter().zip(&ids) {
            assert_eq!(&interner[id], name);
            assert_eq!(interner.intern(name), id);
        }
        assert_eq!(interner.len(), 500);
    }
}
