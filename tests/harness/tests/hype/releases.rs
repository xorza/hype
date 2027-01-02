//! Packages of repositories, which the compiler in Hype alone fetches. The repositories are on this
//! machine, under addresses that `git` is told to find there, so no test needs a network.

use std::collections::BTreeMap;
use std::env;
#[cfg(unix)]
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::Command;
use std::thread;

use harness::{remove_folder, repository, sha256};

use crate::SCRATCH;
use crate::beside::copy_library;
use crate::cache::give_library;
use crate::compiler::COMPILER;
use crate::lsp::real;
use crate::run::{End, Run, ended, gave, printed, write_program};

/// What stands for a server: `https://example.org/<name>` is the repository `remotes/<name>`.
pub(crate) struct Remotes {
    /// Holds the repositories, the cache and the packages of a test.
    pub(crate) root: PathBuf,
}

/// A commit of a repository.
struct Commit {
    id: String,
    /// The hash of its content, made here apart from the compiler's.
    hash: String,
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// The hash of `files`, of which those count that end with `.hype` or `.hon`, or lie in the `assets` of a package at the root.
fn content_hash(files: &[(&str, &str)]) -> String {
    let files: BTreeMap<&str, &str> = files.iter().copied().collect();
    let mut list = String::new();
    for (path, text) in files {
        if Path::new(path)
            .extension()
            .is_some_and(|it| it == "hype" || it == "hon")
            || path.starts_with("assets/")
        {
            let digest = hex(&sha256::digest(text.as_bytes()));
            writeln!(list, "{digest}  {path}").unwrap();
        }
    }
    format!("h2:{}", hex(&sha256::digest(list.as_bytes())))
}

impl Remotes {
    /// A new server for the test `group`.
    pub(crate) fn new(group: &str) -> Self {
        let group = format!("releases/{group}");
        let root = SCRATCH.folder(&group, &[]);
        let address = root.join("remotes").to_str().unwrap().replace('\\', "/");
        let slash = if address.starts_with('/') { "" } else { "/" };
        // A checkout here would change the ends of lines, which nothing fetched may show.
        let config = format!(
            "[user]\n\tname = t\n\temail = t@example.org\n[core]\n\tautocrlf = true\n\tsafecrlf = false\n\tprotectNTFS = false\n\
             [url \"file://{slash}{address}/\"]\n\tinsteadOf = https://example.org/\n"
        );
        fs::write(root.join("gitconfig"), config).unwrap();
        let remotes = Self { root };
        remotes.empty_cache();
        remotes
    }

    /// Takes away all that was fetched and made.
    fn empty_cache(&self) {
        let cache = self.root.join("cache");
        if cache.exists() {
            remove_folder(&cache);
        }
        give_library(&cache);
    }

    pub(crate) fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        // A hook of `git` that runs these tests says by them which repository is meant.
        for (name, _) in env::vars_os() {
            if name.to_str().is_some_and(|name| name.starts_with("GIT_")) {
                command.env_remove(name);
            }
        }
        command
            .env("GIT_CONFIG_GLOBAL", self.root.join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "https:file")
            .env("HYPE_CACHE", self.root.join("cache"));
        command
    }

    fn git(&self, folder: &Path, args: &[&str]) -> String {
        let run = ended(self.command(Path::new("git")).args(args), folder);
        assert_eq!(run.end, End::Status(0), "git {args:?}: {}", run.stderr);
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
            .filter(|(path, _)| !path.ends_with("link.hype") && !path.contains("/."))
            .collect();
        Commit {
            id: self.git(&folder, &["rev-parse", "HEAD"]),
            hash: content_hash(&kept),
        }
    }

    /// Commits `files` to the repository `name` and tags them `tag`. Gives the hash of the content.
    pub(crate) fn release(&self, name: &str, tag: &str, files: &[(&str, &str)]) -> String {
        let commit = self.commit(name, files);
        let folder = self.root.join("remotes").join(name);
        self.git(&folder, &["tag", "--force", tag]);
        commit.hash
    }

    /// Writes files under the test's folder.
    pub(crate) fn write(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = self.root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn hype(&self, args: &[&str]) -> Run {
        self.hype_in("", args)
    }

    /// Runs the compiler in a folder of the test's.
    fn hype_in(&self, folder: &str, args: &[&str]) -> Run {
        ended(self.command(&COMPILER).args(args), &self.root.join(folder))
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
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
pub(crate) fn entry(name: &str, tag: &str, hash: &str) -> String {
    format!(
        "Git(url: \"https://example.org/{name}\", name: \"mona.{name}\", at: Tag(\"{tag}\"), hash: \"{hash}\")"
    )
}

/// A manifest of the package `mona.<name>` with a version, and `dependencies` written as they are.
fn manifest(name: &str, version: &str, dependencies: &str) -> String {
    format!(
        "Package(name: \"mona.{name}\", version: \"{version}\", dependencies: ({dependencies}))\n"
    )
}

/// The manifest of the program `mona.app`, with the fields `more` on the line of `)`.
fn app(dependencies: &str, more: &str) -> String {
    format!("Package(name: \"mona.app\", dependencies: (\n{dependencies}\n),\n{more})\n")
}

/// `manifest` with one more field.
fn with_field(manifest: &str, field: &str) -> String {
    manifest.replacen("name: ", &format!("{field}, name: "), 1)
}

/// A module `number` whose `number()` is `value`.
fn number(value: &str) -> String {
    format!("export fn number() -> u8 {{ {value} }}\n")
}

const MAIN: &str = "use a.number.number\n\nfn main() -> u8 { number() }\n";

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_is_fetched_once_and_is_the_bytes_of_its_commit() {
    let remotes = Remotes::new("once");
    let files = [
        ("package.hon", &*manifest("a", "1.4.0", "")),
        // The end of a line is the commit's, whatever a checkout makes of it.
        (
            "src/number.hype",
            "export fn number() -> u8 {\r\n    7\r\n}\r\n",
        ),
        (
            "src/deep/er.hype",
            "export fn over(n: u8) -> u8 { n + 250 }\n",
        ),
        ("README.md", "not kept"),
        ("src/link.hype", "number.hype"),
        ("src/.number.hype", "no module"),
        ("src/.old/number.hype", "no module"),
    ];
    let hash = remotes.release("a", "v1.4.0", &files);
    remotes.write(&[
        (
            "app/package.hon",
            &app(&format!("a: {}", entry("a", "v1.4.0", &hash)), ""),
        ),
        ("app/src/main.hype", MAIN),
    ]);
    let fetching = "fetching `https://example.org/a` v1.4.0\n";
    assert_eq!(remotes.hype(&["run", "app"]), gave(7, "", fetching));
    assert_eq!(remotes.cached("repositories"), [&hash[3..]]);
    assert_eq!(remotes.cached("scratch"), [""; 0]);
    let kept = remotes.root.join("cache/repositories").join(&hash[3..]);
    let text = fs::read_to_string(kept.join("src/number.hype")).unwrap();
    assert_eq!(text, files[1].1);
    assert!(!kept.join("README.md").exists());
    assert!(!kept.join("src/link.hype").exists());
    assert!(!kept.join("src/.number.hype").exists());

    // It needs neither the server nor `git` again.
    remove_folder(&remotes.root.join("remotes"));
    let mut offline = remotes.command(&COMPILER);
    offline.args(["run", "app"]).env("PATH", "");
    assert_eq!(ended(&mut offline, &remotes.root), gave(7, "", ""));

    // What is wrong in it, and a panic, name it and no folder of the machine.
    remotes.write(&[(
        "app/src/main.hype",
        "use a.deep.er.over\n\nfn main() -> u8 { over(7) }\n",
    )]);
    let panicked = "mona.a@v1.4.0/src/deep/er.hype:1:31: panic: integer overflow\n";
    assert_eq!(remotes.hype(&["run", "app"]), gave(101, "", panicked));
}

/// What a package embeds comes with it and is held to the same hash, by its bytes and its path, and no other file counts.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn what_a_release_embeds_comes_with_it() {
    let remotes = Remotes::new("assets");
    let source = "use core.embed.embed_bytes\n\n\
                  export fn number() -> u8 { embed_bytes<\"in/n.bin\">()[0] }\n";
    let fetched = "fetching `https://example.org/a` v1.0.0\n";
    let asked = |hash: &str| {
        remotes.write(&[
            (
                "app/package.hon",
                &app(&format!("a: {}", entry("a", "v1.0.0", hash)), ""),
            ),
            ("app/src/main.hype", MAIN),
        ]);
        remotes.hype(&["run", "app"])
    };
    let mut hashes = Vec::new();
    // The bytes, a file more, one that is no package's, and another path. The tag is moved on, as another version would be
    // another hash.
    for (nth, (path, text, more, code)) in [
        ("assets/in/n.bin", "\x07\r\n", ("README.md", "a"), 7),
        ("assets/in/n.bin", "\x09\r\n", ("README.md", "a"), 9),
        ("assets/in/n.bin", "\x07\r\n", ("assets/more.txt", "a"), 7),
        ("assets/in/n.bin", "\x07\r\n", ("art/more.png", "b"), 7),
        ("assets/n.bin", "\x07\r\n", ("README.md", "a"), 1),
    ]
    .into_iter()
    .enumerate()
    {
        let files = [
            ("package.hon", &*manifest("a", "1.0.0", "")),
            ("src/number.hype", source),
            (path, text),
            more,
        ];
        let hash = remotes.release("a", "v1.0.0", &files);
        let run = asked(&hash);
        if code == 1 {
            assert!(
                run.stderr
                    .contains("\"in/n.bin\" is no file of the package's"),
                "{run:?}"
            );
        } else if nth == 3 {
            // The files of the first, which are there.
            assert_eq!(run, gave(7, "", ""));
        } else {
            assert_eq!(run, gave(code, "", fetched));
        }
        hashes.push(hash);
    }
    assert_eq!(hashes[0], hashes[3]);
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(hashes.len(), 4);
}

/// What is kept beside the files of a repository has a name that none of them has.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_folder_of_a_repository_has_any_name() {
    let remotes = Remotes::new("folders");
    let hash = remotes.release(
        "a",
        "v1.0.0",
        &[
            ("list/package.hon", &manifest("a", "1.0.0", "")),
            ("list/src/number.hype", &number("7")),
        ],
    );
    let a = entry("a", "v1.0.0", &hash).replace("name:", "folder: \"list\", name:");
    remotes.write(&[
        ("app/package.hon", &app(&format!("a: {a}"), "")),
        ("app/src/main.hype", MAIN),
    ]);
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    assert_eq!(remotes.hype(&["run", "app"]), gave(7, "", fetching));
    assert_eq!(remotes.hype(&["run", "app"]), gave(7, "", ""));
}

/// A build is of what its manifests state, whatever was done to the cache since.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_kept_file_that_was_changed_is_an_error() {
    let remotes = Remotes::new("changed");
    let hash = remotes.release(
        "a",
        "v1.0.0",
        &[
            ("workspace.hon", "Workspace(members: (in_: \"in\"))\n"),
            ("in/package.hon", &manifest("a", "1.0.0", "")),
            ("in/src/number.hype", &number("7")),
        ],
    );
    let a = entry("a", "v1.0.0", &hash).replace("name:", "folder: \"in\", name:");
    remotes.write(&[
        ("app/package.hon", &app(&format!("a: {a}"), "")),
        ("app/src/main.hype", MAIN),
    ]);
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    assert_eq!(remotes.hype(&["run", "app"]), gave(7, "", fetching));
    let folder = real(&remotes.root.join("cache"));
    let folder = format!("{}/repositories/{}", folder.to_str().unwrap(), &hash[3..]);
    let kept = Path::new(&folder);
    let inner = [
        "workspace.hon",
        "in/package.hon",
        "in/src/number.hype",
        ".list",
    ];
    for path in inner {
        let error = format!(
            "{folder}/{path}: error: this is not what was fetched: without the folder `{folder}` it is \
             fetched again\n"
        );
        let error = error.replace(MAIN_SEPARATOR_STR, "/");
        let text = fs::read(kept.join(path)).unwrap();
        // With one byte more, which may leave no text, and gone.
        for more in [b"\n", b"\xff"] {
            fs::write(kept.join(path), [&*text, more].concat()).unwrap();
            assert_eq!(remotes.hype(&["run", "app"]), gave(1, "", &error));
        }
        fs::remove_file(kept.join(path)).unwrap();
        assert_eq!(remotes.hype(&["run", "app"]), gave(1, "", &error));
        fs::write(kept.join(path), text).unwrap();
        assert_eq!(remotes.hype(&["run", "app"]), gave(7, "", ""));
    }
    // A module of nobody's is none.
    fs::write(kept.join("in/src/other.hype"), "no module").unwrap();
    assert_eq!(remotes.hype(&["run", "app"]), gave(7, "", ""));
    remove_folder(kept);
    assert_eq!(remotes.hype(&["run", "app"]), gave(7, "", fetching));
}

/// A program of the test's that `git` may run: Windows gives each file one's right.
fn program(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_program(|| fs::write(path, text));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Answers each request that a password is wanted, and gives where it does.
fn locked_server() -> String {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", server.local_addr().unwrap());
    thread::spawn(move || {
        for stream in server.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut line = String::new();
            while stream.read_line(&mut line).unwrap_or(0) > 2 {
                line.clear();
            }
            let answer = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n";
            stream.get_mut().write_all(answer.as_bytes()).unwrap();
        }
    });
    address
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn git_opens_no_window_and_runs_no_hook() {
    let remotes = Remotes::new("person");
    let hash = remotes.release(
        "a",
        "v1.0.0",
        &[("package.hon", &manifest("a", "1.0.0", ""))],
    );
    remotes.write(&[
        (
            "app/package.hon",
            &app(&format!("a: {}", entry("a", "v1.0.0", &hash)), ""),
        ),
        ("app/src/main.hype", "fn main() { }\n"),
    ]);
    let slashes = |path: &Path| path.to_str().unwrap().replace('\\', "/");
    let ran = remotes.root.join("ran");
    let script = |end: &str| format!("#!/bin/sh\necho \"$0\" >> '{}'\n{end}", slashes(&ran));
    let hooks = remotes.root.join("hooks");
    program(&hooks.join("reference-transaction"), &script("exit 1\n"));
    let window = remotes.root.join("window.sh");
    program(&window, &script("echo secret\n"));
    let config = remotes.read("gitconfig");
    let hooked = format!("{config}[core]\n\thooksPath = {}\n", slashes(&hooks));
    remotes.write(&[("gitconfig", &hooked)]);
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    assert_eq!(remotes.hype(&["check", "app"]), gave(0, "", fetching));

    remotes.empty_cache();
    let locked = format!(
        "[core]\n\taskPass = {}\n[url \"{}\"]\n\tinsteadOf = https://example.org/\n",
        slashes(&window),
        locked_server()
    );
    remotes.write(&[("gitconfig", &locked)]);
    let mut command = remotes.command(&COMPILER);
    command
        .args(["check", "app"])
        .env("GIT_ALLOW_PROTOCOL", "http")
        .env("SSH_ASKPASS", &window)
        .env("no_proxy", "127.0.0.1");
    let run = ended(&mut command, &remotes.root);
    assert_eq!(run.end, End::Status(1), "{}", run.stderr);
    assert!(
        run.stderr.contains("v1.0.0 is not fetched\nnote: fatal: "),
        "{}",
        run.stderr
    );
    assert!(!ran.exists(), "{}", remotes.read("ran"));
}

/// `git` says by variables which repository is meant to a hook of its own, and that may run hype.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_repository_of_a_hook_is_left_alone() {
    let remotes = Remotes::new("hook");
    let hash = remotes.release(
        "a",
        "v1.0.0",
        &[("package.hon", &manifest("a", "1.0.0", ""))],
    );
    remotes.commit("elsewhere", &[("a.txt", "a")]);
    let elsewhere = remotes.root.join("remotes/elsewhere");
    remotes.write(&[
        (
            "app/package.hon",
            &app(&format!("a: {}", entry("a", "v1.0.0", &hash)), ""),
        ),
        ("app/src/main.hype", "fn main() { }\n"),
    ]);
    // `git` gives its options so too, and these are the test's address.
    let config = remotes.read("gitconfig");
    let base = config.split('"').nth(1).unwrap();
    remotes.write(&[("gitconfig", "")]);
    let options = [
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", &format!("url.{base}.insteadOf")),
        ("GIT_CONFIG_VALUE_0", "https://example.org/"),
    ];
    let before = remotes.read("remotes/elsewhere/.git/config");
    let known = remotes.git(&elsewhere, &["rev-parse", "--local-env-vars"]);
    let known: Vec<&str> = known.lines().collect();
    assert!(known.contains(&"GIT_DIR"), "{known:?}");
    let mut hook = remotes.command(&COMPILER);
    hook.args(["check", "app"]).envs(options);
    let of_options = ["GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT"];
    for variable in known
        .iter()
        .chain(&["GIT_NAMESPACE", "GIT_QUARANTINE_PATH"])
    {
        if !of_options.contains(variable) {
            hook.env(variable, elsewhere.join(".git"));
        }
    }
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    assert_eq!(ended(&mut hook, &remotes.root), gave(0, "", fetching));
    assert_eq!(remotes.read("remotes/elsewhere/.git/config"), before);
}

/// How often `git` fetches is what it writes of itself. A server of the first protocol gives a commit by its name
/// only where a branch or a tag is at it.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn all_there_is_is_fetched_only_after_a_refusal() {
    let remotes = Remotes::new("refusal");
    let config = remotes.read("gitconfig");
    remotes.write(&[
        ("gitconfig", &format!("{config}[protocol]\n\tversion = 0\n")),
        ("app/src/main.hype", "fn main() { }\n"),
    ]);
    let commit = remotes.commit("a", &[("package.hon", &manifest("a", "1.0.0", ""))]);
    remotes.commit("a", &[]);
    let trace = remotes.root.join("trace");
    for (name, status, fetches) in [("a", 0, 2), ("nowhere", 1, 1)] {
        let entry = format!(
            "a: Git(url: \"https://example.org/{name}\", name: \"mona.a\", at: Commit(\"{}\"), hash: \"{}\")",
            commit.id, commit.hash
        );
        remotes.write(&[("app/package.hon", &app(&entry, "")), ("trace", "")]);
        let mut command = remotes.command(&COMPILER);
        command.args(["check", "app"]).env("GIT_TRACE", &trace);
        let run = ended(&mut command, &remotes.root);
        assert_eq!(run.end, End::Status(status), "{name}: {}", run.stderr);
        let calls = remotes.read("trace");
        let count = calls
            .lines()
            .filter(|it| it.contains("built-in: git fetch "))
            .count();
        assert_eq!(count, fetches, "{name}: {calls}");
        remotes.empty_cache();
    }
}

/// More than one command names, two with the same content.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_of_many_files_arrives_whole() {
    let remotes = Remotes::new("many");
    let texts: Vec<(String, String)> = (0..500)
        .map(|at| {
            let value = if at == 499 { 0 } else { at };
            (
                format!("src/n{at}.hype"),
                format!("export fn number() -> u16 {{ {value} }}\n"),
            )
        })
        .collect();
    let text = manifest("a", "1.0.0", "");
    let mut files = vec![("package.hon", &*text)];
    files.extend(texts.iter().map(|(path, text)| (&**path, &**text)));
    let hash = content_hash(&files);
    for (path, text) in &files {
        remotes.write(&[(&format!("remotes/a/{path}"), text)]);
    }
    let folder = remotes.root.join("remotes/a");
    for args in [
        &["init", "--quiet"][..],
        &["add", "."],
        &["commit", "--quiet", "-m", "x"],
        &["tag", "v1.0.0"],
    ] {
        remotes.git(&folder, args);
    }
    remotes.write(&[
        (
            "app/package.hon",
            &app(&format!("a: {}", entry("a", "v1.0.0", &hash)), ""),
        ),
        ("app/src/main.hype", "fn main() { }\n"),
    ]);
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    assert_eq!(remotes.hype(&["check", "app"]), gave(0, "", fetching));
    for (path, text) in files {
        let kept = format!("cache/repositories/{}/{path}", &hash[3..]);
        assert_eq!(remotes.read(&kept), text, "{path}");
    }
}

/// What is large is fetched only where it is a source, and then by itself: 2 MB that do not get shorter are in no pack.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_large_file_is_fetched_where_it_is_a_source() {
    let remotes = Remotes::new("large");
    let mut art = String::new();
    for at in 0..64_000_u32 {
        write!(art, "{}", hex(&sha256::digest(&at.to_le_bytes())[..16])).unwrap();
    }
    let table = "// one line of many\n".repeat(60_000);
    assert!(art.len() > 1 << 20 && table.len() > 1 << 20);
    let trace = remotes.root.join("trace");
    let packs = remotes.root.join("packs");
    for (version, source, fetches) in [("1.0.0", "", 1), ("1.0.1", &*table, 2)] {
        let tag = &format!("v{version}");
        let text = manifest("a", version, "");
        let files = [("package.hon", &*text), ("src/n.hype", source)];
        remotes.release("a", tag, &[files[0], files[1], ("art.bin", &art)]);
        let folder = remotes.root.join("remotes/a");
        remotes.git(&folder, &["config", "uploadpack.allowFilter", "true"]);
        let hash = content_hash(&files);
        let entry = format!("a: {}", entry("a", tag, &hash));
        remotes.write(&[
            ("app/package.hon", &app(&entry, "")),
            ("app/src/main.hype", "fn main() { }\n"),
            ("trace", ""),
            ("packs", ""),
        ]);
        let mut command = remotes.command(&COMPILER);
        command
            .args(["check", "app"])
            .env("GIT_TRACE", &trace)
            .env("GIT_TRACE_PACKFILE", &packs);
        let fetching = format!("fetching `https://example.org/a` {tag}\n");
        assert_eq!(ended(&mut command, &remotes.root), gave(0, "", &fetching));
        let calls = remotes.read("trace");
        let count = calls
            .lines()
            .filter(|it| it.contains("built-in: git") && it.contains(" fetch "))
            .count();
        assert_eq!(count, fetches, "{calls}");
        let len = fs::metadata(&packs).unwrap().len();
        assert!(0 < len && len < 1 << 19, "{len}");
        let kept = format!("cache/repositories/{}/src/n.hype", &hash[3..]);
        assert_eq!(remotes.read(&kept), source);
    }
}

/// `git` runs `ssh` where a person's `insteadOf` says so, for an address of `https` too.
#[cfg(unix)]
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn ssh_asks_nobody_and_does_not_wait_for_ever() {
    let remotes = Remotes::new("ssh");
    program(
        &remotes.root.join("bin/ssh"),
        "#!/bin/sh\necho \"$@\" >> \"$SSH_LOG\"\nexit 255\n",
    );
    remotes.write(&[
        (
            "gitconfig",
            "[url \"ssh://git@localhost/\"]\n\tinsteadOf = https://example.org/\n",
        ),
        (
            "app/package.hon",
            &app(
                &format!(
                    "a: {}",
                    entry("a", "v1.0.0", &format!("h2:{}", "0".repeat(64)))
                ),
                "",
            ),
        ),
        ("app/src/main.hype", MAIN),
    ]);
    let path = env::var("PATH").unwrap();
    let path = format!("{}:{path}", remotes.root.join("bin").display());
    let mut command = remotes.command(&COMPILER);
    command
        .args(["check", "app"])
        .env("PATH", path)
        .env("SSH_LOG", remotes.root.join("log"))
        .env_remove("GIT_ALLOW_PROTOCOL");
    assert_eq!(ended(&mut command, &remotes.root).end, End::Status(1));
    let asked = remotes.read("log");
    let options =
        "-o BatchMode=yes -o ConnectTimeout=30 -o ServerAliveInterval=15 -o ServerAliveCountMax=4 ";
    assert!(asked.starts_with(options), "{asked}");
}

/// Why a server refuses comes after what it greets by.
#[cfg(unix)]
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_commit_is_looked_for_whatever_a_server_says_before() {
    let remotes = Remotes::new("banner");
    let files = [
        ("package.hon", "Package(name: \"mona.a\")\n"),
        ("src/number.hype", &number("7")),
    ];
    let commit = remotes.commit("a", &files);
    // So it is no end of a branch, which each server gives.
    remotes.commit("a", &files[..1]);
    program(
        &remotes.root.join("bin/ssh"),
        "#!/bin/sh\nyes 'a line of a banner' | head -n 5000 >&2\nfor last; do :; done\neval \"$last\"\n",
    );
    let folder = remotes.root.join("remotes");
    let folder = folder.to_str().unwrap();
    // By this form of its protocol a server gives no commit by its name.
    let config = format!(
        "[url \"ssh://localhost{folder}/\"]\n\tinsteadOf = https://example.org/\n[protocol]\n\tversion = 0\n"
    );
    let a = format!(
        "a: Git(url: \"https://example.org/a\", name: \"mona.a\", at: Commit(\"{}\"), hash: \"{}\")",
        commit.id, commit.hash
    );
    remotes.write(&[
        ("gitconfig", &config),
        ("app/package.hon", &app(&a, "")),
        ("app/src/main.hype", MAIN),
    ]);
    let path = env::var("PATH").unwrap();
    let path = format!("{}:{path}", remotes.root.join("bin").display());
    let mut command = remotes.command(&COMPILER);
    command
        .args(["run", "app"])
        .env("PATH", path)
        .env_remove("GIT_ALLOW_PROTOCOL");
    let fetching = format!("fetching `https://example.org/a` {}\n", commit.id);
    assert_eq!(ended(&mut command, &remotes.root), gave(7, "", &fetching));
}

/// A commit is named by a SHA-1, as nearly every repository has it.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_repository_of_sha_256_is_refused_by_what_git_says() {
    let remotes = Remotes::new("sha256");
    let folder = remotes.root.join("remotes/a");
    fs::create_dir_all(&folder).unwrap();
    remotes.git(
        &folder,
        &[
            "init",
            "--quiet",
            "--initial-branch=main",
            "--object-format=sha256",
        ],
    );
    let hash = remotes.release(
        "a",
        "v1.0.0",
        &[("package.hon", &manifest("a", "1.0.0", ""))],
    );
    let a = format!("a: {}", entry("a", "v1.0.0", &hash));
    remotes.write(&[
        ("app/package.hon", &app(&a, "")),
        ("app/src/main.hype", MAIN),
    ]);
    let run = remotes.hype(&["run", "app"]);
    let error = "fetching `https://example.org/a` v1.0.0\n\
                 app/package.hon: error: `https://example.org/a` at v1.0.0 is not fetched\nnote: ";
    assert_eq!(run.end, End::Status(1));
    assert!(run.stderr.starts_with(error), "{}", run.stderr);
    assert!(run.stderr.contains("sha256"), "{}", run.stderr);
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_highest_version_that_is_asked_for_is_taken() {
    let remotes = Remotes::new("highest");
    let old = remotes.release(
        "a",
        "v1.2.0",
        &[
            ("package.hon", &manifest("a", "1.2.0", "")),
            ("src/number.hype", &number("12")),
        ],
    );
    let new = remotes.release(
        "a",
        "v1.10.0",
        &[
            ("package.hon", &manifest("a", "1.10.0", "")),
            ("src/number.hype", &number("110")),
        ],
    );
    // One that nobody asks for.
    remotes.release(
        "a",
        "v1.11.0",
        &[
            ("package.hon", &manifest("a", "1.11.0", "")),
            ("src/number.hype", &number("111")),
        ],
    );
    // A repository of two packages, a workspace: one names the other by the workspace.
    let shared = remotes.release(
        "b",
        "v0.1.0",
        &[
            (
                "workspace.hon",
                &format!(
                    "Workspace(members: (b: \"b\", c: \"libs/c\"), dependencies: (a: {}), \
                     pins: (a: Path(\"nowhere\")))\n",
                    entry("a", "v1.10.0", &new)
                ),
            ),
            ("b/package.hon", &manifest("b", "0.1.0", "c: Workspace")),
            (
                "b/src/number.hype",
                "use c.number.one_more\n\nexport fn more() -> u8 { one_more() + 1 }\n",
            ),
            (
                "libs/c/package.hon",
                &manifest("c", "0.1.0", "a: Workspace"),
            ),
            (
                "libs/c/src/number.hype",
                "use a.number.number\n\nexport fn one_more() -> u8 { number() + 1 }\n",
            ),
        ],
    );
    let b = format!(
        "b: Git(url: \"https://example.org/b\", folder: \"b\", name: \"mona.b\", at: Tag(\"v0.1.0\"), hash: \"{shared}\")"
    );
    remotes.write(&[
        (
            "app/package.hon",
            &app(&format!("a: {}, {b}", entry("a", "v1.2.0", &old)), ""),
        ),
        (
            "app/src/main.hype",
            "use a.number.number\nuse b.number.more\n\nfn main() -> u8 { more() - number() }\n",
        ),
    ]);
    let run = remotes.hype(&["run", "app"]);
    // 112 - 110.
    assert_eq!(
        (run.end, &*run.stdout),
        (End::Status(2), ""),
        "{}",
        run.stderr
    );
    assert_eq!(remotes.cached("repositories").len(), 3);
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_that_cannot_be_used_says_why() {
    let remotes = Remotes::new("wrong");
    let files = [
        ("package.hon", &*manifest("a", "1.0.0", "")),
        ("src/a.hype", ""),
    ];
    let hash = remotes.release("a", "v1.0.0", &files);
    let zeros = format!("h2:{}", "0".repeat(64));
    let bare = remotes.release("bare", "v1.0.0", &files[1..]);
    // Two names that are one on some systems, and a name that no file has on another.
    let names = |name| [("src/a.hype", ""), (name, ""), ("package.hon", files[0].1)];
    let case = remotes.release("case", "v1.0.0", &names("src/A.hype"));
    let device = remotes.release("device", "v1.0.0", &names("src/aux.hype"));
    // One that would name a terminal's window.
    let escape = remotes.release("escape", "v1.0.0", &names("src/\x1b]0;x\x07.hype"));
    let other = |repository: &str, name: &str, tag: &str, hash: &str| {
        format!(
            "Git(url: \"https://example.org/{repository}\", name: \"mona.{name}\", at: Tag(\"{tag}\"), hash: \"{hash}\")"
        )
    };
    let inner = other("a", "a", "v1.0.0", &hash).replace("name:", "folder: \"no/such\", name:");
    let stated = format!(
        "holds something else than is stated\nnote: its hash is {hash}\nnote: and not {zeros}"
    );
    let name = "`, a name that not every system can have beside the others";
    let cases = [
        (other("a", "a", "v1.0.0", &zeros), stated),
        (
            other("a", "a", "v1.0.1", &hash),
            String::from("is not fetched\nnote: fatal: couldn't find remote ref refs/tags/v1.0.1"),
        ),
        (
            inner,
            String::from("has no package in the folder `no/such`"),
        ),
        (
            other("bare", "a", "v1.0.0", &bare),
            String::from("is no package: it has no `package.hon`"),
        ),
        (
            other("case", "a", "v1.0.0", &case),
            format!("holds the file `src/a.hype{name}"),
        ),
        (
            other("device", "a", "v1.0.0", &device),
            format!("holds the file `src/aux.hype{name}"),
        ),
        (
            other("escape", "a", "v1.0.0", &escape),
            format!("holds the file `src/\\u{{001B}}]0;x\\u{{0007}}.hype{name}"),
        ),
    ];
    for (entry, why) in cases {
        let at = entry.split('"').nth(1).unwrap();
        let tag = if entry.contains("v1.0.1") {
            "v1.0.1"
        } else {
            "v1.0.0"
        };
        remotes.write(&[("app/package.hon", &app(&format!("a: {entry}"), ""))]);
        remotes.write(&[("app/src/main.hype", "fn main() { }\n")]);
        let run = remotes.hype(&["check", "app"]);
        let error = run.stderr.strip_prefix(&format!("fetching `{at}` {tag}\n"));
        let expected = format!("app/package.hon: error: `{at}` at {tag} {why}\n");
        assert_eq!(error.unwrap_or(&run.stderr), expected);
        assert_eq!((run.end, &*run.stdout), (End::Status(1), ""));
    }
    // What was not whole is not kept, nor is what it was made in.
    let mut kept = [&hash[3..], &bare[3..]];
    kept.sort_unstable();
    assert_eq!(remotes.cached("repositories"), kept);
    assert_eq!(remotes.cached("scratch"), [""; 0]);

    // One name, two repositories.
    let twin = remotes.release("twin", "v1.0.0", &files);
    let both = format!(
        "a: {}, b: {}",
        entry("a", "v1.0.0", &hash),
        other("twin", "a", "v1.0.0", &twin)
    );
    remotes.write(&[("app/package.hon", &app(&both, ""))]);
    let two = "app/package.hon: error: `mona.a` comes from two places, and a pin chooses one: \
               `https://example.org/a`, which `app/package.hon` names, and `https://example.org/twin`, \
               which `app/package.hon` does\n";
    assert_eq!(remotes.hype(&["check", "app"]), gave(1, "", two));

    // Without `git`, and with nothing kept.
    remotes.empty_cache();
    remotes.write(&[(
        "app/package.hon",
        &app(&format!("a: {}", entry("a", "v1.0.0", &hash)), ""),
    )]);
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    assert_eq!(remotes.hype(&["check", "app"]), gave(0, "", fetching));
    remotes.empty_cache();
    let mut without = remotes.command(&COMPILER);
    without.args(["check", "app"]).env("PATH", "");
    let no_git =
        "error: no `git` in the folders of `PATH`: a package of a repository is fetched by it\n";
    assert_eq!(ended(&mut without, &remotes.root), gave(1, "", no_git));
}

/// Each error of a manifest once, by the line, whoever's it is: also where a release is chosen, which reads the manifests
/// before the packages are loaded.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn what_is_wrong_in_a_manifest_is_told_once() {
    let remotes = Remotes::new("manifests");
    let source = ("src/a.hype", "");
    let good = remotes.release(
        "a",
        "v1.0.0",
        &[("package.hon", &manifest("a", "1.0.0", "")), source],
    );
    let wrong = "Package(\n    colour: 1,\n    name: \"mona.b\",\n    version: 2,\n)\n";
    let bad = remotes.release("b", "v1.0.0", &[("package.hon", wrong), source]);
    let told = |path: &str| {
        format!(
            "{path}:2:5: error: there is no field of this name\n    colour: 1,\n    ^^^^^^\n\
             {path}:4:14: error: expected a string on one line, with no substitution\n    version: 2,\n             ^\n"
        )
    };
    remotes.write(&[
        ("app/src/main.hype", "fn main() { }\n"),
        (
            "app/package.hon",
            &app(&format!("b: {}", entry("b", "v1.0.0", &bad)), ""),
        ),
        (
            "all/workspace.hon",
            "Workspace(members: (app: \"app\", b: \"b\"))\n",
        ),
        (
            "all/app/package.hon",
            &app(&format!("a: {}", entry("a", "v1.0.0", &good)), ""),
        ),
        ("all/app/src/main.hype", "fn main() { }\n"),
        ("all/b/package.hon", wrong),
        ("all/b/src/b.hype", ""),
        ("b/package.hon", wrong),
        ("b/src/b.hype", ""),
    ]);
    let release = format!(
        "fetching `https://example.org/b` v1.0.0\n{}",
        told("https://example.org/b@v1.0.0/package.hon")
    );
    for (folder, expected) in [
        ("app", release),
        ("all", told("all/b/package.hon")),
        ("b", told("b/package.hon")),
    ] {
        assert_eq!(remotes.hype(&["check", folder]), gave(1, "", &expected));
    }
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
                ("package.hon", &manifest("a", version, "")),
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
                "package.hon",
                &manifest("b", "1.0.0", &format!("a: {}", entry("a", "v1.1.0", &new))),
            ),
            (
                "src/number.hype",
                "use a.number\n\nexport fn value() -> u8 { number.number() }\n",
            ),
        ],
    );
    let b = format!("b: {}", entry("b", "v1.0.0", &b));
    let folder = |version: &str| {
        let manifest = manifest("a", version, "");
        remotes.write(&[
            ("a/package.hon", &manifest),
            ("a/src/number.hype", &number("20")),
        ]);
    };
    let run = |dependencies: &str, more: &str| {
        remotes.write(&[
            ("app/package.hon", &app(dependencies, more)),
            (
                "app/src/main.hype",
                "use b.number.value\n\nfn main() -> u8 { value() }\n",
            ),
        ]);
        let run = remotes.hype(&["run", "app"]);
        let error = run.stderr.lines().find(|line| line.contains("error"));
        (run.end, String::from(error.unwrap_or_default()))
    };
    let well = |status: i32| (End::Status(status), String::new());
    assert_eq!(run(&b, ""), well(11));
    // A pin is exact, though more is asked for.
    let pin = format!("pins: (a: {})", entry("a", "v1.0.0", &old));
    assert_eq!(run(&b, &pin), well(10));
    // One that lies in a folder what is built names, with no pin, as long as it is no older.
    folder("1.1.0");
    let both = format!("{b}, a: Path(\"../a\")");
    assert_eq!(run(&both, ""), well(20));
    folder("1.0.9");
    let older = "app/package.hon: error: `mona.a` in `a` is of the version 1.0.9, and \
                 `mona.b@v1.0.0/package.hon` asks for 1.1.0";
    assert_eq!(run(&both, ""), (End::Status(1), String::from(older)));
    // Pinned, its version is not asked.
    assert_eq!(run(&b, "pins: (a: Path(\"../a\"))"), well(20));
    // Where nothing is fetched, there need be no place for what is.
    remotes.write(&[
        (
            "local/package.hon",
            &app("a: Path(\"../a\")", "pins: (a: Path(\"../a\"))"),
        ),
        ("local/src/main.hype", MAIN),
    ]);
    let mut nowhere = remotes.command(&COMPILER);
    nowhere.args(["run", "local"]);
    for variable in ["HYPE_CACHE", "HOME", "XDG_CACHE_HOME", "LOCALAPPDATA"] {
        nowhere.env_remove(variable);
    }
    assert_eq!(ended(&mut nowhere, &remotes.root), gave(20, "", ""));
    remotes.write(&[
        ("app/package.hon", &app(&both, "")),
        ("app/src/main.hype", MAIN),
    ]);
    nowhere = remotes.command(&COMPILER);
    nowhere.args(["run", "app"]);
    for variable in ["HYPE_CACHE", "HOME", "XDG_CACHE_HOME", "LOCALAPPDATA"] {
        nowhere.env_remove(variable);
    }
    let variable = if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    };
    let told = format!(
        "error: `HYPE_CACHE` is not set and the variable `{variable}` holds no path from the root, so the cache \
         has no place\n"
    );
    assert_eq!(ended(&mut nowhere, &remotes.root), gave(1, "", &told));
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let bytes = OsStr::from_bytes(b"a\xff");
        let told = "error: the variable `HYPE_CACHE` is not UTF-8\n";
        let given = ended(nowhere.env("HYPE_CACHE", bytes), &remotes.root);
        assert_eq!(given, gave(1, "", told));
    }
    // A pin takes the place of a folder too.
    assert_eq!(run(&both, &pin), well(10));

    // It takes the place of a member of the workspace, for the members too.
    let value = |pins: &str| {
        remotes.write(&[
            (
                "both/workspace.hon",
                &format!("Workspace(members: (a: \"a\", app: \"app\"), {pins})\n"),
            ),
            ("both/a/package.hon", &manifest("a", "1.0.0", "")),
            ("both/a/src/number.hype", &number("5")),
            (
                "both/app/package.hon",
                "Package(name: \"mona.app\", dependencies: (a: Workspace))\n",
            ),
            ("both/app/src/main.hype", MAIN),
        ]);
        let run = remotes.hype_in("both", &["run", "app"]);
        assert_eq!(run.stderr, "");
        run.end
    };
    assert_eq!(value(""), End::Status(5));
    assert_eq!(value(&pin), End::Status(10));
    assert_eq!(value("pins: (a: Path(\"../a\"))"), End::Status(20));

    // A pin of a package that is itself pinned away, by its repository being gone, is not fetched.
    remotes.empty_cache();
    remove_folder(&remotes.root.join("remotes/a"));
    assert_eq!(run(&b, "pins: (a: Path(\"../a\"))"), well(20));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_option_is_set_of_a_release_and_of_what_is_pinned_in_its_place() {
    let remotes = Remotes::new("options");
    let files = |size: &str| {
        [
            format!("Package(name: \"mona.a\", version: \"1.0.0\", options: (size: {size}))\n"),
            String::from("use options.size\n\nexport fn number() -> u8 { size }\n"),
        ]
    };
    let [stated, module] = files("1_u8");
    let released = [("package.hon", &*stated), ("src/number.hype", &*module)];
    let hash = remotes.release("a", "v1.0.0", &released);
    let [stated, module] = files("2_u8");
    remotes.write(&[
        ("a/package.hon", &stated),
        ("a/src/number.hype", &module),
        ("app/src/main.hype", MAIN),
    ]);
    let run = || {
        let run = remotes.hype(&["run", "app"]);
        (run.end, run.stdout)
    };
    let gives = |status: i32| (End::Status(status), String::new());
    let plain = entry("a", "v1.0.0", &hash);
    let set = |size: u8| format!("set_options: (a: (size: {size}))");
    let pin = "pins: (a: Path(\"../a\"))";
    for (more, status) in [
        ("", 1),
        (&*set(7), 7),
        (pin, 2),
        (&*format!("{}, {pin}", set(7)), 7),
    ] {
        let manifest = app(&format!("a: {plain}"), more);
        remotes.write(&[("app/package.hon", &manifest)]);
        assert_eq!(run(), gives(status), "{manifest}");
    }

    // A workspace sets them for its members, of what it pins as well.
    remotes.write(&[("app/package.hon", &app("a: Workspace", ""))]);
    for (pin, status) in [("", 9), ("pins: (a: Path(\"a\"))", 9)] {
        let workspace = format!(
            "Workspace(members: (app: \"app\"), dependencies: (a: {plain}), {}, {pin})\n",
            set(9)
        );
        remotes.write(&[("workspace.hon", &workspace)]);
        assert_eq!(run(), gives(status), "{workspace}");
    }
}

const MISSING: &str = "\
app/package.hon: error: this file does not allow all that its build takes, and does with these lines, in the place of any it has of them:
";

const OTHERS: &str = "\
app/package.hon: error: `mona.a` is allowed what it does by its name, and only other packages say where it comes from: a dependency or a pin of what is built has to name its repository
mona.b@v1.0.0/package.hon:1:58: note: it is taken here
";

/// The errors that a check of `mona.app` tells, each with the lines that it asks for and its notes that have a place.
fn refused(remotes: &Remotes, dependencies: &str, more: &str) -> String {
    remotes.write(&[
        ("app/package.hon", &app(dependencies, more)),
        ("app/src/main.hype", "fn main() { }\n"),
    ]);
    let run = remotes.hype(&["check", "app"]);
    let mut told = String::new();
    let mut is_error = false;
    for line in run.stderr.lines() {
        is_error = line.contains(": error: ") || is_error && line.starts_with("    ");
        if is_error || line.contains(": note: ") {
            writeln!(told, "{line}").unwrap();
        }
    }
    told
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_has_unsafe_code_where_what_is_built_names_its_repository() {
    let remotes = Remotes::new("unsafe");
    let wild = "Package(name: \"mona.a\", version: \"1.0.0\", has_unsafe: true)\n";
    let a = remotes.release(
        "a",
        "v1.0.0",
        &[
            ("package.hon", wild),
            ("src/number.hype", &number("1")),
            ("src/wild.hype", "fn wild() { unsafe { } }\n"),
        ],
    );
    let a = entry("a", "v1.0.0", &a);
    let b = remotes.release(
        "b",
        "v1.0.0",
        &[
            ("package.hon", &manifest("b", "1.0.0", &format!("a: {a}"))),
            ("src/number.hype", &number("2")),
        ],
    );
    let b = format!("b: {}", entry("b", "v1.0.0", &b));
    let check = |dependencies: &str, more: &str| refused(&remotes, dependencies, more);
    let allowed = "allow_unsafe: [\"mona.a\"]";
    let missing = format!("{MISSING}    {allowed},\n");
    let both = format!("{OTHERS}{missing}");
    let direct = format!("{b}, a: {a}");
    assert_eq!(check(&b, ""), both);
    assert_eq!(check(&direct, ""), missing);
    assert_eq!(check(&b, allowed), OTHERS);
    assert_eq!(check(&direct, allowed), "");
    assert_eq!(check(&b, &format!("{allowed}, pins: (a: {a})")), "");
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_uses_an_effect_where_what_is_built_names_its_repository() {
    let remotes = Remotes::new("effects");
    let world = "export effect Net { export fn send(self: &Self) }\n";
    let world = remotes.release(
        "world",
        "v1.0.0",
        &[
            ("package.hon", &manifest("world", "1.0.0", "")),
            ("src/net.hype", world),
        ],
    );
    let world = entry("world", "v1.0.0", &world);
    let sends = "use world.net.Net\n\nexport fn send{Net}() { Net.send() }\n";
    let a = remotes.release(
        "a",
        "v1.0.0",
        &[
            (
                "package.hon",
                &manifest("a", "1.0.0", &format!("world: {world}")),
            ),
            ("src/number.hype", sends),
        ],
    );
    let a = entry("a", "v1.0.0", &a);
    let b = remotes.release(
        "b",
        "v1.0.0",
        &[
            ("package.hon", &manifest("b", "1.0.0", &format!("a: {a}"))),
            ("src/number.hype", &number("2")),
        ],
    );
    let b = format!("b: {}", entry("b", "v1.0.0", &b));
    let check = |dependencies: &str, more: &str| refused(&remotes, dependencies, more);
    let allowed = "allow_effects: (Net: [\"mona.a\"])";
    let missing = format!("{MISSING}    allow_effects: (\n        Net: [\"mona.a\"],\n    ),\n");
    let both = format!("{OTHERS}{missing}");
    let direct = format!("{b}, a: {a}");
    assert_eq!(check(&b, ""), both);
    assert_eq!(check(&direct, ""), missing);
    assert_eq!(check(&b, allowed), OTHERS);
    assert_eq!(check(&direct, allowed), "");
    assert_eq!(check(&b, &format!("{allowed}, pins: (a: {a})")), "");

    // A workspace allows it for its members, which are not listed themselves.
    let own = "use a.number.send\nuse world.net.Net\n\nfn main() { }\n\nfn both{Net}() {\n    \
               send{Net}()\n    Net.send()\n}\n";
    remotes.write(&[
        (
            "app/package.hon",
            &app(&format!("a: Workspace, world: {world}"), ""),
        ),
        ("app/src/main.hype", own),
    ]);
    let unlisted = MISSING.trim_end().replace("app/package", "workspace");
    for (listed, first) in [("", &*unlisted), ("\"mona.a\"", "")] {
        let workspace = format!(
            "Workspace(members: (app: \"app\"), allow_effects: (Net: [{listed}]), \
             dependencies: (a: {a}))\n"
        );
        remotes.write(&[("workspace.hon", &workspace)]);
        let run = remotes.hype(&["check", "app"]);
        assert_eq!(run.stderr.lines().next().unwrap_or_default(), first);
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn of_two_commits_the_one_with_the_other_in_its_history_is_taken() {
    let remotes = Remotes::new("commits");
    let commit = |value: &str| {
        remotes.commit(
            "a",
            &[
                ("package.hon", "Package(name: \"mona.a\")\n"),
                ("src/number.hype", &number(value)),
            ],
        )
    };
    let entry = |commit: &Commit| {
        format!(
            "a: Git(url: \"https://example.org/a\", name: \"mona.a\", at: Commit(\"{}\"), hash: \"{}\")",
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
                "lib/package.hon",
                &format!(
                    "Package(name: \"mona.lib\", dependencies: ({}))\n",
                    entry(two)
                ),
            ),
            ("lib/src/lib.hype", ""),
            (
                "app/package.hon",
                &app(&format!("{}, lib: Path(\"../lib\")", entry(one)), ""),
            ),
            ("app/src/main.hype", MAIN),
        ]);
        let run = remotes.hype(&["run", "app"]);
        let error = run.stderr.lines().find(|line| line.contains("error"));
        (run.end, String::from(error.unwrap_or_default()))
    };
    assert_eq!(run(&first, &second), (End::Status(2), String::new()));
    // By the first form of its protocol a server gives no commit by its name but the end of a branch.
    remotes.empty_cache();
    let config = remotes.root.join("gitconfig");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{text}[protocol]\n\tversion = 0\n")).unwrap();
    assert_eq!(run(&second, &first), (End::Status(2), String::new()));
    assert_eq!(run(&first, &side), (End::Status(3), String::new()));
    let apart = format!(
        "app/package.hon: error: `mona.a` is asked for at {} and at {}, and neither has the other in \
         its history",
        second.id, side.id
    );
    let (end, error) = run(&second, &side);
    let swapped = format!(
        "app/package.hon: error: `mona.a` is asked for at {} and at {}, and neither has the other in \
         its history",
        side.id, second.id
    );
    assert_eq!(end, End::Status(1));
    assert!(error == apart || error == swapped, "{error}");
    // What was asked of the history is kept, so the next build needs no server.
    remove_folder(&remotes.root.join("remotes"));
    assert_eq!(run(&second, &first), (End::Status(2), String::new()));
}

/// A panic names the release of its file, so a program is another by it, whatever changed that.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_names_the_release_that_it_is_built_of() {
    let remotes = Remotes::new("named");
    let ends = "export fn number() -> u8 { panic(\"no number\") }\n";
    let files = [
        ("package.hon", &*manifest("a", "1.0.0", "")),
        ("src/number.hype", ends),
    ];
    let hash = remotes.release("a", "v1.0.0", &files);
    // Its text is no part of what a release holds.
    let later = remotes.commit("a", &[files[0], files[1], ("README.md", "later\n")]);
    assert_eq!(later.hash, hash);
    let tag = format!("a: {}", entry("a", "v1.0.0", &hash));
    let commit = tag.replace("Tag(\"v1.0.0\")", &format!("Commit(\"{}\")", later.id));
    let other = |dependency: &str| {
        let manifest = format!("Package(name: \"mona.other\", dependencies: ({dependency}))\n");
        remotes.write(&[("other/package.hon", &manifest)]);
    };
    remotes.write(&[
        (
            "workspace.hon",
            "Workspace(members: (app: \"app\", other: \"other\"))\n",
        ),
        ("app/package.hon", &app(&tag, "")),
        ("app/src/main.hype", MAIN),
        ("other/src/lib.hype", ""),
    ]);
    let built = || {
        let run = remotes.hype(&["build", "--output", "app.exe", "app"]);
        assert_eq!(run.end, End::Status(0), "{}", run.stderr);
        fs::read(remotes.root.join("app.exe")).unwrap()
    };
    let names = |bytes: &[u8], release: &str| {
        let release = release.as_bytes();
        bytes.windows(release.len()).any(|part| part == release)
    };
    other(&tag);
    let first = built();
    assert!(names(&first, "@v1.0.0"));
    // The choice is that of the workspace, and the files of `app` and of what it depends on are the same.
    other(&commit);
    let second = built();
    assert!(!names(&second, "@v1.0.0"));
    remotes.empty_cache();
    assert_eq!(built(), second);
}

/// What was asked of a history is asked again where a tag is moved to other files.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_tag_that_is_moved_has_another_history() {
    let remotes = Remotes::new("moved");
    let tagged = |value: &str| {
        let files = [
            ("package.hon", &*manifest("a", "1.0.0", "")),
            ("src/number.hype", &number(value)),
        ];
        remotes.release("a", "v1.0.0", &files)
    };
    let root = remotes.commit("a", &[("package.hon", "Package(name: \"mona.a\")\n")]);
    let folder = remotes.root.join("remotes/a");
    let commit = remotes.commit(
        "a",
        &[
            ("package.hon", "Package(name: \"mona.a\")\n"),
            ("src/number.hype", &number("1")),
        ],
    );
    let commit = format!(
        "Git(url: \"https://example.org/a\", name: \"mona.a\", at: Commit(\"{}\"), hash: \"{}\")",
        commit.id, commit.hash
    );
    let run_asking = |of_app: &str, of_lib: &str| {
        let lib = format!("Package(name: \"mona.lib\", dependencies: (a: {of_lib}))\n");
        let a = format!("a: {of_app}, lib: Path(\"../lib\")");
        remotes.write(&[
            ("lib/package.hon", &lib),
            ("lib/src/lib.hype", ""),
            ("app/package.hon", &app(&a, "")),
            ("app/src/main.hype", MAIN),
        ]);
        remotes.hype(&["run", "app"])
    };
    let run = |hash: &str| run_asking(&entry("a", "v1.0.0", hash), &commit);
    let after = tagged("2");
    assert_eq!(run(&after).end, End::Status(2));
    // What the tag named is fetched again where it is not known.
    let cache = remotes.root.join("cache");
    let forget = || {
        for kind in ["commits", "histories"] {
            remove_folder(&cache.join(kind));
        }
    };
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    forget();
    assert_eq!(run(&after), gave(2, "", fetching));
    // Nor where something else is written there.
    for kind in ["commits", "histories"] {
        for file in fs::read_dir(cache.join(kind)).unwrap() {
            fs::write(file.unwrap().path(), "maybe").unwrap();
        }
    }
    assert_eq!(run(&after), gave(2, "", fetching));
    remotes.git(&folder, &["branch", "old"]);
    remotes.git(
        &folder,
        &["checkout", "--quiet", "--force", "-b", "side", &root.id],
    );
    let beside = tagged("3");
    // It is moved, and what is stated is what it named before.
    remove_folder(&cache.join("histories"));
    assert_eq!(run(&after), gave(2, "", ""));
    // The manifest that asks for the tag is told of, whichever is asked for first.
    let tag = entry("a", "v1.0.0", &after);
    forget();
    for (of_app, of_lib, by) in [(&tag, &commit, "app"), (&commit, &tag, "lib")] {
        let error = format!(
            "{fetching}{by}/package.hon: error: `https://example.org/a` at v1.0.0 holds something else \
             than is stated\nnote: its hash is {beside}\nnote: and not {after}\n"
        );
        assert_eq!(run_asking(of_app, of_lib), gave(1, "", &error));
    }
    remove_folder(&cache);
    let found = run(&after);
    assert_eq!(found.end, End::Status(1));
    let other = "holds something else than is stated";
    assert!(found.stderr.contains(other), "{}", found.stderr);
    let found = run(&beside);
    assert_eq!(found.end, End::Status(1));
    assert!(
        found
            .stderr
            .ends_with("and neither has the other in its history\n"),
        "{}",
        found.stderr
    );
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn builds_at_once_fetch_a_release_side_by_side() {
    let remotes = Remotes::new("at_once");
    let files = [
        ("package.hon", &*manifest("a", "1.0.0", "")),
        ("src/number.hype", &number("7")),
    ];
    let a = format!(
        "a: {}",
        entry("a", "v1.0.0", &remotes.release("a", "v1.0.0", &files))
    );
    remotes.write(&[
        ("app/package.hon", &app(&a, "")),
        ("app/src/main.hype", MAIN),
    ]);
    let fetching = "fetching `https://example.org/a` v1.0.0\n";
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let run = remotes.hype(&["check", "app"]);
                // One that starts late finds what another fetched.
                assert!(
                    run == gave(0, "", fetching) || run == printed(""),
                    "{run:?}"
                );
            });
        }
    });
    assert_eq!(remotes.cached("repositories").len(), 1);
    assert_eq!(remotes.cached("scratch"), [""; 0]);
    assert_eq!(remotes.hype(&["check", "app"]), printed(""));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_package_is_added_at_its_newest_version() {
    let remotes = Remotes::new("add");
    let package = |version: &str, value: &str| {
        [
            ("package.hon", manifest("a", version, "")),
            ("src/number.hype", number(value)),
        ]
    };
    let release = |tag: &str, version: &str, value: &str| {
        let files = package(version, value);
        remotes.release(
            "a",
            tag,
            &files.each_ref().map(|(path, text)| (*path, &**text)),
        )
    };
    let old = release("v1.4.0", "1.4.0", "4");
    let hash = release("v1.10.0", "1.10.0", "10");
    release("v2", "2.0.0", "2");
    release("nightly", "3.0.0", "3");
    remotes.write(&[
        (
            "app/package.hon",
            "// The app.\nPackage(\n    name: \"mona.app\", // mine\n)\n",
        ),
        ("app/src/main.hype", MAIN),
        ("empty/README.md", ""),
    ]);
    let address = "https://example.org/a";
    let fetching = "fetching `https://example.org/a` v1.10.0\n";
    assert_eq!(
        remotes.hype_in("app", &["add", address]),
        gave(
            0,
            "added a: mona.a v1.10.0 of `https://example.org/a`\n",
            fetching
        )
    );
    let added = format!(
        "// The app.\nPackage(\n    name: \"mona.app\", // mine\n    dependencies: (\n        \
         a: Git(\n            url: \"{address}\",\n            name: \"mona.a\",\n            \
         at: Tag(\"v1.10.0\"),\n            hash: \"{hash}\",\n        ),\n    ),\n)\n"
    );
    assert_eq!(remotes.read("app/package.hon"), added);
    assert_eq!(remotes.hype_in("app", &["run"]), gave(10, "", ""));

    let known = "package.hon: error: `mona.a` is a dependency already, `a`: `hype update a` moves it to its \
                 newest version\n";
    assert_eq!(
        remotes.hype_in("app", &["add", address, "--as", "b"]),
        gave(1, "", &format!("{fetching}{known}"))
    );
    assert_eq!(remotes.read("app/package.hon"), added);
    assert_eq!(
        remotes.hype_in("empty", &["add", address]),
        gave(
            1,
            "",
            "package.hon: error: there is no such file: one that says `Package(name: \"owner.package\")` makes a package\n"
        )
    );

    // An older one, by another name, where the file has a dependency with a comment.
    remotes.write(&[(
        "old/package.hon",
        "Package(\n    name: \"mona.old\",\n    dependencies: (\n        \
         app: Path(\"../app\") // beside\n    ),\n)\n",
    )]);
    let run = remotes.hype_in("old", &["add", "--as", "b", "--at", "v1.4.0", address]);
    assert_eq!(
        run.stdout,
        "added b: mona.a v1.4.0 of `https://example.org/a`\n"
    );
    assert_eq!(
        remotes.read("old/package.hon"),
        format!(
            "Package(\n    name: \"mona.old\",\n    dependencies: (\n        \
             app: Path(\"../app\"), // beside\n        b: Git(\n            \
             url: \"{address}\",\n            name: \"mona.a\",\n            at: Tag(\"v1.4.0\"),\n            \
             hash: \"{old}\",\n        ),\n    ),\n)\n"
        )
    );
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_package_that_cannot_be_added_changes_nothing() {
    let remotes = Remotes::new("not_added");
    let b = manifest("b", "1.0.0", "");
    let several = [
        ("lib/a/package.hon", &*manifest("a", "1.0.0", "")),
        ("lib/a/src/number.hype", &*number("1")),
        ("b/package.hon", &*b),
        ("b/src/number.hype", &*number("2")),
    ];
    remotes.release("several", "v1.0.0", &several);
    remotes.release(
        "wrong",
        "v1.5.0",
        &[("package.hon", &b), ("src/b.hype", "")],
    );
    let commit = remotes.commit("untagged", &[("package.hon", &b), ("src/b.hype", "")]);
    let alone = "Package(name: \"mona.app\")\n";
    remotes.write(&[("app/package.hon", alone), ("app/src/main.hype", "")]);
    let refused = |args: &[&str], fetched: &str, message: &str| {
        let fetching = if fetched.is_empty() {
            String::new()
        } else {
            format!("fetching `https://example.org/{fetched}\n")
        };
        assert_eq!(
            remotes.hype_in("app", &[&["add"], args].concat()),
            gave(1, "", &format!("{fetching}package.hon: error: {message}\n"))
        );
        assert_eq!(remotes.read("app/package.hon"), alone);
    };
    refused(
        &["https://example.org/several"],
        "several` v1.0.0",
        "`https://example.org/several` has several packages, and the command takes the folder of one\n\
         note: one is in `b`\nnote: one is in `lib/a`",
    );
    refused(
        &["https://example.org/several", "lib"],
        "several` v1.0.0",
        "`https://example.org/several` at v1.0.0 has no package in the folder `lib`",
    );
    // A label that is none is told before a repository is asked for anything.
    refused(
        &["https://example.org/none", "--as", "fn"],
        "",
        "`fn` is no name of a dependency: `--as` gives it one",
    );
    refused(
        &["https://example.org/none", "--as", "core"],
        "",
        "every package has `core` with no entry, and `std` by `std: Compiler`, and no other dependency is named so",
    );
    refused(
        &["https://example.org/untagged"],
        "",
        "`https://example.org/untagged` has no tag of a version, as `v1.4.0`: `--at` takes a commit",
    );
    refused(
        &["https://example.org/wrong"],
        "wrong` v1.5.0",
        "`mona.b` at v1.5.0 states the version 1.0.0",
    );
    // A folder that no manifest can name is none to take a package from.
    let odd = [
        ("${a}/package.hon", &*b),
        ("${a}/src/number.hype", ""),
        ("a${b/package.hon", &*b),
        ("a${b/src/number.hype", ""),
    ];
    remotes.release("odd", "v1.0.0", &odd);
    refused(
        &["https://example.org/odd"],
        "odd` v1.0.0",
        "`https://example.org/odd` at v1.0.0 is no package: it has no `package.hon`",
    );
    let beside = [&odd[..], &[("ok/package.hon", &*b), ("ok/src/a.hype", "")]].concat();
    remotes.release("beside", "v1.0.0", &beside);
    remotes.write(&[("taker/package.hon", "Package(name: \"mona.taker\")\n")]);
    let run = remotes.hype_in("taker", &["add", "https://example.org/beside"]);
    assert_eq!(
        run.stdout,
        "added b: mona.b v1.0.0 of `https://example.org/beside`\n"
    );
    assert!(remotes.read("taker/package.hon").contains("folder: \"ok\""));
    // What is wrong with the workspace of a repository is told of that file.
    remotes.release(
        "unlisted",
        "v1.0.0",
        &[("workspace.hon", "Workspace(members: 1)\n")],
    );
    let run = remotes.hype_in("app", &["add", "https://example.org/unlisted"]);
    let told = "https://example.org/unlisted/workspace.hon:1:20: error: ";
    assert!(run.stderr.contains(told), "{}", run.stderr);
    assert_eq!(remotes.read("app/package.hon"), alone);

    let run = remotes.hype_in(
        "app",
        &["add", "https://example.org/untagged", "--at", &commit.id],
    );
    let short = &commit.id[..12];
    assert_eq!(
        run.stdout,
        format!("added b: mona.b {short} of `https://example.org/untagged`\n")
    );
    let with_b = remotes.read("app/package.hon");
    assert_eq!(
        with_b,
        format!(
            "Package(\n    name: \"mona.app\",\n    dependencies: (\n        b: Git(\n            \
             url: \"https://example.org/untagged\",\n            name: \"mona.b\",\n            \
             at: Commit(\"{}\"),\n            hash: \"{}\",\n        ),\n    ),\n)\n",
            commit.id, commit.hash
        )
    );
    let run = remotes.hype_in("app", &["add", "https://example.org/none", "--as", "b"]);
    assert_eq!(
        run.stderr,
        "package.hon: error: another dependency has the name `b`: \
         `--as` gives this one its own\n"
    );
    assert_eq!(remotes.read("app/package.hon"), with_b);

    // The packages a repository has for others are those of its workspace.
    let listed = [
        &several[..],
        &[("workspace.hon", "Workspace(members: (a: \"lib/a\"))\n")],
    ]
    .concat();
    remotes.release("listed", "v1.0.0", &listed);
    let run = remotes.hype_in("app", &["add", "https://example.org/listed"]);
    assert_eq!(
        run.stdout,
        "added a: mona.a v1.0.0 of `https://example.org/listed`\n"
    );
    assert!(
        remotes
            .read("app/package.hon")
            .contains("folder: \"lib/a\"")
    );
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_adds_and_updates_for_its_members() {
    let remotes = Remotes::new("workspace");
    let release = |name: &str, version: &str, value: &str| {
        let manifest = manifest(name, version, "");
        let files = [
            ("package.hon", &*manifest),
            ("src/number.hype", &*number(value)),
        ];
        remotes.release(name, &format!("v{version}"), &files)
    };
    let a_1 = release("a", "1.0.0", "1");
    let b_1 = release("b", "1.0.0", "1");
    let c_1 = release("c", "1.0.0", "1");
    let commit = remotes.commit("d", &[("package.hon", &manifest("d", "1.0.0", ""))]);
    let d = format!(
        "Git(url: \"https://example.org/d\", name: \"mona.d\", at: Commit(\"{}\"), hash: \"{}\")",
        commit.id, commit.hash
    );
    remotes.write(&[
        (
            "workspace.hon",
            "Workspace(members: (app: \"app\", tool: \"tool\"))\n",
        ),
        ("app/package.hon", &app("", "")),
        ("app/src/main.hype", MAIN),
        ("tool/package.hon", "Package(name: \"mona.tool\")\n"),
        ("tool/src/tool.hype", ""),
    ]);
    let added = |folder: &str, args: &[&str], stdout: &str| {
        let run = remotes.hype_in(folder, args);
        assert_eq!(
            (run.end, &*run.stdout),
            (End::Status(0), stdout),
            "{}",
            run.stderr
        );
    };
    added(
        "",
        &["add", "https://example.org/a"],
        "added a: mona.a v1.0.0 of `https://example.org/a`\n",
    );
    // The workspace has it, by its own name for it.
    added(
        "app",
        &["add", "https://example.org/a", "--as", "x"],
        "added a: mona.a, as the workspace has it\n",
    );
    assert_eq!(
        remotes.read("app/package.hon"),
        "Package(\n    name: \"mona.app\",\n    dependencies: (a: Workspace),\n)\n"
    );
    assert_eq!(remotes.hype_in("app", &["run"]).end, End::Status(1));

    let list = |a: (&str, &str), b: (&str, &str)| {
        format!(
            "Workspace(\n    members: (app: \"app\", tool: \"tool\"),\n    dependencies: (\n        \
             // First.\n        a: {},\n        b: {},\n        d: {d},\n    ),\n    pins: (c: {}),\n)\n",
            entry("a", a.0, a.1),
            entry("b", b.0, b.1),
            entry("c", "v1.0.0", &c_1),
        )
    };
    let tool = |a: (&str, &str)| {
        format!(
            "Package(name: \"mona.tool\", dependencies: (own: {}))\n",
            entry("a", a.0, a.1)
        )
    };
    // As `fmt` has them.
    let holds = |workspace: &str, tool: &str| {
        remotes.write(&[
            ("formatted/workspace.hon", workspace),
            ("formatted/app/package.hon", &app("", "")),
            ("formatted/app/src/a.hype", ""),
            ("formatted/tool/package.hon", tool),
            ("formatted/tool/src/a.hype", ""),
        ]);
        remotes.hype(&["fmt", "formatted"]);
        for path in ["workspace.hon", "tool/package.hon"] {
            assert_eq!(
                remotes.read(path),
                remotes.read(&format!("formatted/{path}"))
            );
        }
    };
    let (old_a, old_b) = (("v1.0.0", &*a_1), ("v1.0.0", &*b_1));
    remotes.write(&[
        ("workspace.hon", &list(old_a, old_b)),
        ("tool/package.hon", &tool(old_a)),
    ]);
    assert_eq!(remotes.hype(&["fmt"]).end, End::Status(0));
    let a_2 = release("a", "1.2.0", "2");
    let b_2 = release("b", "2.0.0", "2");
    release("c", "2.0.0", "2");
    let (new_a, new_b) = (("v1.2.0", &*a_2), ("v2.0.0", &*b_2));

    assert_eq!(
        remotes.hype(&["update", "b"]),
        gave(
            0,
            "workspace.hon: b v1.0.0 -> v2.0.0 of `https://example.org/b`\n",
            "fetching `https://example.org/b` v2.0.0\nfetching `https://example.org/c` v1.0.0\n"
        )
    );
    holds(&list(old_a, new_b), &tool(old_a));
    let stays = format!(
        "workspace.hon: d stays at the commit {}\nworkspace.hon: the pin of c stays\n",
        &commit.id[..12]
    );
    // From a member's folder, every file of the workspace.
    let run = remotes.hype_in("app", &["update"]);
    let up = |line: &str| line.replace("workspace.hon", "../workspace.hon");
    assert_eq!(
        (run.end, run.stdout, run.stderr),
        (
            End::Status(0),
            String::from(
                "../workspace.hon: a v1.0.0 -> v1.2.0 of `https://example.org/a`\n\
                 ../tool/package.hon: own v1.0.0 -> v1.2.0 of `https://example.org/a`\n"
            ),
            format!("fetching `https://example.org/a` v1.2.0\n{}", up(&stays)),
        )
    );
    holds(&list(new_a, new_b), &tool(new_a));
    assert_eq!(
        remotes.hype(&["update"]),
        gave(
            0,
            "",
            &format!("{stays}no dependency has a newer version\n")
        )
    );
    assert_eq!(
        remotes.hype(&["update", "json"]),
        gave(
            1,
            "",
            "workspace.hon: error: no dependency has the name `json`\n"
        )
    );

    // A name of the workspace is no member's own, nor the other way.
    for (folder, label) in [("", "own"), ("app", "d")] {
        let run = remotes.hype_in(folder, &["add", "https://example.org/c", "--as", label]);
        let taken = format!(
            "error: another dependency has the name `{label}`: `--as` gives this one its own\n"
        );
        assert!(run.stderr.ends_with(&taken), "{}", run.stderr);
    }
    holds(&list(new_a, new_b), &tool(new_a));

    // A newest version that is none, or of another package: nothing is written.
    remotes.release(
        "b",
        "v3.0.0",
        &[("package.hon", &manifest("b", "2.9.0", ""))],
    );
    release("a", "1.3.0", "3");
    let run = remotes.hype(&["update"]);
    assert_eq!(run.end, End::Status(1));
    assert!(
        run.stderr
            .ends_with("workspace.hon: error: `mona.b` at v3.0.0 states the version 2.9.0\n"),
        "{}",
        run.stderr
    );
    remotes.release(
        "b",
        "v3.0.0",
        &[("package.hon", &manifest("e", "3.0.0", ""))],
    );
    let run = remotes.hype(&["update", "b"]);
    assert_eq!(run.end, End::Status(1));
    holds(&list(new_a, new_b), &tool(new_a));
}

/// How a program anywhere comes to the library: the repository as it is, at the tag its version says.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_library_is_added_to_a_program_in_a_folder_of_its_own() {
    let remotes = Remotes::new("library");
    let folder = remotes.root.join("remotes/hype");
    copy_library(&folder.join("library"));
    // By which one package of the library names another.
    fs::copy(
        repository().join("workspace.hon"),
        folder.join("workspace.hon"),
    )
    .unwrap();
    let version_of = |package: &str| {
        let manifest = remotes.read(&format!("remotes/hype/library/{package}/package.hon"));
        let (_, version) = manifest.split_once("version: \"").unwrap();
        version.split_once('"').unwrap().0.to_owned()
    };
    let version = version_of("crypto");
    assert_eq!(version_of("tls"), version);
    remotes.git(&folder, &["init", "--quiet", "--initial-branch=main"]);
    remotes.git(&folder, &["add", "--all"]);
    remotes.git(&folder, &["commit", "--quiet", "-m", "x"]);
    remotes.git(&folder, &["tag", &format!("v{version}")]);

    remotes.write(&[(
        "app/package.hon",
        "Package(name: \"mona.app\", dependencies: (std: Compiler))\n",
    )]);
    // Those that every package has are the compiler's.
    let refused = remotes.hype_in("app", &["add", "https://example.org/hype", "library/std"]);
    assert_eq!(refused.end, End::Status(1));
    let says = "every package has `core` with no entry, and `std` by `std: Compiler`";
    assert!(refused.stderr.contains(says), "{}", refused.stderr);

    let run = remotes.hype_in(
        "app",
        &["add", "https://example.org/hype", "library/crypto"],
    );
    assert_eq!(
        run,
        gave(
            0,
            &format!("added crypto: hype.crypto v{version} of `https://example.org/hype`\n"),
            &format!("fetching `https://example.org/hype` v{version}\n")
        )
    );
    remotes.write(&[(
        "app/src/main.hype",
        "use crypto.sha256.sum256\nuse std.out.Out\n\nfn main{Out}() {\n    Out.print(sum256(\"abc\".as_bytes())[0])\n}\n",
    )]);
    // Its keys come of `Random`, which the program allows it, whatever it calls of it.
    let refused = remotes.hype_in("app", &["run"]);
    assert_eq!(refused.end, End::Status(1));
    let grant = "allow_effects: (Random: [\"hype.crypto\"])";
    let told = "    allow_effects: (\n        Random: [\"hype.crypto\"],\n    ),\n";
    assert!(refused.stderr.contains(told), "{}", refused.stderr);
    let added = remotes.read("app/package.hon");
    remotes.write(&[("app/package.hon", &with_field(&added, grant))]);
    // The first byte of FIPS 180-4's example, `ba7816bf…`.
    assert_eq!(remotes.hype_in("app", &["run"]), gave(0, "186\n", ""));

    // What it does is told as it is added, with what the file has already.
    let run = remotes.hype_in("app", &["add", "https://example.org/hype", "library/tls"]);
    assert_eq!(run.end, End::Status(0));
    assert_eq!(
        run.stdout,
        format!("added tls: hype.tls v{version} of `https://example.org/hype`\n")
    );
    let told: Vec<_> = run
        .stderr
        .lines()
        .filter(|line| !line.starts_with("note: "))
        .collect();
    let fetching = format!("fetching `https://example.org/hype` v{version}");
    let missing = MISSING
        .trim_end()
        .replace("app/package.hon: error", "package.hon: warning");
    assert_eq!(
        told,
        [
            &*fetching,
            &*missing,
            "    allow_unsafe: [\"hype.tls\"],",
            "    allow_effects: (",
            "        Random: [\"hype.crypto\", \"hype.tls\"],",
            "        Clock: [\"hype.tls\"],",
            "        Fs: [\"hype.tls\"],",
            "        Net: [\"hype.tls\"],",
            "        Tasks: [\"hype.tls\"],",
            "    ),",
        ]
    );
    remotes.write(&[(
        "app/src/main.hype",
        "use std.out.Out\nuse tls.server_name.ServerName\n\nfn main{Out}() {\n    let name = ServerName.parse(\"example.com.\") catch _ { return }\n    Out.print(name)\n}\n",
    )]);
    // It asks two of the systems, reads the list of the third, and connects.
    let refused = remotes.hype_in("app", &["run"]);
    assert_eq!(refused.end, End::Status(1));
    let grant = "allow_unsafe: [\"hype.tls\"]";
    assert!(refused.stderr.contains(grant), "{}", refused.stderr);
    let mut effects = String::from("[\"hype.crypto\", \"hype.tls\"]");
    for effect in ["Clock", "Fs", "Net", "Tasks"] {
        let grant = format!("{effect}: [\"hype.tls\"]");
        assert!(refused.stderr.contains(&grant), "{}", refused.stderr);
        write!(effects, ", {grant}").unwrap();
    }
    let grants = remotes
        .read("app/package.hon")
        .replace("[\"hype.crypto\"]", &effects);
    remotes.write(&[("app/package.hon", &with_field(&grants, grant))]);
    assert_eq!(
        remotes.hype_in("app", &["run"]),
        gave(0, "example.com\n", "")
    );
}
