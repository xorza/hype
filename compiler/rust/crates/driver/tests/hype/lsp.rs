//! Whole conversations of an editor with `hype lsp`, which the compiler in Hype alone has. What each answer
//! is made of is tested in its packages, `ide` and `lsp`.

use std::path::Path;
use std::process::Command;

use crate::self_hosted::COMPILER;
use crate::{fed, repository};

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
    let start = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"capabilities":{}}}"#;
    let open = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a.hype","languageId":"hype","version":1,"text":"fn a( ) { }\n"}}}"#;
    let format = r#"{"jsonrpc":"2.0","id":"f","method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///a.hype"},"options":{}}}"#;
    let end = r#"{"jsonrpc":"2.0","id":1,"method":"shutdown"}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;
    let (said, status) = talk(&repository(), &[start, open, format, end, exit]);
    assert_eq!(status, Some(0));
    assert!(said[0].starts_with(r#"{"jsonrpc":"2.0","id":0,"result":{"capabilities":{"#));
    assert_eq!(
        said[1..],
        [
            r#"{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":"file:///a.hype","version":1,"diagnostics":[]}}"#,
            r#"{"jsonrpc":"2.0","id":"f","result":[{"range":{"start":{"line":0,"character":0},"end":{"line":1,"character":0}},"newText":"fn a() { }\n"}]}"#,
            r#"{"jsonrpc":"2.0","id":1,"result":null}"#,
        ]
    );
    // An editor that is gone ends the server, and it says so.
    assert_eq!(talk(&repository(), &[start]).1, Some(1));
}
