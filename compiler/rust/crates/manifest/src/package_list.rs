use alloc::vec::Vec;

use source::Span;
use syntax::{Node, NodeId};

use crate::entries::Reader;
use crate::error::{Form, ManifestError};
use crate::package_name::PackageName;

/// Packages by their names, as `allow_unsafe` lists those a build takes from outside that may have `unsafe` code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageList {
    names: Vec<PackageName>,
    /// Where the list is written.
    pub at: Span,
}

impl PackageList {
    /// Reads `value`: an array of packages' names, each once. Each that is wrong is reported.
    pub(crate) fn read(reader: &mut Reader<'_>, value: NodeId) -> Self {
        let mut list = Self {
            names: Vec::new(),
            at: reader.ast.span(reader.text, value),
        };
        let Node::Array { items } = reader.ast.node(value) else {
            reader.expected(Form::Packages, value);
            return list;
        };
        for &item in reader.ast.list(items) {
            let Some(written) = reader.string(item) else {
                continue;
            };
            let at = reader.ast.span(reader.text, item);
            match PackageName::new(written) {
                None => reader.error(ManifestError::NameForm { at }),
                Some(name) if list.contains(&name) => {
                    reader.error(ManifestError::DuplicatePackage { at });
                }
                Some(name) => list.names.push(name),
            }
        }
        list
    }

    pub fn contains(&self, name: &PackageName) -> bool {
        self.names.contains(name)
    }
}
