//! A changed file is one that `hype lsp` answers of.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use harness::{Mutator, Suite, side_by_side};

use crate::asked::Compiler;
use crate::changed::{at_least, is_tested};
use crate::compared::cases;
use crate::lsp::{Server, actions, asked, changed, opened, real, uri, written};
use crate::sweep::Sweep;

/// An editor has a file that is half written most of the time, so no text ends the server: each changed
/// copy of a case is checked to its end, which the error of a file beside it is told at. It is one of the
/// syntax, which is told whatever stops the check.
#[test]
#[ignore = "`cargo gate-changed` runs it"]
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
    // Which packages these are of is not known, so none of their modules is read.
    const UNREAD: [&str; 4] = [
        "err_dependencies",
        "err_dependency_ring",
        "err_workspace_nested",
        "err_workspace_wrong",
    ];

    let Some(sweep) = Sweep::of(&[Compiler::InHype]) else {
        return;
    };
    let folders: Vec<PathBuf> = [Suite::Check, Suite::Mir, Suite::Run]
        .into_iter()
        .flat_map(|suite| cases("lsp", &suite.corpus()))
        // Whole, as the second copy is a change to what the first left in the server.
        .filter(|case| is_tested(&case.name()))
        .map(|case| real(&case.folder))
        .filter(|folder| folder.join("src/main.hype").exists())
        .filter(|folder| !UNREAD.iter().any(|case| folder.ends_with(case)))
        .collect();
    assert!(!folders.is_empty());
    let picked_count = AtomicUsize::new(0);
    side_by_side(&folders, |_, folder| {
        let main = folder.join("src/main.hype");
        let text = fs::read_to_string(&main).unwrap();
        let beside = folder.join("src/beside_it.hype");
        let mut mutator = Mutator::of(folder.file_name().unwrap().to_str().unwrap());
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
    assert!(picked_count.into_inner() >= at_least(10));
    sweep.keep();
}
