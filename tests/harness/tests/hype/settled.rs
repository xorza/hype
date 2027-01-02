//! What a run does not ask the compilers again, as an earlier one did and it was right.

use std::panic::Location;
use std::path::Path;
use std::sync::LazyLock;
use std::{env, fs};

use harness::{Mode, Question, Settled, SettledCases, repository, sha256};

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::earlier::takes_earlier;

pub(crate) static SETTLED: LazyLock<Settled> = LazyLock::new(|| {
    if Mode::from_env() == Mode::Bless {
        return Settled::nothing();
    }
    let path = SCRATCH.kept("settled");
    if !takes_earlier() && path.exists() {
        fs::remove_file(&path).unwrap();
    }
    Settled::open(&path)
});

static NOTHING: LazyLock<Settled> = LazyLock::new(Settled::nothing);

/// The one that `hype` is held to, which has the library in it.
pub(crate) static OF_PEER: LazyLock<Question> = LazyLock::new(|| hash_of(Compiler::Peer.path()));

/// These tests, which say what is asked of a case and what is right.
static OF_TESTS: LazyLock<Question> = LazyLock::new(|| hash_of(&env::current_exe().unwrap()));

static OF_IN_C: LazyLock<Question> = LazyLock::new(|| of_compiler(Compiler::InC));
static OF_PEER_AND_TOOLS: LazyLock<Question> = LazyLock::new(|| of_compiler(Compiler::Peer));
static OF_IN_HYPE: LazyLock<Question> = LazyLock::new(|| of_compiler(Compiler::InHype));

/// A compiler, and of one in C the tools that the tests have of it.
fn of_compiler(compiler: Compiler) -> Question {
    let tools: &[&str] = match compiler {
        Compiler::InC | Compiler::Peer => &["interpret", "texts"],
        Compiler::InHype => &[],
    };
    let tools = tools
        .iter()
        .map(|name| hash_of(Path::new(compiler.tool(name).get_program())));
    let mut all = vec![hash_of(compiler.path())];
    all.extend(tools);
    let all: Vec<&[u8]> = all.iter().map(|it| &it[..]).collect();
    Settled::question(&all)
}

/// What every answer hangs on that these tests have of the compilers `asked`. Where one is asked and not named, CI alone tells that
/// what was right is no longer.
pub(crate) fn of_tests_and(asked: &[Compiler]) -> Question {
    let mut all: Vec<&[u8]> = vec![&*OF_TESTS];
    all.extend(asked.iter().map(|compiler| match compiler {
        Compiler::InC => &OF_IN_C[..],
        Compiler::Peer => &OF_PEER_AND_TOOLS[..],
        Compiler::InHype => &OF_IN_HYPE[..],
    }));
    Settled::question(&all)
}

/// What `test` asks the one that `hype` is held to about the program `text`.
pub(crate) fn asked_of_peer(test: &str, text: &str) -> Question {
    assert!(
        !text.contains(repository().to_str().unwrap()),
        "what it names there may be another by now:\n{text}"
    );
    let of_all = of_tests_and(&[Compiler::Peer]);
    Settled::question(&[&of_all, test.as_bytes(), text.as_bytes()])
}

/// The cases that a check asks the compilers `asked` about. Another place that calls this asks something else, also of the
/// same suite.
#[track_caller]
pub(crate) fn cases_of(asked: &[Compiler]) -> SettledCases<'static> {
    let place = Location::caller().to_string();
    SettledCases {
        settled: &SETTLED,
        asked: Settled::question(&[&of_tests_and(asked), place.as_bytes()]),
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

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_answer_hangs_on_each_compiler_that_is_asked() {
    // Not the two in C, which on a machine are one build.
    let asked: [&[Compiler]; 4] = [&[], &[Compiler::Peer], &[Compiler::InHype], &Compiler::BOTH];
    let of_all = asked.map(of_tests_and);
    for (nth, of) in of_all.iter().enumerate() {
        assert_eq!(of_all.iter().position(|it| it == of), Some(nth));
    }
}
