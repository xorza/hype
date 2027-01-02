//! A cache that a test has for itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use crate::SCRATCH;
use crate::compiler::{COMPILER, started};
use crate::run::{End, Run, ended, printed};

/// A folder in which a compiler keeps what it makes.
pub(crate) struct Cache(pub(crate) PathBuf);

/// What the compiler keeps of its library once it built one program for this machine: two trees, and that `std` is right.
static LIBRARY: LazyLock<Cache> = LazyLock::new(|| {
    let root = SCRATCH.folder(
        "self/library",
        &[
            ("package.hon", MANIFEST),
            // Of a program with an error nothing is kept, and of what it depends on all.
            ("src/main.hype", b"fn main() { none }\n"),
        ],
    );
    let library = Cache::empty("self/library_kept");
    // `COMPILER` waits for this.
    let mut build = Command::new(started());
    let run = ended(build.arg("build").env("HYPE_CACHE", &library.0), &root);
    assert_eq!(run.end, End::Status(1), "{run:?}");
    assert_eq!(
        library.trees().len(),
        2,
        "those of `core` and those of `std`"
    );
    assert_eq!(library.packages().len(), 1, "that of `std`");
    library
});

/// Of a program that uses `std`.
const MANIFEST: &[u8] = b"Package(name: \"t.a\", dependencies: (std: Compiler))\n";

/// Links what is kept of the library into the cache at `folder`, as far as it is not there, so a test neither writes its 11 MB nor
/// checks all of `std`. One that changes a file of it in place changes it for all.
pub(crate) fn give_library(folder: &Path) {
    for (kind, files) in [("trees", LIBRARY.trees()), ("packages", LIBRARY.packages())] {
        let to = folder.join("made").join(kind);
        fs::create_dir_all(&to).unwrap();
        for file in files {
            let to = to.join(file.file_name().unwrap());
            // By its name it is the same file.
            if !to.exists() {
                fs::hard_link(file, to).unwrap();
            }
        }
    }
}

impl Cache {
    /// One that has the library, as every cache has after a build, and nothing else.
    pub(crate) fn of_library(name: &str) -> Self {
        let cache = Self::empty(name);
        give_library(&cache.0);
        cache
    }

    /// One that holds nothing yet.
    pub(crate) fn empty(name: &str) -> Self {
        Self(SCRATCH.folder(name, &[]))
    }

    /// One in which nothing is kept.
    pub(crate) fn of_nothing(name: &str) -> Self {
        let cache = Self::empty(name);
        assert_eq!(cache.run(&cache.0, &["cache", "--limit", "0"]), printed(""));
        cache
    }

    pub(crate) fn run(&self, folder: &Path, args: &[&str]) -> Run {
        let mut command = Command::new(&*COMPILER);
        ended(command.args(args).env("HYPE_CACHE", &self.0), folder)
    }

    /// The records of packages.
    pub(crate) fn packages(&self) -> Vec<PathBuf> {
        self.entries("packages")
    }

    /// The trees of `core` and those of `std`, as far as they are kept.
    pub(crate) fn trees(&self) -> Vec<PathBuf> {
        self.entries("trees")
    }

    fn entries(&self, kind: &str) -> Vec<PathBuf> {
        let entries = fs::read_dir(self.0.join("made").join(kind)).unwrap();
        entries.map(|entry| entry.unwrap().path()).collect()
    }
}

/// By another key than a build asks for, what is given would be of no use, and nobody would be told.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_build_takes_the_library_that_a_cache_is_given() {
    let root = SCRATCH.folder(
        "self/library_taken",
        &[
            ("package.hon", MANIFEST),
            ("src/main.hype", b"fn main() { }\n"),
        ],
    );
    let kept = |cache: &Cache| {
        assert_eq!(cache.run(&root, &["build"]), printed(""));
        [cache.trees().len(), cache.packages().len()]
    };
    // Those of `std` and of the program.
    let given = Cache::of_library("self/library_given");
    assert_eq!(kept(&given), [2, 2]);
    give_library(&given.0);
    assert_eq!(kept(&given), [2, 2]);
    assert_eq!(kept(&Cache::empty("self/library_made")), [2, 2]);
}
