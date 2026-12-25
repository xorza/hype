//! What a debugger reads in an executable, which the compiler in Hype alone writes: DWARF on
//! every target, and a PDB beside it for Windows.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use corpus::{DebugCall, DebugInfo, DebugRow, Executable, Pdb, PdbCall, side_by_side};

use crate::SCRATCH;
use crate::compiler::{COMPILER, PACKAGE, hype};
use crate::host::{TARGETS, WINDOWS, executable, mark_of_hype};
use crate::run::printed;

/// The line a PDB has for code that no source line wrote.
const HIDDEN_LINE: u32 = 0xfe_efee;

/// The innermost call whose code is at `addr`.
fn call_at(calls: &[DebugCall], addr: u64) -> Option<&DebugCall> {
    let has_addr = |call: &&DebugCall| call.runs.iter().any(|run| (run.0..run.1).contains(&addr));
    let call = calls.iter().find(has_addr)?;
    Some(call_at(&call.calls, addr).unwrap_or(call))
}

/// Each call has code, in runs apart from each other, and those in it are inside one of them.
fn check_calls(calls: &[DebugCall], around: &[(u64, u64)], case: &str) {
    for call in calls {
        assert!(!call.runs.is_empty(), "{case}: {call:?}");
        assert!(
            call.runs.iter().all(|run| run.0 < run.1),
            "{case}: {call:?}"
        );
        assert!(call.runs.is_sorted_by(|a, b| a.1 < b.0), "{case}: {call:?}");
        for run in &call.runs {
            let is_inside = |around: &(u64, u64)| around.0 <= run.0 && run.1 <= around.1;
            assert!(around.iter().any(is_inside), "{case}: {call:?}");
        }
        check_calls(&call.calls, &call.runs, case);
    }
}

/// The debug info of an executable is of its whole code, a function after another, and each
/// row at a place a file of the program has: one of `package`, or of another where the
/// repository, or a copy of it, at `root` has it.
fn check_debug_info(file: &[u8], package: &Path, root: &Path, case: &str) {
    let executable = Executable::read(file);
    let info = DebugInfo::read(&executable).expect("an executable has debug info");
    let text = executable.section("text").unwrap();
    assert_eq!(info.rows[0].addr, text.addr, "{case}");
    assert_eq!(info.end, text.addr + text.bytes.len() as u64, "{case}");
    assert!(info.rows.is_sorted_by(|a, b| a.addr < b.addr), "{case}");

    // How many characters each line has, of each file.
    let mut lines: HashMap<&str, Vec<u32>> = HashMap::new();
    let file_of = |path: &str| match path.split_once('/').unwrap() {
        ("src", _) => package.join(path),
        ("hype.core", path) => root.join("library/core").join(path),
        ("hype.std", path) => root.join("library/std").join(path),
        (name, path) => {
            let folder = name.strip_prefix("hype.").unwrap();
            root.join("compiler/hype").join(folder).join(path)
        }
    };
    let mut functions = info.functions.iter().peekable();
    let mut row_of_function = 0;
    let mut calls: &[DebugCall] = &[];
    let mut own_file = None;
    for row in &info.rows {
        if let Some(function) = functions.next_if(|function| function.addr == row.addr) {
            row_of_function = 0;
            calls = &function.calls;
            own_file = function.declared.as_ref().map(|(path, _)| path);
            let end = function.addr + u64::from(function.len);
            check_calls(calls, &[(function.addr, end)], case);
            let place = row.place.as_ref();
            let declared = place.map(|(path, line, _)| (path.clone(), *line));
            assert_eq!(function.declared, declared, "{case}: {}", function.name);
        }
        // The body begins with the second row, where a debugger stops.
        let is_prologue_end = row_of_function == 1;
        assert_eq!(row.is_prologue_end, is_prologue_end, "{case}: {row:?}");
        row_of_function += 1;
        // A row is in the file of the function whose code it is.
        let call = call_at(calls, row.addr);
        let file = call.map_or(own_file, |call| Some(&call.declared.0));
        assert_eq!(
            row.place.as_ref().map(|place| &place.0),
            file,
            "{case}: {row:?}"
        );
        let Some((path, line, col)) = &row.place else {
            continue;
        };
        let lens = lines.entry(path).or_insert_with(|| {
            let text = fs::read_to_string(file_of(path));
            let text = text.unwrap_or_else(|error| panic!("{case}: {path}: {error}"));
            let lines = text.lines();
            lines
                .map(|line| line.chars().count().try_into().unwrap())
                .collect()
        });
        let len = lens[*line as usize - 1];
        assert!((1..=len).contains(col), "{case}: {row:?}");
    }
    assert_eq!(functions.next(), None, "{case}: a function with no row");
}

/// The line of a row in a function with `calls` in it: that of a call, for the code of one.
fn line_in(calls: &[DebugCall], row: &DebugRow) -> Option<u32> {
    let has_row = |call: &&DebugCall| {
        let mut runs = call.runs.iter();
        runs.any(|run| (run.0..run.1).contains(&row.addr))
    };
    match calls.iter().find(has_row) {
        Some(call) => Some(call.place.1),
        None => row.place.as_ref().map(|(_, line, _)| *line),
    }
}

/// The calls of a function in a PDB are those of the DWARF, by their names, their code and its lines.
fn check_pdb_calls(
    given: &[PdbCall],
    expected: &[DebugCall],
    rows: &[DebugRow],
    start: u64,
    case: &str,
) {
    assert_eq!(given.len(), expected.len(), "{case}");
    for (call, expected) in given.iter().zip(expected) {
        assert_eq!(call.name, expected.name, "{case}");
        assert_eq!(call.declared, expected.declared, "{case}");
        let mut lines: Vec<(u32, u32, u32)> = Vec::new();
        let offset = |addr: u64| u32::try_from(addr - start).unwrap();
        for run in &expected.runs {
            let first = rows.partition_point(|row| row.addr < run.0);
            let count = rows[first..].partition_point(|row| row.addr < run.1);
            for (nth, row) in rows[first..first + count].iter().enumerate() {
                let line = line_in(&expected.calls, row).unwrap();
                if nth != 0 && lines.last().unwrap().2 == line {
                    continue;
                }
                if nth != 0 {
                    lines.last_mut().unwrap().1 = offset(row.addr);
                }
                lines.push((offset(row.addr), offset(run.1), line));
            }
        }
        assert_eq!(call.lines, lines, "{case}: {}", call.name);
        check_pdb_calls(&call.calls, &expected.calls, rows, start, case);
    }
}

/// The PDB of an executable says of its functions what the DWARF does, by their names and by
/// their places.
fn check_pdb(file: &[u8], path: &Path, case: &str) {
    let pdb = Pdb::read(&fs::read(path).unwrap());
    let name = path.file_name().unwrap().to_str().unwrap();
    let record = (pdb.id, pdb.age, String::from(name));
    assert_eq!(Executable::pdb_record(file), Some(record), "{case}");

    let executable = Executable::read(file);
    // The headers of the sections, which the PDB holds too, are the executable's own.
    let headers = pdb.section_headers();
    assert_eq!(headers.len(), 40 * executable.sections().len(), "{case}");
    let mut places = file.windows(headers.len());
    assert!(places.any(|bytes| bytes == headers), "{case}");
    let info = DebugInfo::read(&executable).unwrap();
    let start = executable.section("text").unwrap().addr;
    assert_eq!(pdb.functions.len(), info.functions.len(), "{case}");
    let mut rows = info.rows.iter().peekable();
    for (function, expected) in pdb.functions.iter().zip(&info.functions) {
        assert_eq!(function.name, expected.name, "{case}");
        let addr = start + u64::from(function.offset);
        assert_eq!(addr, expected.addr, "{case}: {}", function.name);
        check_pdb_calls(&function.calls, &expected.calls, &info.rows, start, case);
        // A line for each row, but for one on the line of the row before it. The code of a call is of
        // the line of the outermost one.
        let mut lines: Vec<(u32, u32)> = Vec::new();
        let end = addr + u64::from(function.len);
        let mut file = None;
        while let Some(row) = rows.next_if(|row| row.addr < end) {
            let line = line_in(&expected.calls, row).unwrap_or(HIDDEN_LINE);
            file = file.or_else(|| row.place.as_ref().map(|(path, _, _)| path.clone()));
            if lines.len() < 2 || lines.last().is_some_and(|last| last.1 != line) {
                lines.push(((row.addr - addr).try_into().unwrap(), line));
            }
        }
        let lines = expected.declared.as_ref().map(|_| (file.unwrap(), lines));
        assert_eq!(function.lines, lines, "{case}: {}", function.name);
    }
    assert_eq!(rows.next(), None, "{case}");
    let offsets: Vec<u32> = pdb.functions.iter().map(|it| it.offset).collect();
    assert_eq!(pdb.addresses(), offsets, "{case}");
    let last = pdb.functions.last().unwrap();
    assert_eq!(pdb.find(&last.name), Some(last.offset), "{case}");
}

const STEPS: &str = "\
@cold fn add(a: i32, b: i32) -> i32 {
    a + b
}

@cold fn pick(is_first: bool, n: i32) -> i32 {
    mut value = n + 1
    if is_first {
        value += 2
    } else {
        value -= 3
    }
    value
}

@cold fn count(to: i32) {
    mut at = 0_i32
    while at < to {
        if to > 1 {
            at = add(at, 0)
        }
        at += 1
    }
}

struct T { x: i32 }

impl T {
    @cold fn get(self: &Self) -> i32 { self.x }
}

fn main() {
    pick(true, 5).drop()
    count(2)
    T(x: 1).get().drop()
    t.get().drop()
}
";

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_step_of_a_body_begins_a_row() {
    let above = SCRATCH.folder("debug_info/steps", &[]);
    let steps = format!("use main.t\n{STEPS}");
    let package = SCRATCH.folder(
        "debug_info/steps/steps",
        &[
            ("package.hype", b"name = \"mona.steps\"\n"),
            ("src/main.hype", steps.as_bytes()),
            ("src/main/t.hype", b"@cold pub fn get() -> i32 { 2 }\n"),
        ],
    );
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, "--output", "a.exe", "steps"];
        assert_eq!(hype(&above, &args), printed(""));
        let file = executable(&above.join("a.exe"), &mark_of_hype(target));
        check_debug_info(&file, &package, &above, target);
        let info = DebugInfo::read(&Executable::read(&file)).unwrap();
        // The line and the column of each row of a function, the lines as `STEPS` has them.
        let places = |name: &str| -> Vec<(u32, u32)> {
            let name = format!("main.{name}");
            let function = info.functions.iter().find(|it| it.name == name).unwrap();
            let addrs = function.addr..function.addr + u64::from(function.len);
            let rows = info.rows.iter().filter(|row| addrs.contains(&row.addr));
            rows.map(|row| {
                let (path, line, col) = row.place.as_ref().unwrap();
                assert_eq!(path, "src/main.hype");
                (line - 1, *col)
            })
            .collect()
        };
        // The frame and the parameters, the sum, the return at the brace, and the panic, which
        // is the sum's.
        assert_eq!(places("add"), [(1, 10), (2, 5), (3, 1), (2, 5)], "{target}");
        let lines = |name: &str| -> Vec<u32> { places(name).iter().map(|at| at.0).collect() };
        // Each way of an `if` is of its own lines, and neither goes back to the `if` as it ends. No
        // instruction is of line 12, as the value is in its register. The panics are last, and the way
        // of the `else` comes first, by the order of the form.
        assert_eq!(lines("pick"), [5, 6, 7, 10, 8, 13, 6, 10, 8], "{target}");
        // The loop is entered at a row of its own, as no other step is ahead of it.
        // The end of a loop's body goes on to the condition, and the call in it to the next step.
        // The sum's panic goes on with the sum's line, and the loop is after what follows it.
        assert_eq!(lines("count"), [15, 17, 17, 23, 18, 19, 21], "{target}");

        if target == WINDOWS {
            check_pdb(&file, &above.join("a.pdb"), target);
            // Two names of one hash, which takes no notice of their cases.
            let pdb = Pdb::read(&fs::read(above.join("a.pdb")).unwrap());
            let places = ["main.T.get", "main.t.get"].map(|name| {
                let function = pdb.functions.iter().find(|it| it.name == name).unwrap();
                assert_eq!(pdb.find(name), Some(function.offset));
                function.offset
            });
            assert_ne!(places[0], places[1]);
            assert_eq!(pdb.find("main.T.GET"), None);
        }
    }
}

/// Two programs hold nearly all the language: the compiler, looked at for Windows, which has both
/// forms, and the tour, for the others. Refused: each case of `tests/run`, a hundred builds more.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_has_the_debug_info_of_its_whole_code() {
    const TOUR: &str = "examples/tour";
    let root = COMPILER.ancestors().nth(3).unwrap();
    let builds = TARGETS.map(|(target, _)| {
        let package = if target == WINDOWS { PACKAGE } else { TOUR };
        (package, target)
    });
    side_by_side(&builds, |_, &(package, target)| {
        let folder = SCRATCH.folder(&format!("debug_info/whole/{target}"), &[]);
        let path = folder.join("program.exe");
        let output = path.to_str().unwrap();
        let args = ["build", "--target", target, "--output", output, package];
        assert_eq!(hype(root, &args), printed(""));
        let file = executable(&path, &mark_of_hype(target));
        check_debug_info(&file, &root.join(package), root, target);

        let info = DebugInfo::read(&Executable::read(&file)).unwrap();
        let mut names = HashSet::new();
        for function in &info.functions {
            assert!(names.insert(&function.name), "{} is twice", function.name);
        }
        if target == WINDOWS {
            let path = path.with_extension("pdb");
            check_pdb(&file, &path, target);
            let pdb = Pdb::read(&fs::read(path).unwrap());
            // Of the 4096 chains the PDB's tables have, many hold several.
            assert!(pdb.functions.len() > 1024, "{}", pdb.functions.len());
            for function in &pdb.functions {
                let found = pdb.find(&function.name);
                assert_eq!(found, Some(function.offset), "{}", function.name);
            }
        }
    });
}

/// Two packages may lie in folders of one name, and two modules may name a type alike.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn what_is_named_alike_is_told_apart() {
    const P: &str = "export struct P { export x: i32 }\n@cold export fn make() -> P { P(x: 1) }\n";
    let main = "\
use a.m
use b.m.one
use b.n

trait Get { fn get(self: &Self) -> i32 }
impl Get for m.P { @cold fn get(self: &Self) -> i32 { self.x } }
impl Get for n.P { @cold fn get(self: &Self) -> i32 { self.x } }

@cold fn got[T: Get](value: T) -> i32 { value.get() }

fn main() {
    got(m.make()).drop()
    got(n.make()).drop()
    one().drop()
}
";
    let above = SCRATCH.folder(
        "debug_info/alike",
        &[
            ("a/util/package.hype", b"name = \"mona.first\"\n"),
            ("a/util/src/m.hype", P.as_bytes()),
            ("b/util/package.hype", b"name = \"mona.second\"\n"),
            ("b/util/src/m.hype", b"@cold export fn one() -> i32 { 1 }\n"),
            ("b/util/src/n.hype", P.as_bytes()),
            (
                "app/package.hype",
                b"name = \"mona.app\"\n\
                  dependencies = (a: (path: \"../a/util\"), b: (path: \"../b/util\"))\n",
            ),
            ("app/src/main.hype", main.as_bytes()),
        ],
    );
    let args = ["build", "--target", WINDOWS, "--output", "a.exe", "app"];
    assert_eq!(hype(&above, &args), printed(""));
    let file = fs::read(above.join("a.exe")).unwrap();
    let info = DebugInfo::read(&Executable::read(&file)).unwrap();
    let functions: Vec<(&str, &str)> = info
        .functions
        .iter()
        .filter_map(|it| Some((it.name.as_str(), it.declared.as_ref()?.0.as_str())))
        .collect();
    assert_eq!(
        functions,
        [
            ("main.main", "src/main.hype"),
            ("mona.first/m.make", "mona.first/src/m.hype"),
            ("main.got[mona.first/m.P]", "src/main.hype"),
            ("mona.second/n.make", "mona.second/src/n.hype"),
            ("main.got[mona.second/n.P]", "src/main.hype"),
            ("mona.second/m.one", "mona.second/src/m.hype"),
            ("main.<mona.first/m.P as main.Get>.get", "src/main.hype"),
            ("main.<mona.second/n.P as main.Get>.get", "src/main.hype"),
        ]
    );
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_stripped_of_its_debug_info_runs_the_same_code() {
    let above = SCRATCH.folder("debug_info/stripped", &[]);
    SCRATCH.folder(
        "debug_info/stripped/pong",
        &[
            ("package.hype", b"name = \"mona.game\"\nunsafe = true\n"),
            ("src/main.hype", b"fn main() { }\n"),
        ],
    );
    for (target, _) in TARGETS {
        let build = |name: &str, options: &[&str]| {
            let output = format!("out/{name}.exe");
            let args = ["build", "pong", "--target", target, "--output", &output];
            assert_eq!(hype(&above, &[&args[..], options].concat()), printed(""));
            let path = above.join(output);
            let file = executable(&path, &mark_of_hype(target));
            fs::remove_file(&path).unwrap();
            // Windows alone has a second file, which the name of the executable gives the name of.
            let pdb = fs::read(path.with_extension("pdb")).ok();
            (file, pdb)
        };
        let (whole, pdb) = build("whole", &[]);
        let (stripped, no_pdb) = build("stripped", &["--strip"]);
        assert_eq!(pdb.is_some(), target == WINDOWS);
        assert_eq!(no_pdb, None);
        assert!(
            build("whole", &[]) == (whole.clone(), pdb),
            "two builds are one"
        );

        let has_name = |file: &[u8]| file.windows(9).any(|bytes| bytes == b"main.main");
        assert!(has_name(&stripped), "{target}");
        let (whole, stripped) = (Executable::read(&whole), Executable::read(&stripped));
        assert!(DebugInfo::read(&whole).is_some(), "{target}");
        assert_eq!(DebugInfo::read(&stripped), None, "{target}");
        let names = |executable: &Executable| -> Vec<String> {
            let sections = executable.sections().iter();
            sections.map(|section| section.name.clone()).collect()
        };
        let mut left = names(&whole);
        left.retain(|name| !name.starts_with("debug_") && name != "buildid");
        assert_eq!(left, names(&stripped), "{target}");
        // Where the code stands is not compared: the headers of the debug info stand before it.
        let code = |executable: &Executable| executable.section("text").unwrap().bytes.clone();
        assert_eq!(code(&whole), code(&stripped), "{target}");
    }
}

/// A line for each call: how deep it is, the name, what declares it and where the call is.
fn told(calls: &[DebugCall], depth: usize, out: &mut Vec<String>) {
    for call in calls {
        let ((file, line), (from, at, col)) = (&call.declared, &call.place);
        let name = &call.name;
        out.push(format!("{depth} {name} {file}:{line} at {from}:{at}:{col}"));
        told(&call.calls, depth + 1, out);
    }
}

/// A function in the place of a call keeps its name, its lines and the place of the call, in a tree
/// where one is in another. Two of one function are two calls.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_function_in_the_place_of_a_call_is_told_of() {
    let main = "\
use shapes.twice

fn halved(of: i64) -> i64 {
    of / 2
}

@cold fn both(of: i64) -> i64 {
    halved(of) + twice(of)
}

fn main() {
    both(3).drop()
}
";
    let shapes = "\
fn sum(a: i64, b: i64) -> i64 {
    a + b
}

pub fn twice(of: i64) -> i64 {
    sum(sum(of, 1), of)
}
";
    let package = SCRATCH.folder(
        "debug_info/calls",
        &[
            ("package.hype", b"name = \"mona.calls\"\n"),
            ("src/main.hype", main.as_bytes()),
            ("src/shapes.hype", shapes.as_bytes()),
        ],
    );
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, "--output", "a.exe"];
        assert_eq!(hype(&package, &args), printed(""));
        let file = executable(&package.join("a.exe"), &mark_of_hype(target));
        check_debug_info(&file, &package, &package, target);
        if target == WINDOWS {
            check_pdb(&file, &package.join("a.pdb"), target);
        }
        let info = DebugInfo::read(&Executable::read(&file)).unwrap();
        let function = info.functions.iter().find(|it| it.name == "main.both");
        let function = function.unwrap();
        let mut calls = Vec::new();
        told(&function.calls, 0, &mut calls);
        assert_eq!(
            calls,
            [
                "0 main.halved src/main.hype:3 at src/main.hype:8:5",
                "0 shapes.twice src/shapes.hype:5 at src/main.hype:8:18",
                "1 shapes.sum src/shapes.hype:1 at src/shapes.hype:6:9",
                "1 shapes.sum src/shapes.hype:1 at src/shapes.hype:6:5",
            ],
            "{target}"
        );
        let names: Vec<&str> = info.functions.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(
            names,
            ["_start", "main.main", "main.both", "panic"],
            "{target}"
        );
    }
}
