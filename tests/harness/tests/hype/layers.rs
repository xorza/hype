//! The modules of `sema` stand in an order, which its `AGENTS.md` decides: each uses those before it, but
//! for the few uses listed here.

use std::collections::{BTreeSet, HashSet};
use std::fs;

use harness::{hype_files, repository};

/// The folder that is the package.
const PACKAGE: &str = "compiler/hype/sema/src/";

/// The modules at the root of the package, each after those it uses.
const LAYERS: [&str; 11] = [
    "value", "program", "types", "hir", "mir", "borrowck", "machine", "resolve", "check", "drive",
    "code",
];

/// Each use of a later module, by the module that has it.
const UP: [(&str, &str); 16] = [
    // The value that a name stands for is computed as it is asked for, by functions checked first.
    ("check.comptime_value", "drive.reach"),
    ("check.impl_constant", "drive.instantiate"),
    // The tables hold what the later modules make.
    ("program", "hir"),
    ("program", "mir"),
    ("program.cursor", "hir"),
    ("program.frame", "mir"),
    ("program.instances", "mir"),
    ("program.local", "hir"),
    ("program.progress", "drive.reach"),
    ("program.record", "hir"),
    // What a declaration writes names a value.
    ("resolve.reflection", "check.comptime_value"),
    // A named type is held to its bounds once its values are known.
    ("types.named_type", "resolve"),
    ("types.named_type", "resolve.types"),
    ("types.named_values", "check.comptime_value"),
    // The fields of a derived struct are read as its arguments are met.
    ("types.shape", "resolve"),
    ("types.shape", "resolve.derived"),
];

/// A module and its code.
#[derive(Debug, Clone, Copy)]
struct Module<'t> {
    path: &'t str,
    code: &'t str,
}

/// How far from the start of the order the module `path` stands.
fn layer(path: &str) -> usize {
    let root = path.split('.').next().unwrap();
    let at = LAYERS.iter().position(|it| *it == root);
    at.unwrap_or_else(|| panic!("`{root}` has no place in the order"))
}

/// The paths that the `use` lines of `code` name, and the rest of it but its comments.
fn uses(code: &str) -> (Vec<String>, String) {
    let mut paths = Vec::new();
    let mut rest = String::new();
    let mut lines = code.lines();
    while let Some(line) = lines.next() {
        let Some(path) = line.strip_prefix("use ") else {
            rest += line.split("//").next().unwrap();
            rest.push('\n');
            continue;
        };
        let Some((base, names)) = path.split_once('{') else {
            paths.push(String::from(path));
            continue;
        };
        let mut names = String::from(names);
        while !names.contains('}') {
            names += lines.next().unwrap();
        }
        let names = names.trim_end_matches('}').split(',').map(str::trim);
        paths.extend(
            names
                .filter(|it| !it.is_empty())
                .map(|it| format!("{base}{it}")),
        );
    }
    (paths, rest)
}

/// The words of `code` that may be of an import: one after a `.` is a member of what stands before it.
fn names(code: &str) -> HashSet<&str> {
    let is_word = |it: char| it.is_alphanumeric() || it == '_';
    let words = code.split(|it| !is_word(it));
    let mut names = HashSet::new();
    for word in words {
        let before = &code[..word.as_ptr().addr() - code.as_ptr().addr()];
        if !before.ends_with('.') || before.ends_with("..") {
            names.insert(word);
        }
    }
    names
}

/// What stands before a module or an item that is there for the tests alone.
const FOR_TESTS: [&str; 2] = ["@when(test)", "@when(build.test)"];

/// Each use of a later module that the code of `modules` has, by the paths of both. What the tests at the
/// end of a module name is not looked at: they stand after the whole package.
fn uses_up(modules: &[Module<'_>]) -> BTreeSet<(String, String)> {
    let paths: HashSet<&str> = modules.iter().map(|it| it.path).collect();
    let mut found = BTreeSet::new();
    for Module { path, code } in modules {
        if FOR_TESTS
            .iter()
            .any(|it| code.contains(&format!("{it} module\n")))
        {
            continue;
        }
        let ends = FOR_TESTS.map(|it| format!("\n{it}\n"));
        let ends = ends.iter().map(String::as_str);
        let ends = ends.chain(["\ntest \"", "\n@cases("]);
        let end = ends.filter_map(|it| code.find(it)).min();
        let (used, rest) = uses(&code[..end.unwrap_or(code.len())]);
        let names = names(&rest);
        for used in used {
            // The rest are modules of another package.
            let Some(module) = module_of(&paths, &used) else {
                continue;
            };
            let name = used.rsplit('.').next().unwrap();
            if names.contains(name) && layer(module) > layer(path) {
                found.insert((String::from(*path), String::from(module)));
            }
        }
    }
    found
}

/// The module of `paths` that `used` is, or is an item of.
fn module_of<'t>(paths: &HashSet<&str>, used: &'t str) -> Option<&'t str> {
    if paths.contains(used) {
        return Some(used);
    }
    let (module, _) = used.rsplit_once('.')?;
    paths.contains(module).then_some(module)
}

#[test]
fn each_module_of_sema_uses_those_before_it() {
    let files = hype_files().into_iter().filter_map(|file| {
        let path = file.strip_prefix(PACKAGE)?.strip_suffix(".hype")?;
        let code = fs::read_to_string(repository().join(&file)).unwrap();
        Some((path.replace('/', "."), code))
    });
    let files: Vec<(String, String)> = files.collect();
    let modules = files.iter().map(|(path, code)| Module { path, code });
    let modules: Vec<Module<'_>> = modules.collect();
    // It is the package that was read.
    assert!(modules.len() > 100, "{}", modules.len());
    let known = UP.map(|(from, to)| (String::from(from), String::from(to)));
    assert_eq!(uses_up(&modules), BTreeSet::from(known));
}

#[test]
fn a_use_of_a_later_module_is_found() {
    let check = Module {
        path: "check",
        code: "use value.Value\n\npub struct Checker {}\n",
    };
    let value = Module {
        path: "value",
        code: "pub struct Value {}\n",
    };
    let up = |code| {
        let path = "borrowck.loans";
        let found = uses_up(&[check, value, Module { path, code }]);
        found.into_iter().collect::<Vec<_>>()
    };
    let edge = [(String::from("borrowck.loans"), String::from("check"))];
    // An item, one of several over lines, and the module itself.
    assert_eq!(up("use check.Checker\n\nfn a(it: Checker) {}\n"), edge);
    let several = "use check.{\n    Checker, Other,\n}\n\nfn a(it: Other) {}\n";
    assert_eq!(up(several), edge);
    assert_eq!(up("use check\n\nfn a(it: check.Checker) {}\n"), edge);
    // An earlier module's, another package's, and one that a comment or a test alone names.
    assert_eq!(up("use value.Value\n\nfn a(it: Value) {}\n"), []);
    assert_eq!(up("use core.check.Checker\n\nfn a(it: Checker) {}\n"), []);
    assert_eq!(
        up("use check.Checker\n\n/// As a `Checker`.\nfn a() {}\n"),
        []
    );
    let member = "use check.Checker\n\nfn a(it: value.Checker) {}\n";
    assert_eq!(up(member), []);
    let tested = "use check.Checker\n\nfn a() {}\n\ntest \"a\" fn() {\n    Checker()\n}\n";
    assert_eq!(up(tested), []);
    let of_tests = "use check.Checker\n\n@when(test)\nfn a(it: Checker) {}\n";
    assert_eq!(up(of_tests), []);
    let whole = "//! Tests.\n\n@when(test) module\n\nuse check.Checker\n\nfn a(it: Checker) {}\n";
    assert_eq!(up(whole), []);
}
