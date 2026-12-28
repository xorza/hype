//! A package of a test that is a program, and each way there is to run it.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use harness::{Fixture, is_hon_path, with_root};

use crate::SCRATCH;
use crate::asked::Compiler;
use crate::host::{HOST, TARGETS, executable_name};
use crate::run::{Run, ended, printed};

/// A package in a folder of its name. A run from the one above names an error's file
/// `<name>/src/main.hype`, and a panic's `src/main.hype`, as from any folder.
#[derive(Debug)]
pub(crate) struct Program {
    pub(crate) above: PathBuf,
    pub(crate) name: String,
}

impl Program {
    /// `corpus.<name>`, which depends on the standard library.
    /// `modules` is the text of its `main`, and what other files a case has behind that.
    pub(crate) fn new(group: &str, name: &str, modules: &str) -> Self {
        let text = format!(
            "//- package.hon\nPackage(name: \"corpus.{name}\", allow_unsafe: [\"hype.std\"], \
             dependencies: (std: Path(\"{{repo}}/library/std\")))\n\
             //- src/main.hype\n{modules}"
        );
        Self::of_case(group, name, &text)
    }

    /// `corpus.<name>`, which depends on nothing. `modules` is as in [`Self::new`].
    pub(crate) fn alone(group: &str, name: &str, modules: &str) -> Self {
        let text = format!(
            "//- package.hon\nPackage(name: \"corpus.{name}\")\n\
                     //- src/main.hype\n{modules}"
        );
        Self::of_case(group, name, &text)
    }

    /// The package of a case, in `group`. `case` is its file's name, or that without the extension.
    pub(crate) fn of_case(group: &str, case: &str, text: &str) -> Self {
        let name = case.strip_suffix(".hype").unwrap_or(case);
        Self::of_fixture(group, name, &Fixture::parse(name, text))
    }

    /// The packages of a case, whatever stands in them.
    pub(crate) fn of_fixture(group: &str, name: &str, fixture: &Fixture<'_>) -> Self {
        let files = fixture.files().iter();
        let read: Vec<_> = files
            .map(|&(path, text)| (path, as_read(path, text)))
            .collect();
        let is_package = read.iter().any(|&(path, _)| path == "package.hon");
        assert!(is_package, "{name}: a case has a `package.hon`");
        let files: Vec<(&str, &[u8])> = read
            .iter()
            .map(|(path, text)| (*path, text.as_bytes()))
            .collect();
        let package = SCRATCH.folder(&format!("{group}/{name}"), &files);
        Self {
            above: PathBuf::from(package.parent().unwrap()),
            name: String::from(name),
        }
    }

    /// The packages of a case as `--stdin` takes them, in the folder at `within`, which is empty or ends with a `/`. So nothing is
    /// written to the disk.
    pub(crate) fn given(within: &str, fixture: &Fixture<'_>) -> String {
        let mut files = fixture.files().to_vec();
        // A mark stands on a line of its own, so a text that a change left without the end of its last line goes last.
        files.sort_by_key(|(_, text)| !text.is_empty() && !text.ends_with('\n'));
        let mut given = String::new();
        for &(path, text) in &files {
            writeln!(given, "{}{within}{path}", Fixture::MARK).unwrap();
            given.push_str(&as_read(path, text));
        }
        let count = Fixture::parse(fixture.case(), &given).files().len();
        assert_eq!(count, files.len(), "{given}");
        given
    }

    /// Writes the package of the case again, as a program may leave files among its own, and leaves what is built of it.
    pub(crate) fn write_anew(&self, group: &str, text: &str) {
        let [build, aside] = [
            self.folder().join("build"),
            self.above.join("aside").join(&self.name),
        ];
        fs::create_dir_all(aside.parent().unwrap()).unwrap();
        fs::rename(&build, &aside).unwrap();
        Self::of_case(group, &self.name, text);
        fs::rename(aside, build).unwrap();
    }

    pub(crate) fn folder(&self) -> PathBuf {
        self.above.join(&self.name)
    }

    /// What a check gives, the bodies in `form`.
    pub(crate) fn checked(&self, asked: Compiler, form: &str) -> Run {
        let args = ["check", "--dump", form, "--target", TARGETS[0].0, "."];
        asked.run(&self.folder(), &args)
    }

    /// Where `build` writes its executable for `target`.
    pub(crate) fn executable(&self, target: &str) -> PathBuf {
        let folder = self.folder().join("build").join(target);
        folder.join(executable_name(&self.name, target))
    }

    /// Runs the executable that was built for this machine.
    pub(crate) fn native(&self) -> Command {
        self.native_of(*HOST)
    }

    /// Runs the one that was built for `target`, which this machine runs.
    pub(crate) fn native_of(&self, target: &str) -> Command {
        Command::new(self.executable(target))
    }

    /// Builds it for this machine, with nothing said.
    pub(crate) fn build(&self, asked: Compiler) {
        let mut command = asked.command();
        asked.take_library(command.args(["build", &self.name]));
        assert_eq!(ended(&mut command, &self.above), printed(""));
    }

    /// Builds for one target and checks register allocation where the backend has an allocator.
    pub(crate) fn build_for(&self, asked: Compiler, target: &str) -> Run {
        let mut command = asked.command();
        command.arg("build");
        if asked == Compiler::InHype {
            command.arg("--verify");
        }
        asked.take_library(&mut command);
        ended(command.args(["--target", target, &self.name]), &self.above)
    }

    /// Runs in the C test interpreter or through `hype run` on the host.
    pub(crate) fn run_by(&self, asked: Compiler, target: &str) -> Command {
        let mut command = asked.runner(target);
        command.arg(&self.name);
        command
    }

    /// Has the compiler run it for each target it runs, and builds it and runs it for this machine.
    pub(crate) fn everywhere(&self, asked: Compiler) -> Vec<(&'static str, Command)> {
        self.build(asked);
        let targets = match asked {
            Compiler::InC | Compiler::Peer => &TARGETS.map(|(target, _)| target)[..],
            Compiler::InHype => &[*HOST],
        };
        let run = targets
            .iter()
            .map(|&target| (target, self.run_by(asked, target)));
        run.chain([(*HOST, self.native())]).collect()
    }
}

/// A file of a case as a compiler reads it.
fn as_read<'t>(path: &str, text: &'t str) -> Cow<'t, str> {
    if is_hon_path(path) {
        Cow::Owned(with_root(text))
    } else {
        Cow::Borrowed(text)
    }
}
