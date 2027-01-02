//! The compiler in C: the build of it that is under test, and the one that stands beside the compiler in Hype.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::thread;

use harness::repository;

use crate::SCRATCH;
use crate::compiler::{hold_to_the_bootstrap, is_whole_run};
use crate::host::{HOST, executable_name};
use crate::run::{End, ended};

/// One build of the compiler, which has the test tools beside it.
#[derive(Debug, Clone)]
pub(crate) struct Bootstrap {
    compiler: PathBuf,
}

/// The preset of the build that the tests of the C compiler are of. In CI on Linux that is TinyCC's, the link before this compiler in
/// the chain that it is there to shorten.
static TESTED: LazyLock<&str> = LazyLock::new(|| {
    if cfg!(target_os = "linux") && is_whole_run() {
        "tcc"
    } else {
        BESIDE
    }
});

/// The preset of the one that `hype` is started from and held to, by the compiler that the machine has. TinyCC's takes 2.5 times as long.
const BESIDE: &str = "native";

/// The one that `HYPE_BOOTSTRAP` names, for both.
static NAMED: LazyLock<Option<Bootstrap>> = LazyLock::new(|| {
    let compiler = PathBuf::from(env::var_os("HYPE_BOOTSTRAP")?);
    let compiler = compiler.canonicalize().unwrap();
    Some(Bootstrap { compiler })
});

pub(crate) static UNDER_TEST: LazyLock<Bootstrap> =
    LazyLock::new(|| NAMED.clone().unwrap_or_else(|| Bootstrap::built(*TESTED)));

pub(crate) static PEER: LazyLock<Bootstrap> = LazyLock::new(|| {
    if *TESTED == BESIDE {
        return UNDER_TEST.clone();
    }
    NAMED.clone().unwrap_or_else(|| Bootstrap::built(BESIDE))
});

impl Bootstrap {
    /// Has CMake build the source as it stands. Where nothing changed, it does nothing.
    fn built(preset: &str) -> Self {
        // One process at a time writes the folder of the build.
        LazyLock::force(&SCRATCH);
        let folder = repository().join("compiler/c");
        let threads = thread::available_parallelism().map_or(1, usize::from);
        let threads = threads.to_string();
        for args in [
            &["--preset", preset][..],
            &["--build", "--preset", preset, "--parallel", &threads],
        ] {
            let run = ended(Command::new("cmake").args(args), &folder);
            assert_eq!(run.end, End::Status(0), "{}{}", run.stdout, run.stderr);
        }
        let build = repository().join("build/c").join(preset);
        let name = executable_name("bootstrap-c", *HOST);
        // Visual Studio has a folder for each configuration.
        let paths = ["", "Debug"].map(|configuration| build.join(configuration).join(&name));
        let built = paths.into_iter().find(|path| path.exists());
        let compiler = built.expect("CMake says that it is built");
        Self { compiler }
    }

    pub(crate) fn compiler(&self) -> &Path {
        &self.compiler
    }

    pub(crate) fn tool(&self, name: &str) -> PathBuf {
        self.compiler.with_file_name(executable_name(name, *HOST))
    }
}

/// It starts among the first, as libtest takes tests by their names and so by their modules: most of what a compiler that is
/// not optimized does to build another one is one thread's, by which the whole chain ends the last of all.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn it_leads_to_the_compiler_that_the_tests_run() {
    hold_to_the_bootstrap();
}
