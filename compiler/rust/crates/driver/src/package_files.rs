use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use collections::StrInterner;
use manifest::{Manifest, Member, Standing, Workspace};
use sema::Module;
use source::SourceFile;
use syntax::Ast;

use crate::error::LoadError;

/// How deep folders nest under `src`: more than a package has, and what ends the walk where a
/// link leads to a folder above itself.
const FOLDER_DEPTH_MAX: usize = 32;

/// A source file as it lies on the disk.
#[derive(Debug)]
pub(crate) struct ModuleFile {
    pub(crate) path: PathBuf,
    /// The names of its module path.
    pub(crate) names: Vec<String>,
}

/// Where the manifest of the package in the folder `package` lies.
pub(crate) fn manifest(package: &Path) -> PathBuf {
    package.join(Manifest::FILE)
}

/// Where the file of the workspace in the folder `workspace` lies.
pub(crate) fn workspace(workspace: &Path) -> PathBuf {
    let workspace = workspace.strip_prefix(".").unwrap_or(workspace);
    workspace.join(Workspace::FILE)
}

/// The nearest folder with a workspace's file: `folder`, a path with no link in it, or one above.
pub(crate) fn nearest_workspace(folder: &Path) -> Result<Option<&Path>, LoadError> {
    for above in folder.ancestors() {
        if exists(&workspace(above))? {
            return Ok(Some(above));
        }
    }
    Ok(None)
}

/// Whether the folder at `inner`, a path from the workspace's folder, is the member `member`.
pub(crate) fn is_member(member: &Member, inner: &Path) -> bool {
    if member.path == Workspace::ROOT {
        return inner.as_os_str().is_empty();
    }
    member.path.split('/').eq(inner.iter())
}

/// Whether the package in the folder `package` has a module `main`, so a command takes it for a
/// program.
pub(crate) fn has_program(package: &Path) -> Result<bool, LoadError> {
    let main = package.join(Module::FOLDER).join("main");
    exists(&main.with_extension(Module::EXTENSION))
}

/// Whether the package in the folder `package` is the one every other sees, by its name. One with
/// no manifest, or with one that is wrong, is not: who asks for it is told.
pub(crate) fn is_core(package: &Path) -> Result<bool, LoadError> {
    let path = manifest(package);
    if !exists(&path)? {
        return Ok(false);
    }
    let file = read(path)?;
    let ast = Ast::parse_manifest(file.text());
    let manifest = Manifest::read(
        &ast,
        file.text(),
        Standing::Member(None),
        &mut StrInterner::default(),
        &mut Vec::new(),
    );
    Ok(manifest.is_some_and(|manifest| manifest.name().text() == Manifest::CORE))
}

/// Whether there is a file at `path`.
pub(crate) fn exists(path: &Path) -> Result<bool, LoadError> {
    match path.try_exists() {
        // What is no folder holds no file.
        Err(error) if error.kind() == io::ErrorKind::NotADirectory => Ok(false),
        exists => io_at(path, exists),
    }
}

/// Finds every source file under the `src` of the package in the folder `package`, and reads
/// none: a folder's files before its folders, each kind in the order of the names, so a run is
/// the same on every system.
pub(crate) fn modules(package: &Path) -> Result<Vec<ModuleFile>, LoadError> {
    let mut modules = Vec::new();
    // The folders still to read, each with the module path it stands for.
    let mut folders = vec![(package.join(Module::FOLDER), Vec::<String>::new())];
    while let Some((folder, mut path)) = folders.pop() {
        let mut entries = Vec::new();
        for entry in io_at(&folder, fs::read_dir(&folder))? {
            let entry = io_at(&folder, entry)?;
            // A program keeps such ones beside a file that is being changed, and some lead to nothing.
            if !entry.file_name().as_encoded_bytes().starts_with(b".") {
                entries.push(entry.path());
            }
        }
        entries.sort();
        let mut subfolders = Vec::new();
        for entry in entries {
            // A link is what it leads to.
            let is_folder = io_at(&entry, fs::metadata(&entry))?.is_dir();
            let is_source = entry.extension().is_some_and(|it| it == Module::EXTENSION);
            if !is_folder && !is_source {
                continue;
            }
            let name = if is_folder {
                entry.file_name()
            } else {
                entry.file_stem()
            };
            let Some(name) = name.and_then(|name| name.to_str()) else {
                return Err(LoadError::NameNotUtf8 { path: entry });
            };
            path.push(String::from(name));
            if is_folder {
                if path.len() > FOLDER_DEPTH_MAX {
                    return Err(LoadError::TooDeep { path: entry });
                }
                subfolders.push((entry, path.clone()));
            } else {
                modules.push(ModuleFile {
                    path: entry,
                    names: path.clone(),
                });
            }
            path.pop();
        }
        // Reversed, so they come off the stack in the order of their names.
        folders.extend(subfolders.into_iter().rev());
    }
    Ok(modules)
}

/// Reads the text of one file.
pub(crate) fn read(path: PathBuf) -> Result<SourceFile, LoadError> {
    let bytes = io_at(&path, fs::read(&path))?;
    source(path, bytes)
}

/// The file `path`, which holds `bytes`.
pub(crate) fn source(path: PathBuf, bytes: Vec<u8>) -> Result<SourceFile, LoadError> {
    let Ok(text) = String::from_utf8(bytes) else {
        return Err(LoadError::NotUtf8 { path });
    };
    let Some(name) = path.to_str() else {
        return Err(LoadError::NameNotUtf8 { path });
    };
    SourceFile::new(String::from(name), text).map_err(|source| LoadError::Source { path, source })
}

pub(crate) fn io_at<T>(path: &Path, result: io::Result<T>) -> Result<T, LoadError> {
    result.map_err(|source| LoadError::Io {
        path: PathBuf::from(path),
        source,
    })
}
