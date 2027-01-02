//! Files that packages name by address and hash, which the compiler in Hype alone fetches, by `curl`. They come from a server on this
//! machine, so no test needs a network.

use std::fs;
use std::io::{BufRead as _, BufReader, ErrorKind};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use harness::{remove_folder, repository, sha256};

use crate::SCRATCH;
use crate::cache::give_library;
use crate::compiler::COMPILER;
use crate::host::{HOST, WINDOWS, executable_name};
use crate::releases::{Remotes, entry, hex};
use crate::run::{End, Run, ended, gave, printed, spawn};
use crate::running::Running;

/// Of a server named `localhost`, by its own word, from 2000 to 2100.
const CERTIFICATE: &str = "\
-----BEGIN CERTIFICATE-----
MIIBmjCCAT+gAwIBAgIUeL7Qc2+EbKcwGqv+Sbd6eBfVd1UwCgYIKoZIzj0EAwIw
FDESMBAGA1UEAwwJaHlwZSB0ZXN0MCAXDTAwMDEwMTAwMDAwMFoYDzIxMDAwMTAx
MDAwMDAwWjAUMRIwEAYDVQQDDAloeXBlIHRlc3QwWTATBgcqhkjOPQIBBggqhkjO
PQMBBwNCAAQEDfpGQqC0uldjoE4Tes1iLjXOc7ObaIU3e4kmY2GAQVL3NING+iqI
+DAK8g5MV9AlrOd7p3ttPAjrk3+Iqu5Lo20wazAdBgNVHQ4EFgQUkIPgJ8IvoV6R
CRSHFLkIlD21txowFAYDVR0RBA0wC4IJbG9jYWxob3N0MA8GA1UdEwEB/wQFMAMB
Af8wEwYDVR0lBAwwCgYIKwYBBQUHAwEwDgYDVR0PAQH/BAQDAgKEMAoGCCqGSM49
BAMCA0kAMEYCIQDMCveRmQ30NQt97H/MyxI8zZkfTZYI3jc0MtReKsXyOQIhAIps
rmxvjVxMvAnpkla3yVIfytNP3iJcO4bmqArHwcI6
-----END CERTIFICATE-----
";

/// Its key, which is no secret.
const KEY: &str = "\
-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgrNUoeCX7HyBVNGvx
Z/nJUY6SCcKs5CC8j8rUV7i2nsOhRANCAAQEDfpGQqC0uldjoE4Tes1iLjXOc7Ob
aIU3e4kmY2GAQVL3NING+iqI+DAK8g5MV9AlrOd7p3ttPAjrk3+Iqu5L
-----END PRIVATE KEY-----
";

/// The server's executable.
static PROGRAM: LazyLock<PathBuf> = LazyLock::new(|| {
    let program = SCRATCH
        .folder("files/server", &[])
        .join(executable_name("server", *HOST));
    let args = [
        "build",
        "--output",
        program.to_str().unwrap(),
        "tests/peers/file_server",
    ];
    let run = ended(Command::new(&*COMPILER).args(args), &repository());
    assert_eq!(run, printed(""));
    program
});

/// A server by `https`, and who asks it.
struct Server {
    /// Holds its answers, a cache and the packages of a test.
    root: PathBuf,
    address: String,
    running: Option<Running>,
}

/// An answer that has all of a file.
fn whole(text: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{text}",
        text.len()
    )
}

fn hash(text: &str) -> String {
    format!("sha256:{}", hex(&sha256::digest(text.as_bytes())))
}

/// A target that this machine is not, of another system.
fn other_target() -> &'static str {
    if *HOST == WINDOWS {
        "x86_64-linux"
    } else {
        WINDOWS
    }
}

impl Server {
    /// A new one for the test `group`, which gives each of `answers` by its name.
    fn new(group: &str, answers: &[(&str, &str)]) -> Self {
        let root = SCRATCH.folder(&format!("files/{group}"), &[]);
        let certificate = root.join("certificate");
        let slashes = certificate.to_str().unwrap().replace('\\', "/");
        // Windows asks a certificate's issuer whether it still holds, which this one has nobody for.
        let config = format!("cacert = \"{slashes}\"\nssl-no-revoke\nnoproxy = \"*\"\n");
        let mut server = Self {
            root,
            address: String::new(),
            running: None,
        };
        server.write(&[
            ("certificate", CERTIFICATE),
            ("key", KEY),
            ("person/.curlrc", &config),
        ]);
        for (name, answer) in answers {
            server.write(&[(&format!("answers/{name}"), answer)]);
        }
        give_library(&server.root.join("cache"));
        let mut command = Command::new(&*PROGRAM);
        command
            .args(["certificate", "key", "answers"])
            .current_dir(&server.root);
        let mut running = spawn(command.stdout(Stdio::piped())).unwrap();
        let mut port = String::new();
        let mut lines = BufReader::new(running.take_stdout().unwrap());
        lines.read_line(&mut port).unwrap();
        server.address = format!("https://localhost:{}", port.trim());
        server.running = Some(running);
        server
    }

    fn stop(&mut self) {
        if let Some(mut running) = self.running.take() {
            running.kill();
            running.wait();
        }
    }

    fn write(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = self.root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&*COMPILER);
        command
            .args(args)
            .env("CURL_HOME", self.root.join("person"))
            .env("HYPE_CACHE", self.root.join("cache"));
        command
    }

    fn hype(&self, args: &[&str]) -> Run {
        ended(&mut self.command(args), &self.root)
    }

    /// As `hype`, where no program is found.
    fn hype_alone(&self, args: &[&str]) -> Run {
        ended(self.command(args).env("PATH", ""), &self.root)
    }

    /// An entry of `files` for the answer `from`, whose file is to hold `text`.
    fn file(&self, target: &str, name: &str, from: &str, text: &str) -> String {
        let (address, hash) = (&self.address, hash(text));
        format!(
            "File(target: \"{target}\", name: \"{name}\", url: \"{address}/{from}\", hash: \"{hash}\")"
        )
    }

    fn fetching(&self, from: &str) -> String {
        format!("fetching `{}/{from}`\n", self.address)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The manifest of the package `mona.<name>` with `files`.
fn with_files(name: &str, files: &[String]) -> String {
    let files = files.join(",\n");
    format!(
        "Package(\n    name: \"mona.{name}\",\n    has_unsafe: true,\n    files: [\n{files}\n],\n)\n"
    )
}

/// That of a program which depends on packages in the folders beside it.
fn app(name: &str, folders: &[&str]) -> String {
    let places: Vec<String> = folders
        .iter()
        .map(|it| format!("{it}: Path(\"../{it}\")"))
        .collect();
    let allowed: Vec<String> = folders.iter().map(|it| format!("\"mona.{it}\"")).collect();
    format!(
        "Package(name: \"mona.{name}\", dependencies: (std: Compiler, {}), allow_unsafe: [{}])\n",
        places.join(", "),
        allowed.join(", ")
    )
}

/// A program that prints what the file at `path` holds.
fn printing(path: &str) -> String {
    format!(
        "use std.fs.Fs\nuse std.out.Out\n\nfn main{{Fs, Out}}(heap: Heap) {{\n    \
         Out.print(Fs.read_text(heap, \"{path}\") catch why {{ panic(\"${{why}}\") }})\n}}\n"
    )
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_of_a_package_lies_beside_the_executable() {
    let mut server = Server::new(
        "beside",
        &[("here", &whole("hello")), ("there", &whole("other"))],
    );
    let host = *HOST;
    let beside = format!("app/build/{host}/lib.so");
    let files = [
        server.file(host, "lib.so", "here", "hello"),
        server.file(other_target(), "lib.so", "there", "other"),
    ];
    server.write(&[
        ("lib/package.hon", &with_files("lib", &files)),
        ("lib/src/lib.hype", ""),
        ("app/package.hon", &app("app", &["lib"])),
        ("app/src/main.hype", &printing(&beside)),
    ]);
    // What makes no executable asks for none.
    assert_eq!(server.hype_alone(&["check", "app"]), printed(""));
    assert!(!server.root.join("cache/files").exists());
    assert_eq!(
        server.hype(&["run", "app"]),
        gave(0, "hello\n", &server.fetching("here"))
    );
    let kept = server.root.join("cache/files").join(&hash("hello")[7..]);
    assert_eq!(fs::read_to_string(&kept).unwrap(), "hello");
    assert_eq!(
        server.hype(&["build", "--target", other_target(), "app"]),
        gave(0, "", &server.fetching("there"))
    );
    let other = server
        .root
        .join("app/build")
        .join(other_target())
        .join("lib.so");
    assert_eq!(fs::read_to_string(other).unwrap(), "other");

    // Nothing is asked of the network again, also where the file that lay there is another, or is gone.
    server.stop();
    let path = server.root.join(&beside);
    let written = || fs::metadata(&path).unwrap().modified().unwrap();
    let first = written();
    assert_eq!(server.hype_alone(&["run", "app"]), printed("hello\n"));
    assert_eq!(
        server.hype_alone(&["build", "--verify", "app"]),
        printed("")
    );
    assert_eq!(written(), first, "the same bytes are left alone");
    fs::write(&path, "wrong").unwrap();
    assert_eq!(server.hype_alone(&["run", "app"]), printed("hello\n"));
    fs::remove_file(&path).unwrap();
    assert_eq!(server.hype_alone(&["build", "app"]), printed(""));
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello");

    // One that is kept is held to its hash, and one that is not there needs its address.
    fs::remove_file(&path).unwrap();
    fs::write(&kept, "jello").unwrap();
    let changed = server.hype_alone(&["build", "app"]);
    assert_eq!(changed.end, End::Status(1));
    let shown = kept.to_str().unwrap().replace('\\', "/");
    assert!(
        changed.stderr.ends_with(&format!(
            "{}: error: this is not what was fetched: once it is gone it is fetched again\n",
            shown.rsplit_once("files/").unwrap().1
        )),
        "{}",
        changed.stderr
    );
    fs::remove_file(&kept).unwrap();
    assert_eq!(
        server.hype_alone(&["build", "app"]),
        gave(
            1,
            "",
            "error: no `curl` in the folders of `PATH`: a file that a package names is fetched by it\n"
        )
    );
    let refused = server.hype(&["build", "app"]);
    assert_eq!(refused.end, End::Status(1));
    let start = format!(
        "{}lib/package.hon: error: `{}/here` is not fetched\nnote: curl: (7) ",
        server.fetching("here"),
        server.address
    );
    assert!(refused.stderr.starts_with(&start), "{}", refused.stderr);
    assert!(!path.exists());
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_that_cannot_be_used_says_why() {
    let plain = TcpListener::bind("127.0.0.1:0").unwrap();
    plain.set_nonblocking(true).unwrap();
    let to_plain = format!(
        "HTTP/1.1 302 Found\r\nLocation: http://{}/a\r\nContent-Length: 0\r\n\r\n",
        plain.local_addr().unwrap()
    );
    let server = Server::new(
        "refused",
        &[
            ("other", &whole("jello")),
            ("plain", &to_plain),
            (
                "moved",
                "HTTP/1.1 302 Found\r\nLocation: /right\r\nContent-Length: 0\r\n\r\n",
            ),
            ("right", &whole("hello")),
            (
                "large",
                "HTTP/1.1 200 OK\r\nContent-Length: 268435457\r\n\r\nhello",
            ),
            ("short", "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nhello"),
            (
                "gone",
                "HTTP/1.1 404 Not Found\r\nContent-Length: 5\r\n\r\nhello",
            ),
        ],
    );
    let build = |from: &str| {
        let files = [server.file(*HOST, "lib.so", from, "hello")];
        server.write(&[
            ("app/package.hon", &with_files("app", &files)),
            ("app/src/main.hype", "fn main() { }\n"),
        ]);
        server.hype(&["build", "app"])
    };
    let begins = |from: &str| {
        format!(
            "{}app/package.hon: error: `{}/{from}` ",
            server.fetching(from),
            server.address
        )
    };
    let other = format!(
        "is another file than is stated\nnote: its hash is {}\nnote: and not {}\n",
        hash("jello"),
        hash("hello")
    );
    assert_eq!(
        build("other"),
        gave(1, "", &format!("{}{other}", begins("other")))
    );
    assert_eq!(
        build("large"),
        gave(
            1,
            "",
            &format!("{}is larger than 256 MiB\n", begins("large"))
        )
    );
    // The words are those of `curl`, its numbers the same for all.
    for (from, number) in [("plain", 1), ("short", 18), ("gone", 22)] {
        let run = build(from);
        assert_eq!(run.end, End::Status(1), "{from}");
        let start = format!("{}is not fetched\nnote: curl: ({number}) ", begins(from));
        assert!(run.stderr.starts_with(&start), "{}", run.stderr);
    }
    assert_eq!(
        plain.accept().unwrap_err().kind(),
        ErrorKind::WouldBlock,
        "nobody came by `http`"
    );
    assert!(!server.root.join("cache/files").exists());
    assert!(!server.root.join("app/build").join(*HOST).exists());
    assert_eq!(build("moved"), gave(0, "", &server.fetching("moved")));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_name_beside_an_executable_is_that_of_one_file() {
    let server = Server::new("names", &[("a", &whole("a")), ("b", &whole("b"))]);
    let host = *HOST;
    let file = |name: &str, from: &str| server.file(host, name, from, from);
    let program = executable_name("one", host);
    let debug = if cfg!(windows) {
        "one.pdb"
    } else if cfg!(target_os = "macos") {
        "one.dSYM"
    } else {
        "one.debug"
    };
    let member = |name: &str, on: &str| {
        format!("Package(name: \"mona.{name}\", dependencies: ({on}: Path(\"../{on}\")))\n")
    };
    server.write(&[
        (
            "all/workspace.hon",
            "Workspace(members: (one: \"one\", two: \"two\", same: \"same\"), allow_unsafe: [\"mona.a\", \"mona.b\"])\n",
        ),
        (
            "all/a/package.hon",
            &with_files("a", &[file("lib.so", "a")]),
        ),
        (
            "all/b/package.hon",
            &with_files("b", &[file("lib.so", "b")]),
        ),
        ("all/a/src/a.hype", ""),
        ("all/b/src/b.hype", ""),
        ("all/one/package.hon", &member("one", "a")),
        ("all/one/src/main.hype", "fn main() { }\n"),
        ("all/two/package.hon", &member("two", "b")),
        ("all/two/src/main.hype", "fn main() { }\n"),
        ("all/same/package.hon", &member("same", "a")),
        ("all/same/src/main.hype", "fn main() { }\n"),
        (
            "both/package.hon",
            &app("both", &["all/a", "all/b"])
                .replace("all/a:", "a:")
                .replace("all/b:", "b:")
                .replace("mona.all/", "mona."),
        ),
        ("both/src/main.hype", "fn main() { }\n"),
    ]);
    let twice = |by: &str, other: &str| {
        format!(
            "{by}/package.hon: error: `lib.so` and `lib.so` of `{other}/package.hon` would be one file beside the executable\n"
        )
    };
    // Of one program nothing is fetched, as it is known before. Of two in one folder the first is written.
    assert_eq!(
        server.hype(&["build", "both"]),
        gave(1, "", &twice("all/b", "all/a"))
    );
    let told = server.fetching("a") + &twice("all/b", "all/a");
    assert_eq!(server.hype(&["build", "all"]), gave(1, "", &told));
    // Each alone has its own there, whichever was there before.
    let beside = server.root.join("all/build").join(host).join("lib.so");
    let lies = || fs::read_to_string(&beside).unwrap();
    for (folder, told, text) in [
        ("all/two", server.fetching("b"), "b"),
        ("all/one", String::new(), "a"),
        ("all/same", String::new(), "a"),
        ("all/two", String::new(), "b"),
    ] {
        assert_eq!(
            server.hype(&["run", folder]),
            gave(0, "", &told),
            "{folder}"
        );
        assert_eq!(lies(), text, "{folder}");
    }
    for name in [&*program, debug] {
        server.write(&[("all/a/package.hon", &with_files("a", &[file(name, "a")]))]);
        let told = format!(
            "all/a/package.hon: error: an executable, or what a debugger reads of one, has the name of the file `{name}` beside it\n"
        );
        assert_eq!(server.hype(&["build", "all/one"]), gave(1, "", &told));
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_tests_of_a_package_find_its_file() {
    let server = Server::new("tests", &[("a", &whole("a"))]);
    let beside = format!("build/{}/lib.so", *HOST);
    let manifest = with_files("lib", &[server.file(*HOST, "lib.so", "a", "a")]).replace(
        "    has_unsafe",
        "    dependencies: (std: Compiler),\n    has_unsafe",
    );
    let module = format!(
        "use std.bench.Bench\nuse std.fs.Fs\n\ntest \"it is there\" fn{{Fs}}(heap: Heap) {{ assert(Fs.read_text(heap, \"{beside}\")?.as_str() == \"a\") }}\n\
         bench \"it is timed\" fn{{Fs}}(bench: Bench) {{ bench.move().run(|| Fs.info(\"{beside}\") is Ok(_)).drop() }}\n"
    );
    server.write(&[
        ("lib/package.hon", &manifest),
        ("lib/src/lib.hype", &module),
    ]);
    let run = server.hype(&["test", "lib"]);
    assert_eq!(run.end, End::Status(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(run.stderr, server.fetching("a"));
    fs::remove_file(server.root.join("lib").join(&beside)).unwrap();
    for command in ["test", "bench"] {
        let run = server.hype_alone(&[command, "lib"]);
        assert_eq!(run.end, End::Status(0), "{}{}", run.stdout, run.stderr);
        assert_eq!(run.stderr, "");
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_names_files_too() {
    let server = Server::new("release", &[("a", &whole("a"))]);
    let remotes = Remotes::new("files");
    let manifest = with_files("a", &[server.file(*HOST, "lib.so", "a", "a")])
        .replace("    has_unsafe", "    version: \"1.0.0\",\n    has_unsafe");
    let hash = remotes.release(
        "a",
        "v1.0.0",
        &[("package.hon", &manifest), ("src/a.hype", "")],
    );
    let manifest = format!(
        "Package(name: \"mona.app\", dependencies: (std: Compiler, a: {}), allow_unsafe: [\"mona.a\"])\n",
        entry("a", "v1.0.0", &hash)
    );
    let beside = format!("app/build/{}/lib.so", *HOST);
    remotes.write(&[
        ("app/package.hon", &manifest),
        ("app/src/main.hype", &printing(&beside)),
    ]);
    let run = |args: &[&str]| {
        let mut command = remotes.command(&COMPILER);
        ended(
            command
                .args(args)
                .env("CURL_HOME", server.root.join("person")),
            &remotes.root,
        )
    };
    let fetching = format!(
        "fetching `https://example.org/a` v1.0.0\n{}",
        server.fetching("a")
    );
    assert_eq!(run(&["run", "app"]), gave(0, "a\n", &fetching));
    remove_folder(&remotes.root.join("app/build"));
    assert_eq!(run(&["run", "app"]), printed("a\n"));
}
