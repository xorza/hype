//! What a checker lets pass is run: a program without `unsafe` never does what has no meaning.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::time::Duration;

use harness::{
    Fixture, Mutator, Question, Suite, is_hon_path, left_out, side_by_side, tell, test_name,
};

use crate::asked::{Compiler, NOWHERE};
use crate::changed::{at_least, is_past_shared_limit, is_tested};
use crate::compared::{Batch, Given};
use crate::host::HOST;
use crate::program::Program;
use crate::run::End;
use crate::settled::{SETTLED, asked_of_peer};
use crate::texts::{Text, facts};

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
    question: Question,
}

impl Changed<'_> {
    fn given(&self) -> String {
        given(self.case, self.file, &self.text)
    }
}

/// The files of `case` with `text` for the one at `file`.
fn given(case: &Fixture<'_>, file: usize, text: &str) -> String {
    Program::given("", &case.with_text(file, text))
}

/// Whether the case has a program that answers for nothing itself, and reaches the system by what it prints alone: no word
/// that a change could put to another use.
fn is_safe_to_run(case: &Fixture<'_>) -> bool {
    let mut modules = case.sources().filter(|(_, (path, _))| !is_hon_path(path));
    let mut has_main = false;
    let is_safe = modules.all(|(_, (_, text))| {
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

/// `text` with one word or line changed, `count` times.
fn changed_at_random(name: &str, text: &str, count: usize) -> Vec<String> {
    let mut mutator = Mutator::of(name);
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

/// Changed copies of each of `cases`, `count` of each module at random.
fn changed<'t>(cases: &'t [Fixture<'t>], count: usize) -> Vec<Changed<'t>> {
    let mut changed = Vec::new();
    for case in cases {
        let mut nth = 0;
        for (file, (path, text)) in case.sources() {
            if is_hon_path(path) {
                continue;
            }
            let mut texts = ended_early(text);
            texts.extend(changed_at_random(case.case(), text, count));
            for text in texts {
                let name = format!("{}_{nth}", case.case());
                nth += 1;
                if is_tested(&name) {
                    let question = asked_of_peer("soundness", &given(case, file, &text));
                    changed.push(Changed {
                        case,
                        name,
                        file,
                        text,
                        question,
                    });
                }
            }
        }
    }
    changed
}

/// Those that parse.
fn parsed<'c, 't>(changed: &'c [Changed<'t>]) -> Vec<&'c Changed<'t>> {
    let texts: Vec<Text<'_>> = changed.iter().map(|it| Text::module(&it.text)).collect();
    let mut facts = facts(Compiler::Peer, &texts).into_iter();
    let with = changed.iter().filter(|_| facts.next().unwrap().parses);
    with.collect()
}

/// Those that nothing is told against by a check of many as one workspace, as the interpreter reads the library anew for each,
/// and with them each that no workspace can have.
fn accepted<'c, 't>(changed: &[&'c Changed<'t>]) -> Vec<&'c Changed<'t>> {
    let members = changed.iter().enumerate().map(|(nth, it)| {
        let case = it.case.with_text(it.file, &it.text);
        Given::member(&it.name, nth, &case)
    });
    let members: Vec<Option<Given>> = members.collect();
    let given: Vec<&Given> = members.iter().flatten().collect();
    let batches: Vec<&[&Given]> = given.chunks(Batch::MEMBERS_MAX).collect();
    let accepted = side_by_side(&batches, |_, batch| Given::accepted(batch.to_vec(), *HOST));
    let accepted: HashSet<&str> = accepted.iter().flatten().map(|it| &*it.name).collect();
    let with = changed.iter().zip(&members);
    let with = with.filter(|(it, member)| member.is_none() || accepted.contains(&*it.name));
    with.map(|(it, _)| *it).collect()
}

#[test]
#[ignore = "`cargo gate-changed` runs it"]
fn no_accepted_program_does_what_is_undefined() {
    let mut asked = Vec::new();
    let mut settled_count = 0;
    let mut late_count = 0;
    let mut checked_count = 0;
    let mut run_count = 0;
    let mut ended_count = 0;
    let mut wrong = String::new();
    for (suite, count) in [(Suite::Check, 24), (Suite::Mir, 24), (Suite::Run, 2)] {
        let mut paths = suite.corpus().cases();
        paths.retain(|path| !is_past_shared_limit(path));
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
        let mut changed = changed(&cases, count);
        let all_count = changed.len();
        changed.retain(|it| !SETTLED.has(&it.question));
        settled_count += all_count - changed.len();
        asked.extend(changed.iter().map(|it| it.question));
        let parsed = parsed(&changed);
        checked_count += parsed.len();
        let accepted = accepted(&parsed);
        let runs = side_by_side(&accepted, |_, it| {
            Compiler::Peer.interpret_given(*HOST, &it.given(), LIMIT)
        });
        run_count += runs.len();
        for (it, run) in accepted.iter().zip(runs) {
            // A panic is an end that the language gives a program.
            ended_count += usize::from(matches!(run.end, End::Status(0 | 101)));
            // It may do anything after that, and the limit is the machine's.
            if matches!(run.end, End::Late(_)) {
                asked.retain(|question| *question != it.question);
                late_count += 1;
            }
            if matches!(run.end, End::Status(UNDEFINED_STATUS) | End::Signal) {
                let given = Given {
                    name: it.name.clone(),
                    text: it.given(),
                };
                let place = given.place();
                writeln!(wrong, "{}: {}\n{}", place.display(), run.end, run.stderr).unwrap();
            }
        }
    }
    if let Some(told) = left_out(
        &test_name(),
        settled_count,
        settled_count + asked.len() + late_count,
    ) {
        tell(&told);
    }
    println!(
        "{checked_count} programs were checked, {run_count} run, {ended_count} ran to an end, and {late_count} past the limit"
    );
    if settled_count == 0 {
        assert!(checked_count > at_least(1000), "{checked_count}");
        assert!(ended_count > at_least(50), "{ended_count}");
    }
    assert!(
        wrong.is_empty(),
        "accepted, and does what is undefined:\n{wrong}"
    );
    for question in &asked {
        SETTLED.add(question);
    }
    assert!(fs::read_dir(&*NOWHERE).unwrap().next().is_none());
}
