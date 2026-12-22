//! The packages a command is asked for: it names one folder, a package's or a workspace's.

use std::fs;
use std::path::{Path, PathBuf};

use hype_collections::{StrInterner, Table};
use hype_manifest::{Member, Workspace};
use hype_sema::Module;
use hype_source::SourceFile;
use hype_syntax::Ast;

use crate::error::LoadError;
use crate::package_files::{self, io_at};

/// The folders of the packages that a command over `folder` takes: those of its members, in the
/// order its workspace lists them, or itself.
pub(crate) fn packages(folder: &Path) -> Result<Vec<PathBuf>, LoadError> {
    let Some(workspace) = workspace(folder)? else {
        return Ok(vec![PathBuf::from(folder)]);
    };
    let members = workspace.members().iter();
    members
        .map(|member| member_folder(folder, member))
        .collect()
}

/// The folders of the packages of `folder` that have a program.
pub(crate) fn programs(folder: &Path) -> Result<Vec<PathBuf>, LoadError> {
    let packages = packages(folder)?;
    // One package that has none is told so where it is checked.
    if packages == [folder] {
        return Ok(packages);
    }
    let mut programs = Vec::new();
    for package in packages {
        let main = package.join(Module::FOLDER).join("main");
        let main = main.with_extension(Module::EXTENSION);
        if package_files::exists(&main)? {
            programs.push(package);
        }
    }
    if programs.is_empty() {
        let workspace = package_files::workspace(folder);
        return Err(LoadError::NoProgram { workspace });
    }
    Ok(programs)
}

/// The folder of the one package of `folder` that has a program. A package in the workspace's own
/// folder comes before the other members.
pub(crate) fn program(folder: &Path) -> Result<PathBuf, LoadError> {
    let mut programs = programs(folder)?;
    if programs.iter().any(|program| program == folder) {
        return Ok(PathBuf::from(folder));
    }
    if programs.len() > 1 {
        return Err(LoadError::SeveralPrograms {
            workspace: package_files::workspace(folder),
            programs,
        });
    }
    Ok(programs.pop().expect("a workspace with none is an error"))
}

/// What the workspace in `folder` states, where one lies there.
fn workspace(folder: &Path) -> Result<Option<Workspace>, LoadError> {
    let path = package_files::workspace(folder);
    if !package_files::exists(&path)? {
        return Ok(None);
    }
    let file = package_files::read(path)?;
    let ast = Ast::parse_manifest(file.text());
    let mut errors = Vec::new();
    let workspace = Workspace::read(&ast, file.text(), &mut StrInterner::default(), &mut errors);
    workspace.map(Some).ok_or_else(|| {
        let mut files: Table<SourceFile> = Table::new();
        let file = files.push(file);
        let syntax = ast.errors().iter().map(|error| error.diagnostic(file));
        let stated = errors.iter().map(|error| error.diagnostic(file));
        let mut diagnostics: Vec<_> = syntax.chain(stated).collect();
        diagnostics.sort_by_key(|diagnostic| diagnostic.place);
        let mut report = String::new();
        for diagnostic in diagnostics {
            diagnostic.render(&files, &mut report);
        }
        LoadError::Workspace { report }
    })
}

/// The folder of a member of the workspace in `folder`: in it, and in no workspace nearer to the
/// member, or what the member says of its workspace would be of another.
fn member_folder(folder: &Path, member: &Member) -> Result<PathBuf, LoadError> {
    if member.path == Workspace::ROOT {
        return Ok(PathBuf::from(folder));
    }
    let mut shown = PathBuf::from(folder.strip_prefix(".").unwrap_or(folder));
    shown.extend(member.path.split('/'));
    let root = io_at(folder, fs::canonicalize(folder))?;
    let real = io_at(&shown, fs::canonicalize(&shown))?;
    let is_here = package_files::nearest_workspace(&real)? == Some(&*root)
        && real
            .strip_prefix(&root)
            .is_ok_and(|inner| package_files::is_member(member, inner));
    if !is_here {
        return Err(LoadError::StrayMember {
            workspace: package_files::workspace(folder),
            member: member.path.clone(),
        });
    }
    Ok(shown)
}
