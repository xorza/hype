//! What `hype lsp` writes in another form does what it did: places of programs that run, picked by a fixed
//! sequence, are written so, and each program prints what it printed.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use harness::{Mutator, Suite, remove_folder, side_by_side};

use crate::asked::Compiler;
use crate::changed::{at_least, is_tested};
use crate::compared::cases;
use crate::compiler::{hype, is_whole_run};
use crate::host::{HOST, executable_name};
use crate::lsp::{Position, Server, actions, after, changed, edited, opened, real, unquoted, uri};
use crate::run::{End, ended, transcript};
use crate::sweep::Sweep;

/// Where a word, a mark or a run of spaces starts or ends.
fn is_edge(text: &str, at: usize) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let before = text[..at].chars().next_back();
    let after = text[at..].chars().next();
    !(word(before) && word(after))
}

/// A part of a text: whole lines, a place, the start of a form, or what may be a value, on one line.
fn picked_part(text: &str, sequence: &mut Mutator) -> (usize, usize) {
    const LINES_MAX: usize = 6;
    let at = sequence.boundary(text);
    let line = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let end_of = |from: usize| text[from..].find('\n').map_or(text.len(), |len| from + len);
    let kind = sequence.below(5);
    if kind == 0 {
        let mut end = end_of(at);
        for _ in 0..sequence.below(LINES_MAX) {
            end = end_of((end + 1).min(text.len()));
        }
        return (line, end);
    }
    if kind == 1 {
        const FORMS: [&str; 4] = ["if ", "match ", "else ", "catch "];
        let form = FORMS[sequence.below(FORMS.len())];
        let start = text[at..].find(form).map_or(at, |start| at + start);
        return (start, start);
    }
    let edges = |from: usize, to: usize| {
        (from..=to).filter(|&at| text.is_char_boundary(at) && is_edge(text, at))
    };
    let starts: Vec<usize> = edges(line, end_of(at)).collect();
    let start = starts[sequence.below(starts.len())];
    if kind == 2 {
        return (start, start);
    }
    let ends: Vec<usize> = edges(start, end_of(at)).collect();
    (start, ends[sequence.below(ends.len())])
}

/// The next message that starts with `head`.
fn answered(server: &mut Server, head: &str) -> String {
    loop {
        let said = server.next();
        if said.starts_with(head) {
            return said;
        }
    }
}

/// What a program gives, with no place in its text.
fn given(above: &Path, name: &str, output: &Path) -> String {
    // It starts with no file that another run left.
    let place = output.with_extension("run");
    if place.exists() {
        remove_folder(&place);
    }
    fs::create_dir(&place).unwrap();
    let path = output.to_str().unwrap();
    let built = hype(above, &["build", "--verify", "--output", path, name]);
    assert_eq!((built.end, &*built.stderr), (End::Status(0), ""), "{name}");
    let said = transcript(ended(&mut Command::new(output), &place));
    let mut parts = said.split(".hype:");
    let mut given = String::from(parts.next().unwrap());
    for part in parts {
        given.truncate(given.rfind(char::is_whitespace).map_or(0, |end| end + 1));
        given.push_str(part.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':'));
    }
    given
}

#[test]
#[ignore = "`cargo gate-changed` runs it"]
fn a_program_in_another_form_does_what_it_did() {
    const REFACTORINGS: usize = 10;
    // One case of so many: all of them at 16 rounds, 2 min here, found nothing that these do not.
    const STEP: u64 = 3;
    const ROUNDS_PER_CASE: usize = 7;
    const PARTS_PER_ROUND: usize = 60;

    let Some(sweep) = Sweep::of(&[Compiler::InHype]) else {
        return;
    };
    let mut cases = cases("refactorings", &Suite::Run.corpus());
    // What an assertion says is of how it is written, and so is the size of a closure, which `field_order` prints.
    cases.retain(|case| {
        let name = case.name();
        !name.starts_with("panic_assert")
            && name != "field_order"
            && Mutator::seed_of(&name).is_multiple_of(STEP)
            && is_tested(&name)
    });
    // How often each was made, and refused once it was picked.
    let counts: Mutex<BTreeMap<String, [usize; 2]>> = Mutex::default();
    let wrong = side_by_side(&cases, |_, case| {
        let folder = real(&case.folder);
        let main = folder.join("src/main.hype");
        let Ok(mut text) = fs::read_to_string(&main) else {
            return String::new();
        };
        let above = folder.parent().unwrap();
        let name = folder.file_name().unwrap().to_str().unwrap();
        let output = folder.join(executable_name("it", *HOST));
        let before = given(above, name, &output);
        let mut sequence = Mutator::of(&case.name());
        let mut server = Server::start();
        server.send(&opened(&folder, "src/main.hype", &text));
        let mut done = Vec::new();
        let mut picked: Vec<String> = Vec::new();
        for round in 1..=ROUNDS_PER_CASE {
            // It is answered once all is checked, and what is offered at a call depends on that.
            server.send(&format!(
                r#"{{"id":"all","method":"textDocument/references","params":{{"textDocument":{{"uri":"{}"}},"position":{{"line":0,"character":0}},"context":{{"includeDeclaration":true}}}}}}"#,
                uri(&main)
            ));
            answered(&mut server, r#"{"jsonrpc":"2.0","id":"all","#);
            for _ in 0..PARTS_PER_ROUND {
                let (start, end) = picked_part(&text, &mut sequence);
                let [start, end] = [start, end].map(|at| {
                    let Position { line, character } = Position::of(&text, at);
                    format!(r#"{{"line":{line},"character":{character}}}"#)
                });
                server.send(&format!(
                    r#"{{"id":{round},"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":"{}","version":{round}}},"range":{{"start":{start},"end":{end}}},"context":{{"only":["refactor"]}}}}}}"#,
                    uri(&main)
                ));
            }
            let head = format!(r#"{{"jsonrpc":"2.0","id":{round},"#);
            let mut offered: Vec<String> = Vec::new();
            let mut left = PARTS_PER_ROUND;
            while left > 0 {
                let said = server.next();
                if said.starts_with(&head) {
                    left -= 1;
                    offered.extend(actions(&said).map(String::from));
                }
            }
            if offered.is_empty() {
                continue;
            }
            let title_of = |action: &str| unquoted(after(action, r#""title":""#).unwrap()).0;
            let mut titles: Vec<String> = offered.iter().map(|one| title_of(one)).collect();
            titles.sort();
            titles.dedup();
            // One of those that the case had the least of.
            let times = |title: &String| picked.iter().filter(|one| *one == title).count();
            let least = titles.iter().map(times).min().unwrap();
            titles.retain(|one| times(one) == least);
            let title = titles.swap_remove(sequence.below(titles.len()));
            picked.push(title.clone());
            offered.retain(|one| title_of(one) == title);
            let action = &offered[sequence.below(offered.len())];
            let action = action.trim_end_matches(',');
            server.send(&format!(
                r#"{{"id":"picked","method":"codeAction/resolve","params":{action}}}"#
            ));
            let answer = answered(&mut server, r#"{"jsonrpc":"2.0","id":"picked","#);
            let is_refused = answer.contains(r#""error":"#);
            counts.lock().unwrap().entry(title.clone()).or_default()[usize::from(is_refused)] += 1;
            if is_refused {
                let place = after(action, r#""range":"#).unwrap();
                eprintln!("{name}: {title}: {place}\n{answer}");
                continue;
            }
            let written = edited(&text, &answer);
            done.push(format!("{title}\n{answer}"));
            text = written;
            server.send(&changed(&uri(&main), round + 1, &text));
        }
        if done.is_empty() {
            return String::new();
        }
        fs::write(&main, &text).unwrap();
        let now = given(above, name, &output);
        if now == before {
            String::new()
        } else {
            format!("{name}:\n{now}expected:\n{before}{}\n", done.join("\n"))
        }
    })
    .concat();
    assert!(wrong.is_empty(), "{wrong}");
    let counts = counts.into_inner().unwrap();
    eprintln!("{counts:?}");
    if is_whole_run() {
        assert_eq!(counts.len(), REFACTORINGS);
    }
    let [made, refused] = counts
        .into_values()
        .fold([0, 0], |sum, one| [sum[0] + one[0], sum[1] + one[1]]);
    // One is offered where it may be made, but for what the whole check alone tells.
    assert!(made >= at_least(400), "{made}");
    assert!(refused * 10 <= made);
    sweep.keep();
}
