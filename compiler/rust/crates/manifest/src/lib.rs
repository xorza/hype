//! The two files that say what is built: a package's `package.hype` and a workspace's
//! `workspace.hype`, each read from its tree once.

#![no_std]

extern crate alloc;

mod dependency;
mod entries;
mod error;
mod package;
mod package_list;
mod package_name;
mod package_option;
mod portable_name;
#[cfg(test)]
mod tests;
mod workspace;

pub use crate::dependency::{Dependency, PathBase};
pub use crate::error::{Form, ManifestError, ManifestFile};
pub use crate::package::{Manifest, Standing, UnsafeCode};
pub use crate::package_list::PackageList;
pub use crate::package_name::PackageName;
pub use crate::package_option::PackageOption;
pub use crate::workspace::{Member, Workspace};
