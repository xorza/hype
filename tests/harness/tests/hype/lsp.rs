//! Whole conversations of an editor with `hype lsp`, which the compiler in Hype alone has. What each answer
//! is made of is tested in its packages, `ide` and `lsp`.

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use harness::{Mutator, Suite, repository, side_by_side};

use crate::SCRATCH;
use crate::compared::cases;
use crate::compiler::COMPILER;
use crate::run::{End, fed};

fn frame(message: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{message}", message.len())
}

/// Sends `messages` from the folder `folder`, and gives what the server says and how it ends.
fn talk(folder: &Path, messages: &[&str]) -> (Vec<String>, End) {
    let input: String = messages.iter().map(|message| frame(message)).collect();
    let run = fed(
        Command::new(&*COMPILER)
            .arg("lsp")
            .env("HYPE_CACHE", &*CACHE),
        folder,
        input.as_bytes(),
    );
    assert_eq!(run.stderr, "");
    let mut said = Vec::new();
    let mut rest = &*run.stdout;
    while !rest.is_empty() {
        let (header, after) = rest.split_once("\r\n\r\n").unwrap();
        let len = header.strip_prefix("Content-Length: ").unwrap();
        let (message, after) = after.split_at(len.parse().unwrap());
        said.push(String::from(message));
        rest = after;
    }
    (said, run.end)
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_editor_opens_a_file_formats_it_and_leaves() {
    // On no disk, so its errors are told at once and not once nothing waits.
    let start = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"capabilities":{}}}"#;
    let open = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"untitled:a.hype","languageId":"hype","version":1,"text":"fn a( ) { }\n"}}}"#;
    let format = r#"{"jsonrpc":"2.0","id":"f","method":"textDocument/formatting","params":{"textDocument":{"uri":"untitled:a.hype"},"options":{}}}"#;
    let shutdown = r#"{"jsonrpc":"2.0","id":1,"method":"shutdown"}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;
    let (said, end) = talk(&repository(), &[start, open, format, shutdown, exit]);
    assert_eq!(end, End::Status(0));
    assert!(said[0].starts_with(r#"{"jsonrpc":"2.0","id":0,"result":{"capabilities":{"#));
    assert_eq!(
        said[1..],
        [
            r#"{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":"untitled:a.hype","version":1,"diagnostics":[]}}"#,
            r#"{"jsonrpc":"2.0","id":"f","result":[{"range":{"start":{"line":0,"character":0},"end":{"line":1,"character":0}},"newText":"fn a() { }\n"}]}"#,
            r#"{"jsonrpc":"2.0","id":1,"result":null}"#,
        ]
    );
    // An editor that is gone ends the server, and it says so.
    assert_eq!(talk(&repository(), &[start]).1, End::Status(1));
}

/// `text` as a string of JSON has it.
fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            c if c.is_control() => write!(quoted, "\\u{:04x}", u32::from(c)).unwrap(),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The request `kind` about a place in the file `uri`.
fn asked(kind: &str, uri: &str, line: usize, character: usize) -> String {
    format!(
        r#"{{"id":1,"method":"textDocument/{kind}","params":{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{line},"character":{character}}},"context":{{"includeDeclaration":true}},"newName":"other","range":{{"start":{{"line":0,"character":0}},"end":{{"line":{line},"character":{character}}}}}}}}}"#
    )
}

/// A notice of the file `path` of `folder`, which is told of by its text.
pub(crate) fn opened(folder: &Path, path: &str, text: &str) -> String {
    let (uri, text) = (uri(&folder.join(path)), quoted(text));
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"hype","version":1,"text":{text}}}}}}}"#
    )
}

/// A notice that the open file `uri` has another text.
pub(crate) fn changed(uri: &str, version: usize, text: &str) -> String {
    let text = quoted(text);
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}","version":{version}}},"contentChanges":[{{"text":{text}}}]}}}}"#
    )
}

/// That another tool wrote a file.
fn written(uri: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","method":"workspace/didChangeWatchedFiles","params":{{"changes":[{{"uri":"{uri}","type":2}}]}}}}"#
    )
}

/// As the server writes it, but for what a folder of a test's has none of.
pub(crate) fn uri(path: &Path) -> String {
    let path = path.to_str().unwrap().replace('\\', "/");
    format!(
        "file://{}{path}",
        if path.starts_with('/') { "" } else { "/" }
    )
}

/// An error in one line: the line, where it starts and ends there, all from 0, and the message.
type Wrong<'text> = (u32, u32, u32, &'text str);

/// The errors of a file as the server tells them: each is its line, where it starts and ends in it, and what
/// it says.
fn told(uri: &str, version: Option<u32>, errors: &[Wrong<'_>]) -> String {
    let errors: Vec<String> = errors
        .iter()
        .map(|(line, start, end, message)| {
            format!(
                r#"{{"range":{{"start":{{"line":{line},"character":{start}}},"end":{{"line":{line},"character":{end}}}}},"severity":1,"source":"hype","message":"{message}"}}"#
            )
        })
        .collect();
    let version = version.map_or_else(String::new, |version| format!(r#","version":{version}"#));
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{uri}"{version},"diagnostics":[{}]}}}}"#,
        errors.join(","),
    )
}

/// A cache with nothing in it, to which the servers write `core` alone.
static CACHE: LazyLock<PathBuf> = LazyLock::new(|| SCRATCH.folder("lsp/cache", &[]));

/// How long a server has for one message: many times what the slowest takes on a machine that runs
/// every other test beside it.
const WAIT_MAX: Duration = Duration::from_secs(60);

/// A server that has started, with its input open. It is stopped with the test that has it.
pub(crate) struct Server {
    child: Child,
    input: Option<ChildStdin>,
    said: Receiver<String>,
    reader: Option<JoinHandle<()>>,
}

impl Server {
    pub(crate) fn start() -> Self {
        Self::with(&CACHE, "{}")
    }

    /// One of an editor that is able to do `workspace`, an object of its capabilities.
    fn with(cache: &Path, workspace: &str) -> Self {
        let mut child = Command::new(&*COMPILER)
            .arg("lsp")
            .env("HYPE_CACHE", cache)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let (sender, said) = channel();
        let reader = thread::spawn(move || {
            while let Some(message) = read(&mut output) {
                if sender.send(message).is_err() {
                    return;
                }
            }
        });
        let mut server = Self {
            input: child.stdin.take(),
            child,
            said,
            reader: Some(reader),
        };
        server.send(&format!(
            r#"{{"jsonrpc":"2.0","id":0,"method":"initialize","params":{{"capabilities":{{"workspace":{workspace},"textDocument":{{"codeAction":{{"codeActionLiteralSupport":{{}},"dataSupport":true,"resolveSupport":{{"properties":["edit"]}}}}}}}}}}}}"#
        ));
        server.next();
        server
    }

    pub(crate) fn send(&mut self, message: &str) {
        let input = self.input.as_mut().unwrap();
        input.write_all(frame(message).as_bytes()).unwrap();
    }

    /// The next message, once it comes.
    pub(crate) fn next(&mut self) -> String {
        self.next_or_end().unwrap()
    }

    /// The next message, or `None` where the server ends before it.
    fn next_or_end(&mut self) -> Option<String> {
        match self.said.recv_timeout(WAIT_MAX) {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(reader) = self.reader.take() {
                    reader.join().unwrap();
                }
                None
            }
            Err(RecvTimeoutError::Timeout) => panic!("nothing is said in {WAIT_MAX:?}"),
        }
    }

    /// Ends its input, with nothing more said.
    fn end(mut self) {
        drop(self.input.take());
        assert_eq!(self.next_or_end(), None);
        assert_eq!(self.child.wait().unwrap().code(), Some(1));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // One that ended is no error.
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

/// The actions in an answer, as they are written.
pub(crate) fn actions(said: &str) -> impl Iterator<Item = &str> {
    const START: &str = r#"{"title":"#;
    let list = said
        .split_once(r#""result":["#)
        .map_or("", |(_, list)| list);
    let list = list.strip_suffix("]}").unwrap_or("");
    list.match_indices(START).map(move |(at, _)| {
        let action = &list[at..];
        let end = action[1..].find(START).unwrap_or(action.len());
        &action[..end]
    })
}

/// The next message of a server's output, or `None` at its end.
fn read(output: &mut BufReader<ChildStdout>) -> Option<String> {
    let mut header = String::new();
    if output.read_line(&mut header).unwrap() == 0 {
        return None;
    }
    let len = header.trim().strip_prefix("Content-Length: ").unwrap();
    let mut message = vec![0; len.parse().unwrap()];
    output.read_line(&mut header).unwrap();
    // Of a server that is stopped as it writes, no whole one comes.
    output.read_exact(&mut message).ok()?;
    Some(String::from_utf8(message).unwrap())
}

/// The path of a folder as the system names it, which is how the server does.
pub(crate) fn real(folder: &Path) -> PathBuf {
    let real = fs::canonicalize(folder).unwrap();
    PathBuf::from(real.to_str().unwrap().trim_start_matches(r"\\?\"))
}

/// Errors are of the whole workspace: of an open file by the text that is open, and of the others by what is
/// on the disk. The input stays open, so the server does not wait for its end to check.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_is_checked_while_its_files_are_open() {
    let files: [(&str, &[u8]); 5] = [
        ("workspace.hype", b"members = [\"app\", \"lib\"]\n"),
        ("lib/package.hype", b"name = \"t.lib\"\n"),
        ("lib/src/lib.hype", b"export fn one() -> u8 { 1 }\n"),
        (
            "app/package.hype",
            b"name = \"t.app\"\ndependencies = (lib: (path: \"../lib\"))\n",
        ),
        (
            "app/src/main.hype",
            b"use lib.lib.one\nfn main() { let x: u8 = one() }\n",
        ),
    ];
    let root = real(&SCRATCH.folder("lsp/workspace", &files));
    let mut server = Server::start();
    // The library is open with another result than on the disk, which `app` is wrong by.
    server.send(&opened(
        &root,
        "lib/src/lib.hype",
        "export fn one() -> bool { 1 }\n",
    ));
    let library = uri(&root.join("lib/src/lib.hype"));
    assert_eq!(
        server.next(),
        told(
            &library,
            Some(1),
            &[(0, 26, 27, "expected `bool`, found an integer")]
        )
    );
    let app = uri(&root.join("app/src/main.hype"));
    assert_eq!(
        server.next(),
        told(&app, None, &[(1, 24, 29, "expected `u8`, found `bool`")])
    );
    server.end();
}

/// Another tool changed a file since the program was read, and wrote a new one: a rename is of the files as they are,
/// whether the editor says that it tells of them or not, as it tells only of the folders it has open.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_name_is_changed_in_the_files_as_they_are() {
    let files: [(&str, &[u8]); 5] = [
        ("workspace.hype", b"members = [\"app\", \"lib\"]\n"),
        ("lib/package.hype", b"name = \"t.lib\"\n"),
        ("lib/src/lib.hype", b"export fn one() { }\n"),
        (
            "app/package.hype",
            b"name = \"t.app\"\ndependencies = (lib: (path: \"../lib\"))\n",
        ),
        (
            "app/src/main.hype",
            b"use lib.lib.one\nfn main() { one() }\n",
        ),
    ];
    for (folder, workspace) in [
        ("lsp/rename", "{}"),
        (
            "lsp/rename_told",
            r#"{"didChangeWatchedFiles":{"dynamicRegistration":true}}"#,
        ),
    ] {
        let root = real(&SCRATCH.folder(folder, &files));
        let mut server = Server::with(&CACHE, workspace);
        server.send(&opened(&root, "lib/src/lib.hype", "export fn one() { }\n"));
        let library = uri(&root.join("lib/src/lib.hype"));
        assert_eq!(server.next(), told(&library, Some(1), &[]));
        fs::write(
            root.join("app/src/main.hype"),
            "// One.\n\nuse lib.lib.one\nfn main() { one() }\n",
        )
        .unwrap();
        let two = root.join("app/src/two.hype");
        fs::write(&two, "use lib.lib.one\nfn two() { one() }\n").unwrap();
        server.send(&asked("rename", &library, 0, 11));
        let edit = |line: u32, start: u32| {
            let end = start + 3;
            format!(
                r#"{{"range":{{"start":{{"line":{line},"character":{start}}},"end":{{"line":{line},"character":{end}}}}},"newText":"other"}}"#
            )
        };
        let answer = server.next();
        let app = uri(&root.join("app/src/main.hype"));
        for (uri, edits) in [
            (&app, format!("{},{}", edit(2, 12), edit(3, 12))),
            (&uri(&two), format!("{},{}", edit(0, 12), edit(1, 11))),
            (&library, edit(0, 10)),
        ] {
            assert!(answer.contains(uri.as_str()), "{answer}");
            assert!(answer.contains(&format!("[{edits}]")), "{answer}");
        }
        server.end();
    }
}

/// A file may be open before its folder is there.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_is_found_once_its_folder_is_made() {
    let files: [(&str, &[u8]); 2] = [
        ("package.hype", b"name = \"t.app\"\n"),
        ("src/main.hype", b"fn main() { }\n"),
    ];
    let root = real(&SCRATCH.folder("lsp/missing", &files));
    let text = "export fn one() -> u8 { true }\n";
    let path = "src/new/one.hype";
    let one = uri(&root.join(path));
    let mut server = Server::start();
    server.send(&opened(&root, path, text));
    // By itself it is checked for its syntax alone.
    assert_eq!(server.next(), told(&one, Some(1), &[]));
    fs::create_dir(root.join("src/new")).unwrap();
    fs::write(root.join(path), text).unwrap();
    server.send(&format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didSave","params":{{"textDocument":{{"uri":"{one}"}}}}}}"#
    ));
    assert_eq!(
        server.next(),
        told(&one, Some(1), &[(0, 24, 28, "expected `u8`, found `bool`")])
    );
    server.end();
}

/// What `core` declares is found in a file of the cache, which the editor may open like any other.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_declaration_of_core_is_in_a_file_an_editor_opens() {
    let text = "use core.cmp.Ord\nfn f[T: Ord](a: &T) { }\n";
    let files: [(&str, &[u8]); 2] = [
        ("package.hype", b"name = \"t.app\"\n"),
        ("src/main.hype", text.as_bytes()),
    ];
    let root = real(&SCRATCH.folder("lsp/core", &files));
    let main = uri(&root.join("src/main.hype"));
    let cache = SCRATCH.folder("lsp/core_cache", &[]);
    let mut server = Server::with(&cache, "{}");
    server.send(&opened(&root, "src/main.hype", text));
    assert_eq!(server.next(), told(&main, Some(1), &[]));
    server.send(&asked("definition", &main, 1, 8));
    let answer = server.next();
    let (_, found) = answer.split_once("\"uri\":\"").unwrap();
    let (found, _) = found.split_once('"').unwrap();
    let kept = real(&cache.join("repositories"));
    let inner = found.strip_prefix(&*uri(&kept)).unwrap();
    // `/<hash>/src/cmp.hype`
    assert_eq!(inner.len(), 1 + 64 + "/src/cmp.hype".len(), "{inner}");
    assert!(inner.ends_with("/src/cmp.hype"), "{inner}");
    let held = fs::read_to_string(kept.join(&inner[1..])).unwrap();
    let source = repository().join("library/core/src/cmp.hype");
    assert_eq!(held, fs::read_to_string(source).unwrap());
    // Whoever takes the cache away finds it again once a program is read.
    fs::remove_dir_all(&kept).unwrap();
    server.send(&changed(&main, 2, &format!("{text}\n")));
    assert_eq!(server.next(), told(&main, Some(2), &[]));
    assert_eq!(fs::read_to_string(kept.join(&inner[1..])).unwrap(), held);
    // It is checked with its package, which has nothing wrong though nothing runs its tests.
    server.send(&opened(&kept, &inner[1..], &held));
    assert_eq!(server.next(), told(found, Some(1), &[]));
    server.end();
}

/// A cache that is no folder leaves no file of `core` to open, and what is wrong is told all the same.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_checked_with_no_cache() {
    let text = "use core.cmp.Ord\nfn f[T: Ord](a: &T) -> u8 { true }\n";
    let files: [(&str, &[u8]); 3] = [
        ("app/package.hype", b"name = \"t.app\"\n"),
        ("app/src/main.hype", text.as_bytes()),
        ("cache", b""),
    ];
    let folder = real(&SCRATCH.folder("lsp/no_cache", &files));
    let main = uri(&folder.join("app/src/main.hype"));
    let mut server = Server::with(&folder.join("cache"), "{}");
    server.send(&opened(&folder, "app/src/main.hype", text));
    let wrong = "expected `u8`, found `bool`";
    assert_eq!(server.next(), told(&main, Some(1), &[(1, 28, 32, wrong)]));
    server.send(&asked("definition", &main, 1, 8));
    assert_eq!(server.next(), r#"{"jsonrpc":"2.0","id":1,"result":[]}"#);
    server.end();
}

/// Of a release that is not in the cache the server says so, and asks no repository.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_that_is_not_kept_is_an_error_of_the_manifest() {
    let manifest = format!(
        "name = \"t.app\"\ndependencies = (a: (git: \"https://example.org/a\", name: \"mona.a\", tag: \"v1.0.0\", hash: \"h1:{}\"))\n",
        "0".repeat(64)
    );
    let files: [(&str, &[u8]); 2] = [
        ("package.hype", manifest.as_bytes()),
        ("src/main.hype", b"fn main() { }\n"),
    ];
    let root = real(&SCRATCH.folder("lsp/release", &files));
    let mut server = Server::start();
    server.send(&opened(&root, "src/main.hype", "fn main() { }\n"));
    let package = root.join("package.hype");
    let why = "`https://example.org/a` at v1.0.0 is not fetched: `hype check` fetches it";
    assert_eq!(server.next(), told(&uri(&package), None, &[(0, 0, 0, why)]));
    assert_eq!(
        server.next(),
        told(&uri(&root.join("src/main.hype")), Some(1), &[])
    );
    server.end();
}

/// What is wrong in a workspace's file is told once, where it stands, whether the file is open or not.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_errors_of_a_workspace_are_at_their_places() {
    // The syntax error is in the second case alone.
    let field = "a workspace has no key of this name";
    let comma = "expected `,` or `)`, found a number";
    let cases: [(&str, &[Wrong<'_>]); 2] = [
        ("members = [\"a\"]\n\nnope = 1\n", &[(2, 0, 4, field)]),
        (
            "members = [\"a\"]\n\noptions = (a: 1 2)\n",
            &[(2, 0, 7, field), (2, 16, 17, comma)],
        ),
    ];
    for (nth, (text, errors)) in cases.into_iter().enumerate() {
        let files: [(&str, &[u8]); 3] = [
            ("workspace.hype", text.as_bytes()),
            ("a/package.hype", b"name = \"t.a\"\n"),
            ("a/src/main.hype", b"fn main() { }\n"),
        ];
        let root = real(&SCRATCH.folder(&format!("lsp/wrong_workspace_{nth}"), &files));
        let workspace = uri(&root.join("workspace.hype"));
        let main = uri(&root.join("a/src/main.hype"));

        let mut server = Server::start();
        server.send(&opened(&root, "a/src/main.hype", "fn main() { }\n"));
        assert_eq!(server.next(), told(&workspace, None, errors));
        assert_eq!(server.next(), told(&main, Some(1), &[]));
        server.end();

        let mut server = Server::start();
        server.send(&opened(&root, "workspace.hype", text));
        assert_eq!(server.next(), told(&workspace, Some(1), errors));
        server.end();
    }
}

/// A module may have the name of a manifest, and is told of with its package.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_module_named_as_a_manifest_is_a_module() {
    let text = "export fn one() -> u8 { true }\n";
    let files: [(&str, &[u8]); 3] = [
        ("package.hype", b"name = \"t.app\"\n"),
        ("src/main.hype", b"fn main() { }\n"),
        ("src/deep/package.hype", text.as_bytes()),
    ];
    let root = real(&SCRATCH.folder("lsp/module", &files));
    let path = "src/deep/package.hype";
    let mut server = Server::start();
    server.send(&opened(&root, path, text));
    assert_eq!(
        server.next(),
        told(
            &uri(&root.join(path)),
            Some(1),
            &[(0, 24, 28, "expected `u8`, found `bool`")]
        )
    );
    server.end();
}

/// An editor has a file that is half written most of the time, so no text ends the server: each changed
/// copy of a case is checked to its end, which the error of a file beside it is told at. It is one of the
/// syntax, which is told whatever stops the check.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn no_text_of_a_file_ends_the_server() {
    const MUTANTS_PER_CASE: usize = 2;
    const QUESTIONS_PER_MUTANT: usize = 40;
    const KINDS: [&str; 14] = [
        "hover",
        "definition",
        "typeDefinition",
        "documentHighlight",
        "completion",
        "signatureHelp",
        "references",
        "prepareRename",
        "rename",
        "semanticTokens/full",
        "inlayHint",
        "documentSymbol",
        "foldingRange",
        "formatting",
    ];
    const SEED: u64 = 0x9e37_79b9_7f4a_7c15;
    // The packages of these are not found, so none of their modules is read.
    const UNREAD: [&str; 3] = [
        "err_dependencies",
        "err_dependency_ring",
        "err_workspace_nested",
    ];

    let folders: Vec<PathBuf> = [Suite::Check, Suite::Mir, Suite::Run]
        .into_iter()
        .flat_map(|suite| cases("lsp", &suite.corpus()))
        .map(|case| real(&case.folder))
        .filter(|folder| folder.join("src/main.hype").exists())
        .filter(|folder| !UNREAD.iter().any(|case| folder.ends_with(case)))
        .collect();
    assert!(!folders.is_empty());
    let picked_count = AtomicUsize::new(0);
    side_by_side(&folders, |nth, folder| {
        let main = folder.join("src/main.hype");
        let text = fs::read_to_string(&main).unwrap();
        let beside = folder.join("src/beside_it.hype");
        let mut mutator = Mutator::new(SEED ^ u64::try_from(nth).unwrap());
        let mut server = Server::start();
        for version in 1..=MUTANTS_PER_CASE {
            let mut mutant = text.clone();
            if version == 1 {
                mutator.mutate(&mut mutant);
            } else {
                mutator.edit_line(&mut mutant);
            }
            // Told each time, as each has it on another line.
            let line = version - 1;
            fs::write(&beside, format!("{}fn f() {{ ) }}\n", "\n".repeat(line))).unwrap();
            // A text that is the one before says nothing of the disk.
            server.send(&written(&uri(&beside)));
            server.send(&if version == 1 {
                opened(folder, "src/main.hype", &mutant)
            } else {
                changed(&uri(&main), version, &mutant)
            });
            for (nth, line) in mutant.lines().enumerate().take(QUESTIONS_PER_MUTANT) {
                let character = nth * 7 % (line.len() + 1);
                server.send(&asked(
                    KINDS[nth % KINDS.len()],
                    &uri(&main),
                    nth,
                    character,
                ));
            }
            // All that its every place lacks.
            server.send(&asked("codeAction", &uri(&main), mutant.lines().count(), 0));
            server.send(r#"{"id":3,"method":"workspace/symbol","params":{"query":""}}"#);
            let line = format!(
                r#"{{"uri":"{}","diagnostics":[{{"range":{{"start":{{"line":{line},"#,
                uri(&beside)
            );
            loop {
                let said = server.next_or_end();
                let said = said.unwrap_or_else(|| panic!("{}:\n{mutant}", main.display()));
                if said.contains(&line) {
                    break;
                }
                for action in actions(&said) {
                    picked_count.fetch_add(1, Relaxed);
                    server.send(&format!(
                        r#"{{"id":2,"method":"codeAction/resolve","params":{action}}}"#
                    ));
                }
            }
        }
    });
    // Some of the texts lack something.
    assert!(picked_count.into_inner() >= 10);
}
