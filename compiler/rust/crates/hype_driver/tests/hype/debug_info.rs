//! What a debugger reads in an executable, which the compiler in Hype alone writes: DWARF on
//! every target, and a PDB beside it for Windows.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use hype_corpus::{DebugInfo, Executable, Pdb, Suite, side_by_side};

use crate::self_hosted::{COMPILER, PACKAGE, port};
use crate::{
    SCRATCH, TARGETS, WINDOWS, executable, executable_name, library_beside, package, printed,
};

/// The line a PDB has for code that no source line wrote.
const HIDDEN_LINE: u32 = 0xfe_efee;

/// The debug info of an executable is of its whole code, a function after another, and each
/// row at a place a file of the program has: one of `package`, or of the library beside it.
fn check_debug_info(file: &[u8], package: &Path, case: &str) {
    let executable = Executable::read(file);
    let info = DebugInfo::read(&executable).expect("an executable has debug info");
    let text = executable.section("text").unwrap();
    assert_eq!(info.rows[0].addr, text.addr, "{case}");
    assert_eq!(info.end, text.addr + text.bytes.len() as u64, "{case}");
    assert!(info.rows.is_sorted_by(|a, b| a.addr < b.addr), "{case}");

    // How many characters each line has, of each file.
    let mut lines: HashMap<&str, Vec<u32>> = HashMap::new();
    let library = package.with_file_name("library");
    let mut functions = info.functions.iter().peekable();
    let mut row_of_function = 0;
    for row in &info.rows {
        if let Some(function) = functions.next_if(|function| function.addr == row.addr) {
            row_of_function = 0;
            let place = row.place.as_ref();
            let declared = place.map(|(path, line, _)| (path.clone(), *line));
            assert_eq!(function.declared, declared, "{case}: {}", function.name);
        }
        // The body begins with the second row, where a debugger stops.
        let is_prologue_end = row_of_function == 1;
        assert_eq!(row.is_prologue_end, is_prologue_end, "{case}: {row:?}");
        row_of_function += 1;
        let Some((path, line, col)) = &row.place else {
            continue;
        };
        let lens = lines.entry(path).or_insert_with(|| {
            let text = fs::read_to_string(package.join(path));
            let text = text.or_else(|_| fs::read_to_string(library.join(path)));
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
        // A line for each row, but for one on the line of the row before it.
        let mut lines: Vec<(u32, u32)> = Vec::new();
        let end = addr + u64::from(function.len);
        let mut file = None;
        while let Some(row) = rows.next_if(|row| row.addr < end) {
            let line = row.place.as_ref().map_or(HIDDEN_LINE, |(_, line, _)| *line);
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

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_that_runs_has_the_debug_info_of_its_whole_code() {
    library_beside("debug_info/run");
    let builds: Vec<_> = Suite::Run
        .corpus()
        .cases()
        .into_iter()
        .enumerate()
        .flat_map(|(nth, case)| {
            let text = fs::read_to_string(&case).unwrap();
            let file_name = case.file_name().unwrap().to_str().unwrap();
            let (name, above) = package("debug_info/run", file_name, &text);
            // One target of each architecture, as a system changes none of what is said:
            // Windows, which has both forms, and the other two in turn.
            let targets = [TARGETS[3], TARGETS[nth % 2]];
            targets.map(|(target, mark)| (above.clone(), name.clone(), target, mark))
        })
        .collect();
    side_by_side(&builds, |_, (above, name, target, mark)| {
        let case = format!("{name} for {target}");
        let built = port(above, &["build", "--target", target, name]);
        assert_eq!(built, printed(""), "{case}");
        let folder = above.join(name).join("build").join(target);
        let path = folder.join(executable_name(name, target));
        let file = executable(&path, mark);
        check_debug_info(&file, &above.join(name), &case);
        if *target == WINDOWS {
            check_pdb(&file, &path.with_extension("pdb"), &case);
        }
    });
}

const STEPS: &str = "\
fn add(a: i32, b: i32) -> i32 {
    a + b
}

fn pick(is_first: bool) -> i32 {
    mut value = 1_i32
    if is_first {
        value = 2
    } else {
        value = 3
    }
    value
}

fn count(to: i32) {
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
    fn get(self: &Self) -> i32 { self.x }
}

fn main() {
    pick(true).drop()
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
            ("src/main/t.hype", b"pub fn get() -> i32 { 2 }\n"),
        ],
    );
    for (target, mark) in TARGETS {
        let args = ["build", "--target", target, "--output", "a.exe", "steps"];
        assert_eq!(port(&above, &args), printed(""));
        let file = executable(&above.join("a.exe"), mark);
        check_debug_info(&file, &package, target);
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
        assert_eq!(places("add"), [(1, 4), (2, 5), (3, 1), (2, 5)], "{target}");
        let lines = |name: &str| -> Vec<u32> { places(name).iter().map(|at| at.0).collect() };
        // Each way of an `if` is of its own lines, and neither goes back to the `if` as it ends.
        assert_eq!(lines("pick"), [5, 6, 7, 8, 10, 12, 13], "{target}");
        // The end of a loop's body goes on to the condition, and the call in it to the next step.
        // The last is where the sum's panic is.
        assert_eq!(lines("count"), [15, 16, 17, 18, 19, 21, 23, 21], "{target}");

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

/// The compiler itself has more functions than the 4096 chains the PDB's tables have.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_function_is_found_by_its_name_among_many() {
    let root = COMPILER.ancestors().nth(6).unwrap();
    let folder = SCRATCH.folder("debug_info/many", &[]);
    let output = folder.join("compiler.exe");
    let output = output.to_str().unwrap();
    let args = ["build", "--target", WINDOWS, "--output", output, PACKAGE];
    assert_eq!(port(root, &args), printed(""));
    let path = folder.join("compiler.pdb");
    check_pdb(&fs::read(output).unwrap(), &path, "the compiler");
    let pdb = Pdb::read(&fs::read(path).unwrap());
    // Where a name is several functions', one of them is found.
    let mut offsets: HashMap<&str, Vec<u32>> = HashMap::new();
    for function in &pdb.functions {
        let same = offsets.entry(&function.name).or_default();
        same.push(function.offset);
    }
    assert!(offsets.len() > 4096, "{}", offsets.len());
    let is_found = |(name, offsets): (&&str, &Vec<u32>)| {
        pdb.find(name)
            .is_some_and(|offset| offsets.contains(&offset))
    };
    assert!(offsets.iter().all(is_found));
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
    for (target, mark) in TARGETS {
        let build = |name: &str, options: &[&str]| {
            let output = format!("out/{name}.exe");
            let args = ["build", "pong", "--target", target, "--output", &output];
            assert_eq!(port(&above, &[&args[..], options].concat()), printed(""));
            let path = above.join(output);
            let file = executable(&path, mark);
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
