//! Packages of repositories, which the compiler in Hype alone fetches. The repositories are on this
//! machine, under addresses that `git` is told to find there, so no test needs a network.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use collections::sha256;

use crate::self_hosted::COMPILER;
use crate::{Run, SCRATCH, ended, gave, library_beside, printed};

/// What stands for a server: `https://example.org/<name>` is the repository `remotes/<name>`.
struct Remotes {
    /// Holds the repositories, the cache and the packages of a test.
    root: PathBuf,
}

/// A commit of a repository.
struct Commit {
    id: String,
    /// The hash of its content, made here apart from the compiler's.
    hash: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// The hash of `files`, of which the `.hype` ones count.
fn content_hash(files: &[(&str, &str)]) -> String {
    let files: BTreeMap<&str, &str> = files.iter().copied().collect();
    let mut list = String::new();
    for (path, text) in files {
        if Path::new(path).extension().is_some_and(|it| it == "hype") {
            let digest = hex(&sha256::digest(text.as_bytes()));
            writeln!(list, "{digest}  {path}").unwrap();
        }
    }
    format!("h1:{}", hex(&sha256::digest(list.as_bytes())))
}

impl Remotes {
    /// A new server for the test `group`, beside the library.
    fn new(group: &str) -> Self {
        let group = format!("releases/{group}");
        let root = SCRATCH.folder(&group, &[]);
        library_beside(&group);
        let address = root.join("remotes").to_str().unwrap().replace('\\', "/");
        let slash = if address.starts_with('/') { "" } else { "/" };
        // A checkout here would change the ends of lines, which nothing fetched may show.
        let config = format!(
            "[user]\n\tname = t\n\temail = t@example.org\n[core]\n\tautocrlf = true\n\tsafecrlf = false\n\
             [url \"file://{slash}{address}/\"]\n\tinsteadOf = https://example.org/\n"
        );
        fs::write(root.join("gitconfig"), config).unwrap();
        Self { root }
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .env("GIT_CONFIG_GLOBAL", self.root.join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "https:file")
            .env("HYPE_CACHE", self.root.join("cache"));
        command
    }

    fn git(&self, folder: &Path, args: &[&str]) -> String {
        let run = ended(self.command(Path::new("git")).args(args), folder);
        assert_eq!(run.status, Some(0), "git {args:?}: {}", run.stderr);
        String::from(run.stdout.trim())
    }

    /// Commits `files` as all that the repository `name` holds, which is made where it is new.
    fn commit(&self, name: &str, files: &[(&str, &str)]) -> Commit {
        let folder = self.root.join("remotes").join(name);
        if !folder.exists() {
            fs::create_dir_all(&folder).unwrap();
            self.git(&folder, &["init", "--quiet", "--initial-branch=main"]);
        }
        self.git(
            &folder,
            &["rm", "-r", "--quiet", "--cached", "--ignore-unmatch", "."],
        );
        for (path, text) in files {
            // By its object, so a name that this system does not hold may be one.
            let blob = self.root.join("blob");
            fs::write(&blob, text).unwrap();
            let blob = blob.to_str().unwrap();
            let id = self.git(&folder, &["hash-object", "-w", "--no-filters", blob]);
            let mode = if path.ends_with("link.hype") {
                "120000"
            } else {
                "100644"
            };
            let info = format!("{mode},{id},{path}");
            self.git(&folder, &["update-index", "--add", "--cacheinfo", &info]);
        }
        self.git(&folder, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
        let kept: Vec<(&str, &str)> = files
            .iter()
            .copied()
            .filter(|(path, _)| !path.ends_with("link.hype"))
            .collect();
        Commit {
            id: self.git(&folder, &["rev-parse", "HEAD"]),
            hash: content_hash(&kept),
        }
    }

    /// Commits `files` to the repository `name` and tags them `tag`. Gives the hash of the content.
    fn release(&self, name: &str, tag: &str, files: &[(&str, &str)]) -> String {
        let commit = self.commit(name, files);
        let folder = self.root.join("remotes").join(name);
        self.git(&folder, &["tag", "--force", tag]);
        commit.hash
    }

    /// Writes files under the test's folder.
    fn write(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = self.root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn hype(&self, args: &[&str]) -> Run {
        ended(self.command(&COMPILER).args(args), &self.root)
    }

    /// The names of the folders the cache holds of a kind.
    fn cached(&self, kind: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.root.join("cache").join(kind)) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

/// An entry of the package `mona.<name>` of the repository of its name, at a tag.
fn entry(name: &str, tag: &str, hash: &str) -> String {
    format!(
        "(git: \"https://example.org/{name}\", name: \"mona.{name}\", tag: \"{tag}\", hash: \"{hash}\")"
    )
}

/// A manifest of the package `mona.<name>` with a version, and `dependencies` written as they are.
fn manifest(name: &str, version: &str, dependencies: &str) -> String {
    format!("name = \"mona.{name}\"\nversion = \"{version}\"\ndependencies = ({dependencies})\n")
}

/// The manifest of the program `mona.app`.
fn app(dependencies: &str, more: &str) -> String {
    format!("name = \"mona.app\"\ndependencies = ({dependencies})\n{more}")
}

/// A module `number` whose `number()` is `value`.
fn number(value: &str) -> String {
    format!("pub fn number() -> u8 {{ {value} }}\n")
}

const MAIN: &str = "use a.number.number\n\nfn main() -> u8 { number() }\n";

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_is_fetched_once_and_is_the_bytes_of_its_commit() {
    let remotes = Remotes::new("once");
    let files = [
        ("package.hype", &*manifest("a", "1.4.0", "")),
        // The end of a line is the commit's, whatever a checkout makes of it.
        (
            "src/number.hype",
            "pub fn number() -> u8 {\r\n    7\r\n}\r\n",
        ),
        ("src/deep/er.hype", "pub fn over(n: u8) -> u8 { n + 250 }\n"),
        ("README.md", "not kept"),
        ("src/link.hype", "number.hype"),
    ];
    let hash = remotes.release("a", "v1.4.0", &files);
    remotes.write(&[
        (
            "app/package.hype",
            &app(&format!("a: {}", entry("a", "v1.4.0", &hash)), ""),
        ),
        ("app/src/main.hype", MAIN),
    ]);
    let fetching = "fetching `https://example.org/a` v1.4.0\n";
    assert_eq!(remotes.hype(&["run", "app"]), gave(7, "", fetching));
    assert_eq!(remotes.cached("packages"), [&hash[3..]]);
    assert_eq!(remotes.cached("scratch"), [""; 0]);
    let kept = remotes.root.join("cache/packages").join(&hash[3..]);
    let text = fs::read_to_string(kept.join("src/number.hype")).unwrap();
    assert_eq!(text, files[1].1);
    assert!(!kept.join("README.md").exists());
    assert!(!kept.join("src/link.hype").exists());

    // It needs neither the server nor `git` again.
    fs::remove_dir_all(remotes.root.join("remotes")).unwrap();
    let mut offline = remotes.command(&COMPILER);
    offline.args(["run", "app"]).env("PATH", "");
    assert_eq!(ended(&mut offline, &remotes.root), gave(7, "", ""));

    // What is wrong in it, and a panic, name it and no folder of the machine.
    remotes.write(&[(
        "app/src/main.hype",
        "use a.deep.er.over\n\nfn main() -> u8 { over(7) }\n",
    )]);
    let panicked = "mona.a@v1.4.0/src/deep/er.hype:1:28: panic: integer overflow\n";
    assert_eq!(remotes.hype(&["run", "app"]), gave(101, "", panicked));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_highest_version_that_is_asked_for_is_taken() {
    let remotes = Remotes::new("highest");
    let old = remotes.release(
        "a",
        "v1.2.0",
        &[
            ("package.hype", &manifest("a", "1.2.0", "")),
            ("src/number.hype", &number("12")),
        ],
    );
    let new = remotes.release(
        "a",
        "v1.10.0",
        &[
            ("package.hype", &manifest("a", "1.10.0", "")),
            ("src/number.hype", &number("110")),
        ],
    );
    // One that nobody asks for.
    remotes.release(
        "a",
        "v1.11.0",
        &[
            ("package.hype", &manifest("a", "1.11.0", "")),
            ("src/number.hype", &number("111")),
        ],
    );
    // A repository of two packages, a workspace: one names the other by the workspace.
    let shared = remotes.release(
        "b",
        "v0.1.0",
        &[
            (
                "workspace.hype",
                &format!(
                    "members = [\"b\", \"libs/c\"]\ndependencies = (a: {}, c: (path: \"libs/c\"))\npins = (a: (path: \"nowhere\"))\n",
                    entry("a", "v1.10.0", &new)
                ),
            ),
            ("b/package.hype", &manifest("b", "0.1.0", "c: workspace")),
            ("b/src/number.hype", "use c.number.one_more\n\npub fn more() -> u8 { one_more() + 1 }\n"),
            ("libs/c/package.hype", &manifest("c", "0.1.0", "a: workspace")),
            ("libs/c/src/number.hype", "use a.number.number\n\npub fn one_more() -> u8 { number() + 1 }\n"),
        ],
    );
    let b = format!(
        "b: (git: \"https://example.org/b\", path: \"b\", name: \"mona.b\", tag: \"v0.1.0\", hash: \"{shared}\")"
    );
    remotes.write(&[
        (
            "app/package.hype",
            &app(&format!("a: {}, {b}", entry("a", "v1.2.0", &old)), ""),
        ),
        (
            "app/src/main.hype",
            "use a.number.number\nuse b.number.more\n\nfn main() -> u8 { more() - number() }\n",
        ),
    ]);
    let run = remotes.hype(&["run", "app"]);
    // 112 - 110.
    assert_eq!((run.status, &*run.stdout), (Some(2), ""), "{}", run.stderr);
    assert_eq!(remotes.cached("packages").len(), 3);
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_that_cannot_be_used_says_why() {
    let remotes = Remotes::new("wrong");
    let files = [
        ("package.hype", &*manifest("a", "1.0.0", "")),
        ("src/a.hype", ""),
    ];
    let hash = remotes.release("a", "v1.0.0", &files);
    let zeros = format!("h1:{}", "0".repeat(64));
    // Two names that are one on some systems, and a name that no file has on another.
    let names = |name| [("src/a.hype", ""), (name, ""), ("package.hype", files[0].1)];
    let case = remotes.release("case", "v1.0.0", &names("src/A.hype"));
    let device = remotes.release("device", "v1.0.0", &names("src/aux.hype"));
    let other = |repository: &str, name: &str, tag: &str, hash: &str| {
        format!(
            "(git: \"https://example.org/{repository}\", name: \"mona.{name}\", tag: \"{tag}\", hash: \"{hash}\")"
        )
    };
    let inner = other("a", "a", "v1.0.0", &hash).replace("name:", "path: \"no/such\", name:");
    let stated = format!(
        "holds something else than is stated: its hash is\n    {hash}, and not\n    {zeros}"
    );
    let name = "a name that not every system can have beside the others";
    let cases = [
        (other("a", "a", "v1.0.0", &zeros), stated),
        (
            other("a", "a", "v1.0.1", &hash),
            String::from("is not fetched\n    fatal: couldn't find remote ref refs/tags/v1.0.1"),
        ),
        (
            inner,
            String::from("has no package in the folder `no/such`"),
        ),
        (
            other("case", "a", "v1.0.0", &case),
            format!("holds the file `src/a.hype`, {name}"),
        ),
        (
            other("device", "a", "v1.0.0", &device),
            format!("holds the file `src/aux.hype`, {name}"),
        ),
    ];
    for (entry, why) in cases {
        let at = entry.split('"').nth(1).unwrap();
        let tag = if entry.contains("v1.0.1") {
            "v1.0.1"
        } else {
            "v1.0.0"
        };
        remotes.write(&[("app/package.hype", &app(&format!("a: {entry}"), ""))]);
        remotes.write(&[("app/src/main.hype", "fn main() { }\n")]);
        let run = remotes.hype(&["check", "app"]);
        let error = run.stderr.strip_prefix(&format!("fetching `{at}` {tag}\n"));
        let expected = format!("app/package.hype: error: `{at}` at {tag} {why}\n");
        assert_eq!(error.unwrap_or(&run.stderr), expected);
        assert_eq!((run.status, &*run.stdout), (Some(1), ""));
    }
    // What was not whole is not kept, nor is what it was made in.
    assert_eq!(remotes.cached("packages"), [&hash[3..]]);
    assert_eq!(remotes.cached("scratch"), [""; 0]);

    // One name, two repositories.
    let twin = remotes.release("twin", "v1.0.0", &files);
    let both = format!(
        "a: {}, b: {}",
        entry("a", "v1.0.0", &hash),
        other("twin", "a", "v1.0.0", &twin)
    );
    remotes.write(&[("app/package.hype", &app(&both, ""))]);
    let two = "app/package.hype: error: `mona.a` comes from two places, and a pin chooses one: \
               `https://example.org/a`, which `app/package.hype` names, and `https://example.org/twin`, \
               which `app/package.hype` does\n";
    assert_eq!(remotes.hype(&["check", "app"]), gave(1, "", two));

    // Without `git`, and with nothing kept.
    fs::remove_dir_all(remotes.root.join("cache")).unwrap();
    remotes.write(&[(
        "app/package.hype",
        &app(&format!("a: {}", entry("a", "v1.0.0", &hash)), ""),
    )]);
    // As a hook of `git` runs it, whose repository is another.
    let elsewhere = remotes.root.join("elsewhere");
    let mut hook = remotes.command(&COMPILER);
    hook.args(["check", "app"]);
    for variable in ["GIT_DIR", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY"] {
        hook.env(variable, &elsewhere);
    }
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    assert_eq!(ended(&mut hook, &remotes.root), gave(0, "", fetching));
    assert!(!elsewhere.exists());
    fs::remove_dir_all(remotes.root.join("cache")).unwrap();
    let mut without = remotes.command(&COMPILER);
    without.args(["check", "app"]).env("PATH", "");
    let no_git =
        "error: no `git` in the folders of `PATH`: a package of a repository is fetched by it\n";
    assert_eq!(ended(&mut without, &remotes.root), gave(1, "", no_git));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_folder_or_a_pin_takes_the_place_of_a_release() {
    let remotes = Remotes::new("places");
    let release = |version: &str, value: &str| {
        remotes.release(
            "a",
            &format!("v{version}"),
            &[
                ("package.hype", &manifest("a", version, "")),
                ("src/number.hype", &number(value)),
            ],
        )
    };
    let [old, new] = [release("1.0.0", "10"), release("1.1.0", "11")];
    let b = remotes.release(
        "b",
        "v1.0.0",
        &[
            (
                "package.hype",
                &manifest("b", "1.0.0", &format!("a: {}", entry("a", "v1.1.0", &new))),
            ),
            (
                "src/number.hype",
                "use a.number\n\npub fn value() -> u8 { number.number() }\n",
            ),
        ],
    );
    let b = format!("b: {}", entry("b", "v1.0.0", &b));
    let folder = |version: &str| {
        let manifest = manifest("a", version, "");
        remotes.write(&[
            ("a/package.hype", &manifest),
            ("a/src/number.hype", &number("20")),
        ]);
    };
    let run = |dependencies: &str, more: &str| {
        remotes.write(&[
            ("app/package.hype", &app(dependencies, more)),
            (
                "app/src/main.hype",
                "use b.number.value\n\nfn main() -> u8 { value() }\n",
            ),
        ]);
        let run = remotes.hype(&["run", "app"]);
        let error = run.stderr.lines().find(|line| line.contains("error"));
        (run.status.unwrap(), String::from(error.unwrap_or_default()))
    };
    let well = |status: i32| (status, String::new());
    assert_eq!(run(&b, ""), well(11));
    // A pin is exact, though more is asked for.
    let pin = format!("pins = (a: {})\n", entry("a", "v1.0.0", &old));
    assert_eq!(run(&b, &pin), well(10));
    // One that lies in a folder what is built names, with no pin, as long as it is no older.
    folder("1.1.0");
    let both = format!("{b}, a: (path: \"../a\")");
    assert_eq!(run(&both, ""), well(20));
    folder("1.0.9");
    let older = "app/package.hype: error: `mona.a` in `a` is of the version 1.0.9, and \
                 `mona.b@v1.0.0/package.hype` asks for 1.1.0";
    assert_eq!(run(&both, ""), (1, String::from(older)));
    // Pinned, its version is not asked.
    assert_eq!(run(&b, "pins = (a: (path: \"../a\"))\n"), well(20));
    // A pin takes the place of a folder too.
    assert_eq!(run(&both, &pin), well(10));

    // A pin of a package that is itself pinned away, by its repository being gone, is not fetched.
    fs::remove_dir_all(remotes.root.join("cache")).unwrap();
    fs::remove_dir_all(remotes.root.join("remotes/a")).unwrap();
    assert_eq!(run(&b, "pins = (a: (path: \"../a\"))\n"), well(20));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_has_unsafe_code_where_what_is_built_names_its_repository() {
    let remotes = Remotes::new("unsafe");
    let wild = format!("{}unsafe = true\n", manifest("a", "1.0.0", ""));
    let a = remotes.release(
        "a",
        "v1.0.0",
        &[("package.hype", &wild), ("src/number.hype", &number("1"))],
    );
    let a = entry("a", "v1.0.0", &a);
    let b = remotes.release(
        "b",
        "v1.0.0",
        &[
            ("package.hype", &manifest("b", "1.0.0", &format!("a: {a}"))),
            ("src/number.hype", &number("2")),
        ],
    );
    let b = format!("b: {}", entry("b", "v1.0.0", &b));
    let check = |dependencies: &str, more: &str| {
        remotes.write(&[
            ("app/package.hype", &app(dependencies, more)),
            ("app/src/main.hype", "fn main() { }\n"),
        ]);
        let run = remotes.hype(&["check", "app"]);
        let first = run.stderr.lines().find(|line| line.contains("error"));
        String::from(first.unwrap_or_default())
    };
    let allowed = "allow_unsafe = [\"mona.a\"]\n";
    let unlisted = "app/package.hype: error: `mona.a` may have `unsafe` code, which this file allows \
                    only to the packages it lists, as `allow_unsafe = [\"mona.a\"]`";
    let foreign = "app/package.hype:3:16: error: `mona.a` may have `unsafe` code, and only other \
                   packages say where it comes from: a dependency or a pin of what is built has to \
                   name its repository";
    let direct = format!("{b}, a: {a}");
    assert_eq!(check(&b, ""), unlisted);
    assert_eq!(check(&direct, ""), unlisted);
    assert_eq!(check(&b, allowed), foreign);
    assert_eq!(check(&direct, allowed), "");
    assert_eq!(check(&b, &format!("{allowed}pins = (a: {a})\n")), "");
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn of_two_commits_the_one_with_the_other_in_its_history_is_taken() {
    let remotes = Remotes::new("commits");
    let commit = |value: &str| {
        remotes.commit(
            "a",
            &[
                ("package.hype", "name = \"mona.a\"\n"),
                ("src/number.hype", &number(value)),
            ],
        )
    };
    let entry = |commit: &Commit| {
        format!(
            "a: (git: \"https://example.org/a\", name: \"mona.a\", commit: \"{}\", hash: \"{}\")",
            commit.id, commit.hash
        )
    };
    let first = commit("1");
    let second = commit("2");
    let folder = remotes.root.join("remotes/a");
    remotes.git(
        &folder,
        &["checkout", "--quiet", "--force", "-b", "side", &first.id],
    );
    let side = commit("3");
    // Neither is the end of a branch, which counts below.
    commit("4");
    remotes.git(&folder, &["checkout", "--quiet", "--force", "main"]);
    commit("5");
    let run = |one: &Commit, two: &Commit| {
        remotes.write(&[
            (
                "lib/package.hype",
                &format!("name = \"mona.lib\"\ndependencies = ({})\n", entry(two)),
            ),
            ("lib/src/lib.hype", ""),
            (
                "app/package.hype",
                &app(&format!("{}, lib: (path: \"../lib\")", entry(one)), ""),
            ),
            ("app/src/main.hype", MAIN),
        ]);
        let run = remotes.hype(&["run", "app"]);
        let error = run.stderr.lines().find(|line| line.contains("error"));
        (run.status.unwrap(), String::from(error.unwrap_or_default()))
    };
    assert_eq!(run(&first, &second), (2, String::new()));
    // By the first form of its protocol a server gives no commit by its name but the end of a branch.
    fs::remove_dir_all(remotes.root.join("cache")).unwrap();
    let config = remotes.root.join("gitconfig");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{text}[protocol]\n\tversion = 0\n")).unwrap();
    assert_eq!(run(&second, &first), (2, String::new()));
    assert_eq!(run(&first, &side), (3, String::new()));
    let apart = format!(
        "app/package.hype: error: `mona.a` is asked for at {} and at {}, and neither has the other in \
         its history",
        second.id, side.id
    );
    let (status, error) = run(&second, &side);
    let swapped = format!(
        "app/package.hype: error: `mona.a` is asked for at {} and at {}, and neither has the other in \
         its history",
        side.id, second.id
    );
    assert_eq!(status, 1);
    assert!(error == apart || error == swapped, "{error}");
    // What was asked of the history is kept, so the next build needs no server.
    fs::remove_dir_all(remotes.root.join("remotes")).unwrap();
    assert_eq!(run(&second, &first), (2, String::new()));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn builds_at_once_fetch_a_release_side_by_side() {
    let remotes = Remotes::new("at_once");
    let files = [
        ("package.hype", &*manifest("a", "1.0.0", "")),
        ("src/number.hype", &number("7")),
    ];
    let a = format!(
        "a: {}",
        entry("a", "v1.0.0", &remotes.release("a", "v1.0.0", &files))
    );
    remotes.write(&[
        ("app/package.hype", &app(&a, "")),
        ("app/src/main.hype", MAIN),
    ]);
    let runs: Vec<_> = (0..8)
        .map(|_| {
            let mut command = remotes.command(&COMPILER);
            command.args(["check", "app"]).current_dir(&remotes.root);
            command.spawn().unwrap()
        })
        .collect();
    for mut run in runs {
        assert_eq!(run.wait().unwrap().code(), Some(0));
    }
    assert_eq!(remotes.cached("packages").len(), 1);
    assert_eq!(remotes.cached("scratch"), [""; 0]);
    assert_eq!(remotes.hype(&["check", "app"]), printed(""));
}
