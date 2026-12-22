//! The two files that say what is built: a package's `package.hype` and a workspace's
//! `workspace.hype`, each read from its tree once.

#![no_std]

extern crate alloc;

mod dependency;
mod entries;
mod error;
mod manifest;
mod package_name;
#[cfg(test)]
mod tests;
mod unsafe_list;
mod workspace;

pub use crate::dependency::{Dependency, PathBase};
pub use crate::error::{Form, ManifestError, ManifestFile};
pub use crate::manifest::{Manifest, Standing, UnsafeCode};
pub use crate::package_name::PackageName;
pub use crate::unsafe_list::UnsafeList;
pub use crate::workspace::{Member, Workspace};
