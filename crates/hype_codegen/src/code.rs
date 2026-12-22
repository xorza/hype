use alloc::vec::Vec;

use hype_collections::index;
use hype_link::{RelocationKind, SymbolRef};

use crate::rows::Rows;

/// The code of one function as it is written: its bytes, the places in it a branch aims at,
/// and the places that wait for an address of the program. Cleared and filled again for the
/// next function, so a function costs no allocation once one as large was written.
#[derive(Debug, Default)]
pub(crate) struct Code {
    bytes: Vec<u8>,
    /// Where each label is, in bytes from the function's start, once it is bound.
    labels: Vec<Option<u32>>,
    links: Vec<Link>,
    rows: Rows,
}

/// A place in a function a branch aims at, bound to it before the function ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Label(u32);

/// Four bytes that hold an address of the program, which the linker fills in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Link {
    /// Where they are, in bytes from the function's start.
    pub(crate) at: u32,
    pub(crate) kind: RelocationKind,
    pub(crate) target: SymbolRef,
}

impl Code {
    pub(crate) fn clear(&mut self) {
        self.bytes.clear();
        self.labels.clear();
        self.links.clear();
        self.rows.clear();
    }

    /// The bytes written so far.
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn links(&self) -> &[Link] {
        &self.links
    }

    pub(crate) const fn rows(&self) -> &Rows {
        &self.rows
    }

    /// The instructions written next are those of `source`, a place in the function's file.
    pub(crate) fn row(&mut self, source: u32) {
        self.rows.push(self.here(), source);
    }

    /// Where the next instruction is written.
    pub(crate) fn here(&self) -> u32 {
        index::from_usize(self.bytes.len())
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// Writes over the bytes at `at`, which were written before.
    pub(crate) fn replace(&mut self, at: u32, bytes: &[u8]) {
        let at = index::to_usize(at);
        self.bytes[at..at + bytes.len()].copy_from_slice(bytes);
    }

    /// A label with no place yet.
    pub(crate) fn label(&mut self) -> Label {
        let label = Label(index::from_usize(self.labels.len()));
        self.labels.push(None);
        label
    }

    /// The label is the next instruction written.
    pub(crate) fn bind(&mut self, label: Label) {
        let here = self.here();
        let place = &mut self.labels[index::to_usize(label.0)];
        assert!(place.is_none(), "a label has one place");
        *place = Some(here);
    }

    /// Where a label is, which is bound.
    pub(crate) fn place(&self, label: Label) -> u32 {
        self.labels[index::to_usize(label.0)].expect("a label is bound")
    }

    /// The four bytes at `at` hold an address.
    pub(crate) fn link(&mut self, at: u32, kind: RelocationKind, target: SymbolRef) {
        self.links.push(Link { at, kind, target });
    }
}
