use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use manifest::ManifestError;
use source::{Diagnostic, FileId, Location, Place, Severity, Span};

use crate::program::Program;
use crate::program::error::{note, text_at, told};
use crate::program::module::{Module, ModuleId};
use crate::program::package::{PackageId, Symbol};

/// What is wrong with the packages of a build, their manifests, options and files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageError {
    Manifest {
        file: FileId,
        error: ManifestError,
    },
    /// A package that declares the name of `first`, one added before it from another folder.
    PackageTwice {
        package: PackageId,
        first: PackageId,
    },
    /// A package that may have `unsafe` code, by its own word, where `file`, what is built or its
    /// workspace, does not list it: in `list`, where it has one.
    UnsafeNotAllowed {
        package: PackageId,
        file: FileId,
        list: Option<Span>,
        /// Where a manifest names it as a dependency.
        taken: Location,
    },
    /// A file or a folder of a module's path that is not named as a name is written:
    /// `part`, which is no name, a keyword or `_`. It is about the module's file itself.
    ModuleName {
        module: ModuleId,
        part: Symbol,
    },
    /// A file at the module that the options of its package are.
    OptionsModule {
        module: ModuleId,
    },
    /// A module at `core`, or below a folder of that name, which starts a path in the package.
    CoreModule {
        module: ModuleId,
    },
    /// An option set that `package` does not declare. `at` is its name.
    OptionUnknown {
        at: Location,
        package: PackageId,
    },
    /// An option set a second time, by another entry of the same package. `at` is its name.
    OptionTwice {
        at: Location,
        first: Location,
    },
    /// An option set by a package that is not what is built. `at` is its name.
    OptionOfDependency {
        at: Location,
    },
    /// A dependency named as the first part of the path of a module of its package, `module`,
    /// so a `use` path that starts with the name could lead to either. `at` is the name in the
    /// manifest.
    DependencyNamesModule {
        at: Location,
        module: ModuleId,
    },
    /// An item with the name of a module beside it. `at` is the item's name.
    SharesModuleName {
        at: Location,
        module: ModuleId,
    },
}

impl PackageError {
    pub(super) fn diagnostic(&self, program: &Program) -> Diagnostic {
        let mut notes = Vec::new();
        let (message, location) = match *self {
            Self::Manifest { file, error } => return error.diagnostic(file),
            Self::PackageTwice { package, first } => {
                let (name, at) = named(program, package);
                notes = note("the first is here", named(program, first).1);
                (
                    format!("another package of this build has the name `{name}`"),
                    at,
                )
            }
            Self::UnsafeNotAllowed {
                package,
                file,
                list,
                taken,
            } => {
                let (name, _) = named(program, package);
                return Diagnostic {
                    severity: Severity::Error,
                    message: format!(
                        "`{name}` may have `unsafe` code, which this file allows only to the \
                         packages it lists, as `allow_unsafe = [\"{name}\"]`"
                    ),
                    place: list.map_or(Place::File(file), |span| {
                        Place::Span(Location { file, span })
                    }),
                    notes: note("it is taken here", taken),
                };
            }
            Self::ModuleName { module, part } => {
                let message = format!(
                    "`{}` names no module: a file or a folder under `{}` is named as a name \
                     is written, and no keyword",
                    &program.symbols[part],
                    Module::FOLDER
                );
                return Diagnostic {
                    severity: Severity::Error,
                    message,
                    place: Place::File(program.module(module).file()),
                    notes,
                };
            }
            Self::OptionsModule { module } => {
                let message = String::from(
                    "the module `options` is the options that `package.hype` declares, so no file \
                     is it too",
                );
                return Diagnostic {
                    severity: Severity::Error,
                    message,
                    place: Place::File(program.module(module).file()),
                    notes,
                };
            }
            Self::CoreModule { module } => {
                let message = String::from(
                    "`core` starts a path in the package that every other one sees, so no module \
                     of a package's own is named so",
                );
                return Diagnostic {
                    severity: Severity::Error,
                    message,
                    place: Place::File(program.module(module).file()),
                    notes,
                };
            }
            Self::OptionUnknown { at, package } => (
                format!(
                    "`{}` has no option `{}`",
                    named(program, package).0,
                    text_at(program, at)
                ),
                at,
            ),
            Self::OptionTwice { at, first } => {
                notes = note("the first is here", first);
                (
                    format!("the option `{}` is set twice", text_at(program, at)),
                    at,
                )
            }
            Self::OptionOfDependency { at } => (
                String::from(
                    "the options of a dependency are set by the package that is built, or by its \
                     workspace: another one takes them as they are",
                ),
                at,
            ),
            Self::DependencyNamesModule { at, module } => {
                let file = program.files()[program.module(module).file()].name();
                let message = format!(
                    "the dependency `{}` has the name the module in `{file}` starts with",
                    text_at(program, at)
                );
                (message, at)
            }
            Self::SharesModuleName { at, module } => {
                let file = program.files()[program.module(module).file()].name();
                (
                    format!("`{}` is also the module in `{file}`", text_at(program, at)),
                    at,
                )
            }
        };
        told(message, location, notes)
    }
}

/// The name a package declares, and where.
fn named(program: &Program, package: PackageId) -> (&str, Location) {
    let package = &program.packages[package];
    let manifest = package.manifest().expect("a package with a name");
    let at = Location {
        file: package.manifest_file,
        span: manifest.name_at(),
    };
    (manifest.name().text(), at)
}
