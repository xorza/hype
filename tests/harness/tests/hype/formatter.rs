//! Both formatters must agree on the style of every file and preserve its tree and comments.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::slice;
use std::{fs, iter};

use crate::SCRATCH;
use crate::asked::{Compiler, of_both};
use crate::beside::workspace;
use crate::compared::first_difference;
use crate::compiler::scratch_left_in;
use crate::run::{End, Run, fed, gave, printed};
use crate::texts::{Facts, Text, deepest, facts};
use harness::{
    Fixture, Mode, Outcome, Suite, hype_files, is_manifest_path, repository, side_by_side,
};

of_both! {
    fmt_writes_the_files_of_a_package_that_change,
    #[cfg(unix)]
    a_file_of_two_names_is_formatted_once,
    a_text_is_formatted_from_the_standard_input,
    a_workspace_is_formatted_with_its_members,
}

/// A file to format.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Source {
    is_manifest: bool,
    pub(crate) text: String,
}

impl Source {
    fn facts(sources: &[Self]) -> Vec<Facts> {
        let texts = sources.iter().map(|source| Text {
            path: "",
            text: &source.text,
            is_manifest: source.is_manifest,
        });
        facts(&texts.collect::<Vec<_>>())
    }
}

/// What each of the sources that parse becomes. A result is formatted already.
pub(crate) fn formatted(group: &str, sources: Vec<Source>) -> HashMap<Source, String> {
    /// How many files a run is given.
    const FILES_PER_RUN: usize = 64;

    let mut seen = HashSet::new();
    let facts = Source::facts(&sources);
    let sources: Vec<Source> = sources
        .into_iter()
        .zip(facts)
        .filter(|(source, facts)| facts.parses && seen.insert(source.clone()))
        .map(|(source, _)| source)
        .collect();
    let parts: Vec<&[Source]> = sources.chunks(FILES_PER_RUN).collect();
    let texts = side_by_side(&parts, |nth, part| {
        let [bootstrap, reference] = Compiler::BOTH.map(|asked| {
            let folder = asked.place(&format!("formatter/{group}/{nth}"));
            texts_formatted(asked, &folder, part).unwrap_or_else(|wrong| {
                let alone = part.iter().find_map(|source| {
                    texts_formatted(asked, &folder, slice::from_ref(source)).err()
                });
                panic!("{asked:?} {}", alone.unwrap_or(wrong))
            })
        });
        for ((given, expected), source) in bootstrap.iter().zip(&reference).zip(*part) {
            assert!(
                given == expected,
                "{}\n{}",
                source.text,
                first_difference(printed(given), printed(expected))
            );
        }
        reference
    });
    sources
        .into_iter()
        .zip(texts.into_iter().flatten())
        .collect()
}

/// What the files become in one run, over a workspace whose every manifest is a package's.
fn texts_formatted(
    asked: Compiler,
    folder: &str,
    sources: &[Source],
) -> Result<Vec<String>, String> {
    const MAIN: &[u8] = b"fn main() { }\n";
    let mut members = String::from("members = [\n    \"modules\",\n");
    let mut mains = vec![String::from("modules/src/main.hype")];
    let paths: Vec<String> = (0..)
        .zip(sources)
        .map(|(nth, source)| {
            if source.is_manifest {
                writeln!(members, "    \"p{nth}\",").unwrap();
                mains.push(format!("p{nth}/src/main.hype"));
                format!("p{nth}/package.hype")
            } else {
                format!("modules/src/f{nth}.hype")
            }
        })
        .collect();
    members.push_str("]\n");
    let mut files: Vec<(&str, &[u8])> = vec![
        ("workspace.hype", members.as_bytes()),
        ("modules/package.hype", b"name = \"corpus.modules\"\n"),
    ];
    files.extend(mains.iter().map(|path| (path.as_str(), MAIN)));
    for (path, source) in paths.iter().zip(sources) {
        files.push((path, source.text.as_bytes()));
    }
    let written: HashSet<_> = files.iter().map(|&(path, _)| path).collect();
    assert_eq!(written.len(), files.len(), "a source overwrites another");
    let folder = SCRATCH.folder(folder, &files);
    let run = asked.run(&folder, &["fmt"]);
    let read = |path: &String| fs::read_to_string(folder.join(path)).unwrap();
    let texts: Vec<String> = paths.iter().map(read).collect();
    if run.end != End::Status(0) || !run.stderr.is_empty() {
        return Err(format!("{run:?}\n{}", sources[0].text));
    }
    let again = asked.run(&folder, &["fmt", "--check"]);
    if again != printed("") {
        return Err(format!(
            "a second format changes it: {again:?}\n{}",
            texts[0]
        ));
    }
    Ok(texts)
}

/// The files of a case, or of a file that is one.
pub(crate) fn sources_of(path: &str, text: &str) -> Vec<Source> {
    let is_manifest = is_manifest_path(path);
    let case = Fixture::parse(path, text);
    case.files()
        .iter()
        .map(|&(name, text)| Source {
            is_manifest: is_manifest || Fixture::is_manifest(name),
            text: String::from(text),
        })
        .collect()
}

/// Every file of the repository, by its path.
pub(crate) fn every_file() -> Vec<(String, String)> {
    let read = |path: String| {
        let text = fs::read_to_string(repository().join(&path)).unwrap();
        (path, text)
    };
    hype_files().into_iter().map(read).collect()
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn fmt() {
    let corpus = Suite::Fmt.corpus();
    let mut sources = Vec::new();
    for path in corpus.cases() {
        sources.extend(sources_of("case", &fs::read_to_string(path).unwrap()));
    }
    let formatted = formatted("suite", sources);
    corpus.check(Mode::from_env(), |case, text| {
        let text = Fixture::parse(case, text).rewritten(|name, text| {
            let source = Source {
                is_manifest: Fixture::is_manifest(name),
                text: String::from(text),
            };
            let formatted = formatted.get(&source);
            formatted
                .unwrap_or_else(|| panic!("{case}: {name} has an error"))
                .clone()
        });
        vec![Outcome {
            extension: "fmt",
            text,
        }]
    });
}

/// Every file of the repository as it stands, and laid out in two other ways, each of which
/// becomes the same.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_is_formatted_to_one_text_whatever_its_layout() {
    /// The text to give for a line of code.
    type Layout = fn(&str) -> String;
    let layouts: [Layout; 2] = [
        |line| String::from(line.trim_start_matches(' ')),
        |line| {
            line.replace('(', "(\n")
                .replace('[', "[\n")
                .replace('{', "{\n")
        },
    ];
    let mut paths = Vec::new();
    let mut sources = Vec::new();
    for (path, text) in every_file() {
        let of_file = sources_of(&path, &text);
        paths.extend(iter::repeat_n(path, of_file.len()));
        sources.extend(of_file);
    }
    let mut laid_out = Vec::new();
    for ((path, source), facts) in paths.iter().zip(&sources).zip(Source::facts(&sources)) {
        // A line of a string of several is no code.
        let is_code = facts.parses && !facts.has_block;
        for layout in layouts.iter().filter(|_| is_code) {
            let lines = source.text.split_inclusive('\n').map(|line| {
                // A line end in one of these is another text.
                if line.contains("//") || line.contains(['"', '\'']) {
                    String::from(line)
                } else {
                    layout(line)
                }
            });
            let changed = Source {
                is_manifest: source.is_manifest,
                text: lines.collect(),
            };
            laid_out.push((path, source, changed));
        }
    }
    let changed = laid_out.iter().map(|(_, _, changed)| changed.clone());
    let formatted = formatted("layouts", sources.iter().cloned().chain(changed).collect());
    laid_out.retain(|(_, _, changed)| formatted.contains_key(changed));
    // Most of them parse: a sweep that formats none proves nothing.
    assert!(laid_out.len() > 600, "{}", laid_out.len());
    for (path, source, changed) in &laid_out {
        let texts = [changed, *source].map(|source| printed(&formatted[source]));
        let [given, expected] = texts;
        assert!(
            given == expected,
            "{path}:\n{}",
            first_difference(given, expected)
        );
    }
}

/// Where each run of letters and digits ends, and each other character but a blank.
fn token_ends(text: &str) -> Vec<usize> {
    let is_word = |it: char| it.is_alphanumeric() || it == '_';
    let mut ends = Vec::new();
    for (at, it) in text.char_indices() {
        let end = at + it.len_utf8();
        let goes_on = is_word(it) && text[end..].starts_with(is_word);
        if !it.is_whitespace() && !goes_on {
            ends.push(end);
        }
    }
    ends
}

/// A comment after each token of an item, or of a manifest's line, stays behind what it stood behind.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_comment_stays_where_it_is_put() {
    const COMMENT: &str = "// here";
    let without_blanks = |text: &str| -> String {
        text.chars()
            .filter(|it| !it.is_whitespace() && *it != ',')
            .collect()
    };
    let mut commented = Vec::new();
    for path in Suite::Fmt.corpus().cases() {
        let text = fs::read_to_string(path.with_extension("fmt")).unwrap();
        for source in sources_of("case", &text) {
            // What starts a line after an empty one is another item, as one's own lines are further in.
            let mut items: Vec<String> = Vec::new();
            for part in source.text.split_inclusive("\n\n") {
                match items.last_mut() {
                    Some(item) if part.starts_with([' ', '}']) => item.push_str(part),
                    _ => items.push(String::from(part)),
                }
            }
            for item in items {
                commented.extend(token_ends(&item).into_iter().map(|end| {
                    let (before, after) = item.split_at(end);
                    let changed = Source {
                        is_manifest: source.is_manifest,
                        text: format!("{before} {COMMENT}\n{after}"),
                    };
                    (without_blanks(before), changed)
                }));
            }
        }
    }
    let texts = commented.iter().map(|(_, source)| source.clone()).collect();
    let formatted = formatted("comments", texts);
    assert!(formatted.len() >= 1000, "{}", formatted.len());
    for (before, source) in &commented {
        let Some(text) = formatted.get(source) else {
            continue;
        };
        let at = text.find(COMMENT).unwrap();
        assert_eq!(
            without_blanks(&text[..at]),
            *before,
            "{}\nbecame\n{text}",
            source.text
        );
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_tree_as_deep_as_one_gets_fits_the_stack() {
    let cases = [
        ("{ ", "a", " }"),
        ("f(", "a", ")"),
        ("[", "a", "]"),
        ("-(", "a", ")"),
        ("-!", "a", ""),
        ("|a| ", "a", ""),
        ("if a { } else ", "{ }", ""),
        ("match a { b => ", "c", " }"),
        ("", "a", " + a"),
        ("", "a", ".b()"),
        ("", "a", " else a"),
    ];
    let texts = cases.map(|(open, middle, close)| {
        let nested = |count: usize| {
            let (open, close) = (open.repeat(count), close.repeat(count));
            format!("fn f() {{ {open}{middle}{close} }}")
        };
        let count = deepest(nested);
        assert!(count >= 60, "{open}{middle}{close}: {count}");
        Source {
            is_manifest: false,
            text: nested(count),
        }
    });
    assert_eq!(formatted("deep", Vec::from(texts)).len(), cases.len());
}

/// The code of this repository is in the one style: all but the suites whose layout is a part
/// of what they test, or whose places in a file are.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_code_of_the_repository_is_formatted() {
    let apart = [
        "tests/cases/build/",
        "tests/cases/check/",
        "tests/cases/fmt/",
        "tests/cases/interpret/",
        "tests/cases/ir/",
        "tests/cases/manifest/",
        "tests/cases/mir/",
        "tests/cases/syntax/",
        "tests/cases/target/",
    ];
    let mut files = every_file();
    files.retain(|(path, _)| !apart.iter().any(|folder| path.starts_with(folder)));
    let sources = files.iter().flat_map(|(path, text)| sources_of(path, text));
    let formatted = formatted("repository", sources.collect());
    let mut unformatted = String::new();
    for (path, text) in &files {
        let styled = Fixture::parse(path, text).rewritten(|name, text| {
            let source = Source {
                is_manifest: Fixture::is_manifest(name) || is_manifest_path(path),
                text: String::from(text),
            };
            // One with an error is there for it.
            formatted.get(&source).cloned().unwrap_or(source.text)
        });
        if styled == *text {
            continue;
        }
        match Mode::from_env() {
            Mode::Bless => fs::write(repository().join(path), styled).unwrap(),
            Mode::Compare => unformatted.extend(["  ", path.as_str(), "\n"]),
        }
    }
    assert!(
        unformatted.is_empty(),
        "not in the one style, which HYPE_BLESS=1 writes them in:\n{unformatted}"
    );
}

fn fmt_writes_the_files_of_a_package_that_change(asked: Compiler) {
    const UGLY: &[u8] = b"fn  one(){}";
    const FORMATTED: &[u8] = b"fn one() { }\n";
    const WRONG: &[u8] = b"fn  one( { }";
    const MARKED: &[u8] = b"\xef\xbb\xbffn one() { }\n";
    let folder = SCRATCH.folder(
        &asked.place("formatter/package"),
        &[
            (
                "app/package.hype",
                b"\xef\xbb\xbfname=\"mona.app\"\ndependencies = (json: (path: \"../json\"))\n",
            ),
            ("app/src/main.hype", UGLY),
            ("app/src/same.hype", FORMATTED),
            ("app/src/deep/one.hype", UGLY),
            ("app/src/deep/two.hype", MARKED),
            ("json/package.hype", b"name=\"mona.json\"\n"),
            ("json/src/main.hype", UGLY),
            ("wrong/package.hype", b"name = \"mona.wrong\"\n"),
            ("wrong/src/a.hype", WRONG),
            ("wrong/src/b.hype", UGLY),
        ],
    );
    let read = |path: &str| fs::read(folder.join(path)).unwrap();
    let app = folder.join("app");
    let names = "package.hype\nsrc/main.hype\nsrc/deep/one.hype\nsrc/deep/two.hype\n";

    let checked = asked.run(&app, &["fmt", "--check"]);
    assert_eq!(checked, gave(1, names, "4 files are not formatted\n"));
    assert_eq!(read("app/src/main.hype"), UGLY);

    // A file that does not change is not written: it could not be here.
    let same = app.join("src/same.hype");
    let mut permissions = fs::metadata(&same).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&same, permissions.clone()).unwrap();
    assert_eq!(asked.run(&app, &["fmt"]), printed(names));
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "the file is this test's own, and Windows deletes none that is read-only"
    )]
    permissions.set_readonly(false);
    fs::set_permissions(&same, permissions).unwrap();
    assert_eq!(
        read("app/package.hype"),
        b"name = \"mona.app\"\ndependencies = (json: (path: \"../json\"))\n"
    );
    assert_eq!(read("app/src/main.hype"), FORMATTED);
    assert_eq!(read("app/src/deep/one.hype"), FORMATTED);
    assert_eq!(read("app/src/deep/two.hype"), FORMATTED);
    // Nothing it was written by stays.
    assert_eq!(scratch_left_in(&app.join("src")), [""; 0]);
    // What it depends on is left alone.
    assert_eq!(read("json/src/main.hype"), UGLY);
    assert_eq!(asked.run(&app, &["fmt", "--check"]), printed(""));

    // A file with an error stays, and the one beside it does not.
    let run = asked.run(&folder, &["fmt", "wrong"]);
    assert_eq!(run.end, End::Status(1));
    assert_eq!(run.stdout, "wrong/src/b.hype\n");
    assert_eq!(
        run.stderr,
        "wrong/src/a.hype:1:10: error: expected a name, found `{`\nfn  one( { }\n         ^\n"
    );
    assert_eq!(read("wrong/src/a.hype"), WRONG);
    assert_eq!(read("wrong/src/b.hype"), FORMATTED);
}

/// A file that two names lead to, as the manifest of two packages, is written once, and is by the other name what
/// it is to be.
#[cfg(unix)]
fn a_file_of_two_names_is_formatted_once(asked: Compiler) {
    use std::os::unix::fs::PermissionsExt as _;

    let root = SCRATCH.folder(
        &asked.place("fmt/linked"),
        &[
            ("workspace.hype", b"members = [\"a\", \"b\"]\n"),
            ("a/package.hype", b"name=\"t.linked\""),
            ("a/src/a.hype", b"fn  one(){}"),
            ("b/src/b.hype", b"fn  one(){}"),
        ],
    );
    std::os::unix::fs::symlink("../a/package.hype", root.join("b/package.hype")).unwrap();
    assert_eq!(
        asked.run(&root, &["fmt"]),
        printed("a/package.hype\na/src/a.hype\nb/package.hype\nb/src/b.hype\n")
    );
    let read = |name: &str| fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("b/package.hype"), "name = \"t.linked\"\n");
    assert_eq!(read("b/src/b.hype"), "fn one() { }\n");
    let link = fs::symlink_metadata(root.join("b/package.hype")).unwrap();
    assert!(link.is_symlink());

    let target = root.join("a/package.hype");
    fs::write(&target, b"name=\"t.changed\"").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o750)).unwrap();
    let long = format!("b/src/{}.hype", "a".repeat(249));
    fs::write(root.join(&long), b"fn  two(){}").unwrap();
    assert_eq!(
        asked.run(&root, &["fmt", "b"]),
        printed(&format!("b/package.hype\n{long}\n"))
    );
    assert_eq!(read("a/package.hype"), "name = \"t.changed\"\n");
    assert!(root.join("b/package.hype").is_symlink());
    assert_eq!(
        target.metadata().unwrap().permissions().mode() & 0o777,
        0o750
    );
    assert_eq!(read(&long), "fn two() { }\n");
}

/// A module or a manifest, by which of the two parses.
fn a_text_is_formatted_from_the_standard_input(asked: Compiler) {
    let cases: [(&[u8], Run); 10] = [
        (b"\xef\xbb\xbffn  one(){}", printed("fn one() { }\n")),
        (b"fn  one(){}", printed("fn one() { }\n")),
        (b"name=\"mona.app\"", printed("name = \"mona.app\"\n")),
        (
            b"// a comment\n\n\n// two",
            printed("// a comment\n\n// two\n"),
        ),
        (b"", printed("")),
        // The error of a module stands behind that of a manifest, and here before it.
        (
            b"fn  one( { }",
            gave(
                1,
                "",
                "<stdin>:1:10: error: expected a name, found `{`\nfn  one( { }\n         ^\n",
            ),
        ),
        (
            b"name = 1\nname",
            gave(
                1,
                "",
                "<stdin>:2:5: error: expected `=`, found the end of the file\nname\n    ^\n",
            ),
        ),
        // Even: a module's.
        (
            b"1",
            gave(
                1,
                "",
                "<stdin>:1:1: error: expected an item, found a number\n1\n^\n",
            ),
        ),
        (
            b"fn a() { }\xff",
            gave(1, "", "<stdin>: error: not UTF-8\n"),
        ),
        (b"fn one() { }\r\n", printed("fn one() { }\n")),
    ];
    let folder = SCRATCH.folder(&asked.place("formatter/input"), &[]);
    for (input, expected) in cases {
        let run = fed(asked.command().args(["fmt", "--stdin"]), &folder, input);
        assert_eq!(run, expected, "{}", String::from_utf8_lossy(input));
    }
}

fn a_workspace_is_formatted_with_its_members(asked: Compiler) {
    let root = workspace(&asked.place("formatter/workspace"));
    assert_eq!(asked.run(&root, &["fmt", "--check"]), gave(0, "", ""));
    let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    let file = fs::read_to_string(root.join("workspace.hype")).unwrap();
    // A mark at its start keeps no command that takes it away from its packages.
    write(
        "workspace.hype",
        &format!("\u{feff}{}", file.replace(" = ", "=")),
    );
    write("app/src/main.hype", "fn  main(){}");
    write("alone/src/main.hype", "fn  main(){}");
    // A package that is not listed is none of it.
    let names = "workspace.hype\napp/src/main.hype\n";
    assert_eq!(asked.run(&root, &["fmt"]), printed(names));
    assert_eq!(
        fs::read_to_string(root.join("workspace.hype")).unwrap(),
        file
    );
    assert_eq!(
        asked.run(&root, &["fmt", "alone"]),
        printed("alone/src/main.hype\n")
    );

    // The members of a workspace whose file is wrong are not known, so it alone is told of.
    write("app/src/main.hype", "fn  main(){}");
    write("workspace.hype", "members = [\"app\", 1]\n");
    let error = "workspace.hype:1:19: error: expected a string with no substitution\n\
                 members = [\"app\", 1]\n                  ^\n";
    assert_eq!(asked.run(&root, &["fmt"]), gave(1, "", error));
}
