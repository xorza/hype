//! The compiler in Hype that these tests run, and what builds it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, OnceLock};
use std::{env, fs};

use harness::sha256::{self, digest};
use harness::side_by_side;

use crate::SCRATCH;
use crate::beside::repository_beside;
use crate::bootstrap::BOOTSTRAP;
use crate::host::{HOST, TARGETS, executable_name};
use crate::run::{Run, WELL, ended, printed, transcript, write_program};

type Digest = [u8; sha256::DIGEST_LEN];

/// Where the compiler in Hype lies in the repository, and in a copy of it.
pub(crate) const PACKAGE: &str = "compiler/hype/driver";

/// The folder that `HYPE_COMPILERS` names, where the compiler is built for each target as this process would build it:
/// `<target>/hype`, with its debug file. CI builds it once for all of its machines.
static GIVEN: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let folder = PathBuf::from(env::var_os("HYPE_COMPILERS")?);
    Some(folder.canonicalize().unwrap())
});

/// The compiler in Hype: the one of [`GIVEN`], the one that an earlier run kept, where that is of the same sources, or built once a
/// process: by itself, as the one a user runs is, so what these tests run is optimized. A kept one of other sources starts it where it
/// can, as what the bootstrap builds is not optimized and takes five times as long to build the next.
pub(crate) static COMPILER: LazyLock<PathBuf> = LazyLock::new(|| {
    let sources = &*SOURCES;
    let folder = sources.root.join("build").join(*HOST);
    fs::create_dir_all(&folder).unwrap();
    let name = executable_name("hype", *HOST);
    let path = folder.join(&name);
    let kept = Kept::of_host();
    let ready = if let Some(given) = &*GIVEN {
        given.join(*HOST).join(name)
    } else if kept.is_of(&sources.files) {
        kept.compiler
    } else if kept.compiler.exists()
        && let Ok(path) = built_twice(&kept.compiler, &folder)
    {
        return path;
    } else {
        BY_BOOTSTRAP.clone().unwrap()
    };
    write_program(|| fs::copy(ready, &path).map(drop));
    path
});

/// The same compiler, started by the bootstrap.
static BY_BOOTSTRAP: LazyLock<Result<PathBuf, String>> = LazyLock::new(|| {
    let folder = SCRATCH.folder("self/by_bootstrap", &[]);
    built_twice(&BOOTSTRAP, &folder)
});

/// The copy of the repository's workspace that this process builds its compilers from.
struct Sources {
    root: PathBuf,
    /// The hash of each file, by its path from `root`, before anything is built there.
    files: BTreeMap<PathBuf, Digest>,
}

static SOURCES: LazyLock<Sources> = LazyLock::new(|| {
    let root = repository_beside("self/repository");
    let files = files_below(&root).into_iter();
    let files = files.map(|(path, bytes)| (path, digest(&bytes))).collect();
    Sources { root, files }
});

/// The compiler that a run leaves for the next, once it is the one that the bootstrap leads to.
struct Kept {
    compiler: PathBuf,
    /// The [`sum`] of its sources and of itself: of a pair that is not whole it says nothing.
    sum: PathBuf,
}

impl Kept {
    fn of_host() -> Self {
        let compiler = SCRATCH.kept(&executable_name(&format!("hype-{}", *HOST), *HOST));
        Self {
            sum: compiler.with_extension("sum"),
            compiler,
        }
    }

    fn is_of(&self, sources: &BTreeMap<PathBuf, Digest>) -> bool {
        let Ok(compiler) = fs::read(&self.compiler) else {
            return false;
        };
        fs::read(&self.sum).is_ok_and(|kept| kept == sum(sources, &compiler))
    }

    fn keep(&self, sources: &BTreeMap<PathBuf, Digest>, compiler: &Path) {
        fs::create_dir_all(self.compiler.parent().unwrap()).unwrap();
        // Whole or not at all, wherever this process ends.
        let copy = self.compiler.with_extension("new");
        fs::copy(compiler, &copy).unwrap();
        fs::rename(copy, &self.compiler).unwrap();
        fs::write(&self.sum, sum(sources, &fs::read(compiler).unwrap())).unwrap();
    }
}

/// One hash of the files that a compiler is built from, with their paths, and of the compiler.
fn sum(sources: &BTreeMap<PathBuf, Digest>, compiler: &[u8]) -> Digest {
    let mut all = Vec::new();
    for (path, file) in sources {
        all.extend(digest(path.to_str().unwrap().as_bytes()));
        all.extend(file);
    }
    all.extend(digest(compiler));
    digest(&all)
}

/// The folder of [`BUILT`] that has `<target>/hype`, each with its debug file.
static COMPILERS: LazyLock<PathBuf> = LazyLock::new(|| SCRATCH.folder("self/compilers", &[]));

/// Where the compiler for each of [`TARGETS`] is, once it is built.
static BUILT: [OnceLock<PathBuf>; TARGETS.len()] = [const { OnceLock::new() }; TARGETS.len()];

/// The compiler for `target`, which [`COMPILER`] builds once a process.
pub(crate) fn built_for(target: &str) -> &'static Path {
    let nth = TARGETS.iter().position(|&(of, _)| of == target).unwrap();
    BUILT[nth].get_or_init(|| {
        let folder = COMPILERS.join(target);
        fs::create_dir_all(&folder).unwrap();
        // Under the name of the one that builds it, as an executable for Windows states that of its PDB.
        let path = folder.join(executable_name("hype", target));
        let output = path.to_str().unwrap();
        let args = [
            "build", "--verify", "--target", target, "--output", output, PACKAGE,
        ];
        assert_eq!(hype(&SOURCES.root, &args), printed(""), "{target}");
        path
    })
}

/// The compiler in Hype, built in `folder` by one that `compiler` builds, or what the first build with
/// something in the way gave.
fn built_twice(compiler: &Path, folder: &Path) -> Result<PathBuf, String> {
    let first = folder.join(executable_name("first", *HOST));
    let second = folder.join(executable_name("hype", *HOST));
    for (compiler, output) in [(compiler, &first), (&first, &second)] {
        let args = ["build", "--output", output.to_str().unwrap(), PACKAGE];
        let built = transcript(ended(Command::new(compiler).args(args), &SOURCES.root));
        if built != WELL {
            return Err(built);
        }
    }
    Ok(second)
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
    // The repository's workspace has some 250.
    const FOLDERS_MAX: usize = 4096;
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
    let kept = Kept::of_host();
    if !is_same {
        fs::remove_file(kept.compiler).unwrap();
        panic!(
            "the compiler that the last run kept is or builds another one than the bootstrap does. It is \
             removed, so the next run starts at the bootstrap"
        );
    }
    if !kept.is_of(&SOURCES.files) {
        kept.keep(&SOURCES.files, &COMPILER);
    }
}

/// So the one that runs here, built by itself or kept, builds itself again, and they are the same.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_compiler_builds_itself_for_every_target() {
    side_by_side(&TARGETS, |_, (target, _)| built_for(target));
    if let Some(given) = &*GIVEN {
        assert_eq!(other_files(&COMPILERS, given), [""; 0]);
    }
    let [second, third] = [&*COMPILER, built_for(*HOST)].map(|path| fs::read(path).unwrap());
    assert!(second == third, "the second and the third compiler differ");
}

#[test]
fn a_kept_compiler_is_of_its_sources_alone() {
    let sources = |files: [(&str, &str); 2]| {
        let files = files.map(|(path, text)| (PathBuf::from(path), digest(text.as_bytes())));
        BTreeMap::from(files)
    };
    let of = sources([("a.hype", "1"), ("b.hype", "2")]);
    let folder = SCRATCH.folder("kept_compiler", &[]);
    let kept = Kept {
        compiler: folder.join("hype"),
        sum: folder.join("hype.sum"),
    };
    assert!(!kept.is_of(&of));
    fs::write(&kept.compiler, "code").unwrap();
    assert!(!kept.is_of(&of));
    fs::write(&kept.sum, sum(&of, b"code")).unwrap();
    assert!(kept.is_of(&of));
    for other in [
        [("a.hype", "1"), ("b.hype", "3")],
        [("a.hype", "1"), ("c.hype", "2")],
        [("a.hype", "2"), ("b.hype", "1")],
    ] {
        assert!(!kept.is_of(&sources(other)), "{other:?}");
    }
    fs::write(&kept.compiler, "cope").unwrap();
    assert!(!kept.is_of(&of));
}

/// What stays in a folder of what the compiler writes a file by, whose name starts so.
pub(crate) fn scratch_left_in(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name.starts_with(".hype-")).collect()
}
