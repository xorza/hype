//! What a checker lets pass is run: a program without `unsafe` never does what has no meaning.

use std::fmt::Write as _;
use std::fs;
use std::time::Duration;

use harness::{Fixture, Mutator, Suite, side_by_side};

use crate::asked::Compiler;
use crate::beside::library_beside;
use crate::host::HOST;
use crate::program::Program;
use crate::run::{End, run_of, try_output_of};
use crate::texts::{OF_BOTH, Text, facts};

/// What `interpret` ends with where a program does what has no meaning.
const UNDEFINED_STATUS: i32 = 102;

/// How long a changed program may run: a loop that lost its end is no mistake of the checker.
const LIMIT: Duration = Duration::from_secs(2);

/// A case with one module changed.
#[derive(Debug)]
struct Changed<'t> {
    case: &'t Fixture<'t>,
    name: String,
    /// The module, by its place among the files of the case, and what is in it.
    file: usize,
    text: String,
}

/// Whether the case has a program that answers for nothing itself, and reaches the system by what it prints alone: no word
/// that a change could put to another use.
fn is_safe_to_run(case: &Fixture<'_>) -> bool {
    let mut modules = case
        .files()
        .iter()
        .filter(|(name, _)| !Fixture::is_manifest(name));
    let mut has_main = false;
    let is_safe = modules.all(|(_, text)| {
        has_main |= text.contains("fn main(");
        let mut libraries = text.split("std.").skip(1);
        !text.contains("unsafe") && libraries.all(|after| after.starts_with("out."))
    });
    is_safe && has_main
}

/// `text` once for each name of it that something is done with: with a line more, behind the last that has the name in the item
/// it is declared in, which gives away what it holds. What still refers to that is wrong from there on.
fn ended_early(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut ended = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim_start();
        let Some(rest) = line
            .strip_prefix("let ")
            .or_else(|| line.strip_prefix("mut "))
        else {
            continue;
        };
        let Some(name) = Mutator::words(rest)
            .into_iter()
            .next()
            .map(|word| &rest[word])
        else {
            continue;
        };
        if !rest.starts_with(name) {
            continue;
        }
        let item = lines[at + 1..].iter().take_while(|it| !it.starts_with('}'));
        let mut last = None;
        let mut is_used = false;
        for (later, line) in item.enumerate() {
            for word in Mutator::words(line) {
                if line[word.clone()] == *name {
                    last = Some(at + 1 + later);
                    let before = line[..word.start].trim_end_matches("mut ");
                    is_used |= before.ends_with('&') || line[word.end..].starts_with('.');
                }
            }
        }
        if let Some(last) = last
            && is_used
        {
            let (before, after) = lines.split_at(last + 1);
            let end = format!("{name}.move().drop()\n");
            ended.push([&*before.concat(), &end, &after.concat()].concat());
        }
    }
    ended
}

#[test]
fn a_value_ends_behind_the_last_line_that_names_it() {
    let text = "fn f() {\n    let (a) = b\n    mut c_1 = d\n    let e = &mut c_1\n    let c = e.f\n    c_12\n}\nc_1\n";
    let end = |before: &str, line: &str| text.replace(before, &format!("{line}\n{before}"));
    assert_eq!(
        ended_early(text),
        [
            end("    let c = e.f\n", "c_1.move().drop()"),
            end("    c_12\n", "e.move().drop()"),
        ]
    );
}

/// `text` with one word or line changed, `count` times. They are the same whatever other texts there are.
fn changed_at_random(name: &str, text: &str, count: usize) -> Vec<String> {
    let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let mut mutator = Mutator::new(seed);
    let changed = (0..count).map(|nth| {
        let mut text = String::from(text);
        if nth % 2 == 0 {
            mutator.edit_line(&mut text);
        } else {
            mutator.replace_word(&mut text);
        }
        text
    });
    changed.collect()
}

/// Changed copies of each of `cases` that parse, `count` of each module at random.
fn changed<'t>(cases: &'t [Fixture<'t>], count: usize) -> Vec<Changed<'t>> {
    let mut changed = Vec::new();
    for case in cases {
        let mut nth = 0;
        for (file, (name, text)) in case.files().iter().enumerate() {
            if Fixture::is_manifest(name) {
                continue;
            }
            let mut texts = ended_early(text);
            texts.extend(changed_at_random(case.case(), text, count));
            for text in texts {
                let name = format!("{}_{nth}", case.case());
                nth += 1;
                changed.push(Changed {
                    case,
                    name,
                    file,
                    text,
                });
            }
        }
    }
    let texts: Vec<Text<'_>> = changed.iter().map(|it| Text::module(&it.text)).collect();
    let mut facts = facts(&texts).into_iter();
    changed.retain(|_| {
        let facts = facts.next().unwrap();
        facts.parses && !facts.is_left_out
    });
    changed
}

#[test]
fn no_accepted_program_does_what_is_undefined() {
    let mut run_count = 0;
    let mut ended_count = 0;
    let mut wrong = String::new();
    for (suite, count) in [(Suite::Check, 24), (Suite::Mir, 24), (Suite::Run, 2)] {
        let group = format!("soundness/{}", suite.name());
        library_beside(&group);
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
        let cases: Vec<Fixture<'_>> = cases.filter(is_safe_to_run).collect();
        let changed = changed(&cases, count);
        let runs = side_by_side(&changed, |_, it| {
            let case = it.case.with_text(it.file, &it.text);
            let program = Program::of_fixture(&group, &it.name, &case);
            let mut command = program.run_by(Compiler::InC, *HOST);
            let run = try_output_of(command.current_dir(&program.above), b"", LIMIT).unwrap();
            run_of(run)
        });
        run_count += runs.len();
        for (it, run) in changed.iter().zip(runs) {
            // A panic is an end that the language gives a program.
            ended_count += usize::from(matches!(run.end, End::Status(0 | 101)));
            if matches!(run.end, End::Status(UNDEFINED_STATUS) | End::Signal) {
                writeln!(wrong, "{}: {}\n{}", it.name, run.end, run.stderr).unwrap();
            }
        }
    }
    println!("{run_count} programs were checked, and {ended_count} ran to an end");
    assert!(run_count > 1000, "{run_count}");
    assert!(ended_count > 50, "{ended_count}");
    assert!(
        wrong.is_empty(),
        "accepted, and does what is undefined:\n{wrong}"
    );
}
