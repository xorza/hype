//! The compiler in Hype that these tests run, and what builds it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::{env, fs};

use crate::SCRATCH;
use crate::beside::repository_beside;
use crate::bootstrap::BOOTSTRAP;
use crate::host::{HOST, TARGETS, executable_name};
use crate::run::{Run, WELL, ended, transcript, write_program};

/// Where the compiler in Hype lies in the repository, and in a copy of it.
pub(crate) const PACKAGE: &str = "compiler/hype/driver";

/// The folder that `HYPE_COMPILERS` names, where the compiler is built for each target as this process would build it:
/// `<target>/hype`, with its debug file. CI builds it once for all of its machines.
static GIVEN: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let folder = PathBuf::from(env::var_os("HYPE_COMPILERS")?);
    Some(folder.canonicalize().unwrap())
});

/// The compiler in Hype: the one of [`GIVEN`], or built once a process: by itself, as the one a user runs is, so what these
/// tests run is optimized. The one the last run kept starts it where it can, as what the bootstrap builds
/// is not optimized and takes five times as long to build the next.
pub(crate) static COMPILER: LazyLock<PathBuf> = LazyLock::new(|| {
    let folder = REPOSITORY.join("build").join(*HOST);
    fs::create_dir_all(&folder).unwrap();
    let name = executable_name("hype", *HOST);
    let path = folder.join(&name);
    if let Some(given) = &*GIVEN {
        let given = given.join(*HOST).join(name);
        write_program(|| fs::copy(given, &path).map(drop));
        return path;
    }
    let kept = kept();
    if kept.exists()
        && let Ok(path) = built_twice(&kept, &folder)
    {
        return path;
    }
    let built = BY_BOOTSTRAP.as_ref().unwrap();
    write_program(|| fs::copy(built, &path).map(drop));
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

/// The files that differ between `built`, where this process built the compiler for each target, and the folder it is given.
pub(crate) fn other_than_given(built: &Path) -> Vec<String> {
    GIVEN
        .as_deref()
        .map_or_else(Vec::new, |given| other_files(built, given))
}

/// The files of any target that two folders of compilers do not have alike, by their paths.
fn other_files(built: &Path, given: &Path) -> Vec<String> {
    let mut other = Vec::new();
    for (target, _) in TARGETS {
        let [mut built, given] = [built, given].map(|folder| files_below(&folder.join(target)));
        // The executable, and its debug file.
        assert!(built.len() >= 2, "{target}: {:?}", built.keys());
        for (path, bytes) in given {
            if built.remove(&path) != Some(bytes) {
                other.push(format!("{target}/{}", path.display()));
            }
        }
        other.extend(
            built
                .keys()
                .map(|path| format!("{target}/{}", path.display())),
        );
    }
    other
}

/// The bytes of each file, by its path from `folder`.
fn files_below(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    // `hype.dSYM/Contents/Resources/DWARF` is the deepest that the compiler makes.
    const FOLDERS_MAX: usize = 16;
    let mut files = BTreeMap::new();
    let mut folders = vec![folder.to_path_buf()];
    let mut nth = 0;
    while let Some(from) = folders.get(nth).cloned() {
        nth += 1;
        assert!(nth <= FOLDERS_MAX, "{}", folder.display());
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                folders.push(entry.path());
            } else {
                let path = entry.path().strip_prefix(folder).unwrap().to_path_buf();
                files.insert(path, fs::read(entry.path()).unwrap());
            }
        }
    }
    files
}

#[test]
fn each_file_that_two_folders_of_compilers_do_not_have_alike_is_named() {
    let files = TARGETS.map(|(target, _)| {
        [
            (format!("{target}/hype"), b"code"),
            (format!("{target}/deep/hype.debug"), b"info"),
        ]
    });
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .flatten()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .collect();
    let built = SCRATCH.folder("compilers_built", &files);
    let given = SCRATCH.folder("compilers_given", &files);
    assert_eq!(other_files(&built, &given), [""; 0]);

    fs::write(given.join("aarch64-linux/hype"), b"cope").unwrap();
    fs::remove_file(given.join("aarch64-macos/deep/hype.debug")).unwrap();
    fs::write(given.join("x86_64-windows/more"), b"").unwrap();
    let debug = Path::new("deep").join("hype.debug");
    let expected = [
        String::from("aarch64-linux/hype"),
        format!("aarch64-macos/{}", debug.display()),
        String::from("x86_64-windows/more"),
    ];
    assert_eq!(other_files(&built, &given), expected);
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
    let is_same = fs::read(&*COMPILER).unwrap() == by_bootstrap;
    if GIVEN.is_some() {
        assert!(
            is_same,
            "the bootstrap of this machine leads to another compiler than the one of `HYPE_COMPILERS`"
        );
        return;
    }
    let kept = kept();
    if !is_same {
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
