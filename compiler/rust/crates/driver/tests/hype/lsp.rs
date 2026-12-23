//! Whole conversations of an editor with `hype lsp`, which the compiler in Hype alone has. What each answer
//! is made of is tested in its packages, `ide` and `lsp`.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use crate::self_hosted::COMPILER;
use crate::{SCRATCH, fed, repository};

fn frame(message: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{message}", message.len())
}

/// Sends `messages` from the folder `folder`, and gives what the server says and how it ends.
fn talk(folder: &Path, messages: &[&str]) -> (Vec<String>, Option<i32>) {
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
    (said, run.status)
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_editor_opens_a_file_formats_it_and_leaves() {
    // On no disk, so its errors are told at once and not once nothing waits.
    let start = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"capabilities":{}}}"#;
    let open = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"untitled:a.hype","languageId":"hype","version":1,"text":"fn a( ) { }\n"}}}"#;
    let format = r#"{"jsonrpc":"2.0","id":"f","method":"textDocument/formatting","params":{"textDocument":{"uri":"untitled:a.hype"},"options":{}}}"#;
    let end = r#"{"jsonrpc":"2.0","id":1,"method":"shutdown"}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;
    let (said, status) = talk(&repository(), &[start, open, format, end, exit]);
    assert_eq!(status, Some(0));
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
    assert_eq!(talk(&repository(), &[start]).1, Some(1));
}

/// A notice of the file `path` of `folder`, which is told of by its text.
fn opened(folder: &Path, path: &str, text: &str) -> String {
    let uri = uri(&folder.join(path));
    let text = text.replace('\n', "\\n").replace('"', "\\\"");
    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"hype","version":1,"text":"{text}"}}}}}}"#
    )
}

/// As the server writes it, but for what a folder of a test's has none of.
fn uri(path: &Path) -> String {
    let path = path.to_str().unwrap().replace('\\', "/");
    format!(
        "file://{}{path}",
        if path.starts_with('/') { "" } else { "/" }
    )
}

/// The errors of a file as the server tells them: each is its line, where it starts and ends in it, and what
/// it says.
fn told(uri: &str, version: Option<u32>, errors: &[(u32, u32, u32, &str)]) -> String {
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

/// A server that has started, with its input open.
struct Server {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Server {
    /// Starts it with nothing in its cache.
    fn start() -> Self {
        let cache = SCRATCH.folder("lsp/cache", &[]);
        let mut child = Command::new(&*COMPILER)
            .arg("lsp")
            .env("HYPE_CACHE", cache)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut server = Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        };
        server
            .send(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"capabilities":{}}}"#);
        server.next();
        server
    }

    fn send(&mut self, message: &str) {
        self.input.write_all(frame(message).as_bytes()).unwrap();
    }

    /// The next message, once it comes.
    fn next(&mut self) -> String {
        let mut header = String::new();
        self.output.read_line(&mut header).unwrap();
        let len = header.trim().strip_prefix("Content-Length: ").unwrap();
        let mut message = vec![0; len.parse().unwrap()];
        self.output.read_line(&mut header).unwrap();
        self.output.read_exact(&mut message).unwrap();
        String::from_utf8(message).unwrap()
    }

    /// Ends its input, with nothing more said.
    fn end(mut self) {
        drop(self.input);
        let mut rest = String::new();
        self.output.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "");
        assert_eq!(self.child.wait().unwrap().code(), Some(1));
    }
}

/// The path of a folder as the system names it, which is how the server does.
fn real(folder: &Path) -> PathBuf {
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
        ("lib/src/lib.hype", b"pub fn one() -> u8 { 1 }\n"),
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
        "pub fn one() -> bool { 1 }\n",
    ));
    let library = uri(&root.join("lib/src/lib.hype"));
    assert_eq!(
        server.next(),
        told(
            &library,
            Some(1),
            &[(0, 23, 24, "expected `bool`, found an integer")]
        )
    );
    let app = uri(&root.join("app/src/main.hype"));
    assert_eq!(
        server.next(),
        told(&app, None, &[(1, 24, 29, "expected `u8`, found `bool`")])
    );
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
    let named = package.to_str().unwrap().replace('\\', "/");
    let why = format!(
        "{named}: error: `https://example.org/a` at v1.0.0 is not fetched: `hype check` fetches it"
    );
    assert_eq!(
        server.next().replace("\\\\", "/"),
        told(&uri(&package), None, &[(0, 0, 0, &why)])
    );
    assert_eq!(
        server.next(),
        told(&uri(&root.join("src/main.hype")), Some(1), &[])
    );
    server.end();
}
