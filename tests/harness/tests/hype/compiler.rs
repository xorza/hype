//! The compiler in Hype that these tests run, and what builds it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use crate::SCRATCH;
use crate::beside::repository_beside;
use crate::bootstrap::BOOTSTRAP;
use crate::host::{HOST, executable_name};
use crate::run::{Run, WELL, ended, transcript};

/// Where the compiler in Hype lies in the repository, and in a copy of it.
pub(crate) const PACKAGE: &str = "compiler/hype/driver";

/// The one in C and the one in Hype.
pub(crate) fn checkers() -> [&'static Path; 2] {
    [&BOOTSTRAP, &COMPILER]
}

/// The compiler in Hype, built once a process: by itself, as the one a user runs is, so what these
/// tests run is optimized. The one the last run kept starts it where it can, as what the bootstrap builds
/// is not optimized and takes five times as long to build the next.
pub(crate) static COMPILER: LazyLock<PathBuf> = LazyLock::new(|| {
    let folder = REPOSITORY.join("build").join(*HOST);
    fs::create_dir_all(&folder).unwrap();
    let kept = kept();
    if kept.exists()
        && let Ok(path) = built_twice(&kept, &folder)
    {
        return path;
    }
    let path = folder.join(executable_name("hype", *HOST));
    fs::copy(BY_BOOTSTRAP.as_ref().unwrap(), &path).unwrap();
    path
});

/// The same compiler, started by the bootstrap.
static BY_BOOTSTRAP: LazyLock<Result<PathBuf, String>> = LazyLock::new(|| {
    let folder = SCRATCH.folder("self/by_bootstrap", &[]);
    built_twice(&BOOTSTRAP, &folder)
});

static REPOSITORY: LazyLock<PathBuf> = LazyLock::new(|| repository_beside("self/repository"));

/// Where a run leaves its compiler for the next.
fn kept() -> PathBuf {
    SCRATCH.kept(&executable_name(&format!("hype-{}", *HOST), *HOST))
}

/// The compiler in Hype, built in `folder` by one that `compiler` builds, or what the first build with
/// something in the way gave.
fn built_twice(compiler: &Path, folder: &Path) -> Result<PathBuf, String> {
    let first = folder.join(executable_name("first", *HOST));
    let second = folder.join(executable_name("hype", *HOST));
    for (compiler, output) in [(compiler, &first), (&first, &second)] {
        let args = ["build", "--output", output.to_str().unwrap(), PACKAGE];
        let built = transcript(ended(Command::new(compiler).args(args), &REPOSITORY));
        if built != WELL {
            return Err(built);
        }
    }
    Ok(second)
}

/// What the compiler in Hype gives for `args`, run from `folder`.
pub(crate) fn hype(folder: &Path, args: &[&str]) -> Run {
    ended(Command::new(&*COMPILER).args(args), folder)
}

/// What the tests run is what the bootstrap leads to, whichever built it. The name of this module
/// has it start among the first, so its long builds run while the others wait for theirs.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_kept_compiler_builds_the_one_the_bootstrap_builds() {
    let by_bootstrap = fs::read(BY_BOOTSTRAP.as_ref().unwrap()).unwrap();
    let kept = kept();
    if fs::read(&*COMPILER).unwrap() != by_bootstrap {
        fs::remove_file(kept).unwrap();
        panic!(
            "the compiler that the last run kept builds another one than the bootstrap does. It is \
             removed, so the next run starts at the bootstrap"
        );
    }
    // Whole or not at all, wherever this process ends.
    let copy = kept.with_extension("new");
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::copy(&*COMPILER, &copy).unwrap();
    fs::rename(copy, kept).unwrap();
}

/// What stays in a folder of what the compiler writes a file by, whose name starts so.
pub(crate) fn scratch_left_in(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name.starts_with(".hype-")).collect()
}
