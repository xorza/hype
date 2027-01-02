//! What a debugger reads in the file beside an executable, which the compiler in Hype alone writes: DWARF for Linux
//! and macOS, and a PDB for Windows.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::Path;

use harness::{
    DebugCall, DebugInfo, DebugPlace, DebugVariable, Executable, Pdb, PdbCall, PdbPlace,
    PdbVariable, remove_folder, repository, side_by_side,
};

use crate::SCRATCH;
use crate::compiler::{COMPILER, PACKAGE, built_for, hype, self_built};
use crate::host::{TARGETS, WINDOWS, debug_file, executable, mark};
use crate::run::printed;

/// The line a PDB has for code that no source line wrote.
const HIDDEN_LINE: u32 = 0xfe_efee;

/// The kinds of the program headers whose bytes a debug file has: a note, and these headers.
const PT_NOTE: u32 = 4;
const PT_PHDR: u32 = 6;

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
        check_variables(&call.variables, case);
    }
}

/// Where a variable moves, each place is in the order of the code and is not empty, and it starts and ends in
/// code that the variable's name is known in.
fn check_variables(variables: &[DebugVariable], case: &str) {
    for variable in variables {
        let known = &variable.runs;
        let place = match &variable.place {
            DebugPlace::Gone => continue,
            DebugPlace::Stays(place) => {
                assert!(!place.is_empty(), "{case}: {variable:?}");
                continue;
            }
            DebugPlace::Moves(places) => places,
        };
        assert!(!place.is_empty(), "{case}: {variable:?}");
        assert!(
            place.is_sorted_by(|a, b| a.1 <= b.0),
            "{case}: {variable:?}"
        );
        for (start, end, place) in place {
            assert!(start < end, "{case}: {variable:?}");
            assert!(!place.is_empty(), "{case}: {variable:?}");
            let starts = known.iter().any(|run| run.0 <= *start && *start < run.1);
            assert!(starts, "{case}: {variable:?}");
            let ends = known.iter().any(|run| run.0 < *end && *end <= run.1);
            assert!(ends, "{case}: {variable:?}");
        }
    }
}

/// The files that a program is made of: those of `package`, and of another where the repository has it.
struct Sources<'p> {
    package: &'p Path,
    /// How many characters each line has, of each file read so far.
    lens: HashMap<String, Vec<u32>>,
}

impl<'p> Sources<'p> {
    fn new(package: &'p Path) -> Self {
        Self {
            package,
            lens: HashMap::new(),
        }
    }

    /// How many characters a line has, which is one the file has.
    fn line_len(&mut self, path: &str, line: u32) -> u32 {
        if !self.lens.contains_key(path) {
            let file = match path.split_once('/').unwrap() {
                ("src", _) => self.package.join(path),
                (name, path) => {
                    let name = name.strip_prefix("hype.").unwrap();
                    let folder = match name {
                        "args" | "core" | "serial" | "std" => "library",
                        _ => "compiler/hype",
                    };
                    repository().join(folder).join(name).join(path)
                }
            };
            let text = fs::read_to_string(file).unwrap_or_else(|error| panic!("{path}: {error}"));
            let lens = text.lines();
            let lens = lens.map(|line| line.chars().count().try_into().unwrap());
            self.lens.insert(String::from(path), lens.collect());
        }
        self.lens[path][line as usize - 1]
    }
}

/// The debug info of an executable is of its whole code, a function after another, and each
/// row at a place a file of the program has.
fn check_dwarf(file: &[u8], info: &DebugInfo, sources: &mut Sources<'_>, case: &str) {
    let executable = Executable::read(file);
    let text = executable.section("text").unwrap();
    assert_eq!(info.rows[0].addr, text.addr, "{case}");
    assert_eq!(info.end, text.addr + text.size, "{case}");
    assert!(info.rows.is_sorted_by(|a, b| a.addr < b.addr), "{case}");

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
            check_variables(&function.variables, case);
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
        let len = sources.line_len(path, *line);
        assert!((1..=len).contains(col), "{case}: {row:?}");
    }
    assert_eq!(functions.next(), None, "{case}: a function with no row");
}

/// The calls of a PDB are at places their files have, and those in one are in its code.
fn check_pdb_calls(calls: &[PdbCall], around: (u32, u32), sources: &mut Sources<'_>, case: &str) {
    for call in calls {
        let (path, line) = &call.declared;
        sources.line_len(path, *line);
        assert!(!call.lines.is_empty(), "{case}: {call:?}");
        for &(start, end, line) in &call.lines {
            assert!(start < end, "{case}: {call:?}");
            assert!(around.0 <= start && end <= around.1, "{case}: {call:?}");
            sources.line_len(path, line);
        }
        let start = call.lines.iter().map(|line| line.0).min().unwrap();
        let end = call.lines.iter().map(|line| line.1).max().unwrap();
        check_pdb_calls(&call.calls, (start, end), sources, case);
        check_pdb_variables(&call.variables, case);
    }
}

/// Each place of a variable has code, all of it that which the variable's name is known in.
fn check_pdb_variables(variables: &[PdbVariable], case: &str) {
    for variable in variables {
        let PdbPlace::Moves(places) = &variable.place else {
            continue;
        };
        for (start, end, _) in places {
            assert!(start < end, "{case}: {variable:?}");
            assert!(variable.known.0 <= *start, "{case}: {variable:?}");
            assert!(*end <= variable.known.1, "{case}: {variable:?}");
        }
    }
}

/// Each field is in what it is a field of, and each rule of the program's own is for a type it has.
fn check_pdb_types(pdb: &Pdb, case: &str) {
    for name in pdb.types.defined() {
        let layout = pdb.types.layout(name).unwrap();
        for (field, _, offset) in &layout.fields {
            assert!(*offset <= layout.size, "{case}: {name}.{field}");
        }
    }
    let ruled = rules(pdb)
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| !name.contains("$<str$>") && !name.contains("$<slice$<*> >"));
    for name in ruled {
        let layout = pdb.types.layout(&name).unwrap();
        assert!(layout.is_union, "{case}: {name}");
    }
}

/// Each rule for how a debugger shows a type: the type's name, and what the rule says.
fn rules(pdb: &Pdb) -> Vec<(String, String)> {
    let text = str::from_utf8(pdb.added_file("hype.natvis")).unwrap();
    let rules = text.lines().filter_map(|line| {
        let (name, rule) = line.strip_prefix("<Type Name=\"")?.split_once("\">")?;
        assert!(!name.contains('"'), "{line}");
        for (at, _) in name.match_indices('&') {
            let entities = ["&lt;", "&gt;", "&amp;", "&quot;"];
            assert!(
                entities.iter().any(|it| name[at..].starts_with(it)),
                "{line}"
            );
        }
        let name = name.replace("&lt;", "<").replace("&gt;", ">");
        let name = name.replace("&quot;", "\"").replace("&amp;", "&");
        Some((name, String::from(rule.strip_suffix("</Type>").unwrap())))
    });
    rules.collect()
}

/// The PDB is the one its executable names, and it is of the whole code: a function after another, each found by
/// its name and by its place, and each line one that a file of the program has.
fn check_pdb(file: &[u8], pdb: &Pdb, name: &str, sources: &mut Sources<'_>, case: &str) {
    let record = (pdb.id, pdb.age, String::from(name));
    assert_eq!(Executable::pdb_record(file), record, "{case}");
    check_pdb_types(pdb, case);

    let executable = Executable::read(file);
    // The headers of the sections, which the PDB holds too, are the executable's own.
    let headers = pdb.section_headers();
    assert_eq!(headers.len(), 40 * executable.sections().len(), "{case}");
    let mut places = file.windows(headers.len());
    assert!(places.any(|bytes| bytes == headers), "{case}");
    let mut end = 0;
    for function in &pdb.functions {
        assert_eq!(function.offset, end, "{case}: {}", function.name);
        end += function.len;
        check_pdb_calls(&function.calls, (function.offset, end), sources, case);
        check_pdb_variables(&function.variables, case);
        let Some((path, lines)) = &function.lines else {
            assert!(function.calls.is_empty(), "{case}: {}", function.name);
            continue;
        };
        assert_eq!(lines[0].0, 0, "{case}: {}", function.name);
        assert!(lines.is_sorted_by(|a, b| a.0 < b.0), "{case}: {function:?}");
        // The body begins with the second row, where a debugger stops.
        assert_eq!(
            function.body,
            lines.get(1).map_or(0, |line| line.0),
            "{case}: {}",
            function.name
        );
        for &(offset, line) in lines {
            assert!(offset < function.len, "{case}: {}", function.name);
            if line != HIDDEN_LINE {
                sources.line_len(path, line);
            }
        }
    }
    assert_eq!(u64::from(end), executable.section("text").unwrap().size);
    let offsets: Vec<u32> = pdb.functions.iter().map(|it| it.offset).collect();
    assert_eq!(pdb.addresses(), offsets, "{case}");
    let mut names = HashSet::new();
    for function in &pdb.functions {
        assert!(names.insert(&function.name), "{} is twice", function.name);
        let found = pdb.find(&function.name);
        assert_eq!(found, Some(function.offset), "{case}: {}", function.name);
    }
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
    mix(3).drop()
}

@cold fn mix(to: u32) -> u32 {
    mut mixed = 1_u32
    mut at = 0_u32
    while at < to {
        mixed = mixed ^ at
        at = at.wrapping_add(1)
    }
    mixed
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
            ("package.hon", b"Package(name: \"mona.steps\")\n"),
            ("src/main.hype", steps.as_bytes()),
            ("src/main/t.hype", b"@cold pub fn get() -> i32 { 2 }\n"),
        ],
    );
    let mut sources = Sources::new(&package);
    // The lines of each function's code, as `STEPS` has them, and one more in the file.
    let steps: [(&str, &[u32]); 4] = [
        // The frame and the parameters, the sum, the return at the brace, and the panic, which
        // is the sum's.
        ("main.add", &[1, 2, 3, 2]),
        // Each way of an `if` is of its own lines, and neither goes back to the `if` as it ends. No
        // instruction is of line 12, as the value is in its register. The panics are last, and the way
        // of the `else` comes first, by the order of the form.
        ("main.pick", &[5, 6, 7, 10, 8, 13, 6, 10, 8]),
        // The loop is entered at a row of its own, as no other step is ahead of it.
        // The end of a loop's body goes on to the condition, and the call in it to the next step.
        // What follows the loop is after it, and the sum's panic is last.
        ("main.count", &[15, 17, 17, 18, 19, 21, 23, 21]),
        // Without a call in it, the condition stands again where the loop goes round.
        ("main.mix", &[39, 42, 42, 43, 44, 42, 47]),
    ];
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, "--output", "a.exe", "steps"];
        assert_eq!(hype(&above, &args), printed(""));
        let path = above.join("a.exe");
        let file = executable(&path, mark(target));
        let debug = debug_file(&path, target);
        if target == WINDOWS {
            let pdb = Pdb::read(&debug);
            check_pdb(&file, &pdb, "a.pdb", &mut sources, target);
            for (name, expected) in steps {
                let function = pdb.functions.iter().find(|it| it.name == name).unwrap();
                let (path, lines) = function.lines.as_ref().unwrap();
                assert_eq!(path, "src/main.hype");
                let lines: Vec<u32> = lines.iter().map(|line| line.1 - 1).collect();
                // One of the line before it begins no line, but for the body's first.
                let mut expected = Vec::from(expected);
                let body = expected.split_off(1);
                expected.extend(body.chunk_by(|a, b| a == b).map(|same| same[0]));
                assert_eq!(lines, expected, "{name}");
            }
            // Two names of one hash, which takes no notice of their cases.
            let places = ["main.T.get", "main.t.get"].map(|name| pdb.find(name).unwrap());
            assert_ne!(places[0], places[1]);
            assert_eq!(pdb.find("main.T.GET"), None);
            continue;
        }
        let info = DebugInfo::read(&Executable::read(&debug));
        check_dwarf(&file, &info, &mut sources, target);
        // The line and the column of each row of a function.
        let places = |name: &str| -> Vec<(u32, u32)> {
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
        for (name, expected) in steps {
            let lines: Vec<u32> = places(name).iter().map(|at| at.0).collect();
            assert_eq!(lines, expected, "{target}: {name}");
        }
        assert_eq!(
            places("main.add"),
            [(1, 10), (2, 5), (3, 1), (2, 5)],
            "{target}"
        );
    }
}

/// Two programs hold nearly all the language: the compiler, looked at for Windows, which has both
/// forms, where this run builds it for that, and else the tour. Refused: each case of `tests/cases/run`, a hundred builds more.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_has_the_debug_info_of_its_whole_code() {
    const TOUR: &str = "examples/tour";
    let root = COMPILER.ancestors().nth(3).unwrap();
    side_by_side(&TARGETS, |_, &(target, mark)| {
        if target == WINDOWS && self_built().contains(&target) {
            let path = built_for(target);
            let pdb = Pdb::read(&debug_file(path, target));
            let package = root.join(PACKAGE);
            let mut sources = Sources::new(&package);
            check_pdb(
                &executable(path, mark),
                &pdb,
                "hype.pdb",
                &mut sources,
                target,
            );
            // Of the 4096 chains the PDB's tables have, many hold several.
            assert!(pdb.functions.len() > 1024, "{}", pdb.functions.len());
            return;
        }
        let folder = SCRATCH.folder(&format!("debug_info/whole/{target}"), &[]);
        let path = folder.join("program.exe");
        let output = path.to_str().unwrap();
        let args = ["build", "--target", target, "--output", output, TOUR];
        assert_eq!(hype(root, &args), printed(""));
        let file = executable(&path, mark);
        let debug = debug_file(&path, target);
        let package = root.join(TOUR);
        let mut sources = Sources::new(&package);
        if target == WINDOWS {
            let pdb = Pdb::read(&debug);
            check_pdb(&file, &pdb, "program.pdb", &mut sources, target);
            return;
        }
        let info = DebugInfo::read(&Executable::read(&debug));
        check_dwarf(&file, &info, &mut sources, target);
        let mut names = HashSet::new();
        for function in &info.functions {
            assert!(names.insert(&function.name), "{} is twice", function.name);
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

@cold fn got<T: Get>(value: T) -> i32 { value.get() }

fn main() {
    got(m.make()).drop()
    got(n.make()).drop()
    one().drop()
}
";
    let above = SCRATCH.folder(
        "debug_info/alike",
        &[
            ("a/util/package.hon", b"Package(name: \"mona.first\")\n"),
            ("a/util/src/m.hype", P.as_bytes()),
            ("b/util/package.hon", b"Package(name: \"mona.second\")\n"),
            ("b/util/src/m.hype", b"@cold export fn one() -> i32 { 1 }\n"),
            ("b/util/src/n.hype", P.as_bytes()),
            (
                "app/package.hon",
                b"Package(name: \"mona.app\", dependencies: (a: Path(\"../a/util\"), \
                  b: Path(\"../b/util\")))\n",
            ),
            ("app/src/main.hype", main.as_bytes()),
        ],
    );
    let target = "x86_64-linux";
    let args = ["build", "--target", target, "--output", "alike", "app"];
    assert_eq!(hype(&above, &args), printed(""));
    let debug = debug_file(&above.join("alike"), target);
    let info = DebugInfo::read(&Executable::read(&debug));
    let functions: Vec<(&str, &str)> = info
        .functions
        .iter()
        .filter_map(|it| Some((it.name.as_str(), it.declared.as_ref()?.0.as_str())))
        .filter(|(name, _)| !name.starts_with("hype."))
        .collect();
    assert_eq!(
        functions,
        [
            ("main.main", "src/main.hype"),
            ("mona.first/m.make", "mona.first/src/m.hype"),
            ("main.got<mona.first/m.P>", "src/main.hype"),
            ("mona.second/n.make", "mona.second/src/n.hype"),
            ("main.got<mona.second/n.P>", "src/main.hype"),
            ("mona.second/m.one", "mona.second/src/m.hype"),
            ("main.<mona.first/m.P as main.Get>.get", "src/main.hype"),
            ("main.<mona.second/n.P as main.Get>.get", "src/main.hype"),
        ]
    );
}

const NAMES: &str = "\
struct Point { x: i64, y: i64 }

fn twice(n: i64) -> i64 {
    let double = n * 2
    double
}

@cold fn moved(at: &Point, name: &Str, by: Option<i64>) -> i64 {
    let y = twice(at.y)
    let y = if by is Some(more) { y + more } else { y }
    let add = |x: i64| x + y
    call(&add) + i64.wrapping_from(name.len())
}

@cold fn call(f: &fn(i64) -> i64) -> i64 { f(1) }

trait Cell<T> {
    type Unit
    fn unit(self: &Self) -> Self.Unit
}
impl Cell<bool> for Point {
    type Unit = i64
    fn unit(self: &Self) -> i64 { self.x }
}
@cold fn told(it: &dyn Cell<bool, Unit = i64>) -> i64 { it.unit() }

fn main() {
    moved(&Point(x: 1, y: 2), \"ab\", Some(3)).drop()
    told(&Point(x: 1, y: 2)).drop()
}
";

/// The parameters of a function come first, then its locals from the outside in. A name is known from the line
/// after its `let` on, and one that no code is after is left out, as `double` is.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_function_has_its_variables_where_they_are_known() {
    let package = SCRATCH.folder(
        "debug_info/names",
        &[
            ("package.hon", b"Package(name: \"mona.names\")\n"),
            ("src/main.hype", NAMES.as_bytes()),
        ],
    );
    let expected = "\
main.moved
    at: &main.Point
    name: &str
    by: hype.core/option.Option<i64>
    let y: i64 from 10
    let more: i64 from 10
    let y: i64 from 11
    let add: main.moved.{closure#0} from 12
    main.twice
        n: i64
main.<main.Point as main.Cell<bool>>.unit
    self: &main.Point
main.told
    it: &dyn main.Cell<bool, Unit = i64>
main.moved.{closure#0}
    x: i64
    let y: i64 from 11
main.call
    f: &fn(i64) -> i64
";
    for target in ["x86_64-linux", "aarch64-linux", "aarch64-macos"] {
        let args = ["build", "--target", target, "--output", "names"];
        assert_eq!(hype(&package, &args), printed(""));
        let debug = debug_file(&package.join("names"), target);
        let info = DebugInfo::read(&Executable::read(&debug));
        let mut text = String::new();
        for function in &info.functions {
            if function.name.starts_with("main.") && function.name != "main.main" {
                writeln!(text, "{}", function.name).unwrap();
                write_scope(&info, &function.variables, &function.calls, 1, &mut text);
            }
        }
        assert_eq!(text, expected, "{target}");
    }

    // A PDB has a block once for each run of its code, of which the outer ones here have a second for the panics.
    // A parameter of more than a register is none to a debugger, which would take the register for its address.
    let expected = "\
main.moved
    at: main::Point*
    let name: ref$<str$>
    let by: hype::core::option::Option<i64>
    let y: i64
    let more: i64
    let y: i64
    let add: main::moved::closure$0
    let y: i64
    let more: i64
    let y: i64
    let add: main::moved::closure$0
    main.twice
        n: i64
main.<main.Point as main.Cell<bool>>.unit
    self: main::Point*
main.told
    let it: ref$<dyn$<main::Cell<bool,assoc$<Unit,i64> > > >
main.moved.{closure#0}
    x: i64
    let y: i64
main.call
    let f: ref$<fn$<i64,i64> >
";
    let args = ["build", "--target", WINDOWS, "--output", "names.exe"];
    assert_eq!(hype(&package, &args), printed(""));
    let pdb = Pdb::read(&debug_file(&package.join("names.exe"), WINDOWS));
    let mut text = String::new();
    for function in &pdb.functions {
        if function.name.starts_with("main.") && function.name != "main.main" {
            writeln!(text, "{}", function.name).unwrap();
            write_pdb_scope(&function.variables, &function.calls, 1, &mut text);
        }
    }
    assert_eq!(text, expected);
}

/// As [`write_scope`], of a PDB.
fn write_pdb_scope(variables: &[PdbVariable], calls: &[PdbCall], depth: usize, text: &mut String) {
    let indent = " ".repeat(4 * depth);
    for PdbVariable {
        name, ty, is_param, ..
    } in variables
    {
        let word = if *is_param { "" } else { "let " };
        writeln!(text, "{indent}{word}{name}: {ty}").unwrap();
    }
    for call in calls {
        writeln!(text, "{indent}{}", call.name).unwrap();
        write_pdb_scope(&call.variables, &call.calls, depth + 1, text);
    }
}

const HELD: &str = "\
enum Shape { Circle(radius: f64), Rect(w: u16, h: u16), Empty }

enum Only { One(a: u8) }

struct register { shape: Shape, only: Only, next: Option<&register>, ways: Array<Option<Way>, 3> }

enum Way { Up, Down }

@cold fn all(of: &register, list: &[(name: &Str, ends: bool)], tag: &mut [char]) -> usize {
    list.len() + tag.len()
}

fn main() {
    let ways = [Some(Way.Up), None, Some(Way.Down)]
    let of = register(shape: Shape.Empty, only: Only.One(1), next: None, ways: ways.move())
    all(&of, &[(name: \"a\", ends: true)], &mut ['a']).drop()
    shown<\"a&b\">(2).drop()
}

@cold fn shown<T: &Str>(n: i32) -> i32 {
    let add = Some(|x: i32| x + n)
    match add.move() {
        Some(add) => add(1),
        None => 0,
    }
}
";

/// Each type that a variable leads to, by a name that C++ could have, and for an enum the rule that shows
/// which variant it is.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_pdb_has_the_types_of_variables_and_how_they_are_shown() {
    let package = SCRATCH.folder(
        "debug_info/held",
        &[
            ("package.hon", b"Package(name: \"mona.held\")\n"),
            ("src/main.hype", HELD.as_bytes()),
        ],
    );
    let args = ["build", "--target", WINDOWS, "--output", "held.exe"];
    assert_eq!(hype(&package, &args), printed(""));
    let pdb = Pdb::read(&debug_file(&package.join("held.exe"), WINDOWS));
    let all = pdb.functions.iter().find(|it| it.name == "main.all");
    let mut left: Vec<String> = all
        .unwrap()
        .variables
        .iter()
        .map(|it| it.ty.clone())
        .collect();
    left.reverse();
    let rules: HashMap<String, String> = rules(&pdb).into_iter().collect();
    let (mut seen, mut text) = (HashSet::new(), String::new());
    while let Some(name) = left.pop() {
        let name = name.trim_end_matches('*');
        let name = name.split_once('[').map_or(name, |(of, _)| of);
        let Some(layout) = pdb.types.layout(name) else {
            continue;
        };
        if !seen.insert(String::from(name)) {
            continue;
        }
        let word = if layout.is_union { "union" } else { "struct" };
        writeln!(text, "{word} {name}: {}", layout.size).unwrap();
        for (field, ty, offset) in layout.fields {
            writeln!(text, "    {offset} {field}: {ty}").unwrap();
            left.push(ty);
        }
        if let Some(rule) = rules.get(name) {
            writeln!(text, "    {rule}").unwrap();
        }
    }
    let expected = "\
struct main::register$: 32
    0 shape: main::Shape
    24 only: main::Only
    16 next: hype::core::option::Option<ref$<main::register$> >
    26 ways: hype::core::option::Option<main::Way>[3]
union hype::core::option::Option<main::Way>: 1
    0 Some: hype::core::option::Option<main::Way>::Some
    0 tag$: u8
    <DisplayString Condition=\"tag$!=2\">Some {Some}</DisplayString><DisplayString Condition=\"tag$==2\">None</DisplayString><Expand><ExpandedItem Condition=\"tag$!=2\">Some</ExpandedItem></Expand>
struct hype::core::option::Option<main::Way>::Some: 1
    0 value: main::Way
union main::Way: 1
    0 tag$: u8
    <DisplayString Condition=\"tag$==0\">Up</DisplayString><DisplayString Condition=\"tag$==1\">Down</DisplayString><Expand></Expand>
union hype::core::option::Option<ref$<main::register$> >: 8
    0 Some: hype::core::option::Option<ref$<main::register$> >::Some
    0 tag$: u64
    <DisplayString Condition=\"tag$!=0\">Some {Some}</DisplayString><DisplayString Condition=\"tag$==0\">None</DisplayString><Expand><ExpandedItem Condition=\"tag$!=0\">Some</ExpandedItem></Expand>
struct hype::core::option::Option<ref$<main::register$> >::Some: 8
    0 value: main::register$*
union main::Only: 2
    0 One: main::Only::One
    <DisplayString>One {One}</DisplayString><Expand><ExpandedItem>One</ExpandedItem></Expand>
struct main::Only::One: 2
    0 a: u8
union main::Shape: 16
    0 Circle: main::Shape::Circle
    0 Rect: main::Shape::Rect
    8 tag$: u8
    <DisplayString Condition=\"tag$==0\">Circle {Circle}</DisplayString><DisplayString Condition=\"tag$==1\">Rect {Rect}</DisplayString><DisplayString Condition=\"tag$==2\">Empty</DisplayString><Expand><ExpandedItem Condition=\"tag$==0\">Circle</ExpandedItem><ExpandedItem Condition=\"tag$==1\">Rect</ExpandedItem></Expand>
struct main::Shape::Rect: 16
    0 w: u16
    2 h: u16
struct main::Shape::Circle: 16
    0 radius: f64
struct ref$<slice$<tuple$<ends$<bool>,name$<ref$<str$> > > > >: 16
    0 data_ptr: tuple$<ends$<bool>,name$<ref$<str$> > >*
    8 length: u64
struct tuple$<ends$<bool>,name$<ref$<str$> > >: 24
    16 ends: bool
    0 name: ref$<str$>
struct ref$<str$>: 16
    0 data_ptr: u8*
    8 length: u64
    <DisplayString>{data_ptr,[length]s8}</DisplayString><StringView>data_ptr,[length]s8</StringView>
struct ref_mut$<slice$<char> >: 16
    0 data_ptr: char*
    8 length: u64
";
    assert_eq!(text, expected);
    // The first 8 bytes of the SHA-256 of `a&b`.
    let of_text = "main::shown::closure$0<CONST$4e012385d7caf841>";
    let option = format!("hype::core::option::Option<{of_text} >");
    assert!(rules.contains_key(&option));
}

/// Writes the variables of a function or a call, and the calls in it.
fn write_scope(
    info: &DebugInfo,
    variables: &[DebugVariable],
    calls: &[DebugCall],
    depth: usize,
    text: &mut String,
) {
    let indent = " ".repeat(4 * depth);
    for variable in variables {
        write!(text, "{indent}").unwrap();
        if variable.is_param {
            writeln!(text, "{}: {}", variable.name, variable.ty).unwrap();
            continue;
        }
        let is_known = |addr| {
            variable
                .runs
                .iter()
                .any(|run| (run.0..run.1).contains(&addr))
        };
        let rows = info.rows.iter().filter(|row| is_known(row.addr));
        let first = rows.filter_map(|row| Some(row.place.as_ref()?.1)).min();
        let DebugVariable { name, ty, .. } = variable;
        writeln!(text, "let {name}: {ty} from {}", first.unwrap()).unwrap();
    }
    for call in calls {
        writeln!(text, "{indent}{}", call.name).unwrap();
        write_scope(info, &call.variables, &call.calls, depth + 1, text);
    }
}

/// The checksum of the bytes that gdb holds a debug file to.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, &byte| {
        (0..8).fold(sum ^ u32::from(byte), |sum, _| {
            (sum >> 1) ^ if sum & 1 == 1 { 0xedb8_8320 } else { 0 }
        })
    })
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_executable_and_its_debug_file_are_of_one_build() {
    let above = SCRATCH.folder("debug_info/beside", &[]);
    SCRATCH.folder(
        "debug_info/beside/pong",
        &[
            ("package.hon", b"Package(name: \"mona.game\")\n"),
            ("src/main.hype", b"fn main() { }\n"),
        ],
    );
    for (target, _) in TARGETS {
        let build = || {
            let args = ["build", "pong", "--target", target, "--output", "out/a.exe"];
            assert_eq!(hype(&above, &args), printed(""));
            let path = above.join("out/a.exe");
            let file = executable(&path, mark(target));
            let debug = debug_file(&path, target);
            remove_folder(&above.join("out"));
            (file, debug)
        };
        let (file, debug) = build();
        assert!(
            build() == (file.clone(), debug.clone()),
            "two builds are one"
        );

        // The first names no function and nothing of the source.
        for text in [&b"main.main"[..], b"main.hype"] {
            assert!(!file.windows(text.len()).any(|bytes| bytes == text));
            assert!(debug.windows(text.len()).any(|bytes| bytes == text));
        }
        let sections = Executable::read(&file);
        assert!(
            !sections
                .sections()
                .iter()
                .any(|it| it.name.contains("debug_"))
        );
        if target == WINDOWS {
            assert_eq!(Executable::pdb_record(&file).0, Pdb::read(&debug).id);
            continue;
        }
        assert_eq!(Executable::id(&file), Executable::id(&debug), "{target}");
        if target.ends_with("linux") {
            let link = &sections.section("gnu_debuglink").unwrap().bytes;
            let (name, sum) = link.split_at(link.len() - 4);
            // The name, its end, and zeros up to 4 bytes.
            assert_eq!(name, b"a.exe.debug\0");
            assert_eq!(sum, crc32(&debug).to_le_bytes());

            let mut segments = Executable::segments(&file);
            for segment in &mut segments {
                if !matches!(segment.kind, PT_NOTE | PT_PHDR) {
                    segment.file_size = 0;
                }
            }
            assert_eq!(Executable::segments(&debug), segments, "{target}");
        }
        // The sections that are loaded, by their names, places and sizes, are those of the other, which has
        // bytes of no more than the id.
        let all = Executable::read(&debug);
        let loaded = |of: &Executable| -> Vec<(String, u64, u64)> {
            let sections = of.sections().iter();
            let loaded = sections.filter(|it| it.addr != 0 && !it.name.starts_with("debug_"));
            loaded
                .map(|it| (it.name.clone(), it.addr, it.size))
                .collect()
        };
        assert_eq!(loaded(&sections), loaded(&all), "{target}");
        for section in all.sections().iter().filter(|it| it.addr != 0) {
            let is_kept = section.name.starts_with("debug_") || section.name.starts_with("note");
            assert_eq!(
                !section.bytes.is_empty(),
                is_kept,
                "{target}: {}",
                section.name
            );
        }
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

/// A line for each call of a PDB: how deep it is, the name, what declares it and the lines of its code.
fn told_of_pdb(calls: &[PdbCall], depth: usize, out: &mut Vec<String>) {
    for call in calls {
        let (file, line) = &call.declared;
        let lines: Vec<u32> = call.lines.iter().map(|line| line.2).collect();
        let name = &call.name;
        out.push(format!("{depth} {name} {file}:{line} by {lines:?}"));
        told_of_pdb(&call.calls, depth + 1, out);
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
            ("package.hon", b"Package(name: \"mona.calls\")\n"),
            ("src/main.hype", main.as_bytes()),
            ("src/shapes.hype", shapes.as_bytes()),
        ],
    );
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, "--output", "a.exe"];
        assert_eq!(hype(&package, &args), printed(""));
        let path = package.join("a.exe");
        let file = executable(&path, mark(target));
        let debug = debug_file(&path, target);
        let mut sources = Sources::new(&package);
        let functions = ["main.main", "main.both"];
        let mut calls = Vec::new();
        if target == WINDOWS {
            let pdb = Pdb::read(&debug);
            check_pdb(&file, &pdb, "a.pdb", &mut sources, target);
            let own: Vec<_> = pdb
                .functions
                .iter()
                .filter(|it| it.name.starts_with("main."))
                .collect();
            let names: Vec<&str> = own.iter().map(|it| it.name.as_str()).collect();
            assert_eq!(names, functions);
            told_of_pdb(&own[1].calls, 0, &mut calls);
            // A sum has a run of its own for its panic, and so has what it is in.
            assert_eq!(
                calls,
                [
                    "0 main.halved src/main.hype:3 by [4]",
                    "0 shapes.twice src/shapes.hype:5 by [6, 6]",
                    "1 shapes.sum src/shapes.hype:1 by [2, 2]",
                    "1 shapes.sum src/shapes.hype:1 by [2, 2]",
                ]
            );
            continue;
        }
        let info = DebugInfo::read(&Executable::read(&debug));
        check_dwarf(&file, &info, &mut sources, target);
        let own: Vec<_> = info
            .functions
            .iter()
            .filter(|it| it.name.starts_with("main."))
            .collect();
        let names: Vec<&str> = own.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, functions, "{target}");
        told(&own[1].calls, 0, &mut calls);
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
    }
}
