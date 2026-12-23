use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use manifest::{Manifest, PathBase};
use sema::{PackageId, PackagePlace, Program, Role};
use source::{FileId, SourceFile};
use syntax::Tokens;

use crate::error::LoadError;
use crate::package_files::{self, io_at};

// `CORE_FILES`: each file of `library/core` as the compiler was built, by its path there, before
// its text, the manifest first.
include!(concat!(env!("OUT_DIR"), "/core_files.rs"));

/// Reads packages into a program: each folder once, however many paths lead to it, so a build
/// holds one copy of each.
#[derive(Debug)]
pub(crate) struct PackageLoader<'p> {
    program: &'p mut Program,
    /// The packages asked for, in their order.
    built: Vec<Folder>,
    /// By the real path of their folders.
    loaded: HashMap<PathBuf, PackageId>,
    /// By the real path of their folders.
    workspaces: HashMap<PathBuf, WorkspaceFolder>,
}

/// A folder by its two paths.
#[derive(Debug, Clone)]
struct Folder {
    /// The one its files are named by.
    shown: PathBuf,
    /// The one from the root, with no link in it.
    real: PathBuf,
}

#[derive(Debug, Clone)]
struct WorkspaceFolder {
    shown: PathBuf,
    file: FileId,
}

/// A package whose dependencies are being loaded.
#[derive(Debug)]
struct Open {
    id: PackageId,
    shown: PathBuf,
    /// The folder of the workspace that lists it.
    workspace: Option<PathBuf>,
    /// The dependency to load next.
    next: usize,
}

impl<'p> PackageLoader<'p> {
    /// A loader of the packages in the folders `built`.
    pub(crate) fn new(program: &'p mut Program, built: &[PathBuf]) -> Result<Self, LoadError> {
        let folder = |path: &PathBuf| {
            Ok(Folder {
                // A path that starts at the current folder is shown without the `./`.
                shown: PathBuf::from(path.strip_prefix(".").unwrap_or(path)),
                real: io_at(path, fs::canonicalize(path))?,
            })
        };
        Ok(Self {
            program,
            built: built.iter().map(folder).collect::<Result<_, _>>()?,
            loaded: HashMap::new(),
            workspaces: HashMap::new(),
        })
    }

    /// Reads the packages asked for, and every package they depend on, depth first in the order
    /// a manifest names them.
    pub(crate) fn load(mut self) -> Result<Vec<PackageId>, LoadError> {
        let built = self.built.clone();
        let mut packages = Vec::new();
        for folder in built {
            packages.push(match self.loaded.get(&folder.real) {
                // One before it depends on it.
                Some(&id) => id,
                None => self.load_with_dependencies(folder)?,
            });
        }
        self.load_core()?;
        self.share();
        Ok(packages)
    }

    /// Reads the package every other one sees: the member that is it of the workspace of what is
    /// built, or the one the compiler holds. What is loaded may be it already.
    fn load_core(&mut self) -> Result<(), LoadError> {
        if self.program.core().is_some() {
            return Ok(());
        }
        if let Some(folder) = self.member_core()? {
            if !self.loaded.contains_key(&folder.real) {
                self.load_with_dependencies(folder)?;
            }
            // One whose manifest is wrong is no `core`, and the check says why.
            return Ok(());
        }
        let mut files = CORE_FILES.iter().map(|&(path, text)| {
            let file = SourceFile::new(format!("{}/{path}", Manifest::CORE), String::from(text));
            (path, file.expect("the compiler's own files are short"))
        });
        let (_, manifest) = files.next().expect("the manifest is the first");
        let place = PackagePlace {
            workspace: None,
            role: Role::Dependency,
        };
        let core = self.program.add_package(manifest, place);
        for (path, file) in files {
            let module = path
                .strip_prefix("src/")
                .and_then(|it| it.strip_suffix(".hype"));
            let names = module.expect("a module lies in `src`").split('/');
            self.program
                .add_module(core, &names.collect::<Vec<_>>(), file);
        }
        Ok(())
    }

    /// The folder of the member named `hype.core` of a workspace that lists what is built.
    fn member_core(&self) -> Result<Option<Folder>, LoadError> {
        for built in &self.built {
            let Some(id) = self.loaded.get(&built.real) else {
                continue;
            };
            let Some(file) = self.program.package(*id).workspace() else {
                continue;
            };
            let mut workspaces = self.workspaces.values();
            let listing = workspaces.find(|workspace| workspace.file == file);
            let shown = &listing.expect("what lists a package is read").shown;
            // What is wrong with it is reported by the check.
            let Ok(workspace) = self.program.workspace(file) else {
                continue;
            };
            for member in workspace.members() {
                let folder = shown.join(&member.path);
                if package_files::is_core(&folder)? {
                    return Folder::at(folder).map(Some);
                }
            }
        }
        Ok(None)
    }

    /// Tells the program which of its packages the workspaces' files name, by any member or none, so
    /// what is built does not hang on which member is.
    fn share(&mut self) {
        let mut workspaces: Vec<_> = self.workspaces.values().collect();
        workspaces.sort_by_key(|workspace| workspace.file);
        for WorkspaceFolder { shown, file } in workspaces {
            let Ok(workspace) = self.program.workspace(*file) else {
                continue;
            };
            let named: Vec<_> = workspace
                .dependencies()
                .iter()
                .filter_map(|dependency| {
                    // One that no package takes may lead nowhere.
                    let folder = Folder::at(shown.join(&dependency.path)).ok()?;
                    let &package = self.loaded.get(&folder.real)?;
                    Some((dependency.name, package))
                })
                .collect();
            for (name, package) in named {
                self.program.add_shared(*file, name, package);
            }
        }
    }

    /// Reads a package that is not loaded, and what it depends on. A package that depends on
    /// itself, through others or not, is an error.
    fn load_with_dependencies(&mut self, folder: Folder) -> Result<PackageId, LoadError> {
        let first = self.load_package(folder)?;
        let id = first.id;
        // The one asked for first: at most one a folder, each loaded once.
        let mut stack = vec![first];
        while let Some(open) = stack.last_mut() {
            let Ok(manifest) = self.program.package(open.id).manifest() else {
                // What is wrong with it is reported by the check.
                stack.pop();
                continue;
            };
            let Some(dependency) = manifest.dependencies().get(open.next) else {
                stack.pop();
                continue;
            };
            open.next += 1;
            let (from, name) = (open.id, dependency.name);
            let base = match dependency.base {
                PathBase::Package => &open.shown,
                PathBase::Workspace => {
                    let workspace = open.workspace.as_ref();
                    workspace.expect("a member's manifest alone is read with a workspace")
                }
            };
            let folder = Folder::at(base.join(&dependency.path))?;
            let to = if let Some(&to) = self.loaded.get(&folder.real) {
                if let Some(first) = stack.iter().position(|open| open.id == to) {
                    let open = stack[first..].iter().chain([&stack[first]]);
                    return Err(LoadError::Cycle {
                        folders: open.map(|open| open.shown.clone()).collect(),
                    });
                }
                to
            } else {
                let open = self.load_package(folder)?;
                let to = open.id;
                stack.push(open);
                to
            };
            self.program.add_dependency(from, name, to);
        }
        Ok(id)
    }

    /// Reads one package.
    fn load_package(&mut self, folder: Folder) -> Result<Open, LoadError> {
        // The manifest first: a folder that is no package has none.
        let manifest = package_files::read(package_files::manifest(&folder.shown))?;
        let workspace = self.workspace_of(&folder)?;
        let is_built = self.built.iter().any(|built| built.real == folder.real);
        let place = PackagePlace {
            workspace: workspace.as_ref().map(|workspace| workspace.file),
            role: if is_built {
                Role::Built
            } else {
                Role::Dependency
            },
        };
        let id = self.program.add_package(manifest, place);
        // A module comes before those in its folder, which go with it.
        let mut left_out: Vec<Vec<String>> = Vec::new();
        for module in package_files::modules(&folder.shown)? {
            if left_out.iter().any(|above| module.names.starts_with(above)) {
                continue;
            }
            let file = package_files::read(module.path)?;
            if Tokens::leaves_out(file.text()) {
                left_out.push(module.names);
                continue;
            }
            let names: Vec<&str> = module.names.iter().map(String::as_str).collect();
            self.program.add_module(id, &names, file);
        }
        self.loaded.insert(folder.real, id);
        Ok(Open {
            id,
            shown: folder.shown,
            workspace: workspace.map(|workspace| workspace.shown),
            next: 0,
        })
    }

    /// The workspace that lists `package`: the nearest one, where that one does.
    fn workspace_of(&mut self, package: &Folder) -> Result<Option<WorkspaceFolder>, LoadError> {
        let Some(real) = package_files::nearest_workspace(&package.real)? else {
            return Ok(None);
        };
        let inner = package.real.strip_prefix(real).expect("a folder above it");
        let workspace = if let Some(known) = self.workspaces.get(real) {
            known.clone()
        } else {
            let mut path = package.shown.clone();
            path.extend(inner.iter().map(|_| ".."));
            let shown = Folder::at(path)?.shown;
            let file = package_files::read(package_files::workspace(&shown))?;
            let file = self.program.add_workspace(file);
            let read = WorkspaceFolder { shown, file };
            self.workspaces.insert(PathBuf::from(real), read.clone());
            read
        };
        let is_listed = match self.program.workspace(workspace.file) {
            Ok(stated) => {
                let mut members = stated.members().iter();
                members.any(|member| package_files::is_member(member, inner))
            }
            // Nobody knows, and the check reports why.
            Err(_) => true,
        };
        Ok(is_listed.then_some(workspace))
    }
}

impl Folder {
    /// The folder at `path`, shown by the shortest path that a reader can tell from it: `a/../b`
    /// is `b`, but where a link makes that another folder.
    fn at(path: PathBuf) -> Result<Self, LoadError> {
        // The current folder is the empty path.
        let real_path = |path: &Path| fs::canonicalize(Path::new(".").join(path));
        let real = io_at(&path, real_path(&path))?;
        let mut short = PathBuf::new();
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir
                    if matches!(short.components().next_back(), Some(Component::Normal(_))) =>
                {
                    short.pop();
                }
                part => short.push(part),
            }
        }
        let is_same = real_path(&short).is_ok_and(|it| it == real);
        Ok(Self {
            shown: if is_same { short } else { path },
            real,
        })
    }
}
