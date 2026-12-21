use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hyperion_sema::{PackageId, Program, SemaError};
use hyperion_source::{Diagnostic, SourceFile};

use crate::error::LoadError;

/// One run of `hype`: the program, and every read of a file.
#[derive(Debug, Default)]
pub(crate) struct Session {
    program: Program,
}

impl Session {
    /// The source files' extension.
    const EXTENSION: &str = "hype";
    /// How deep folders nest under `src`: more than a package has, and what ends the walk
    /// where a link leads to a folder above itself.
    const FOLDER_DEPTH_MAX: usize = 32;

    /// Reads a package: its `package.hype`, and every source file under its `src`, each
    /// folder's entries in the order of their names, so a run is the same on every system.
    pub(crate) fn load(&mut self, package: &Path) -> Result<PackageId, LoadError> {
        // A path that starts at the current folder is shown without the `./`.
        let package = package.strip_prefix(".").unwrap_or(package);
        let manifest = Self::read(package.join("package.hype"))?;
        let id = self.program.add_package(manifest);

        let src = package.join("src");
        // The folders still to read, each with the module path it stands for.
        let mut folders = vec![(src, Vec::<String>::new())];
        while let Some((folder, mut path)) = folders.pop() {
            let mut entries = Vec::new();
            for entry in Self::io(&folder, fs::read_dir(&folder))? {
                entries.push(Self::io(&folder, entry)?.path());
            }
            // A folder's files are read before its folders, each kind in the order of the
            // names.
            entries.sort();
            let mut subfolders = Vec::new();
            for entry in entries {
                // A link is what it leads to.
                let is_folder = Self::io(&entry, fs::metadata(&entry))?.is_dir();
                let is_source = entry.extension().is_some_and(|it| it == Self::EXTENSION);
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
                    if path.len() > Self::FOLDER_DEPTH_MAX {
                        return Err(LoadError::TooDeep { path: entry });
                    }
                    subfolders.push((entry, path.clone()));
                } else {
                    let file = Self::read(entry)?;
                    let names: Vec<&str> = path.iter().map(String::as_str).collect();
                    self.program.add_module(id, &names, file);
                }
                path.pop();
            }
            // Reversed, so they come off the stack in the order of their names.
            folders.extend(subfolders.into_iter().rev());
        }
        Ok(id)
    }

    fn read(path: PathBuf) -> Result<SourceFile, LoadError> {
        let bytes = Self::io(&path, fs::read(&path))?;
        let Ok(text) = String::from_utf8(bytes) else {
            return Err(LoadError::NotUtf8 { path });
        };
        let Some(name) = path.to_str() else {
            return Err(LoadError::NameNotUtf8 { path });
        };
        SourceFile::new(String::from(name), text)
            .map_err(|source| LoadError::Source { path, source })
    }

    fn io<T>(path: &Path, result: std::io::Result<T>) -> Result<T, LoadError> {
        result.map_err(|source| LoadError::Io {
            path: PathBuf::from(path),
            source,
        })
    }

    /// Appends every error of the program as it prints: file by file in the order they were
    /// read, in a file by place, and at one place the syntax's before the rest. The status is
    /// a failure where there is one.
    pub(crate) fn report(&self, out: &mut String) -> ExitCode {
        let program = &self.program;
        let mut diagnostics: Vec<Diagnostic> = Vec::new();
        for file in program.files().ids() {
            let errors = program.ast(file).errors();
            diagnostics.extend(errors.iter().map(|error| error.diagnostic(file)));
        }
        diagnostics.extend(program.errors().iter().map(SemaError::diagnostic));
        // Stable, so what is equal stays in the order above.
        diagnostics.sort_by_key(|diagnostic| {
            let location = diagnostic.location;
            (location.file, location.span.start(), location.span.end())
        });
        for diagnostic in &diagnostics {
            diagnostic.render(program.files(), out);
        }
        if diagnostics.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }
}
