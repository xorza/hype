//! Changed copies of the cases, which both compilers judge alike.

use std::collections::{BTreeMap, HashSet};
use std::fs;

use harness::{Fixture, Mutator, Suite, side_by_side};

use crate::asked::Compiler;
use crate::asked::NOWHERE;
use crate::compared::{Batch, Check, Expects, Files, Given, hold};
use crate::host::TARGETS;
use crate::program::Program;
use crate::texts::{Text, facts};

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

/// Changed copies of every case.
fn changed<'t>(cases: &'t [Fixture<'t>]) -> Vec<Mutant<'t>> {
    const MUTANTS_PER_CASE: usize = 24;

    let mut written = Vec::new();
    for case in cases {
        let mut mutator = Mutator::of(case.case());
        let changeable = case.changeable();
        for nth in 0..MUTANTS_PER_CASE {
            let file = changeable[nth % changeable.len()];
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
        .map(|&(path, text)| Text::of_case(path, text))
        .collect();
    let unparsed: HashSet<&str> = files
        .iter()
        .zip(facts(Compiler::Peer, &files))
        .filter(|(_, facts)| !facts.parses)
        .map(|(file, _)| file.text)
        .collect();
    let texts = written
        .iter()
        .map(|(case, _, file, text)| Text::of_case(case.files()[*file].0, text));
    let facts = facts(Compiler::Peer, &texts.collect::<Vec<_>>());
    let mut mutants = Vec::new();
    for ((case, nth, file, text), facts) in written.into_iter().zip(facts) {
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

/// Whether a case is past a limit of a whole program, which the members of a workspace share: which of
/// them is past it hangs on all the others, and each takes seconds.
fn is_past_shared_limit(suite: Suite, case: &str) -> bool {
    let told = suite.corpus().folder.join(case).with_extension("err");
    fs::read_to_string(told).is_ok_and(|told| told.contains(" a program may have\n"))
}

/// The copies as packages: each that a workspace can have is in one with others.
fn placed(suite: Suite, dump: &'static str, mutants: &[Mutant<'_>]) -> (Vec<Check>, Vec<Batch>) {
    const MANIFEST: &str = "package.hon";

    let past_limit: HashSet<&str> = mutants
        .iter()
        .map(|mutant| mutant.case.case())
        .filter(|case| is_past_shared_limit(suite, case))
        .collect();
    let suite = format!("mutants/{}", suite.name());
    let mut checks = Vec::new();
    let mut batches: BTreeMap<String, Batch> = BTreeMap::new();
    let mut names = HashSet::new();
    // Of those that do not parse, and of those that do.
    let mut counts = [0; 2];
    for mutant in mutants {
        let mutant_name = format!("{}_{}", mutant.case.case(), mutant.nth);
        let is_new = names.insert(mutant_name.clone());
        assert!(is_new, "two changed copies are {mutant_name}");
        let case = mutant.case.with_text(mutant.file, &mutant.text);
        let own_name = format!("Package(name: \"corpus.{}\"", mutant.case.case());
        let mut files = case.files().iter().enumerate();
        // One with no end of its last line has no other file behind it.
        let is_ended = mutant.text.is_empty() || mutant.text.ends_with('\n');
        let is_batched = is_ended
            && files.all(|(nth, &(path, text))| {
                if path != MANIFEST {
                    return path.starts_with("src/");
                }
                let rest = text.strip_prefix(&*own_name);
                let is_plain =
                    rest.is_some_and(|rest| [")\n", ", has_unsafe: true)\n"].contains(&rest));
                is_plain && nth != mutant.file
            });
        if !is_batched {
            let name = format!("{suite}/{mutant_name}");
            let text = Program::given("", &case);
            checks.push(Check {
                files: Files::Given(Given { name, text }),
                package: String::from("."),
                dump,
                target: TARGETS[0].0,
                expects: Expects::Anything,
            });
            continue;
        }
        // No two packages of a workspace have one name.
        let mut files = case.files().iter();
        let manifest = files.position(|&(path, _)| path == MANIFEST).unwrap();
        let name = format!("Package(name: \"corpus.{mutant_name}\"");
        let renamed = case.files()[manifest].1.replace(&own_name, &name);
        let case = case.with_text(manifest, &renamed);
        let group = if past_limit.contains(mutant.case.case()) {
            // The first in the order of the groups, so that none is left to run at the end.
            format!("{suite}/alone_{mutant_name}")
        } else {
            // One that does not parse keeps every other package from being checked.
            let count = &mut counts[usize::from(mutant.parses)];
            let kind = if mutant.parses { "parsed" } else { "unparsed" };
            *count += 1;
            format!("{suite}/{kind}_{}", (*count - 1) / Batch::MEMBERS_MAX)
        };
        let text = Program::given(&format!("{mutant_name}/"), &case);
        let batch = batches.entry(group).or_insert_with_key(|group| Batch {
            name: group.clone(),
            members: Vec::new(),
            dump,
        });
        batch.members.push(Given {
            name: mutant_name,
            text,
        });
    }
    (checks, batches.into_values().collect())
}

/// Changed copies of the cases that name no library, as a program is wrong in more ways than the
/// cases are.
#[test]
#[ignore = "`cargo gate-changed` runs it"]
fn a_changed_package_is_checked_as_the_bootstrap_checks_it() {
    let mut checks = Vec::new();
    let mut batches = Vec::new();
    for (suite, dump) in [(Suite::Check, "hir"), (Suite::Mir, "mir")] {
        let paths = suite.corpus().cases();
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
        let (alone, together) = placed(suite, dump, &changed(&cases));
        checks.extend(alone);
        batches.extend(together);
    }
    assert!(batches.len() > 40, "{}", batches.len());
    let wrong = side_by_side(&batches, |_, batch| batch.difference()).concat();
    assert!(wrong.is_empty(), "{wrong}");
    hold(&checks);
    assert!(fs::read_dir(&*NOWHERE).unwrap().next().is_none());
}
