//! What both compilers are asked alike: a case as a package, a check of one or of many as a workspace, a build,
//! and the first difference between two runs.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use harness::{
    Corpus, Fixture, Question, Settled, left_out, repository, side_by_side, tell, test_name,
};

use crate::SCRATCH;
use crate::asked::{Compiler, NOWHERE};
use crate::host::TARGETS;
use crate::program::Program;
use crate::run::{End, Run, fed, gave, whole_transcript};
use crate::settled::{OF_PEER, SETTLED};
use crate::slots;

/// Where a check has the files that it is run on.
#[derive(Debug)]
pub(crate) enum Files {
    /// In a folder.
    On(PathBuf),
    /// On the standard input, as `--stdin` takes them.
    Given(Given),
}

/// The files of a package or a workspace, as one text.
#[derive(Debug)]
pub(crate) struct Given {
    pub(crate) name: String,
    pub(crate) text: String,
}

impl Files {
    fn as_given(&self) -> Option<&str> {
        match self {
            Self::On(_) => None,
            Self::Given(given) => Some(&given.text),
        }
    }

    /// Where one who looks at a difference finds them.
    fn place(&self, package: &str) -> PathBuf {
        match self {
            Self::On(folder) => folder.join(package),
            Self::Given(given) => given.place(),
        }
    }
}

impl Given {
    /// The case `name` as one package of a workspace, in a folder of its name. `nth` tells it from the others, as no two packages
    /// have one name, and that of a case may be as long as one can be. `None` where it is more than one package, its manifest
    /// says more than its name, that it uses `std` and that it has `unsafe` code, or it declares an item of the language: a
    /// program has one of each, and a wrong one keeps the bodies of every package from being checked.
    pub(crate) fn member(name: &str, nth: usize, case: &Fixture<'_>) -> Option<Self> {
        const MANIFEST: &str = "package.hon";

        let own_name = format!("\"corpus.{}\"", case.case());
        let mut manifest = None;
        for (file, &(path, text)) in case.files().iter().enumerate() {
            // One with no end of its last line has no other file behind it.
            if !text.is_empty() && !text.ends_with('\n') {
                return None;
            }
            if path == MANIFEST {
                // On one line or on several, and a change that parts a word is none of them.
                let said: Vec<&str> = text.split_whitespace().collect();
                let said = said.join(" ").replace("( ", "(").replace(", )", ")");
                let said = said.strip_prefix(&*format!("Package(name: {own_name}"))?;
                let said = said.replacen(", dependencies: (std: Compiler)", "", 1);
                let said = said.replacen(", has_unsafe: true", "", 1);
                if ![")", " )"].contains(&&*said) {
                    return None;
                }
                manifest = Some((file, text));
            } else {
                let is_read = path.starts_with("src/") || path.starts_with("assets/");
                if !is_read || text.contains("@lang(") {
                    return None;
                }
            }
        }
        let (manifest, text) = manifest?;
        let renamed = text.replacen(&*own_name, &format!("\"corpus.copy_{nth}\""), 1);
        let case = case.with_text(manifest, &renamed);
        Some(Self {
            name: String::from(name),
            text: Program::given(&format!("{name}/"), &case),
        })
    }

    /// The workspace of `members`.
    fn workspace(members: &[&Self]) -> String {
        let names = members.iter().map(|member| &*member.name);
        let names: Vec<String> = names.map(|name| format!("{name}: \"{name}\"")).collect();
        let names = names.join(", ");
        let mark = Fixture::MARK;
        let mut text = format!("{mark}workspace.hon\nWorkspace(members: ({names}))\n");
        text.extend(members.iter().map(|member| &*member.text));
        text
    }

    /// Takes out of `members` those in which a check of them all tells of an error, and gives whether there are any.
    fn retain_accepted(members: &mut Vec<&Self>, run: &Run) -> bool {
        let places = run
            .stderr
            .lines()
            .filter_map(|line| line.split_once(": error: "));
        let folders = places.filter_map(|(place, _)| place.split_once('/'));
        let refused: HashSet<&str> = folders.map(|(folder, _)| folder).collect();
        let count = members.len();
        members.retain(|member| !refused.contains(&*member.name));
        members.len() < count
    }

    /// Those of `members` that the bootstrap says nothing against as it checks them as one workspace. What is wrong with one may
    /// keep it from what is wrong with another, so the rest are asked of again until none is refused. One that is given back may
    /// still be wrong, as where the check ends by a signal, and one that is left out is told to be.
    pub(crate) fn accepted<'g>(mut members: Vec<&'g Self>, target: &str) -> Vec<&'g Self> {
        while !members.is_empty() {
            let text = Self::workspace(&members);
            let mut command = Compiler::Peer.command();
            command.args(["check", "--target", target, "--stdin", "."]);
            let run = fed(&mut command, &NOWHERE, text.as_bytes());
            if !Self::retain_accepted(&mut members, &run) {
                break;
            }
        }
        members
    }

    /// Writes the text for one who looks at what is wrong with it, and gives where.
    pub(crate) fn place(&self) -> PathBuf {
        let files = [("given", self.text.as_bytes())];
        let folder = SCRATCH.folder(&format!("differs/{}", self.name), &files);
        folder.join("given")
    }
}

/// A run of `check` shared by the compilers.
#[derive(Debug)]
pub(crate) struct Check {
    pub(crate) files: Files,
    pub(crate) package: String,
    pub(crate) dump: &'static str,
    pub(crate) target: &'static str,
    pub(crate) expects: Expects,
}

/// What is known of a check before it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expects {
    /// Nothing is wrong. An error leaves the dump out, and two runs without one are the same.
    Dump,
    /// Each file is read, and what is wrong is told of the code: a file that is not there leaves both
    /// compilers with nothing to differ in.
    Read,
    /// A path of it may lead nowhere, and a manifest may be none.
    Anything,
}

/// What a check gives by the compiler in Hype, and by the bootstrap.
#[derive(Debug)]
struct Runs {
    given: Run,
    expected: Run,
    /// Whether the bootstrap was not asked, as it gave the same before.
    is_settled: bool,
}

/// What comparisons of the two compilers find.
#[derive(Debug, Default)]
pub(crate) struct Difference {
    /// Nothing where they agree.
    wrong: String,
    settled_count: usize,
    count: usize,
}

impl Difference {
    fn of(wrong: String, runs_settled: &[bool]) -> Self {
        Self {
            wrong,
            settled_count: runs_settled.iter().filter(|it| **it).count(),
            count: runs_settled.len(),
        }
    }

    fn and(mut self, other: &Self) -> Self {
        self.wrong += &other.wrong;
        self.settled_count += other.settled_count;
        self.count += other.count;
        self
    }

    /// Ends the test where one of `all` is wrong, and tells how often the bootstrap was not asked.
    pub(crate) fn hold(all: &[Self]) {
        let all = all.iter().fold(Self::default(), Self::and);
        let what = format!("{}, what the bootstrap gives", test_name());
        if let Some(told) = left_out(&what, all.settled_count, all.count) {
            tell(&told);
        }
        assert!(all.wrong.is_empty(), "{}", all.wrong);
    }
}

/// Whether the bootstrap gives for `args` and the packages of `text` what `hype` `gave`. `None` where these name a file of the
/// repository, as it may be another by now.
fn question(args: &[&str], text: &str, gave: &Run) -> Option<Question> {
    if text.contains(repository().to_str().unwrap()) {
        return None;
    }
    let args = args.join("\n");
    let end = format!("{:?}", gave.end);
    let parts = [&*args, text, &end, &gave.stdout, &gave.stderr].map(str::as_bytes);
    Some(Settled::question(&[&[&OF_PEER[..]], &parts[..]].concat()))
}

impl Check {
    /// The first difference from the bootstrap.
    pub(crate) fn difference(&self) -> Difference {
        let runs = self.runs();
        let is_settled = [runs.is_settled];
        let is_expected = match self.expects {
            Expects::Dump => runs.expected.end == End::Status(0),
            Expects::Read => !runs.expected.is_unread(),
            Expects::Anything => true,
        };
        if !is_expected {
            let place = self.files.place(&self.package);
            let wrong = format!("{}: {}", place.display(), runs.expected.stderr);
            return Difference::of(wrong, &is_settled);
        }
        Difference::of(self.difference_of(runs), &is_settled)
    }

    fn runs(&self) -> Runs {
        let Self {
            files,
            package,
            dump,
            target,
            expects: _,
        } = self;
        let mut args = vec!["check", "--dump", dump, "--target", target, package];
        let (folder, input) = match files {
            Files::On(folder) => (folder, &[][..]),
            Files::Given(given) => {
                args.push("--stdin");
                (&*NOWHERE, given.text.as_bytes())
            }
        };
        // The workspace of the repository.
        let is_large = matches!(files, Files::On(_)) && package == ".";
        let _large = is_large.then(slots::take_large);
        let run = |asked: Compiler| fed(asked.command().args(&args), folder, input);
        let given = run(Compiler::InHype);
        let question = files
            .as_given()
            .and_then(|text| question(&args, text, &given));
        if question.is_some_and(|question| SETTLED.has(&question)) {
            return Runs {
                expected: given.clone(),
                given,
                is_settled: true,
            };
        }
        let expected = run(Compiler::Peer);
        if let Some(question) = question
            && given == expected
        {
            SETTLED.add(&question);
        }
        Runs {
            given,
            expected,
            is_settled: false,
        }
    }

    fn difference_of(&self, runs: Runs) -> String {
        if runs.given == runs.expected {
            return String::new();
        }
        let first = first_difference(runs.given, runs.expected);
        let place = self.files.place(&self.package);
        format!(
            "{} for {}, {}:\n{first}",
            place.display(),
            self.target,
            self.dump
        )
    }
}

/// Changed cases, each a package given in the folder of its name, which the compilers check as one
/// workspace: `core` is read once for all of them, which is most of what one alone costs.
#[derive(Debug)]
pub(crate) struct Batch {
    pub(crate) name: String,
    pub(crate) members: Vec<Given>,
    pub(crate) dump: &'static str,
}

impl Batch {
    pub(crate) const MEMBERS_MAX: usize = 64;

    /// What differs from the bootstrap. An error in one member leaves out the dump of
    /// all, so those with none are checked again without the others. One that has an error then had it hidden,
    /// as what is told once a program is, and each is checked alone.
    pub(crate) fn difference(&self) -> Difference {
        const NO_UNSAFE: &str = "this package has no `unsafe` code";

        let members: Vec<&Given> = self.members.iter().collect();
        let (all, runs) = self.together(&members);
        let first = runs.is_settled;
        // The manifests are the test's own, and all that is wrong with one is what a change took out of the code.
        for line in runs.expected.stderr.lines() {
            let is_manifest = line.contains("/package.hon:") || line.contains("workspace.hon:");
            assert!(!is_manifest || line.contains(NO_UNSAFE), "{line}");
        }
        let mut right = members.clone();
        Given::retain_accepted(&mut right, &runs.expected);
        if runs.given != runs.expected {
            return self.apart(&members, all.difference_of(runs), &[first]);
        }
        if right.is_empty() {
            return Difference::of(String::new(), &[first]);
        }
        let (again, runs) = self.together(&right);
        let both = [first, runs.is_settled];
        if runs.given == runs.expected && !runs.expected.stderr.contains("error: ") {
            return Difference::of(String::new(), &both);
        }
        self.apart(&right, again.difference_of(runs), &both)
    }

    fn together(&self, members: &[&Given]) -> (Check, Runs) {
        let check = self.check(".", &self.name, Given::workspace(members));
        let runs = check.runs();
        (check, runs)
    }

    /// What is different in each of `members` alone, or where nothing is, `together`.
    fn apart(&self, members: &[&Given], together: String, settled: &[bool]) -> Difference {
        let alone = members.iter().map(|Given { name, text }| {
            let place = format!("{}/{name}", self.name);
            self.check(name, &place, text.clone()).difference()
        });
        let mut all = Difference::of(String::new(), settled);
        for one in alone {
            all = all.and(&one);
        }
        if all.wrong.is_empty() {
            all.wrong = together;
        }
        all
    }

    fn check(&self, package: &str, name: &str, text: String) -> Check {
        let name = String::from(name);
        Check {
            files: Files::Given(Given { name, text }),
            package: String::from(package),
            dump: self.dump,
            target: TARGETS[0].0,
            expects: Expects::Anything,
        }
    }
}

/// The first line that two runs do not share, with the few before it: a dump is long.
pub(crate) fn first_difference(run: Run, expected: Run) -> String {
    const LINES_BEFORE: usize = 3;
    let (run, expected) = (whole_transcript(run), whole_transcript(expected));
    let given: Vec<&str> = run.lines().collect();
    let wanted: Vec<&str> = expected.lines().collect();
    let same = given.iter().zip(&wanted).take_while(|(a, b)| a == b);
    let at = same.count();
    let before = given[at.saturating_sub(LINES_BEFORE)..at].join("\n");
    let line = |lines: &[&str]| String::from(lines.get(at).copied().unwrap_or("the end"));
    format!(
        "{before}\nline {}, given:\n{}\nexpected:\n{}\n",
        at + 1,
        line(&given),
        line(&wanted)
    )
}

pub(crate) fn hold(checks: &[Check]) {
    assert!(!checks.is_empty());
    Difference::hold(&side_by_side(checks, |_, check| check.difference()));
}

/// A case of a suite, written as a package.
#[derive(Debug)]
pub(crate) struct Case {
    pub(crate) folder: PathBuf,
    /// Whether its manifest says no more than its name, which is none of the library's, that it has `unsafe` code and that it
    /// uses `std`, and it is no workspace.
    pub(crate) is_plain: bool,
}

impl Case {
    pub(crate) fn name(&self) -> String {
        String::from(self.folder.file_name().unwrap().to_str().unwrap())
    }
}

/// The cases of a corpus, each a package in a folder of its name, in the folder of the corpus in
/// `group`.
pub(crate) fn cases(group: &str, corpus: &Corpus) -> Vec<Case> {
    let suite = corpus.folder.file_name().unwrap().to_str().unwrap();
    let group = format!("{group}/{suite}");
    let cases = corpus.cases();
    let written = cases.iter().map(|path| {
        let text = fs::read_to_string(path).unwrap();
        let file = path.file_name().unwrap().to_str().unwrap();
        let folder = Program::of_case(&group, file, &text).folder();
        let manifest = fs::read_to_string(folder.join("package.hon")).unwrap();
        let manifest = manifest.replace("dependencies: (std: Compiler)", "");
        Case {
            is_plain: ![
                "allow_",
                "dependencies",
                "set_options",
                "Path(",
                "Git(",
                "\"hype.",
            ]
            .iter()
            .any(|field| manifest.contains(field))
                && !folder.join("workspace.hon").exists(),
            folder,
        }
    });
    written.collect()
}

#[test]
fn of_a_workspace_those_with_no_error_are_accepted() {
    let member = |nth: usize, name: &str, main: &str| {
        let text = format!(
            "//- package.hon\nPackage(name: \"corpus.{name}\")\n//- src/main.hype\n{main}\n"
        );
        Given::member(name, nth, &Fixture::parse(name, &text))
    };
    let members = [
        ("right", "fn main() {}"),
        ("wrong", "fn main() { let n: i32 = true }"),
        // A warning is no error.
        ("warned", "use core.mem.size_of\nfn main() {}"),
        ("unknown", "fn main() { nothing() }"),
    ];
    let members = members.iter().enumerate();
    let members: Vec<Given> = members
        .map(|(nth, (name, main))| member(nth, name, main).unwrap())
        .collect();
    let accepted = Given::accepted(members.iter().collect(), TARGETS[0].0);
    let names: Vec<&str> = accepted.iter().map(|it| &*it.name).collect();
    assert_eq!(names, ["right", "warned"]);
    assert!(Given::accepted(Vec::new(), TARGETS[0].0).is_empty());
}

#[test]
fn a_case_of_one_package_alone_is_a_member() {
    let member = |text: &str| Given::member("in", 3, &Fixture::parse("it", text));
    let manifest = "//- package.hon\nPackage(name: \"corpus.it\")\n";
    let main = "//- src/main.hype\nfn main() {}\n";
    assert_eq!(
        member(&format!("{manifest}{main}")).unwrap().text,
        "//- in/package.hon\nPackage(name: \"corpus.copy_3\")\n//- in/src/main.hype\nfn main() {}\n"
    );
    let has_unsafe = manifest.replace("\")", "\", has_unsafe: true)");
    let has_unsafe = member(&format!("{has_unsafe}{main}")).unwrap().text;
    assert!(has_unsafe.contains("Package(name: \"corpus.copy_3\", has_unsafe: true)\n"));

    let laid_out = "//- package.hon\nPackage(\n    name: \"corpus.it\",\n    dependencies: (std: Compiler),\n)\n";
    let has_std = member(&format!("{laid_out}{main}")).unwrap().text;
    assert!(has_std.contains(
        "Package(\n    name: \"corpus.copy_3\",\n    dependencies: (std: Compiler),\n)\n"
    ));

    let other = manifest.replace("corpus.it", "corpus.other");
    let depends = manifest.replace("\")", "\", dependencies: (lib: Path(\"lib\")))");
    for none in [
        main.to_owned(),
        format!("{other}{main}"),
        format!("{}{main}", laid_out.replace("Compiler", "Com\npiler")),
        format!("{depends}{main}"),
        format!("{manifest}{main}//- lib/src/lib.hype\nfn f() {{}}\n"),
        format!("{manifest}{main}@lang(gpu_index)\ntrait Place {{ }}\n"),
        format!("{manifest}{main}").trim_end().to_owned(),
    ] {
        assert!(member(&none).is_none(), "{none}");
    }
}

#[test]
fn all_of_a_check_is_part_of_what_is_asked() {
    let text = "//- src/main.hype\nfn main() { }\n";
    let questions = [
        question(&["check"], text, &gave(0, "a", "")),
        question(&["check", "-v"], text, &gave(0, "a", "")),
        question(&["check"], "//- src/main.hype\n", &gave(0, "a", "")),
        question(&["check"], text, &gave(1, "a", "")),
        question(&["check"], text, &gave(0, "b", "")),
        question(&["check"], text, &gave(0, "", "a")),
    ];
    for (nth, question) in questions.iter().enumerate() {
        assert!(question.is_some());
        assert_eq!(questions.iter().position(|it| it == question), Some(nth));
    }
    let of_repository = format!("{text}// {}\n", repository().display());
    assert_eq!(
        question(&["check"], &of_repository, &gave(0, "a", "")),
        None
    );
}
