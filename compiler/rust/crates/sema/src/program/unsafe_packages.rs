//! Which packages of a build may have `unsafe` code: its own by their own word, any other where
//! `allow_unsafe` lists it.

use alloc::vec::Vec;

use collections::BitSet;
use manifest::{PackageList, UnsafeCode};
use source::{FileId, Location};

use crate::program::Program;
use crate::program::error::SemaError;
use crate::program::error::package_error::PackageError;
use crate::program::package::{Package, PackageId, Role, Symbol};
use crate::program::reported::Reported;

impl Package {
    /// The file whose `allow_unsafe` is read where the package is built: its workspace's, or its
    /// manifest.
    fn listing_file(&self) -> FileId {
        self.place.workspace.unwrap_or(self.manifest_file)
    }
}

impl Program {
    /// Reports each package that is not to have `unsafe` code, once for each list that leaves it
    /// out, where a build first reaches it.
    pub(crate) fn hold_to_unsafe_lists(&mut self) {
        let is_built = |id: &PackageId| self.packages[*id].place.role == Role::Built;
        let built: Vec<PackageId> = self.packages.ids().filter(is_built).collect();
        let mut errors = Vec::new();
        for (nth, &first) in built.iter().enumerate() {
            let list = self.packages[first].listing_file();
            let reads_it = |id: &&PackageId| self.packages[**id].listing_file() == list;
            if built[..nth].iter().any(|id| reads_it(&id)) {
                continue;
            }
            // A file that is wrong states nothing, so nothing is refused by it.
            if let Ok(allowed) = self.unsafe_list(first) {
                let roots = built[nth..].iter().filter(reads_it).copied().collect();
                self.hold_to_unsafe_list(roots, list, allowed, &mut errors);
            }
        }
        self.errors.append(&mut errors);
    }

    fn unsafe_list(&self, built: PackageId) -> Result<Option<&PackageList>, Reported> {
        let package = &self.packages[built];
        match package.place.workspace {
            Some(file) => Ok(self.workspace(file)?.allow_unsafe()),
            None => Ok(package.manifest()?.allow_unsafe()),
        }
    }

    /// Holds what the packages `roots` need to `allowed`, the list of `file`.
    fn hold_to_unsafe_list(
        &self,
        roots: Vec<PackageId>,
        file: FileId,
        allowed: Option<&PackageList>,
        errors: &mut Vec<SemaError>,
    ) {
        let mut seen = BitSet::new(self.packages.len());
        for &root in &roots {
            seen.insert(root);
        }
        let mut reached = roots;
        let mut next = 0;
        while let Some(&from) = reached.get(next) {
            next += 1;
            for (&name, &package) in &self.packages[from].dependencies {
                if seen.contains(package) {
                    continue;
                }
                seen.insert(package);
                reached.push(package);
                let is_own = self.packages[package].place.workspace == Some(file);
                let Ok(manifest) = self.packages[package].manifest() else {
                    continue;
                };
                if is_own
                    || manifest.unsafe_code() == UnsafeCode::Refused
                    || allowed.is_some_and(|allowed| allowed.contains(manifest.name()))
                {
                    continue;
                }
                errors.push(SemaError::Package(PackageError::UnsafeNotAllowed {
                    package,
                    file,
                    list: allowed.map(|allowed| allowed.at),
                    taken: self.dependency_location(from, name),
                }));
            }
        }
    }

    /// Where the manifest of `package` names its dependency `name`.
    fn dependency_location(&self, package: PackageId, name: Symbol) -> Location {
        let package = &self.packages[package];
        let manifest = package.manifest().expect("one with dependencies is read");
        let mut dependencies = manifest.dependencies().iter();
        let dependency = dependencies.find(|dependency| dependency.name == name);
        Location {
            file: package.manifest_file,
            span: dependency.expect("a dependency the manifest names").at,
        }
    }
}
