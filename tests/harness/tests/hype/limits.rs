//! Long and deep texts, and the memory they take.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use harness::metrics::told::Told;

use crate::SCRATCH;
use crate::asked::{Compiler, NOWHERE, of_both};
use crate::compiler::{COMPILER, hype};
use crate::host::{HOST, TARGETS, debug_file};
use crate::program::Program;
use crate::run::{End, Run, ended, fed, printed, transcript};
use crate::texts::{Text, deepest, trees};

of_both! {
    the_deepest_tree_is_checked,
    a_chain_is_as_long_as_the_tree_is_high,
    comptime_values_that_wait_on_one_another_are_as_high_as_one_tree,
    a_chain_of_named_types_may_be_longer_than_the_syntax_nests,
    a_search_that_ends_at_a_bound_refuses_no_less,
}

/// How many of each thing that nests stand in one another at most, in both compilers: one more, and the text is
/// told to be too deep, with nothing said beside that. What stands around them takes the rest of the 256 levels.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn what_nests_is_as_deep_as_the_bootstrap_has_it() {
    /// What is before the nest, what opens a level, what is in the innermost, what closes a level, and the
    /// most levels.
    type Nest<'text> = (&'text str, &'text str, &'text str, &'text str, usize);

    let nests: [Nest<'_>; 12] = [
        ("fn f() { ", "[", "1", "]", 253),
        ("fn f() { ", "g(", "1", ")", 253),
        ("fn f() { ", "|| ", "1", "", 253),
        // Three levels each: two operators and the parentheses.
        ("fn f() { ", "2 * (1 + ", "1", ")", 84),
        // A text and its substitution.
        ("fn f() { ", "\"${", "1", "}\"", 126),
        // A block and the statement it is.
        ("fn f() {\n", "{\n", "", "}\n", 127),
        ("fn f() {\n", "comptime if a {\n", "", "}\n", 84),
        ("fn f() {\n", "comptime match x {\n_ => ", "1", "\n}\n", 84),
        ("fn f() { let ", "A(", "a", ")", 252),
        ("struct S { a: ", "*", "u8", "", 253),
        ("struct S { a: ", "V<", "u8", ">", 253),
        ("struct S { a: ", "fn(", "", ")", 254),
    ];
    let texts: Vec<(String, String)> = nests
        .iter()
        .enumerate()
        .flat_map(|(nth, &(before, open, inner, close, most))| {
            let end = match before {
                "fn f() { let " => " = b }\n",
                before if before.ends_with('\n') => "}\n",
                _ => " }\n",
            };
            [most, most + 1].map(|count| {
                let (open, close) = (open.repeat(count), close.repeat(count));
                (
                    format!("{nth}_{count}.hype"),
                    format!("{before}{open}{inner}{close}{end}"),
                )
            })
        })
        .collect();
    let files: Vec<(&str, &[u8])> = texts
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_bytes()))
        .collect();
    let folder = SCRATCH.folder("self/nests", &files);
    let sources: Vec<Text<'_>> = texts
        .iter()
        .map(|(path, text)| Text::of_file(path, text))
        .collect();
    for (nth, ((path, _), expected)) in texts
        .iter()
        .zip(trees(Compiler::Peer, &sources))
        .enumerate()
    {
        let errors = expected.matches(": error: ").count();
        let told = "error: nested deeper than 256 levels\n";
        let is_past = nth % 2 == 1;
        assert_eq!(errors, usize::from(is_past), "{path}");
        assert_eq!(expected.contains(told), is_past, "{path}");
        assert_eq!(
            hype(&folder, &["syntax", path]),
            printed(&expected),
            "{path}"
        );
    }
}

/// A tree as deep as the parser takes is checked whole on the stack that each system gives a program.
fn the_deepest_tree_is_checked(asked: Compiler) {
    /// What opens a level, what is in the innermost, and what closes a level.
    type Nest<'text> = (&'text str, &'text str, &'text str);

    let nests: [Nest<'_>; 9] = [
        ("0 + (", "a", ")"),
        ("-!", "a", ""),
        ("{ ", "a", " }"),
        ("f(", "a", ")"),
        ("if a > 0 { ", "a", " } else { 0 }"),
        ("S(s: ", "a", ").s"),
        // The rest are statements.
        ("loop {\n", "", "break\n}\n"),
        ("while a > 0 {\n", "", "}\n"),
        ("{\ns.s = a\n", "", "}\n"),
    ];
    for (nth, (open, inner, close)) in nests.into_iter().enumerate() {
        let nested = |count: usize| {
            let (open, close) = (open.repeat(count), close.repeat(count));
            let end = if open.ends_with('\n') { "s.s\n" } else { "" };
            format!(
                "trait Next {{ fn next(self: &Self) -> Self }}\n\
                 impl Next for i64 {{ fn next(self: &Self) -> i64 {{ *self }} }}\n\
                 struct S {{ s: i64 }}\n\
                 fn f(a: i64) -> i64 {{ a }}\n\
                 fn deep(a: i64) -> i64 {{\nmut s = S(s: a)\ns.s += 1\n{open}{inner}{close}{end}\n}}\n\
                 fn main() {{ }}\n"
            )
        };
        let count = deepest(nested);
        assert!(count >= 64, "{open}{inner}{close}: {count}");
        let above = asked.place("deepest");
        let program = Program::alone(&above, &format!("nest_{nth}"), &nested(count));
        let run = asked.run(&program.folder(), &["check", "."]);
        assert_eq!(run, printed(""), "{open}{inner}{close}: {count}");
    }
}

/// Each link of a chain is a level of the tree, which has 16,384 at most, and none of what nests in the text. As many are
/// built and run, and formatted by the one that does, with a block, its statement and the function around them.
fn a_chain_is_as_long_as_the_tree_is_high(asked: Compiler) {
    // The tree of a sum is as high as its links, the first `a`, the block and the function: 16,381 and 3. A comparison is
    // one more than an `a`, and so is the block that a last `else` has.
    /// The function's signature, its body with that many links, how many it has at most, and what it is held to.
    type Chain = (&'static str, fn(usize) -> String, usize, &'static str);

    let chains: [Chain; 5] = [
        (
            "sum(a: i64) -> i64",
            |links| format!("a{}", " + a".repeat(links)),
            16_381,
            "sum(1) == 16_382",
        ),
        // A name and a call each.
        (
            "calls(a: i64) -> i64",
            |links| format!("a{}", ".next()".repeat(links)),
            8_190,
            "calls(5) == 8_195",
        ),
        (
            "all(a: i64) -> bool",
            |links| format!("a > 0{} && a < 9", " && a > 0".repeat(links - 1)),
            16_380,
            "all(8) && !all(9) && !all(0)",
        ),
        (
            "any(a: i64) -> bool",
            |links| format!("a > 9{} || a < 0", " || a > 9".repeat(links - 1)),
            16_380,
            "any(-1) && !any(9) && any(10)",
        ),
        (
            "chosen(a: i64) -> i64",
            |links| {
                let mut text = String::from("if a == 0 { 7 }");
                for nth in 1..=links {
                    write!(text, " else if a == {nth} {{ {nth} }}").unwrap();
                }
                text + " else { 0 }"
            },
            16_379,
            "chosen(0) == 7 && chosen(16_379) == 16_379 && chosen(16_380) == 0",
        ),
    ];
    let start = "\
                 trait Next { fn next(self: &Self) -> Self }\n\n\
                 impl Next for i64 { fn next(self: &Self) -> i64 { *self + 1 } }\n\n\
                 fn main() {\n";
    for (nth, (signature, body, most, holds)) in chains.into_iter().enumerate() {
        let text = |links| {
            let body = body(links);
            format!("{start}    assert({holds})\n}}\n\nfn {signature} {{ {body} }}\n")
        };
        let above = asked.place("chains");
        let program = Program::new(&above, &format!("most_{nth}"), &text(most));
        let past = Program::new(&above, &format!("past_{nth}"), &text(most + 1));
        program.build(asked);
        assert_eq!(ended(&mut program.native(), &program.above), printed(""));
        let run = asked.run(&past.folder(), &["check", "."]);
        assert_eq!(run.end, End::Status(1), "{signature}");
        let told = "error: a chain of more than 16384 links\n";
        assert_eq!(run.stderr.matches("error: ").count(), 1, "{signature}");
        assert!(run.stderr.contains(told), "{signature}: {}", run.stderr);
        if asked != Compiler::InHype {
            continue;
        }
        let file = program.folder().join("src/main.hype");
        assert_eq!(
            hype(&program.above, &["fmt", &program.name]).end,
            End::Status(0)
        );
        let formatted = fs::read_to_string(&file).unwrap();
        assert_eq!(hype(&program.above, &["fmt", &program.name]), printed(""));
        assert_eq!(fs::read_to_string(&file).unwrap(), formatted);
        program.build(asked);
        assert_eq!(ended(&mut program.native(), &program.above), printed(""));
    }
}

/// Comptime values that wait on one another are checked on one stack, so their trees have 16,384 levels together at most,
/// and what a function that one of them runs has counts too.
fn comptime_values_that_wait_on_one_another_are_as_high_as_one_tree(asked: Compiler) {
    for (nth, through) in ["B", "b()"].into_iter().enumerate() {
        let text = |links: usize| {
            format!(
                "comptime A: i64 = {through}{}\ncomptime B: i64 = 1{}\nfn b() -> i64 {{ B }}\nfn main() {{ }}\n",
                " + 1".repeat(8_000),
                " + 1".repeat(links)
            )
        };
        let most = [8_380, 8_376][nth];
        let above = asked.place("waiting");
        let kept = Program::alone(&above, &format!("most_{nth}"), &text(most));
        let past = Program::alone(&above, &format!("past_{nth}"), &text(most + 1));
        assert_eq!(asked.run(&kept.folder(), &["check", "."]), printed(""));
        let run = asked.run(&past.folder(), &["check", "."]);
        assert_eq!(run.end, End::Status(1));
        let told = "error: this comptime value and those that wait on it nest deeper than 16384 levels together\n";
        assert!(run.stderr.contains(told), "{}", run.stderr);
    }
}

/// An error is told by what prints of its line, however long that is: by the whole of it, the 33,000 of this one take a
/// minute, and they take a third of a second. Only Linux is asked, whose shell bounds the time.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn many_errors_on_one_line_are_told_by_what_prints_of_it() {
    if !HOST.ends_with("-linux") {
        return;
    }
    let count = 33_000;
    let program = Program::new("self/long", "line_of_errors", &"§ ".repeat(count));
    let mut command = Command::new("sh");
    command
        .args(["-c", "ulimit -c 0 && ulimit -t 10 && exec \"$@\"", "sh"])
        .arg(&*COMPILER)
        .args(["check", "."]);
    let run = ended(&mut command, &program.folder());
    assert_eq!(run.end, End::Status(1), "{}", run.stderr.len());
    let told = "error: no token starts with this character\n...";
    assert_eq!(run.stderr.matches(told).count(), count - 34);
}

/// A long body is checked in a twentieth of a second to a sixth, where a search that goes over all of it for each part took
/// longer than anyone waits. Only Linux is asked, whose shell bounds the time.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_check_of_a_long_body_takes_no_time_by_its_square() {
    if !HOST.ends_with("-linux") {
        return;
    }
    // The move behind a use is looked for by the blocks that lead to each: where every block was asked for each, it took
    // 16 seconds.
    let moved = format!(
        "fn take(of: String) {{ }}\n\nfn f(heap: Heap, is_more: bool) {{\n    \
         let of = String.new(heap)\n    mut count = 0_usize\n    take(of.move())\n{}{}}}\n\nfn main() {{ }}\n",
        "    if is_more { count += 1 }\n".repeat(2000),
        "    count += of.len()\n".repeat(200),
    );
    // Each local is held at the waits after it, and its room is found in one pass over those that have one: from the first
    // again after each that is taken, it took 7 seconds, and over a minute in the bootstrap.
    let mut held =
        String::from("async fn given(n: u64) -> u64 { n }\n\nasync fn long() -> u64 {\n");
    for nth in 0..2000 {
        writeln!(held, "    let n{nth} = given({nth}).await()").unwrap();
    }
    held.push_str("    mut sum = 0_u64\n");
    for nth in 0..2000 {
        writeln!(held, "    sum += n{nth}").unwrap();
    }
    held.push_str(
        "    sum\n}\n\nfn hold(job: &mut async fn()) { }\n\n\
         fn main() { hold(async || { long().await().drop() }) }\n",
    );
    // Each reference is live over the blocks of the calls after it: where a block had a list of those live in it, which was
    // gone through for each, it took the bootstrap 6 seconds.
    let mut lent = String::from("fn at(a: &i32) -> bool { *a == 3 }\n\nfn main() {\n");
    for nth in 0..1000 {
        writeln!(lent, "    let a{nth} = {nth}_i32\n    let r{nth} = &a{nth}").unwrap();
    }
    for nth in 0..1000 {
        writeln!(lent, "    let _ = at(r{nth})").unwrap();
    }
    lent.push_str("}\n");
    // A pattern has a column for each field, however many: the bootstrap took one more step into its stack for each, and
    // called a thousand too many cases.
    let mut wide = String::from("struct Wide {");
    let mut fields = String::new();
    for nth in 0..2000 {
        write!(wide, " at{nth}: i32,").unwrap();
        write!(fields, "at{nth}: 0, ").unwrap();
    }
    write!(
        wide,
        " }}\n\nfn at(of: &Wide) -> i32 {{\n    match of {{ Wide({fields}..) => 1, Wide(..) => 0 }}\n}}\n\nfn main() {{ }}\n"
    )
    .unwrap();
    // The arguments of a call that is wrong are checked once: twice, at each level, took the bootstrap 2 to the 24th.
    let mut deep = String::from("nope");
    for _ in 0..24 {
        deep = format!("Of<Missing>.a({deep})");
    }
    let deep = format!(
        "struct Of<T> {{ t: T }}\n\nimpl<T> Of<T> {{ fn a(t: T) -> Of<T> {{ Of(t:) }} }}\n\nfn main() {{ {deep} }}\n"
    );
    // The first number of each call has its type from the last, so what goes with it is asked of a type not yet known: where
    // all that was asked before was gone through for each, it took the bootstrap 37 seconds.
    let asked_of = format!(
        "trait Held {{ type Of }}\n\nimpl Held for i32 {{ type Of = u64 }}\n\n\
         fn held<T: Held>(a: T, of: T.Of, b: T) {{ }}\n\nfn main() {{\n{}}}\n",
        "    held(1, 2_u64, 3_i32)\n".repeat(24_000),
    );
    // Each value is of use in few blocks of a long function: where all of them were gone through for each, it took the
    // bootstrap 50 seconds.
    let owned_loops = format!(
        "fn main() {{\n{}}}\n",
        "    for i in [1, 2_i32].iter().map(|x| *x) {\n        i.drop()\n    }\n".repeat(4000),
    );
    // Each `?` ends all that is held, one block after another: where each value went through those one by one, it took the
    // bootstrap 68 seconds.
    let mut ended_by_each = String::from("fn at(heap: Heap) -> Result<(), OutOfMemory> {\n");
    for nth in 0..1000 {
        writeln!(ended_by_each, "    let a{nth} = Box.new(heap, 1_i64)?").unwrap();
    }
    ended_by_each.push_str("}\n\nfn main() { }\n");
    for (name, text, told) in [
        (
            "moved_far",
            &moved,
            Some("`of` was moved, and holds no value here"),
        ),
        ("held_long", &held, None),
        ("lent_long", &lent, None),
        ("wide_pattern", &wide, None),
        ("asked_of_many", &asked_of, None),
        ("owned_loops", &owned_loops, None),
        ("ended_by_each", &ended_by_each, None),
        ("deep_calls", &deep, Some("`nope` is not declared")),
    ] {
        let program = Program::new("self/long", name, text);
        for compiler in Compiler::BOTH {
            let mut command = Command::new("sh");
            command
                .args(["-c", "ulimit -c 0 && ulimit -t 5 && exec \"$@\"", "sh"])
                .arg(compiler.path())
                .args(["check", "."]);
            let run = ended(&mut command, &program.folder());
            match told {
                Some(told) => {
                    assert_eq!(run.end, End::Status(1), "{}", run.stderr);
                    assert_eq!(run.stderr.matches(told).count(), 1, "{}", run.stderr);
                }
                None => assert_eq!(run, printed("")),
            }
        }
    }
}

/// The bytes that all stages of a compiler asked of the heap, for `args` from `folder`. It never had more at once, and how much that
/// was hangs on how its threads met.
fn bytes_asked(compiler: &Path, args: &[&str], folder: &Path) -> u64 {
    let run = ended(Command::new(compiler).args(args).arg("--metrics"), folder);
    let mut said = run.stderr.into_bytes();
    let told = Told::take_from(&mut said);
    assert_eq!(String::from_utf8(said).unwrap(), "");
    assert_eq!(run.end, End::Status(0));
    let stages = told.iter().filter(|told| told.stage().is_some());
    stages.map(|told| told.number("bytes").unwrap()).sum()
}

/// Holds what something takes to its length, by what it takes at one, two and four times one: the second step adds twice what the
/// first does, and four times by its square. What the library takes is in each, and so in no step.
fn assert_by_length([one, two, four]: [u64; 3]) {
    let (first, second) = (two - one, four - two);
    assert!(2 * second < 5 * first, "{one}, {two} and {four} bytes");
}

/// A long function takes memory by its length, not by its square.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_check_of_a_long_function_takes_memory_by_its_length() {
    let writes = |count: usize| {
        let mut text = String::from("fn write(out: &mut Writer) {\n");
        for nth in 0..count {
            writeln!(
                text,
                "    let a{nth} = 1_i64\n    out.write(\"${{a{nth}}}\")"
            )
            .unwrap();
        }
        text.push_str("}\n\nfn main() { }\n");
        Program::new("self/long", &format!("writes_{count}"), &text).folder()
    };
    let none = writes(0);
    let lengths = [2000, 4000, 8000].map(writes);
    for compiler in Compiler::BOTH {
        // The first is asked to check the library too.
        bytes_asked(compiler.path(), &["check", "."], &none);
        assert_by_length(
            lengths
                .each_ref()
                .map(|folder| bytes_asked(compiler.path(), &["check", "."], folder)),
        );
    }
}

/// A function of 1.2 MB of code for aarch64 is built, though a conditional branch across it reaches 1 MiB: a thousand
/// lines copy a row of 128 bytes 16 times each. The test it begins with goes past them all, and each check of an index to
/// the panics after them.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_function_is_longer_than_a_conditional_branch_reaches() {
    let mut text = String::from(
        "//- package.hon\nPackage(name: \"corpus.far\")\n\
         //- src/main.hype\ncomptime Rows = Array<Array<u64, 16>, 16>\n\
         \n@cold\nfn long(rows: &mut Rows, is_on: bool, at: usize) -> u64 {\n    if is_on {\n",
    );
    for nth in 0..1_000 {
        writeln!(
            text,
            "        let r{nth} = rows[at + {}]\n        *rows = [{}]",
            nth % 7,
            vec![format!("r{nth}"); 16].join(", ")
        )
        .unwrap();
    }
    text.push_str(
        "    }\n    rows[3][2]\n}\n\nfn main() {\n    \
         let row = [5_u64, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5]\n    \
         mut other = row\n    other[2] = 9\n    \
         mut rows = [other, row, row, row, row, row, row, row, row, row, row, row, row, row, row, row]\n    \
         assert(long(&mut rows, false, 0) == 5)\n    assert(long(&mut rows, true, 0) == 9)\n}\n",
    );
    let program = Program::of_case("self/far", "far", &text);
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, &program.name];
        assert_eq!(transcript(hype(&program.above, &args)), "--- status 0\n");
    }
    assert_eq!(ended(&mut program.native(), &program.above), printed(""));
}

/// A body that awaits many calls is built in memory by their number, with 150 bytes a call for a debugger, and goes on after each where
/// it left off: every third gives its value at once, so a place is come to from the call before it too.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_build_of_a_long_async_body_takes_memory_by_its_length() {
    let build = |calls: u32| {
        let program = awaits(calls);
        let bytes = bytes_asked(&COMPILER, &["build", "."], &program.folder());
        let debug = debug_file(&program.executable(*HOST), *HOST).len();
        assert_eq!(ended(&mut program.native(), &program.folder()), printed(""));
        (bytes, debug)
    };
    // The first is asked to check the library too.
    build(0);
    let taken = [1000, 2000, 4000].map(build);
    assert_by_length(taken.map(|(bytes, _)| bytes));
    let debug = taken[2].1 - taken[1].1;
    assert!(debug < 2000 * 150, "{debug}");
}

/// A program whose `long` awaits `calls` calls, and is run to its end.
fn awaits(calls: u32) -> Program {
    let name = format!("awaits_{calls}");
    let mut text = format!("//- package.hon\nPackage(name: \"corpus.{name}\", has_unsafe: true)\n");
    text.push_str(
        "//- src/main.hype\n@intrinsic\n\
         unsafe fn start_run(job: &mut async fn())\n\n@intrinsic\n\
         unsafe fn resume(job: &mut async fn(), task: *mut u8) -> bool\n\n@intrinsic\n\
         async unsafe fn end_turn()\n\n\
         async fn given(n: u32) -> u32 {\n    if n % 3 != 0 {\n        unsafe { end_turn().await() }\n    }\n    n\n\
         }\n\nasync fn long(sum: &mut u32) {\n",
    );
    // The first one, and one after each call that waits.
    let turns = 1 + calls - calls.div_ceil(3);
    let mut sum = 0_u32;
    for nth in 0..calls {
        sum = sum.wrapping_mul(31).wrapping_add(nth);
        writeln!(
            text,
            "    let n{nth} = given({nth}).await()\n    *sum = sum.wrapping_mul(31).wrapping_add(n{nth})"
        )
        .unwrap();
    }
    write!(
        text,
        "}}\n\n\
         fn turns(job: &mut async fn()) -> u32 {{\n    \
         unsafe {{ start_run(job) }}\n    \
         mut task = 0_u8\n    mut count = 1_u32\n    \
         while !unsafe {{ resume(job, &mut task) }} {{\n        count += 1\n    }}\n    \
         count\n}}\n\n\
         fn main() {{\n    mut sum = 0_u32\n    \
         assert(turns(async || long(&mut sum).await()) == {turns})\n    \
         assert(sum == {sum})\n}}\n"
    )
    .unwrap();
    Program::of_case("self/waits", &name, &text)
}

/// What ends a value is written out for each part that is short, and once for a type whose parts are many: 40
/// enums, each of which holds the one before in two variants, would take 2^40 ends else.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_end_of_types_in_types_is_as_long_as_they_are_many() {
    let mut text = String::from(
        "//- package.hon\nPackage(name: \"corpus.nested\", has_unsafe: true)\n\
         //- src/main.hype\nuse core.ops.Destroy\n\n\
         struct Ended { told: *mut i32 }\n\
         impl Destroy for Ended {\n    fn destroy(self: &mut Self) { unsafe { *self.told += 1 } }\n}\n\
         enum E0 { A(of: Ended), B(of: Ended) }\n",
    );
    let mut value = String::from("E0.B(Ended(told:))");
    for nth in 1..40 {
        writeln!(text, "enum E{nth} {{ A(of: E{0}), B(of: E{0}) }}", nth - 1).unwrap();
        value = format!("E{nth}.{}({value})", if nth % 2 == 0 { "A" } else { "B" });
    }
    write!(
        text,
        "fn end(told: *mut i32) {{ {value}.drop() }}\n\
         fn main() {{\n    mut told = 0_i32\n    end(&mut told)\n    assert(told == 1)\n}}\n"
    )
    .unwrap();
    let program = Program::of_case("self/ends", "nested", &text);
    let mut build = Command::new(&*COMPILER);
    build.args(["build", "."]);
    assert_eq!(ended(&mut build, &program.folder()), printed(""));
    let built = fs::metadata(program.executable(*HOST)).unwrap();
    // The pages of macOS alone make 67 KB of the 34 that it has on Linux.
    assert!(built.len() < 100_000, "{}", built.len());
    assert_eq!(ended(&mut program.native(), &program.folder()), printed(""));
}

/// The nesting bound is on syntax. The next type in the chain can be declared before or after
/// this one. Each wrapper holds one value, so a chain has the size of its one leaf.
fn a_chain_of_named_types_may_be_longer_than_the_syntax_nests(asked: Compiler) {
    const LAST: usize = 256;

    let mut text = String::from("use core.mem.size_of\nstruct After0 { value: u64 }\n");
    for index in 0..LAST {
        let next = index + 1;
        writeln!(
            text,
            "struct Before{index} {{ next: Held<Array<(item: Before{next}), 1>> }}"
        )
        .unwrap();
        writeln!(text, "struct After{next} {{ next: After{index} }}").unwrap();
    }
    writeln!(text, "struct Before{LAST} {{ value: u8 }}").unwrap();
    writeln!(text, "comptime WIDE = size_of<After{LAST}>()").unwrap();
    text.push_str(
        "struct Held<T> { contents: T }\n\
         comptime NARROW = size_of<Before0>()\n\
         fn wide(a: Array<u8, WIDE>) -> Array<u8, 8> { a }\n\
         fn narrow(a: Array<u8, NARROW>) -> Array<u8, 1> { a }\n\
         struct Point { x: i32 }\n\
         impl Point { fn y(self: &Self) -> i32 { self.x } }\n",
    );
    // A type nests 512 deep at most, the `Point` in its boxes among it.
    let boxes = |count: usize, held: &str| "Box<".repeat(count) + held + &">".repeat(count);
    writeln!(text, "comptime Inner = {}", boxes(200, "Point")).unwrap();
    writeln!(text, "comptime Middle = {}", boxes(200, "Inner")).unwrap();
    writeln!(text, "comptime Outer = {}", boxes(111, "Middle")).unwrap();
    text.push_str("fn of_boxes(at: &Outer) -> i32 { at.x + at.y() }\n");
    let program = Program::alone(&asked.place("records"), "chain", &text);
    assert_eq!(asked.run(&program.folder(), &["check", "."]), printed(""));
}

/// A `match` may have any number of arms: 22,500 are taken, and of 2,050 the 50 that no value reaches
/// are each told of. The steps are bounded for each arm, which has two or three.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_match_of_any_length_is_checked_whole() {
    let mut text = String::from("fn texts(s: &Str) -> i32 {\n    match s {\n");
    for nth in 0..22_500 {
        writeln!(text, "        \"k{nth}\" => {nth},").unwrap();
    }
    text.push_str("        _ => 0,\n    }\n}\n\nfn main() { }\n");
    let taken = Program::new("self/match", "taken", &text);

    let mut text = String::from("fn numbers(n: i32) -> i32 {\n    match n {\n");
    let mut told = String::new();
    for nth in 0..2_050 {
        // The last 50 are those from 1,950 to 1,999 again, and the first arm is on the third line.
        let number = if nth < 2_000 { nth } else { nth - 50 };
        writeln!(text, "        {number} => 0,").unwrap();
        if nth >= 2_000 {
            write!(
                told,
                "src/main.hype:{}:9: error: no value reaches this pattern\n        {number} => 0,\n        ^^^^\n\
                 src/main.hype:{}:9: note: every value it matches is matched here\n        {number} => 0,\n        ^^^^\n",
                nth + 3,
                number + 3,
            )
            .unwrap();
        }
    }
    text.push_str("        _ => 0,\n    }\n}\n\nfn main() { }\n");
    let unreached = Program::new("self/match", "unreached", &text);

    for compiler in Compiler::BOTH {
        let mut check = compiler.command();
        assert_eq!(
            ended(check.args(["check", "."]), &taken.folder()),
            printed("")
        );
        let mut check = compiler.command();
        assert_eq!(
            ended(check.args(["check", "."]), &unreached.folder()),
            Run {
                end: End::Status(1),
                stdout: String::new(),
                stderr: told.clone(),
            }
        );
    }
}

/// The parts of a condition, `count` of them, in one order where it is stated and in the other where it is asked.
fn questions(count: usize) -> String {
    let parts: Vec<String> = (0..count).map(|nth| format!("V > {nth}")).collect();
    let stated = parts.join(" || ");
    let parts: Vec<String> = parts.into_iter().rev().collect();
    let asked = parts.join(" || ");
    format!(
        "comptime V = 40_i32\n\n@when({stated})\nfn of() {{ }}\nfn main() {{ comptime if {asked} {{ of() }} }}\n"
    )
}

/// `T.Out` through an impl for each of `count` types in one another, the innermost of which holds what its `Out` is not.
fn projections(count: usize) -> String {
    let value = "N(of: ".repeat(count - 1)
        + "N(of: End(of: &a), side: &b)"
        + &", side: 0_i32)".repeat(count - 1);
    format!(
        "trait Of {{\n    type Out\n    fn given(self: Self) -> Self.Out\n}}\n\
         struct End<T> {{ of: T }}\n\
         impl<T> Of for End<T> {{\n    type Out = T\n    fn given(self: End<T>) -> T {{ self.of }}\n}}\n\
         struct N<T, U> {{ of: T, side: U }}\n\
         impl<T: Of, U> Of for N<T, U> {{\n    type Out = T.Out\n    \
         fn given(self: N<T, U>) -> T.Out {{ self.of.move().given() }}\n}}\n\
         fn main() {{\n    mut a = 1_i32\n    mut b = 2_i32\n    let got = {value}.given()\n    b = 3\n    a = *got\n}}\n"
    )
}

/// A call whose bound is met by `count` impls, each for a part of the type before it, beside two references that it
/// has nothing to do with.
fn goals(count: usize) -> String {
    fn tree(count: usize) -> String {
        match count {
            1 => String::from("Leaf<&u8>"),
            2 => format!("One<{}>", tree(1)),
            _ => {
                let left = (count - 1) / 2;
                format!("Two<{}, {}>", tree(left), tree(count - 1 - left))
            }
        }
    }
    format!(
        "trait Has {{ }}\n\
         struct Leaf<T> {{ of: T }}\nimpl<T> Has for Leaf<T> {{ }}\n\
         struct One<A> {{ of: A }}\nimpl<A: Has> Has for One<A> {{ }}\n\
         struct Two<A, B> {{ a: A, b: B }}\nimpl<A: Has, B: Has> Has for Two<A, B> {{ }}\n\
         fn first<T: Has, A, B>(tree: &T, a: A, b: B) -> A {{\n    tree.drop()\n    b.drop()\n    a\n}}\n\
         fn of(tree: &{}) {{\n    mut a = 1_i32\n    mut b = 2_i32\n    let got = first(tree, &a, &b)\n    \
         b = 3\n    a = *got\n}}\nfn main() {{ }}\n",
        tree(count)
    )
}

/// A method that a bound alone gives, as its trait is not imported: that of an associated type, behind `count` of them.
fn assoc_bounds(count: usize) -> String {
    let mut text = format!(
        "use chain.{{S0, T0}}\nfn at_end<T: T0>(value: &T) -> i32 {{\n    comptime for f in T.fields {{ }}\n    \
         value{}.end()\n}}\nfn main() {{ }}\nfn ends(first: &S0) -> i32 {{ at_end(first) }}\n//- src/chain.hype\n\
         pub trait T{count} {{ fn end(self: &Self) -> i32 }}\npub struct S{count} {{ }}\n\
         impl T{count} for S{count} {{ fn end(self: &Self) -> i32 {{ 1 }} }}\n",
        ".next()".repeat(count)
    );
    for nth in 0..count {
        let next = nth + 1;
        write!(
            text,
            "pub trait T{nth} {{\n    type Next: T{next}\n    fn next(self: &Self) -> &Self.Next\n}}\n\
             pub struct S{nth} {{ next: S{next} }}\n\
             impl T{nth} for S{nth} {{\n    type Next = S{next}\n    fn next(self: &Self) -> &S{next} {{ &self.next }}\n}}\n"
        )
        .unwrap();
    }
    text
}

/// Each of these is a search that nobody is told the end of: past it, what is not known is held to be wrong.
fn a_search_that_ends_at_a_bound_refuses_no_less(asked: Compiler) {
    /// A program of that many, the most that are searched, and how the one error of one more begins.
    type Search = (fn(usize) -> String, usize, &'static str);

    let searches: [Search; 4] = [
        (questions, 16, "error: `of` is there only where `V > 0 || "),
        (
            projections,
            32,
            "error: `b` is lent, and the loan is still used",
        ),
        (
            goals,
            1024,
            "error: `b` is lent, and the loan is still used",
        ),
        (assoc_bounds, 128, "error: `S129` has no method `end`\n"),
    ];
    for (text, most, told) in searches {
        let check = |count| {
            let given = format!(
                "//- package.hon\nPackage(name: \"corpus.bound\")\n//- src/main.hype\n{}",
                text(count)
            );
            let mut command = asked.command();
            fed(
                command.args(["check", "--stdin"]),
                &NOWHERE,
                given.as_bytes(),
            )
        };
        assert_eq!(check(most), printed(""), "{told}");
        let past = check(most + 1);
        assert_eq!(past.end, End::Status(1), "{told}");
        assert_eq!(past.stderr.matches("error: ").count(), 1, "{}", past.stderr);
        assert!(past.stderr.contains(told), "{}", past.stderr);
    }
}
