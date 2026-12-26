//! Changed copies of the cases, which both compilers judge alike.

use std::collections::{BTreeMap, HashSet};
use std::fs;

use harness::{Fixture, Mutator, Suite, side_by_side};

use crate::compared::{Batch, Check, Expects, hold};
use crate::host::TARGETS;
use crate::program::Program;
use crate::texts::{OF_BOTH, Text, facts};

/// Whether an `extern fn` of the text is named where it is not called: a value the compiler in Hype
/// alone has.
fn names_extern_value(text: &str) -> bool {
    text.split("extern fn ").skip(1).any(|declared| {
        let name = declared.split('(').next().unwrap();
        text.match_indices(name).any(|(at, _)| {
            let is_whole = !text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
            let rest = &text[at + name.len()..];
            is_whole && !rest.starts_with(|c: char| c == '(' || c.is_alphanumeric() || c == '_')
        })
    })
}

/// Changed copies of the cases that name no library, as a program is wrong in more ways than the
/// cases are.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_changed_package_is_checked_as_the_bootstrap_checks_it() {
    const MUTANTS_PER_CASE: usize = 24;
    const SEED: u64 = 0x5bd1_e995_9d2c_5681;

    let mut mutator = Mutator::new(SEED);
    let mut checks = Vec::new();
    let mut batches: BTreeMap<String, Batch> = BTreeMap::new();
    let mut folders = HashSet::new();
    for (suite, dump) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let group = format!("self/mutants/{}", suite.name());
        // Of those that do not parse, and of those that do.
        let mut counts = [0; 2];
        let paths = suite.corpus().of(OF_BOTH).cases();
        let written: Vec<(&str, String)> = paths
            .iter()
            .map(|path| {
                let name = path.file_stem().unwrap().to_str().unwrap();
                (name, fs::read_to_string(path).unwrap())
            })
            .collect();
        let mut mutants = Vec::new();
        let mut files = Vec::new();
        for (name, text) in &written {
            let case = Fixture::parse(name, text);
            files.extend(
                case.files()
                    .iter()
                    .map(|&(name, text)| Text::of_case(name, text)),
            );
            for nth in 0..MUTANTS_PER_CASE {
                let (file, text) = case.files()[nth % case.files().len()];
                let mut text = String::from(text);
                match nth % 4 {
                    // Most of these do not parse.
                    0 => mutator.mutate(&mut text),
                    1 => mutator.edit_line(&mut text),
                    // Most of these parse, and few are right.
                    _ => mutator.replace_word(&mut text),
                }
                mutants.push((String::from(file), text));
            }
        }
        let texts = mutants.iter().map(|(file, text)| Text::of_case(file, text));
        let texts: Vec<Text<'_>> = texts.collect();
        let facts_of_mutants = facts(&texts);
        let facts_of_files = facts(&files);
        let all = texts.iter().zip(&facts_of_mutants);
        let all = all.chain(files.iter().zip(&facts_of_files));
        let unparsed: HashSet<&str> = all
            .filter(|(_, facts)| !facts.parses)
            .map(|(text, _)| text.text)
            .collect();
        let mutants = mutants.chunks(MUTANTS_PER_CASE);
        let facts_of_mutants = facts_of_mutants.chunks(MUTANTS_PER_CASE);
        for (((name, text), mutants), facts_of_mutants) in
            written.iter().zip(mutants).zip(facts_of_mutants)
        {
            let case = Fixture::parse(name, text);
            let own_name = format!("name = \"corpus.{name}\"\n");
            let is_batched = case.files().iter().all(|(name, text)| {
                let rest = text.strip_prefix(&*own_name);
                let is_plain = rest.is_some_and(|rest| ["", "unsafe = true\n"].contains(&rest));
                !name.contains('/') && (is_plain || !Fixture::is_manifest(name))
            });
            let manifest = case
                .files()
                .iter()
                .position(|(name, _)| Fixture::is_manifest(name));
            for nth in 0..MUTANTS_PER_CASE {
                let changed = nth % case.files().len();
                let ((_, text), facts) = (&mutants[nth], facts_of_mutants[nth]);
                if facts.is_left_out || names_extern_value(text) {
                    continue;
                }
                let mutant = format!("{name}_{nth}");
                let case = case.with_text(changed, text).renamed(&mutant);
                let mut files = case.files().iter();
                let parses = files.all(|(_, text)| !unparsed.contains(text));
                let expects = if parses {
                    Expects::Verdict
                } else {
                    Expects::Anything
                };
                if !is_batched || manifest == Some(changed) {
                    let folder = Program::of_fixture(&group, &mutant, &case).folder();
                    assert!(
                        folders.insert(folder.clone()),
                        "one mutation overwrites another"
                    );
                    checks.push(Check {
                        folder,
                        package: String::from("."),
                        dump,
                        target: TARGETS[0].0,
                        expects,
                    });
                    continue;
                }
                // No two packages of a workspace have one name.
                let renamed = manifest.map(|nth| {
                    case.files()[nth]
                        .1
                        .replace(&own_name, &format!("name = \"corpus.{mutant}\"\n"))
                });
                let case = match (manifest, &renamed) {
                    (Some(nth), Some(text)) => case.with_text(nth, text),
                    _ => case,
                };
                // One that does not parse keeps every other package from being checked.
                let count = &mut counts[usize::from(parses)];
                let kind = if parses { "parsed" } else { "unparsed" };
                let group = format!("{group}/{kind}_{}", *count / Batch::MEMBERS_MAX);
                *count += 1;
                let Program { above, name } = Program::of_fixture(&group, &mutant, &case);
                assert!(
                    folders.insert(above.join(&name)),
                    "one mutation overwrites another"
                );
                let batch = batches.entry(group).or_insert_with(|| Batch {
                    folder: above,
                    members: Vec::new(),
                    dump,
                    expects,
                });
                batch.members.push(name);
            }
        }
    }
    let batches: Vec<Batch> = batches.into_values().collect();
    assert!(batches.len() > 40, "{}", batches.len());
    let wrong = side_by_side(&batches, |_, batch| batch.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");
    hold(&checks);
}
