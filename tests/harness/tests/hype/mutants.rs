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

/// A case with one of its files changed.
struct Mutant<'t> {
    case: &'t Fixture<'t>,
    /// Which change of the case it is.
    nth: usize,
    /// The file that is changed, by its place among those of the case, and what is in it.
    file: usize,
    text: String,
    /// Whether every file parses.
    parses: bool,
}

/// Changed copies of the cases, but for those that the bootstrap leaves out a file of.
fn changed<'t>(cases: &'t [Fixture<'t>], mutator: &mut Mutator) -> Vec<Mutant<'t>> {
    const MUTANTS_PER_CASE: usize = 24;

    let mut written = Vec::new();
    for case in cases {
        for nth in 0..MUTANTS_PER_CASE {
            let file = nth % case.files().len();
            let mut text = String::from(case.files()[file].1);
            match nth % 4 {
                // Most of these do not parse.
                0 => mutator.mutate(&mut text),
                1 => mutator.edit_line(&mut text),
                // Most of these parse, and few are right.
                _ => mutator.replace_word(&mut text),
            }
            written.push((case, nth, file, text));
        }
    }
    let files = cases.iter().flat_map(Fixture::files);
    let files: Vec<Text<'_>> = files
        .map(|&(name, text)| Text::of_case(name, text))
        .collect();
    let unparsed: HashSet<&str> = files
        .iter()
        .zip(facts(&files))
        .filter(|(_, facts)| !facts.parses)
        .map(|(file, _)| file.text)
        .collect();
    let texts = written
        .iter()
        .map(|(case, _, file, text)| Text::of_case(case.files()[*file].0, text));
    let facts = facts(&texts.collect::<Vec<_>>());
    let mut mutants = Vec::new();
    for ((case, nth, file, text), facts) in written.into_iter().zip(facts) {
        if facts.is_left_out || names_extern_value(&text) {
            continue;
        }
        let mut others = case.files().iter().enumerate();
        let parses = facts.parses
            && others.all(|(other, (_, text))| other == file || !unparsed.contains(text));
        mutants.push(Mutant {
            case,
            nth,
            file,
            text,
            parses,
        });
    }
    mutants
}

/// Writes the copies as packages: each that a workspace can have is in one with others.
fn placed(suite: Suite, dump: &'static str, mutants: &[Mutant<'_>]) -> (Vec<Check>, Vec<Batch>) {
    let suite = format!("self/mutants/{}", suite.name());
    let mut checks = Vec::new();
    let mut batches: BTreeMap<String, Batch> = BTreeMap::new();
    let mut folders = HashSet::new();
    // Of those that do not parse, and of those that do.
    let mut counts = [0; 2];
    for mutant in mutants {
        let mutant_name = format!("{}_{}", mutant.case.case(), mutant.nth);
        let case = mutant.case.with_text(mutant.file, &mutant.text);
        let case = case.renamed(&mutant_name);
        let expects = if mutant.parses {
            Expects::Verdict
        } else {
            Expects::Anything
        };
        let own_name = format!("name = \"corpus.{}\"\n", mutant.case.case());
        let is_batched = case.files().iter().enumerate().all(|(nth, (name, text))| {
            let rest = text.strip_prefix(&*own_name);
            let is_plain = rest.is_some_and(|rest| ["", "unsafe = true\n"].contains(&rest));
            let is_kept = nth != mutant.file;
            !name.contains('/') && (is_plain && is_kept || !Fixture::is_manifest(name))
        });
        if !is_batched {
            let folder = Program::of_fixture(&suite, &mutant_name, &case).folder();
            let is_new = folders.insert(folder.clone());
            assert!(is_new, "one mutation overwrites another");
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
        let mut files = case.files().iter();
        let manifest = files.position(|(name, _)| Fixture::is_manifest(name));
        let renamed = manifest.map(|nth| {
            let name = format!("name = \"corpus.{mutant_name}\"\n");
            (nth, case.files()[nth].1.replace(&own_name, &name))
        });
        let case = match &renamed {
            Some((nth, text)) => case.with_text(*nth, text),
            None => case,
        };
        // One that does not parse keeps every other package from being checked.
        let count = &mut counts[usize::from(mutant.parses)];
        let kind = if mutant.parses { "parsed" } else { "unparsed" };
        let group = format!("{suite}/{kind}_{}", *count / Batch::MEMBERS_MAX);
        *count += 1;
        let Program { above, name } = Program::of_fixture(&group, &mutant_name, &case);
        let is_new = folders.insert(above.join(&name));
        assert!(is_new, "one mutation overwrites another");
        let batch = batches.entry(group).or_insert_with(|| Batch {
            folder: above,
            members: Vec::new(),
            dump,
            expects,
        });
        batch.members.push(name);
    }
    (checks, batches.into_values().collect())
}

/// Changed copies of the cases that name no library, as a program is wrong in more ways than the
/// cases are.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_changed_package_is_checked_as_the_bootstrap_checks_it() {
    const SEED: u64 = 0x5bd1_e995_9d2c_5681;

    let mut mutator = Mutator::new(SEED);
    let mut checks = Vec::new();
    let mut batches = Vec::new();
    for (suite, dump) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let paths = suite.corpus().of(OF_BOTH).cases();
        let written: Vec<(&str, String)> = paths
            .iter()
            .map(|path| {
                let name = path.file_stem().unwrap().to_str().unwrap();
                (name, fs::read_to_string(path).unwrap())
            })
            .collect();
        let cases = written
            .iter()
            .map(|(name, text)| Fixture::parse(name, text));
        let cases: Vec<Fixture<'_>> = cases.collect();
        let (alone, together) = placed(suite, dump, &changed(&cases, &mut mutator));
        checks.extend(alone);
        batches.extend(together);
    }
    assert!(batches.len() > 40, "{}", batches.len());
    let wrong = side_by_side(&batches, |_, batch| batch.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");
    hold(&checks);
}
