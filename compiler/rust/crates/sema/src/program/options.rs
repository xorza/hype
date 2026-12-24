use alloc::vec::Vec;

use collections::IndexMap;
use manifest::PackageOption;
use source::{FileId, Location};
use syntax::NodeId;

use crate::program::Program;
use crate::program::def::DefId;
use crate::program::error::SemaError;
use crate::program::error::package_error::PackageError;
use crate::program::module::Module;
use crate::program::package::{PackageId, PackagePlace, Role, Symbol};

/// What a build sets of the options of its packages: each is a `comptime` value of the module
/// `options`, whose file is the package's manifest.
#[derive(Debug, Default)]
pub(crate) struct Options {
    /// The packages that a workspace's file sets options of, each under its name there.
    pub(crate) shared: Vec<Shared>,
    /// What takes the place of an option's default, a `Labeled` of a manifest or a workspace's file.
    pub(crate) set: IndexMap<DefId, SetOption>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Shared {
    pub(crate) workspace: FileId,
    pub(crate) name: Symbol,
    pub(crate) package: PackageId,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SetOption {
    pub(crate) file: FileId,
    pub(crate) field: NodeId,
    /// Where its name is written.
    at: Location,
}

impl Module {
    /// The module that a package's options are.
    pub const OPTIONS: &str = "options";
}

impl Program {
    /// Reads which options are set: by the package that is built, of what it depends on, or by the
    /// workspace of what is built, of any package. For a program whose items are declared.
    pub(crate) fn set_options(&mut self) {
        for from in self.packages.ids() {
            let package = &self.packages[from];
            let Ok(manifest) = &package.manifest else {
                continue;
            };
            let (file, role) = (package.manifest_file, package.place.role);
            let mut set = Vec::new();
            for dependency in manifest.dependencies() {
                // The driver found no such package, and says so.
                let Some(&to) = package.dependencies.get(&dependency.name) else {
                    continue;
                };
                set.extend(dependency.options.iter().map(|&option| (to, option)));
            }
            for (to, option) in set {
                if role == Role::Built {
                    self.set_option(file, to, option);
                } else {
                    let at = Location {
                        file,
                        span: option.at,
                    };
                    self.errors
                        .push(SemaError::Package(PackageError::OptionOfDependency { at }));
                    break;
                }
            }
        }
        for nth in 0..self.options.shared.len() {
            let Shared {
                workspace,
                name,
                package,
            } = self.options.shared[nth];
            let is_built = |place: PackagePlace| {
                place.role == Role::Built && place.workspace == Some(workspace)
            };
            if !self.packages.iter().any(|package| is_built(package.place)) {
                continue;
            }
            let Some(Ok(stated)) = self.workspaces.get(&workspace) else {
                continue;
            };
            let mut dependencies = stated.dependencies().iter();
            let dependency = dependencies.find(|dependency| dependency.name == name);
            let options = dependency.map_or_else(Vec::new, |it| it.options.clone());
            for option in options {
                self.set_option(workspace, package, option);
            }
        }
    }

    /// Sets `option` of `package`, as `file` states it.
    fn set_option(&mut self, file: FileId, package: PackageId, option: PackageOption) {
        // What is wrong with the manifest is reported.
        let Ok(manifest) = &self.packages[package].manifest else {
            return;
        };
        let at = Location {
            file,
            span: option.at,
        };
        if !manifest.options().iter().any(|it| it.name == option.name) {
            self.errors
                .push(SemaError::Package(PackageError::OptionUnknown {
                    at,
                    package,
                }));
            return;
        }
        // One with a name of the language's is reported, and is not declared.
        let Some(def) = self.option(package, option.name) else {
            return;
        };
        let set = SetOption {
            file,
            field: option.field,
            at,
        };
        match self.options.set.get(&def) {
            Some(first) => {
                let first = first.at;
                self.errors
                    .push(SemaError::Package(PackageError::OptionTwice { at, first }));
            }
            None => {
                self.options.set.insert(def, set);
            }
        }
    }

    fn option(&self, package: PackageId, name: Symbol) -> Option<DefId> {
        let package = &self.packages[package];
        let mut modules = package.modules.values();
        let module = modules.find(|&&module| self.modules[module].file == package.manifest_file)?;
        self.modules[*module].items.get(&name).copied()
    }
}
