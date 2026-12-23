//! Where an executable goes when no path is named.

use std::path::{Path, PathBuf};

use collections::StrInterner;
use manifest::{Manifest, Standing, Workspace};
use sema::{PackageId, Program};
use syntax::Ast;
use target::{Os, Target};

use crate::error::LoadError;
use crate::package_files;

/// `build/<target>/<name>` in the folder of the workspace that lists the package, or in the
/// package's own where none does, `name` the one its manifest gives. No other member may write the
/// same file. For a program with no error.
pub(crate) fn of_program(program: &Program, package: PackageId) -> Result<PathBuf, LoadError> {
    let package = program.package(package);
    let manifest = package.manifest().expect("a program with no error");
    let folder = |file| {
        let file = Path::new(program.files()[file].name());
        file.parent().expect("a file lies in a folder")
    };
    let folder = match package.workspace() {
        Some(file) => {
            let workspace = program.workspace(file).expect("a program with no error");
            is_alone(folder(file), workspace, manifest)?;
            folder(file)
        }
        None => folder(package.manifest_file()),
    };
    Ok(place(folder, manifest.executable_name(), program.target()))
}

/// Holds `manifest`, of a member of the workspace in `folder`, to be the one member with a program
/// whose executable has its name.
fn is_alone(folder: &Path, workspace: &Workspace, manifest: &Manifest) -> Result<(), LoadError> {
    for member in workspace.members() {
        let package = folder.join(&member.path);
        let path = package_files::manifest(&package);
        if !package_files::has_program(&package)? || !package_files::exists(&path)? {
            continue;
        }
        let file = package_files::read(path)?;
        let ast = Ast::parse_manifest(file.text());
        let standing = Standing::Member(Some(workspace));
        let mut symbols = StrInterner::default();
        // What is wrong with it is told where it is built.
        let other = Manifest::read(&ast, file.text(), standing, &mut symbols, &mut Vec::new());
        let Some(other) = other else {
            continue;
        };
        if other.name() != manifest.name() && other.executable_name() == manifest.executable_name()
        {
            return Err(LoadError::SameExecutable {
                workspace: package_files::workspace(folder),
                name: String::from(manifest.executable_name()),
                packages: [manifest, &other].map(|it| String::from(it.name().text())),
            });
        }
    }
    Ok(())
}

/// Windows runs no file whose name does not end in `.exe`.
fn place(folder: &Path, name: &str, target: Target) -> PathBuf {
    let folder = folder.join("build").join(target.to_string());
    match target.os {
        Os::Linux | Os::Macos => folder.join(name),
        Os::Windows => folder.join(format!("{name}.exe")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_executable_goes_to_the_folder_of_its_target() {
        let path = |folder: &str, target: &str| {
            place(
                Path::new(folder),
                "game",
                Target::from_name(target).unwrap(),
            )
        };
        assert_eq!(
            path("", "aarch64-linux"),
            Path::new("build/aarch64-linux/game")
        );
        assert_eq!(
            path("games/pong", "aarch64-macos"),
            Path::new("games/pong/build/aarch64-macos/game")
        );
        assert_eq!(
            path("..", "x86_64-windows"),
            Path::new("../build/x86_64-windows/game.exe")
        );
    }
}
