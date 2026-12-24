//! What each `use` of a module names.

use alloc::vec::Vec;

use manifest::Dependency;
use source::Location;
use syntax::{Node, NodeId, NodeList};

use crate::program::error::SemaError;

use crate::program::error::package_error::PackageError;

use crate::program::error::resolve_error::ResolveError;
use crate::program::module::{Entity, Import, ModuleId};
use crate::program::package::{Package, Symbol};
use crate::program::reported::Reported;
use crate::resolve::Resolver;

impl Resolver<'_> {
    /// The module a `use` brought in under `name`.
    pub(crate) fn imported_module(&self, name: Symbol) -> Option<ModuleId> {
        match self.program.modules[self.module].imports.get(&name)?.target {
            Ok(Entity::Module(module)) => Some(module),
            Ok(Entity::Def(_)) | Err(Reported(())) => None,
        }
    }

    /// Reads every module's `use` lines, and reports an item that has the name of a module
    /// beside it, and a dependency that has the name of a module of its package.
    pub(crate) fn imports(&mut self) {
        let mut clashes = Vec::new();
        for package in self.program.packages.ids() {
            let Package {
                ref manifest,
                ref modules,
                manifest_file,
                ..
            } = self.program.packages[package];
            let Ok(manifest) = manifest else {
                continue;
            };
            let paths = &self.program.paths;
            for dependency in manifest.dependencies() {
                let first = modules
                    .iter()
                    .find(|&(&path, _)| paths[path][0] == dependency.name);
                if let Some((_, &module)) = first {
                    let at = Location {
                        file: manifest_file,
                        span: dependency.at,
                    };
                    clashes.push((at, module));
                }
            }
        }
        for (at, module) in clashes {
            self.error(SemaError::Package(PackageError::DependencyNamesModule {
                at,
                module,
            }));
        }
        for module in self.program.modules.ids() {
            self.enter(module);
            self.shared_name();
            // A package's options are its manifest.
            let Node::File { items, .. } = self.node(self.program.asts[self.file].root()) else {
                continue;
            };
            for nth in 0..items.len() {
                if let Node::Use { path, names } = self.node(self.nth(items, nth)) {
                    self.import(path, names);
                }
            }
        }
    }

    /// Reports the item of the module's parent that has the module's name.
    fn shared_name(&mut self) {
        let module = &self.program.modules[self.module];
        let package = module.package;
        self.path.clear();
        self.path.extend(&self.program.paths[module.path]);
        let name = self.path.pop().expect("a module has a name");
        let parent = self.program.paths.intern(&self.path);
        let Some(&parent) = self.program.packages[package].modules.get(&parent) else {
            return;
        };
        if let Some(&def) = self.program.modules[parent].items.get(&name) {
            let at = self.program.def_location(def);
            let module = self.module;
            self.error(SemaError::Package(PackageError::SharesModuleName {
                at,
                module,
            }));
        }
    }

    /// Reads `use path`, or `use path.{names}`, which is a `use` of each name after the path.
    fn import(&mut self, path: NodeId, names: NodeList) {
        self.path_tokens.clear();
        let mut node = path;
        while let Node::Field { base, name } = self.node(node) {
            self.path_tokens.push(name);
            node = base;
        }
        self.path_tokens.push(self.first_token(node));
        self.path_tokens.reverse();
        if names.is_empty() {
            self.import_one(self.at(path));
        }
        for nth in 0..names.len() {
            let name = self.nth(names, nth);
            self.path_tokens.push(self.first_token(name));
            self.import_one(self.at(name));
            self.path_tokens.pop();
        }
    }

    /// Declares the last name of `path_tokens`: the path leads to a module, or to an item of one.
    /// `at` is where one that leads to nothing is reported.
    fn import_one(&mut self, at: Location) {
        self.path.clear();
        for nth in 0..self.path_tokens.len() {
            let name = self.symbol(self.path_tokens[nth]);
            self.path.push(name);
        }
        let last = *self.path_tokens.last().expect("a path has a name");
        let name = *self.path.last().expect("a path has a name");

        // A path that starts with a dependency's name, or with `core`, and goes on, is a path in
        // that package. `core` names its own modules as any other does.
        let package = self.program.modules[self.module].package;
        let dependencies = &self.program.packages[package].dependencies;
        let dependency = match self.program.core {
            Some(core)
                if core != package && &self.program.symbols[self.path[0]] == Dependency::CORE =>
            {
                Some(core)
            }
            _ => dependencies.get(&self.path[0]).copied(),
        };
        let (package, start) = match dependency {
            Some(dependency) if self.path.len() > 1 => (dependency, 1),
            _ => (package, 0),
        };
        let modules = &self.program.packages[package].modules;
        let whole = self.program.paths.intern(&self.path[start..]);
        let parent = self
            .program
            .paths
            .intern(&self.path[start..self.path.len() - 1]);
        let target = if let Some(&module) = modules.get(&whole) {
            Ok(Entity::Module(module))
        } else if let Some(&parent) = modules.get(&parent) {
            self.item_of(parent, last).map(Entity::Def)
        } else {
            Err(self.error(SemaError::Resolve(ResolveError::UnresolvedPath { at })))
        };

        if self.declarable(last).is_err() {
            return;
        }
        if let Some(first) = self.declared(name) {
            let at = self.at_token(last);
            self.error(SemaError::Resolve(ResolveError::Redeclared { at, first }));
            return;
        }
        let import = Import { target, name: last };
        self.program.modules[self.module]
            .imports
            .insert(name, import);
    }
}
