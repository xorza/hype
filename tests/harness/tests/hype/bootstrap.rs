//! The compiler in C, which these tests hold to the cases and start the one in Hype from.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::thread;

use harness::repository;

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::host::{HOST, executable_name};
use crate::run::{End, Run, ended};
use crate::suites::packages_pass_their_tests;

/// The one `HYPE_BOOTSTRAP` names, or the one built here of the source as it stands.
pub(crate) static BOOTSTRAP: LazyLock<PathBuf> = LazyLock::new(|| {
    env::var_os("HYPE_BOOTSTRAP")
        .map_or_else(built_here, PathBuf::from)
        .canonicalize()
        .unwrap()
});

/// Has CMake build the compiler with what the machine has. Where nothing changed, it does nothing.
fn built_here() -> PathBuf {
    // One process at a time writes the folder of the build.
    LazyLock::force(&SCRATCH);
    let folder = repository().join("compiler/c");
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let threads = threads.to_string();
    for args in [
        &["--preset", "native"][..],
        &["--build", "--preset", "native", "--parallel", &threads],
    ] {
        let run = ended(Command::new("cmake").args(args), &folder);
        assert_eq!(run.end, End::Status(0), "{}{}", run.stdout, run.stderr);
    }
    let build = repository().join("build/c/native");
    let name = executable_name("bootstrap-c", *HOST);
    // Visual Studio has a folder for each configuration.
    let paths = ["", "Debug"].map(|configuration| build.join(configuration).join(&name));
    let built = paths.into_iter().find(|path| path.exists());
    built.expect("CMake says that it is built")
}

pub(crate) fn bootstrap(folder: &Path, args: &[&str]) -> Run {
    ended(Command::new(&*BOOTSTRAP).args(args), folder)
}

/// What it builds is not optimized, so a few of these tests run for most of two minutes, on a core each. It stands here to be
/// among the first that `gate-self` starts, whose other tests have the rest of the machine meanwhile.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_packages_of_the_repository_pass_their_tests() {
    packages_pass_their_tests(Compiler::InC);
}
