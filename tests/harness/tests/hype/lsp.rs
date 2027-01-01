//! Whole conversations of an editor with `hype lsp`, which the compiler in Hype alone has. What each answer
//! is made of is tested in its packages, `ide` and `lsp`.

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use harness::{remove_folder, repository};

use crate::SCRATCH;
use crate::compiler::COMPILER;
use crate::run::{CACHE, End, fed, spawn};
use crate::running::Running;

fn frame(message: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{message}", message.len())
}

/// Sends `messages` from the folder `folder`, and gives what the server says and how it ends.
fn talk(folder: &Path, messages: &[&str]) -> (Vec<String>, End) {
    let input: String = messages.iter().map(|message| frame(message)).collect();
    let run = fed(
        Command::new(&*COMPILER).arg("lsp"),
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
pub(crate) fn asked(kind: &str, uri: &str, line: usize, character: usize) -> String {
    format!(
        r#"{{"id":1,"method":"textDocument/{kind}","params":{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":{line},"character":{character}}},"context":{{"includeDeclaration":true}},"newName":"other","range":{{"start":{{"line":0,"character":0}},"end":{{"line":{line},"character":{character}}}}}}}}}"#
    )
}

/// A notice of the file `path` of `folder`, which is told of by its text.
pub(crate) fn opened(folder: &Path, path: &str, text: &str) -> String {
    opened_as(&uri(&folder.join(path)), text)
}

/// A notice of the file `uri`, which is told of by its text.
pub(crate) fn opened_as(uri: &str, text: &str) -> String {
    let text = quoted(text);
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
pub(crate) fn written(uri: &str) -> String {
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
pub(crate) type Wrong<'text> = (u32, u32, u32, &'text str);

/// The errors of a file as the server tells them: each is its line, where it starts and ends in it, and what
/// it says.
pub(crate) fn told(uri: &str, version: Option<u32>, errors: &[Wrong<'_>]) -> String {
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

/// How long a server has for one message: many times what the slowest takes on a machine that runs
/// every other test beside it.
const WAIT_MAX: Duration = Duration::from_secs(60);

/// A server that has started, with its input open. It is stopped with the test that has it.
pub(crate) struct Server {
    child: Running,
    input: Option<ChildStdin>,
    said: Receiver<String>,
    reader: Option<JoinHandle<()>>,
}

impl Server {
    pub(crate) fn start() -> Self {
        Self::with(&CACHE, "{}")
    }

    /// One of an editor that is able to do `workspace`, an object of its capabilities.
    pub(crate) fn with(cache: &Path, workspace: &str) -> Self {
        let mut command = Command::new(&*COMPILER);
        command.arg("lsp").env("HYPE_CACHE", cache);
        let mut child = spawn(command.stdin(Stdio::piped()).stdout(Stdio::piped())).unwrap();
        let mut output = BufReader::new(child.take_stdout().unwrap());
        let (sender, said) = channel();
        let reader = thread::spawn(move || {
            while let Some(message) = read(&mut output) {
                if sender.send(message).is_err() {
                    return;
                }
            }
        });
        let mut server = Self {
            input: child.take_stdin(),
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
    pub(crate) fn next_or_end(&mut self) -> Option<String> {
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
    pub(crate) fn end(mut self) {
        drop(self.input.take());
        assert_eq!(self.next_or_end(), None);
        assert_eq!(self.child.wait().code(), Some(1));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.child.kill();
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

/// A place of a text as the protocol has it: a line, and a position in it in UTF-16.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Position {
    pub(crate) line: usize,
    pub(crate) character: usize,
}

impl Position {
    pub(crate) fn of(text: &str, at: usize) -> Self {
        let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
        Self {
            line: text[..at].matches('\n').count(),
            character: text[start..at].encode_utf16().count(),
        }
    }

    fn offset(self, text: &str) -> usize {
        let start: usize = text
            .split_inclusive('\n')
            .take(self.line)
            .map(str::len)
            .sum();
        let mut left = self.character;
        for (nth, c) in text[start..].char_indices() {
            if left == 0 {
                return start + nth;
            }
            left -= c.len_utf16();
        }
        text.len()
    }
}

/// What stands after `key` in a message of the server, which writes no space.
pub(crate) fn after<'t>(said: &'t str, key: &str) -> Option<&'t str> {
    said.split_once(key).map(|(_, rest)| rest)
}

fn number(said: &str) -> usize {
    let end = said.find(|c: char| !c.is_ascii_digit()).unwrap();
    said[..end].parse().unwrap()
}

/// The text of the string of JSON that `said` starts with, past its quote, and what is after it.
pub(crate) fn unquoted(said: &str) -> (String, &str) {
    let mut text = String::new();
    let mut rest = said.chars();
    loop {
        match rest.next().unwrap() {
            '"' => return (text, rest.as_str()),
            '\\' => text.push(match rest.next().unwrap() {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'u' => {
                    let digits: String = rest.by_ref().take(4).collect();
                    char::from_u32(u32::from_str_radix(&digits, 16).unwrap()).unwrap()
                }
                other => other,
            }),
            other => text.push(other),
        }
    }
}

/// The text with the edits of an answer, all of one file and in the order of their places.
pub(crate) fn edited(text: &str, answer: &str) -> String {
    let mut edits = Vec::new();
    let mut rest = answer;
    while let Some(edit) = after(rest, r#"{"range":{"start":{"line":"#) {
        let start = Position {
            line: number(edit),
            character: number(after(edit, r#""character":"#).unwrap()),
        };
        let end = after(edit, r#""end":{"line":"#).unwrap();
        let end = Position {
            line: number(end),
            character: number(after(end, r#""character":"#).unwrap()),
        };
        let (new, left) = unquoted(after(edit, r#""newText":""#).unwrap());
        edits.push((start.offset(text)..end.offset(text), new));
        rest = left;
    }
    assert!(!edits.is_empty(), "{answer}");
    let mut written = String::from(text);
    for (at, new) in edits.into_iter().rev() {
        written.replace_range(at, &new);
    }
    written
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
        (
            "workspace.hon",
            b"Workspace(members: (app: \"app\", lib: \"lib\"))\n",
        ),
        ("lib/package.hon", b"Package(name: \"t.lib\")\n"),
        ("lib/src/lib.hype", b"export fn one() -> u8 { 1 }\n"),
        (
            "app/package.hon",
            b"Package(name: \"t.app\", dependencies: (lib: Workspace))\n",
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
        (
            "workspace.hon",
            b"Workspace(members: (app: \"app\", lib: \"lib\"))\n",
        ),
        ("lib/package.hon", b"Package(name: \"t.lib\")\n"),
        ("lib/src/lib.hype", b"export fn one() { }\n"),
        (
            "app/package.hon",
            b"Package(name: \"t.app\", dependencies: (lib: Workspace))\n",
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
        ("package.hon", b"Package(name: \"t.app\")\n"),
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
    let text = "fn f<T: Ord>(a: &T) { }\n";
    let files: [(&str, &[u8]); 2] = [
        ("package.hon", b"Package(name: \"t.app\")\n"),
        ("src/main.hype", text.as_bytes()),
    ];
    let root = real(&SCRATCH.folder("lsp/core", &files));
    let main = uri(&root.join("src/main.hype"));
    let cache = SCRATCH.folder("lsp/core_cache", &[]);
    let mut server = Server::with(&cache, "{}");
    server.send(&opened(&root, "src/main.hype", text));
    assert_eq!(server.next(), told(&main, Some(1), &[]));
    server.send(&asked("definition", &main, 0, 8));
    let answer = server.next();
    let (_, found) = answer.split_once("\"uri\":\"").unwrap();
    let (found, _) = found.split_once('"').unwrap();
    let kept = real(&cache.join("repositories"));
    let inner = found.strip_prefix(&*uri(&kept)).unwrap();
    // `/<hash>/core/src/cmp.hype`
    assert_eq!(inner.len(), 1 + 64 + "/core/src/cmp.hype".len(), "{inner}");
    assert!(inner.ends_with("/core/src/cmp.hype"), "{inner}");
    let held = fs::read_to_string(kept.join(&inner[1..])).unwrap();
    let source = repository().join("library/core/src/cmp.hype");
    assert_eq!(held, fs::read_to_string(source).unwrap());
    // Whoever takes the cache away finds it again once a program is read.
    remove_folder(&kept);
    server.send(&changed(&main, 2, &format!("{text}\n")));
    assert_eq!(server.next(), told(&main, Some(2), &[]));
    assert_eq!(fs::read_to_string(kept.join(&inner[1..])).unwrap(), held);
    // It is checked with its package, which has nothing wrong though nothing runs its tests.
    server.send(&opened(&kept, &inner[1..], &held));
    assert_eq!(server.next(), told(found, Some(1), &[]));
    server.end();
}

/// The path of a file that a package embeds leads to it, and is offered and told of as the files are on the disk.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_path_of_what_is_embedded_is_known() {
    let text = "use core.embed.embed_bytes\nfn icon() -> &[u8] { embed_bytes<\"in/a.png\">() }\n";
    let files: [(&str, &[u8]); 4] = [
        ("package.hon", b"Package(name: \"t.app\")\n"),
        ("src/icon.hype", text.as_bytes()),
        ("assets/in/a.png", b"\xff"),
        ("assets/in/b c.png", b"\xff"),
    ];
    let root = real(&SCRATCH.folder("lsp/assets", &files));
    let icon = uri(&root.join("src/icon.hype"));
    let asset = root.join("assets/in/a.png");
    let mut server = Server::start();
    server.send(&opened(&root, "src/icon.hype", text));
    assert_eq!(server.next(), told(&icon, Some(1), &[]));
    let result = |result: &str| format!(r#"{{"jsonrpc":"2.0","id":1,"result":{result}}}"#);
    let start = r#"{"line":0,"character":0}"#;
    let place = format!(
        r#"[{{"uri":"{}","range":{{"start":{start},"end":{start}}}}}]"#,
        uri(&asset)
    );
    // At both ends of the path and in it, and not on the quote before it.
    for (character, expected) in [(34, &*place), (38, &*place), (42, &*place), (33, "[]")] {
        server.send(&asked("definition", &icon, 1, character));
        assert_eq!(server.next(), result(expected), "{character}");
    }
    server.send(&asked("completion", &icon, 1, 38));
    let answer = server.next();
    let labels: Vec<&str> = answer
        .split("\"label\":\"")
        .skip(1)
        .map(|item| item.split_once('"').unwrap().0)
        .collect();
    assert_eq!(labels, ["a.png", "b c.png"], "{answer}");
    let edit = r#""textEdit":{"range":{"start":{"line":1,"character":37},"end":{"line":1,"character":42}},"newText":"b c.png"}"#;
    assert!(answer.contains(edit), "{answer}");

    let changed = |kind: u8| {
        format!(
            r#"{{"method":"workspace/didChangeWatchedFiles","params":{{"changes":[{{"uri":"{}","type":{kind}}}]}}}}"#,
            uri(&asset)
        )
    };
    fs::remove_file(&asset).unwrap();
    server.send(&changed(3));
    let wrong = r#"\"in/a.png\" is no file of the package's `assets/`, where a path starts, with a `/` between names"#;
    let wrong = [(1, 33, 43, wrong)];
    assert_eq!(server.next(), told(&icon, Some(1), &wrong));
    fs::write(&asset, b"\xff").unwrap();
    server.send(&changed(1));
    assert_eq!(server.next(), told(&icon, Some(1), &[]));
    server.end();
}

/// A cache that is no folder leaves no file of `core` to open, and what is wrong is told all the same.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_checked_with_no_cache() {
    let text = "fn f<T: Ord>(a: &T) -> u8 { true }\n";
    let files: [(&str, &[u8]); 3] = [
        ("app/package.hon", b"Package(name: \"t.app\")\n"),
        ("app/src/main.hype", text.as_bytes()),
        ("cache", b""),
    ];
    let folder = real(&SCRATCH.folder("lsp/no_cache", &files));
    let main = uri(&folder.join("app/src/main.hype"));
    let mut server = Server::with(&folder.join("cache"), "{}");
    server.send(&opened(&folder, "app/src/main.hype", text));
    let wrong = "expected `u8`, found `bool`";
    assert_eq!(server.next(), told(&main, Some(1), &[(0, 28, 32, wrong)]));
    server.send(&asked("definition", &main, 0, 8));
    assert_eq!(server.next(), r#"{"jsonrpc":"2.0","id":1,"result":[]}"#);
    server.end();
}

/// Of a release that is not in the cache the server says so, and asks no repository.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_release_that_is_not_kept_is_an_error_of_the_manifest() {
    let manifest = format!(
        "Package(name: \"t.app\", dependencies: (a: Git(url: \"https://example.org/a\", \
         name: \"mona.a\", at: Tag(\"v1.0.0\"), hash: \"h2:{}\")))\n",
        "0".repeat(64)
    );
    let files: [(&str, &[u8]); 2] = [
        ("package.hon", manifest.as_bytes()),
        ("src/main.hype", b"fn main() { }\n"),
    ];
    let root = real(&SCRATCH.folder("lsp/release", &files));
    let mut server = Server::start();
    server.send(&opened(&root, "src/main.hype", "fn main() { }\n"));
    let package = root.join("package.hon");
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
    let field = "there is no field of this name";
    let comma = "expected `,` or `)`, found a number";
    let cases: [(&str, &[Wrong<'_>]); 2] = [
        (
            "Workspace(\n    members: (a: \"a\"),\n    nope: 1,\n)\n",
            &[(2, 4, 8, field)],
        ),
        (
            "Workspace(\n    members: (a: \"a\"),\n    options: (a: 1 2),\n)\n",
            &[(2, 19, 20, comma)],
        ),
    ];
    for (nth, (text, errors)) in cases.into_iter().enumerate() {
        let files: [(&str, &[u8]); 3] = [
            ("workspace.hon", text.as_bytes()),
            ("a/package.hon", b"Package(name: \"t.a\")\n"),
            ("a/src/main.hype", b"fn main() { }\n"),
        ];
        let root = real(&SCRATCH.folder(&format!("lsp/wrong_workspace_{nth}"), &files));
        let workspace = uri(&root.join("workspace.hon"));
        let main = uri(&root.join("a/src/main.hype"));

        let mut server = Server::start();
        server.send(&opened(&root, "a/src/main.hype", "fn main() { }\n"));
        assert_eq!(server.next(), told(&workspace, None, errors));
        assert_eq!(server.next(), told(&main, Some(1), &[]));
        server.end();

        let mut server = Server::start();
        server.send(&opened(&root, "workspace.hon", text));
        assert_eq!(server.next(), told(&workspace, Some(1), errors));
        server.end();
    }
}

/// A value that lies among the modules is told of alone.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_value_among_the_modules_is_no_module() {
    let text = "Save(level: 7,\n    name \"Ann\")\n";
    let files: [(&str, &[u8]); 3] = [
        ("package.hon", b"Package(name: \"t.app\")\n"),
        ("src/main.hype", b"fn main() { }\n"),
        ("src/deep/save.hon", text.as_bytes()),
    ];
    let root = real(&SCRATCH.folder("lsp/value", &files));
    let path = "src/deep/save.hon";
    let mut server = Server::start();
    server.send(&opened(&root, path, text));
    assert_eq!(
        server.next(),
        told(
            &uri(&root.join(path)),
            Some(1),
            &[(1, 9, 10, "expected `,` or `)`, found a string")]
        )
    );
    server.end();
}
