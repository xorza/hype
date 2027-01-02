//! What a run on a machine does not ask the compilers in C again, as an earlier one did and it was right. CI asks all of it.

use std::panic::Location;
use std::path::Path;
use std::sync::LazyLock;
use std::{env, fs};

use harness::{Mode, Question, Settled, SettledCases, repository, sha256};

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::compiler::is_whole_run;

pub(crate) static SETTLED: LazyLock<Settled> = LazyLock::new(|| {
    if is_whole_run() || Mode::from_env() == Mode::Bless {
        Settled::nothing()
    } else {
        Settled::open(&SCRATCH.kept("settled"))
    }
});

static NOTHING: LazyLock<Settled> = LazyLock::new(Settled::nothing);

/// The one that `hype` is held to, which has the library in it.
pub(crate) static OF_PEER: LazyLock<Question> = LazyLock::new(|| hash_of(Compiler::Peer.path()));

/// These tests, which say what is asked of a case and what is right.
static OF_TESTS: LazyLock<Question> = LazyLock::new(|| hash_of(&env::current_exe().unwrap()));

static OF_TESTED: LazyLock<Question> = LazyLock::new(|| of_tools(Compiler::InC));
static OF_PEER_AND_TOOLS: LazyLock<Question> = LazyLock::new(|| of_tools(Compiler::Peer));

/// A compiler in C, its tools and these tests, all of which an answer about a whole program hangs on.
fn of_tools(compiler: Compiler) -> Question {
    let [interpret, texts] =
        ["interpret", "texts"].map(|name| hash_of(Path::new(compiler.tool(name).get_program())));
    let compiler = hash_of(compiler.path());
    Settled::question(&[&*OF_TESTS, &compiler, &interpret, &texts])
}

/// What `test` asks the one that `hype` is held to about the program `text`.
pub(crate) fn asked_of_peer(test: &str, text: &str) -> Question {
    assert!(
        !text.contains(repository().to_str().unwrap()),
        "what it names there may be another by now:\n{text}"
    );
    Settled::question(&[&*OF_PEER_AND_TOOLS, test.as_bytes(), text.as_bytes()])
}

/// The cases that a test asks `compiler` about. The one in Hype, which the tests are there for, is asked about each.
/// Another place that calls this asks something else, also of the same suite.
#[track_caller]
pub(crate) fn cases_of(compiler: Compiler) -> SettledCases<'static> {
    let of_compiler = match compiler {
        Compiler::InC => &*OF_TESTED,
        Compiler::Peer => &*OF_PEER_AND_TOOLS,
        Compiler::InHype => return all_cases(),
    };
    let place = Location::caller().to_string();
    SettledCases {
        settled: &SETTLED,
        asked: Settled::question(&[of_compiler, place.as_bytes()]),
    }
}

/// None is settled.
pub(crate) fn all_cases() -> SettledCases<'static> {
    SettledCases {
        settled: &NOTHING,
        asked: Question::default(),
    }
}

fn hash_of(program: &Path) -> Question {
    sha256::digest(&fs::read(program).unwrap())
}
