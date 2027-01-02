//! Command lines: what is asked, where what is built is written, how a package and a workspace are found and
//! loaded, and what is told of one that is wrong.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;
#[cfg(unix)]
use std::thread;

use harness::metrics::told::Told;
use harness::{remove_folder, repository};

use crate::SCRATCH;
use crate::asked::{Compiler, of_both};
use crate::beside::{copy_tree, packages, std_and_a_program, workspace};
use crate::compared::{Check, Expects, Files, hold};
#[cfg(unix)]
use crate::compiler::scratch_left_in;
use crate::compiler::{COMPILER, files_below, hype};
use crate::host::{HOST, TARGETS, debug_file, debug_path, executable, executable_name, mark};
use crate::program::Program;
use crate::run::{End, Run, ended, gave, printed};
use crate::sweep::Sweep;

fn a_package_with_nothing_wrong_prints_nothing(asked: Compiler) {
    let silent = printed("");
    // It holds `src/notes.txt`, which is no source file and is not read.
    assert_eq!(asked.run(&packages(), &["check", "clean"]), silent);
    assert_eq!(asked.run(&packages().join("clean"), &["check"]), silent);
    assert_eq!(
        asked.run(&packages().join("clean"), &["check", "."]),
        silent
    );
    let package = SCRATCH.folder(
        &asked.place("async"),
        &[
            ("package.hon", b"Package(name: \"mona.game\")"),
            ("src/jobs.hype", b"pub async fn size() -> usize { 7 }\n"),
            (
                "src/main.hype",
                b"use jobs.size\nasync fn another() -> usize { size().await() }\nfn main() { }\n",
            ),
        ],
    );
    assert_eq!(asked.run(&package, &["check"]), silent);
    // The standard library too, which a case of `tests/cases/run` names.
    let library = repository().join("library");
    assert_eq!(asked.run(&library, &["check", "std"]), silent);
    // Nothing runs the tests of `core` alone, and that is no error of its own.
    assert_eq!(asked.run(&library, &["check", "core"]), silent);
}

fn every_error_of_a_package_prints_in_one_order(asked: Compiler) {
    // The manifest, then each folder's files by name, then its folders: `src/b.hype` is
    // read, has no error, and stands before `src/a/deep.hype`.
    let expected = "\
errors/package.hon:2:17: error: expected `true` or `false`
    has_unsafe: maybe,
                ^^^^^
errors/package.hon:3:11: error: a package's name is an owner and a package, as `\"mona.game\"`: each a lowercase letter, then lowercase letters, digits and `_`, 32 at most, and no device of Windows, as `aux`
    name: \"game\",
          ^^^^^^
errors/package.hon:4:5: error: there is no field of this name
    title: \"Game\",
    ^^^^^
errors/src/a.hype:2:19: error: expected `,` or `)`, found the end of the line
    let x = (1 + 2
                  ^
errors/src/a/deep.hype:1:12: error: expected the end of the line, found a name
fn f() { a b }
           ^
";
    assert_eq!(
        asked.run(&packages(), &["check", "errors"]),
        gave(1, "", expected)
    );
    // From inside the package a file is named from there, by `.` or by nothing.
    let inside = expected.replace("errors/", "");
    for args in [&["check"][..], &["check", "."]] {
        let run = asked.run(&packages().join("errors"), args);
        assert_eq!(run.stderr, inside);
        assert_eq!(run.end, End::Status(1));
    }
}

fn a_package_that_parses_is_checked(asked: Compiler) {
    // By file in the order read, in a file by place, a note after its error.
    let expected = "\
mistyped/src/main.hype:4:23: error: expected `bool`, found `u8`
    let level: bool = map.load(1)
                      ^^^^^^^^^^^
mistyped/src/main.hype:5:9: error: `secret` is private to its module
    map.secret()
        ^^^^^^
mistyped/src/world/map.hype:5:4: note: declared here
fn secret() { }
   ^^^^^^
mistyped/src/main.hype:6:5: error: this value is not used: `.drop()` discards it
    level
    ^^^^^
mistyped/src/world/map.hype:2:13: error: expected `u8`, found a float
    level + 1.5
            ^^^
mistyped/src/world/my-file.hype: error: `my-file` names no module: a file or a folder under `src` is named as a name is written, and no keyword
";
    // What is wrong with a package is the same whatever is asked for.
    let folder = &packages();
    for run in [
        asked.run(folder, &["check", "mistyped"]),
        asked.run_program(folder, &["mistyped"]),
        asked.run(folder, &["build", "mistyped", "--target", TARGETS[0].0]),
    ] {
        assert_eq!(run, gave(1, "", expected));
    }
}

/// A package named `hype.core` in the workspace of what is built is the one each of them sees, where
/// the compiler's own has no module `answer`.
fn a_member_takes_the_place_of_the_core_the_compiler_holds(asked: Compiler) {
    // `hype` builds what it runs, in the folder of the workspace.
    let workspace = SCRATCH.folder(&asked.place("own_core"), &[]);
    copy_tree(&packages().join("own_core"), &workspace, 0);
    let run = asked.run_program(&workspace, &["app"]);
    // 42 less its half.
    assert_eq!(run, gave(21, "", ""));
}

fn a_warning_prints_and_the_command_goes_on(asked: Compiler) {
    let main = "fn main() { old() }\n@deprecated(\"use `new`\") fn old() { }\n";
    let above = SCRATCH.folder(&asked.place("warned"), &[]);
    SCRATCH.folder(
        &asked.place("warned/game"),
        &[
            ("package.hon", b"Package(name: \"mona.game\")"),
            ("src/main.hype", main.as_bytes()),
        ],
    );
    let folder = &above;
    for run in [
        asked.run(folder, &["check", "game"]),
        asked.run_program(folder, &["game"]),
        asked.run(folder, &["build", "game", "--target", TARGETS[0].0]),
    ] {
        assert_eq!(
            run,
            gave(
                0,
                "",
                "game/src/main.hype:1:13: warning: `old` is deprecated: use `new`\n\
                     fn main() { old() }\n            ^^^\n"
            )
        );
    }
    // It is told before the program says anything of its own.
    let main = "fn main() { old() }\n@deprecated(\"use `new`\") fn old() { 1_u8 - 2 }\n";
    let main = main.replace(
        "1_u8 - 2",
        "below(1).drop() }\nfn below(n: u8) -> u8 { n - 2",
    );
    fs::write(above.join("game/src/main.hype"), main).unwrap();
    assert_eq!(
        asked.run_program(&above, &["game"]),
        gave(
            101,
            "",
            "game/src/main.hype:1:13: warning: `old` is deprecated: use `new`\n\
                 fn main() { old() }\n            ^^^\n\
                 src/main.hype:3:25: panic: integer overflow\n"
        )
    );
}

of_both! {
    a_package_with_nothing_wrong_prints_nothing,
    every_error_of_a_package_prints_in_one_order,
    a_package_that_parses_is_checked,
    a_member_takes_the_place_of_the_core_the_compiler_holds,
    a_warning_prints_and_the_command_goes_on,
    an_executable_is_written_where_it_is_asked_for,
    a_program_runs_from_inside_its_package,
    a_command_line_that_runs_nothing_says_so,
    #[cfg(unix)]
    a_name_that_is_no_text_is_told,
    a_package_that_cannot_be_read_says_which_file,
    a_name_that_starts_with_a_dot_is_no_module,
    #[cfg(any(target_os = "linux", windows))]
    a_module_whose_name_is_no_text_is_told,
    #[cfg(unix)]
    a_link_is_no_module,
    folders_nest_to_a_bound,
    what_a_package_embeds_is_in_the_program_once,
    an_asset_that_is_no_text_is_told,
    #[cfg(unix)]
    a_link_is_no_asset,
    a_package_reached_by_two_paths_is_loaded_once,
    a_dependency_may_lie_at_a_whole_path,
    a_manifest_of_the_old_kind_is_told,
    what_a_command_took_is_told,
    what_was_checked_is_counted,
    #[cfg(target_os = "linux")]
    what_cannot_be_told_is_a_failure,
    a_path_through_a_link_leads_past_what_it_leads_to,
    packages_that_depend_on_each_other_are_not_loaded,
    a_library_among_the_members_is_no_program,
    a_command_in_a_workspace_takes_its_members,
    a_workspace_lists_what_may_have_unsafe_code_for_its_members,
    a_package_or_workspace_can_list_effects,
    a_program_is_found_among_the_members,
    what_is_wrong_in_a_workspace_is_told_once_and_by_the_shortest_path,
    a_member_lies_in_its_workspace,
    what_no_program_needs_is_not_told_of,
    what_cannot_be_read_is_told_in_one_order,
    a_manifest_is_read_as_the_format_says,
    a_program_is_the_same_with_a_test_and_without,
}

fn an_executable_is_written_where_it_is_asked_for(asked: Compiler) {
    let files: [(&str, &[u8]); 2] = [
        ("package.hon", b"Package(name: \"mona.game\")"),
        ("src/main.hype", b"fn main() { }"),
    ];
    let silent = printed("");
    for (target, _) in TARGETS {
        let mark = mark(target);
        let above = SCRATCH.folder(&asked.place("build_outputs"), &[]);
        let package = SCRATCH.folder(&asked.place("build_outputs/pong"), &files);

        // In the package's `build`, under the target and the package's part of the name its
        // manifest declares, which its folder's is not, whether the package is named from
        // above or is the current folder.
        let built = package.join("build").join(target);
        let built = built.join(executable_name("game", target));
        assert_eq!(
            asked.run(&above, &["build", "pong", "--target", target]),
            silent
        );
        let first = executable(&built, mark);
        remove_folder(&package.join("build"));
        assert_eq!(asked.run(&package, &["build", "--target", target]), silent);
        // Two builds of one program are the same bytes, and the second replaces the first.
        assert_eq!(executable(&built, mark), first);
        assert_eq!(
            asked.run(&package, &["build", ".", "--target", target]),
            silent
        );
        assert_eq!(executable(&built, mark), first);

        match asked {
            Compiler::InC | Compiler::Peer => {
                assert!(
                    !debug_path(&built, target).try_exists().unwrap(),
                    "{target}"
                );
                assert!(
                    !first.windows(9).any(|bytes| bytes == b"main.main"),
                    "{target}"
                );
            }
            Compiler::InHype => {
                let named = debug_file(&built, target);
                assert!(
                    named.windows(9).any(|bytes| bytes == b"main.main"),
                    "{target}"
                );
            }
        }

        // Or at the path named, in folders made for it.
        let args = [
            "build",
            "pong",
            "--output",
            "out/δ bin/game",
            "--target",
            target,
        ];
        assert_eq!(asked.run(&above, &args), silent);
        assert_eq!(executable(&above.join("out/δ bin/game"), mark), first);
        remove_folder(&package.join("build"));

        #[cfg(unix)]
        modes_and_pipes(asked, &above, target);

        let names = || {
            let entries = fs::read_dir(&above).unwrap();
            let names: BTreeSet<_> = entries.map(|it| it.unwrap().file_name()).collect();
            names
        };
        let before = names();
        for (path, reason) in [
            ("pong", "the file exists already"),
            ("", "not a valid path"),
            ("pong/..", "not a valid path"),
            ("pong/", "the file exists already"),
            ("new/", "not a folder"),
        ] {
            let run = asked.run(
                &above,
                &["build", "pong", "--target", target, "--output", path],
            );
            assert_eq!(run, gave(1, "", &format!("{path}: error: {reason}\n")));
        }
        let below = [
            "build",
            "pong",
            "--target",
            target,
            "--output",
            "pong/package.hon/x",
        ];
        let told = "pong/package.hon: error: the file exists already\n";
        assert_eq!(asked.run(&above, &below), gave(1, "", told));
        #[cfg(windows)]
        {
            let args = ["build", "pong", "--target", target, "--output", "a?b"];
            let told = gave(1, "", "a?b: error: not a valid path\n");
            assert_eq!(asked.run(&above, &args), told);
        }
        // Nor is the debugger's file there of what is not.
        assert_eq!(names(), before, "{target}");
    }

    // A target with no backend yet is one, and says so.
    let above = SCRATCH.folder(&asked.place("build_outputs"), &[]);
    SCRATCH.folder(&asked.place("build_outputs/pong"), &files);
    let run = asked.run(&above, &["build", "pong", "--target", "aarch64-windows"]);
    assert_eq!(
        run.stderr,
        "error: no code is generated for `aarch64-windows` yet\n"
    );
    assert_eq!(run.end, End::Status(1));
}

/// The mask says who may run what is built, what is no file stays what it is, and what cannot be written leaves nothing.
#[cfg(unix)]
fn modes_and_pipes(asked: Compiler, above: &Path, target: &str) {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    for (mask, expected) in [("077", 0o700), ("022", 0o755)] {
        let output = format!("mode_{mask}");
        let script =
            format!("umask {mask} && exec \"$0\" build pong --target {target} --output {output}");
        let mut command = Command::new("sh");
        command.args(["-c", &script]).arg(asked.path());
        assert_eq!(ended(&mut command, above), printed(""), "{mask}");
        let mode = fs::metadata(above.join(&output))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, expected, "{mask}");
    }
    let pipe = above.join("pipe");
    let made = ended(Command::new("mkfifo").arg(&pipe), above);
    assert_eq!(made, printed(""));
    let args = ["build", "pong", "--target", target, "--output", "pipe"];
    let error = gave(1, "", "pipe: error: is no file\n");
    assert_eq!(asked.run(above, &args), error);
    assert!(fs::symlink_metadata(&pipe).unwrap().file_type().is_fifo());

    let kept = above.join("kept");
    fs::create_dir_all(&kept).unwrap();
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o555)).unwrap();
    let args = ["build", "pong", "--target", target, "--output", "kept/game"];
    let error = gave(1, "", "kept/game: error: permission denied\n");
    assert_eq!(asked.run(above, &args), error);
    // A file may have 512 or 1024 bytes, by the shell, and to go past that is an error where its signal is ignored.
    let script =
        "trap '' XFSZ && ulimit -f 1 && exec \"$0\" build pong --target \"$1\" --output kept/game";
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = Command::new("sh");
    command.args(["-c", script]).arg(asked.path()).arg(target);
    let error = gave(1, "", "kept/game: error: system error 27\n");
    assert_eq!(ended(&mut command, above), error);
    assert_eq!(fs::read_dir(&kept).unwrap().count(), 0);
}

fn a_program_runs_from_inside_its_package(asked: Compiler) {
    let package = SCRATCH.folder(
        &asked.place("interpret_inside"),
        &[
            ("package.hon", b"Package(name: \"mona.game\")"),
            (
                "src/main.hype",
                b"fn take(x: i64) { }\nfn main() {\n    take(7 / (7 - 7))\n}",
            ),
        ],
    );
    // From inside the package a file is named from there, by `.` or by nothing.
    for args in [&[][..], &["."]] {
        assert_eq!(
            asked.run_program(&package, args),
            gave(101, "", "src/main.hype:3:10: panic: division by zero\n")
        );
    }
    // A `main` that is no function is none.
    for main in ["", "struct main { }"] {
        let package = SCRATCH.folder(
            &asked.place("run_no_main"),
            &[
                ("package.hon", b"Package(name: \"mona.game\")"),
                ("src/main.hype", main.as_bytes()),
            ],
        );
        assert_eq!(
            asked.run_program(&package, &[]),
            gave(1, "", "src/main.hype: error: no `fn main`\n"),
            "{main:?}"
        );
    }
}

#[cfg(unix)]
fn a_name_that_is_no_text_is_told(asked: Compiler) {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    let folder = SCRATCH.folder(&asked.place("name_no_text"), &[]);
    let tool = asked.name();
    for name in [&b"x\xf0"[..], b"x\xe2\x82", b"x\x80\x1by"] {
        let mut command = asked.command();
        let run = ended(command.arg("check").arg(OsStr::from_bytes(name)), &folder);
        assert_eq!(
            run,
            gave(
                2,
                "",
                &format!("error: argument 2 is not UTF-8\nfor more: {tool} --help\n")
            )
        );
    }
    if asked == Compiler::InHype {
        let mut command = asked.command();
        let given = command
            .args(["run", ".", "--", "a"])
            .arg(OsStr::from_bytes(b"a\xff"));
        assert_eq!(
            ended(given, &folder),
            gave(
                2,
                "",
                "error: argument 5 is not UTF-8\nfor more: hype --help\n"
            )
        );
    }
    let name = "é\u{10ffff}";
    assert_eq!(
        asked.run(&folder, &["check", name]),
        gave(1, "", &format!("{name}: error: no such file or folder\n"))
    );
}

/// The run of `check` on a folder that cannot be loaded: its status is 1, it prints one
/// line, and the line starts with this.
fn assert_not_loaded(asked: Compiler, folder: &Path, line_start: &str) {
    let run = asked.run(folder, &["check"]);
    assert_eq!(run.end, End::Status(1), "{run:?}");
    assert_eq!(run.stdout, "");
    assert!(run.stderr.starts_with(line_start), "{run:?}");
    assert_eq!(run.stderr.matches('\n').count(), 1, "{run:?}");
    assert!(run.stderr.ends_with('\n'), "{run:?}");
}

fn a_package_that_cannot_be_read_says_which_file(asked: Compiler) {
    // The rest of each line is the system's own words.
    let no_manifest = SCRATCH.folder(&asked.place("no_manifest"), &[("src/main.hype", b"")]);
    assert_not_loaded(asked, &no_manifest, "package.hon: error: ");

    assert_not_loaded(asked, &no_manifest.join("src"), "package.hon: error: ");
    let no_folder = asked.run(&no_manifest, &["check", "src/main.hype"]);
    assert_eq!(no_folder.end, End::Status(1));
    assert!(
        no_folder
            .stderr
            .starts_with("src/main.hype/package.hon: error: "),
        "{no_folder:?}"
    );

    let no_src = SCRATCH.folder(
        &asked.place("no_src"),
        &[("package.hon", b"Package(name: \"mona.game\")")],
    );
    assert_not_loaded(asked, &no_src, "src: error: ");

    // A path is shown with one separator, whoever wrote it.
    #[cfg(windows)]
    {
        let above = SCRATCH.folder(
            &asked.place("separators"),
            &[
                (
                    "a/package.hon",
                    br#"Package(name: "mona.a", dependencies: (b: Path("..\\b\\c")))"#,
                ),
                ("a/src/main.hype", b"fn main() { }"),
            ],
        );
        for (folder, told) in [("no\\where", "no/where"), (".\\a\\", "a/../b/c")] {
            assert_eq!(
                asked.run(&above, &["check", folder]),
                gave(1, "", &format!("{told}: error: no such file or folder\n"))
            );
        }
    }

    // 0xff is in no UTF-8 text.
    let not_text = SCRATCH.folder(
        &asked.place("not_text"),
        &[
            ("package.hon", b"Package(name: \"mona.game\")"),
            ("src/a/main.hype", b"fn main() { }\xff"),
        ],
    );
    assert_not_loaded(asked, &not_text, "src/a/main.hype: error: not UTF-8\n");
    let not_text = SCRATCH.folder(
        &asked.place("not_text_manifest"),
        &[("package.hon", b"\xff")],
    );
    assert_not_loaded(asked, &not_text, "package.hon: error: not UTF-8\n");
}

/// A file or a folder under `src` whose name is no UTF-8 is told of by the name as it can be shown, whatever the
/// system gives before it, but one that starts with a `.` is passed over as any such name is.
#[cfg(any(target_os = "linux", windows))]
fn a_module_whose_name_is_no_text_is_told(asked: Compiler) {
    use std::ffi::OsString;
    #[cfg(target_os = "linux")]
    use std::os::unix::ffi::OsStringExt as _;
    #[cfg(windows)]
    use std::os::windows::ffi::OsStringExt as _;

    // Half a pair of surrogates, `H`, is three bytes that are none of UTF-8.
    #[cfg(windows)]
    let names = [
        ("aH.hype", false, Some("src/a\u{fffd}\u{fffd}\u{fffd}.hype")),
        ("bH", true, Some("src/b\u{fffd}\u{fffd}\u{fffd}")),
        (".aH.hype", false, None),
    ]
    .map(|(name, is_folder, told)| {
        let units = name.encode_utf16();
        let units: Vec<u16> = units
            .map(|it| if it == u16::from(b'H') { 0xd800 } else { it })
            .collect();
        (OsString::from_wide(&units), is_folder, told)
    });
    #[cfg(target_os = "linux")]
    let names = [
        (&b"a\xff.hype"[..], false, Some("src/a\u{fffd}.hype")),
        (b"\xffnotes.txt", false, Some("src/\u{fffd}notes.txt")),
        // One for as much of a character as is there, and one for each byte that none starts with.
        (b"\xe2\x82.hype", false, Some("src/\u{fffd}.hype")),
        (
            b"\xed\xa0\x80\xf0\x90\x80",
            true,
            Some("src/\u{fffd}\u{fffd}\u{fffd}\u{fffd}"),
        ),
        (b"b\xff", true, Some("src/b\u{fffd}")),
        (b".a\xff.hype", false, None),
    ]
    .map(|(name, is_folder, told)| (OsString::from_vec(name.to_vec()), is_folder, told));
    for (nth, (name, is_folder, told)) in names.into_iter().enumerate() {
        let folder = SCRATCH.folder(
            &asked.place(&format!("name_no_text_{nth}")),
            &[
                ("package.hon", b"Package(name: \"mona.game\")\n"),
                ("src/main.hype", b"fn main() { }\n"),
            ],
        );
        let path = folder.join("src").join(&name);
        if is_folder {
            fs::create_dir(path).unwrap();
        } else {
            fs::write(path, b"").unwrap();
        }
        let run = asked.run(&folder, &["check"]);
        let expected = told.map_or_else(
            || gave(0, "", ""),
            |told| gave(1, "", &format!("{told}: error: the name is not UTF-8\n")),
        );
        assert_eq!(run, expected, "{name:?}");
    }
}

/// What programs leave beside a file under names that start with a `.` is no module.
fn a_name_that_starts_with_a_dot_is_no_module(asked: Compiler) {
    let folder = SCRATCH.folder(
        &asked.place("dot_names"),
        &[
            ("package.hon", b"Package(\n    name: \"mona.game\",\n)\n"),
            ("src/main.hype", b"fn main() { }\n"),
            ("src/._main.hype", b"\x00\x05\x16\x07\xff"),
            ("src/.old/main.hype", b"no module"),
            ("src/.hype", b"no module"),
        ],
    );
    // As Emacs keeps beside a file that is being changed: it leads to nothing.
    #[cfg(unix)]
    std::os::unix::fs::symlink("somebody@a.1:2", folder.join("src/.#main.hype")).unwrap();
    let commands = match asked {
        Compiler::InC | Compiler::Peer => &["check"][..],
        Compiler::InHype => &["check", "fmt"],
    };
    for command in commands {
        assert_eq!(asked.run(&folder, &[command]), printed(""), "{command}");
    }
}

#[cfg(unix)]
fn a_link_is_no_module(asked: Compiler) {
    use std::os::unix::fs::symlink;
    let check = |folder: &Path| asked.run(folder, &["check"]);
    let file = |name: &'static str| (name, &b"fn f() { }\n"[..]);
    let root = SCRATCH.folder(
        &asked.place("module_links"),
        &[
            ("app/package.hon", b"Package(name: \"mona.app\")\n"),
            file("app/src/a.hype"),
            file("app/src/sub/b.hype"),
            file("app/made/c.hype"),
            file("shared/x.hype"),
            ("other/package.hon", b"Package(name: \"mona.other\")\n"),
        ],
    );
    let refused = |path: &str| {
        let why = "this is a link, and a file of a package has one path: what two share is a \
                   package of its own";
        gave(1, "", &format!("{path}: error: {why}\n"))
    };
    let app = root.join("app");
    // Out of the package, to a module of it, to another file of it, and to a folder above.
    for (to, link) in [
        ("../../shared/x.hype", "src/x.hype"),
        ("a.hype", "src/z.hype"),
        ("../made/c.hype", "src/c.hype"),
        ("../../shared", "src/shared"),
        ("..", "src/sub/up"),
    ] {
        symlink(to, app.join(link)).unwrap();
        assert_eq!(check(&app), refused(link), "{link}");
        fs::remove_file(app.join(link)).unwrap();
    }
    symlink("../shared", root.join("other/src")).unwrap();
    assert_eq!(check(&root.join("other")), refused("src"));
    // One that is no module, and the way to the package itself.
    symlink("a.hype", app.join("src/note.txt")).unwrap();
    symlink("app", root.join("way")).unwrap();
    assert_eq!(check(&root.join("way")), printed(""));
}

fn folders_nest_to_a_bound(asked: Compiler) {
    // 32 folders under `src` are read, the file in the last one too.
    let nested = |depth: usize| format!("src/{}", vec!["d"; depth].join("/"));
    let wrong = b"fn f( { }";
    let at_bound = SCRATCH.folder(
        &asked.place("depth_32"),
        &[
            ("package.hon", b"Package(name: \"mona.game\")"),
            (&format!("{}/deep.hype", nested(32)), wrong),
        ],
    );
    let run = asked.run(&at_bound, &["check"]);
    assert_eq!(run.end, End::Status(1));
    assert!(
        run.stderr.starts_with(&format!(
            "{}/deep.hype:1:7: error: expected a name, found `{{`\n",
            nested(32)
        )),
        "{run:?}"
    );

    // The 33rd is not, with a file in it or without.
    let past_bound = SCRATCH.folder(
        &asked.place("depth_33"),
        &[
            ("package.hon", b"Package(name: \"mona.game\")"),
            (&format!("{}/deep.hype", nested(33)), wrong),
        ],
    );
    assert_not_loaded(
        asked,
        &past_bound,
        &format!("{}: error: folders are nested too deep\n", nested(33)),
    );
}

/// Two calls name one file, and the one that only a function names which nothing calls is not there.
fn what_a_package_embeds_is_in_the_program_once(asked: Compiler) {
    let every: Vec<u8> = (0..=255).collect();
    let unused: Vec<u8> = every.iter().rev().copied().collect();
    let text = "told by two functions and there once, \u{e9}\r\n";
    let main = br#"use core.embed.{embed_bytes, embed_text}
use std.out.Out

comptime BYTES: &[u8] = embed_bytes<"every.bin">()
fn unused() -> &[u8] { embed_bytes<"unused.bin">() }
fn sum(of: &[u8]) -> u32 {
    mut sum = 0_u32
    for byte in of { sum += u32.from(*byte) }
    sum
}
fn main{Out}() {
    let bytes = embed_bytes<"every.bin">()
    Out.print("${bytes.len()} ${sum(bytes)} ${BYTES[255]} ${embed_bytes<"every.bin">()[7]}")
    Out.print("${embed_text<"text.txt">().len()} ${sum(embed_bytes<"text.txt">())}")
}
"#;
    let folder = SCRATCH.folder(
        &asked.place("assets"),
        &[
            (
                "package.hon",
                b"Package(name: \"mona.app\", dependencies: (std: Compiler))\n",
            ),
            ("src/main.hype", main),
            ("assets/every.bin", &every),
            ("assets/unused.bin", &unused),
            ("assets/text.txt", text.as_bytes()),
            // As an editor leaves one.
            ("assets/.text.txt.swp", b"\xff"),
        ],
    );
    let length = text.len();
    let sum: u32 = text.bytes().map(u32::from).sum();
    assert_eq!(
        asked.run_program(&folder, &[]),
        printed(&format!("256 32640 255 7\n{length} {sum}\n"))
    );
    for (target, _) in TARGETS {
        let output = folder.join(format!("{target}.exe"));
        let at = output.to_str().unwrap();
        let run = asked.run(&folder, &["build", "--target", target, "--output", at]);
        assert_eq!(run, printed(""), "{target}");
        let built = fs::read(&output).unwrap();
        let count = |of: &[u8]| built.windows(of.len()).filter(|found| *found == of).count();
        assert_eq!(count(&every), 1, "{target}");
        assert_eq!(count(&unused), 0, "{target}");
        assert_eq!(count(text.as_bytes()), 1, "{target}");
    }
}

fn an_asset_that_is_no_text_is_told(asked: Compiler) {
    for (bytes, from) in [
        (&b"\xff"[..], 0),
        (b"plain\xc3", 5),
        // Half of a pair, and a character of more bytes than it takes.
        (b"\xc3\xa9\xed\xa0\x80", 2),
        (b"ab\xc0\x80", 2),
    ] {
        let folder = SCRATCH.folder(
            &asked.place("asset_no_text"),
            &[
                ("package.hon", b"Package(name: \"mona.app\")\n"),
                (
                    "src/main.hype",
                    b"use core.embed.{embed_bytes, embed_text}\n\
                      fn bytes() -> &[u8] { embed_bytes<\"in/a.bin\">() }\n\
                      fn text() -> &Str { embed_text<\"in/a.bin\">() }\n",
                ),
                ("assets/in/a.bin", bytes),
            ],
        );
        let run = asked.run(&folder, &["check"]);
        let first = run.stderr.lines().next().unwrap_or_default();
        assert_eq!(
            first,
            format!(
                "src/main.hype:3:32: error: \"in/a.bin\" is no text: from its byte {from} on it is \
                 not UTF-8, and `embed_bytes` takes any file"
            )
        );
        assert_eq!(run.stderr.matches("error:").count(), 1, "{run:?}");
    }
}

/// Nor is the folder of them one. A file that is too large is told of too, whether anything embeds it or not.
#[cfg(unix)]
fn a_link_is_no_asset(asked: Compiler) {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let folder = SCRATCH.folder(
        &asked.place("asset_links"),
        &[
            ("package.hon", b"Package(name: \"mona.app\")\n"),
            ("src/main.hype", b"fn main() { }\n"),
            ("assets/a.txt", b"a\n"),
            ("made/b.txt", b"b\n"),
        ],
    );
    let why = "this is a link, and a file of a package has one path: what two share is a package \
               of its own";
    let told = |path: &str| gave(1, "", &format!("{path}: error: {why}\n"));
    let linked = folder.join("assets/b.txt");
    symlink("../made/b.txt", &linked).unwrap();
    assert_eq!(asked.run(&folder, &["check"]), told("assets/b.txt"));
    fs::remove_file(&linked).unwrap();

    let large = fs::File::create(&linked).unwrap();
    large.set_len((256 << 20) + 1).unwrap();
    assert_not_loaded(
        asked,
        &folder,
        "assets/b.txt: error: a file in `assets/` has 256 MiB at most",
    );
    // Without reading it.
    let mut said = asked
        .run(&folder, &["check", "--metrics"])
        .stderr
        .into_bytes();
    let metrics = Told::take_from(&mut said);
    let files = metrics.iter().find(|told| told.of == "files").unwrap();
    let read_bytes = files.number("read_bytes").unwrap();
    assert!(read_bytes < 256 << 20, "{read_bytes}");
    // Of one that can't be read at all that is what is told.
    fs::set_permissions(&linked, fs::Permissions::from_mode(0o000)).unwrap();
    let denied = gave(1, "", "assets/b.txt: error: permission denied\n");
    assert_eq!(asked.run(&folder, &["check"]), denied);
    fs::remove_file(&linked).unwrap();

    remove_folder(&folder.join("assets"));
    symlink("made", folder.join("assets")).unwrap();
    assert_eq!(asked.run(&folder, &["check"]), told("assets"));
}

fn a_package_reached_by_two_paths_is_loaded_once(asked: Compiler) {
    // `app` reaches `text` itself and through `json`, by two paths to one folder: loaded
    // twice, its module would be two, and the error in it printed twice.
    let packages = SCRATCH.folder(
        &asked.place("two_paths"),
        &[
            (
                "app/package.hon",
                b"Package(name: \"mona.app\", dependencies: (json: Path(\"../json\"), \
                  text: Path(\"../text/\")))",
            ),
            (
                "app/src/main.hype",
                b"use text.words\nfn main() { words.f() }",
            ),
            (
                "json/package.hon",
                b"Package(name: \"mona.json\", dependencies: (text: Path(\"../app/../text\")))",
            ),
            ("json/src/parse.hype", b""),
            ("text/package.hon", b"Package(name: \"mona.text\")"),
            ("text/src/words.hype", b"export fn f() { 1_i32 }"),
        ],
    );
    let run = asked.run(&packages.join("app"), &["check"]);
    assert_eq!(
        run,
        gave(
            1,
            "",
            "../text/src/words.hype:1:17: error: this value is not used: \
                 `.drop()` discards it
export fn f() { 1_i32 }
                ^^^^^
"
        )
    );
}

/// From the root of the disk, and on Windows by the share of that disk too, which has no folder above it to look for a
/// workspace in.
fn a_dependency_may_lie_at_a_whole_path(asked: Compiler) {
    let root = SCRATCH.folder(
        &asked.place("whole_path"),
        &[
            ("lib/package.hon", b"Package(name: \"mona.lib\")\n"),
            ("lib/src/numbers.hype", b"export fn one() -> i32 { 1 }\n"),
            (
                "app/src/main.hype",
                b"use lib.numbers.one\nfn main() { let _ = one() }\n",
            ),
        ],
    );
    let library = root.join("lib").to_str().unwrap().replace('\\', "/");
    let manifest =
        format!("Package(name: \"mona.app\", dependencies: (lib: Path(\"{library}\")))\n");
    fs::write(root.join("app/package.hon"), manifest).unwrap();
    assert_eq!(asked.run(&root.join("app"), &["check"]), printed(""));
    if let Some((drive, path)) = library.split_once(':') {
        let shared = format!("//localhost/{drive}${path}");
        if Path::new(&shared).join("package.hon").exists() {
            assert_eq!(asked.run(&root, &["check", &shared]), printed(""));
        }
    }
}

fn a_manifest_of_the_old_kind_is_told(asked: Compiler) {
    for name in ["workspace.hype", "package.hype"] {
        let folder = SCRATCH.folder(&asked.place("old_manifest"), &[(name, b"")]);
        let says = format!(
            "{name}: error: a manifest is a `package.hon` or a `workspace.hon`, as \
             `Package(name: \"mona.game\")` or `Workspace(members: (game: \"game\"))`\n"
        );
        assert_eq!(asked.run(&folder, &["check"]), gave(1, "", &says));
    }
}

/// By `--metrics`, which no help names, on the standard error behind what else is told there.
fn what_a_command_took_is_told(asked: Compiler) {
    // In a workspace of its own, as one above is read too, and where cargo builds inside the repository that is its own.
    let files: [(&str, &[u8]); 3] = [
        ("workspace.hon", b"Workspace(members: (other: \"other\"))"),
        ("game/package.hon", b"Package(name: \"mona.game\")"),
        ("game/src/main.hype", b"fn main() { }"),
    ];
    let workspace = SCRATCH.folder(&asked.place("metrics"), &files);
    let folder = workspace.join("game");
    let built = match asked {
        Compiler::InC | Compiler::Peer => &["load", "declare", "check", "encode", "write"][..],
        Compiler::InHype => &[
            "load", "declare", "check", "shade", "optimize", "encode", "link", "write",
        ],
    };
    let run = |args: &[&str], stages: &[&str]| {
        let run = asked.run(&folder, args);
        let mut said = run.stderr.into_bytes();
        let told = Told::take_from(&mut said);
        let of: Vec<&str> = told.iter().map(|told| &*told.of).collect();
        let stages: Vec<String> = stages.iter().map(|name| format!("stage {name}")).collect();
        let mut wanted: Vec<&str> = stages.iter().map(String::as_str).collect();
        wanted.extend(["programs", "files", "process"]);
        assert_eq!(of, wanted);
        for told in &told {
            let names: Vec<&str> = told.numbers.iter().map(|number| &*number.name).collect();
            let wanted: &[&str] = match &*told.of {
                "programs" => &["packages", "proven", "files", "lines", "instances"],
                "files" => &[
                    "opened",
                    "looked_up",
                    "changed",
                    "flushed",
                    "read_bytes",
                    "written_bytes",
                ],
                "process" => &["memory_max"],
                _ => &["us", "cpu_us", "blocks", "bytes", "heap_max"],
            };
            assert_eq!(names, wanted, "{told}");
        }
        (run.end, String::from_utf8(said).unwrap(), told)
    };
    let number = |told: &[Told], of: &str, name: &str| {
        let told = told.iter().find(|told| told.of == of).unwrap();
        told.number(name).unwrap()
    };

    let package = repository().join("library/core");
    let mut library = vec![fs::read(package.join("package.hon")).unwrap()];
    // Beside the code are notes.
    let sources = files_below(&package.join("src"))
        .into_iter()
        .filter(|(path, _)| path.extension().is_some_and(|it| it == "hype"));
    library.extend(sources.map(|(_, text)| text));
    // One that ends in a line end has another line, with nothing in it.
    let library_lines = library
        .iter()
        .map(|text| text.split(|byte| *byte == b'\n').count());
    let library_lines = library_lines.sum::<usize>();
    let checked = |own_files: usize| {
        let (end, said, told) = run(&["check", "--metrics", "--dump", "mir"], &built[..3]);
        assert_eq!((end, &*said), (End::Status(0), ""));
        // With `core`, and no `std`, as nothing asks for it.
        assert_eq!(number(&told, "programs", "packages"), 2);
        let sources = (library.len() + own_files) as u64;
        assert_eq!(number(&told, "programs", "files"), sources);
        // The files here have a line each.
        let lines = (library_lines + own_files) as u64;
        assert_eq!(number(&told, "programs", "lines"), lines);
        told
    };
    // The file of a workspace is one of the program's where it lists a package of it.
    let listing = "Workspace(members: (game: \"game\"))";
    fs::write(workspace.join("workspace.hon"), listing).unwrap();
    checked(3);
    fs::write(workspace.join("workspace.hon"), files[0].1).unwrap();
    let told = checked(2);
    assert_eq!(number(&told, "files", "written_bytes"), 0);
    assert!(number(&told, "stage load", "blocks") > 0);
    assert!(number(&told, "stage load", "heap_max") > 1 << 20);
    assert!(number(&told, "process", "memory_max") > 1 << 20);

    let (end, said, told) = run(&["build", "--metrics"], built);
    assert_eq!((end, &*said), (End::Status(0), ""));
    let outputs = files_below(&folder.join("build"));
    let size: usize = outputs.values().map(Vec::len).sum();
    let written = number(&told, "files", "written_bytes");
    match asked {
        Compiler::InC | Compiler::Peer => assert_eq!(written, size as u64),
        // It keeps in its cache that a package was right.
        Compiler::InHype => assert!(written >= size as u64, "{written} of {size}"),
    }
    let size: usize = files.iter().map(|(_, text)| text.len()).sum();
    let read = number(&told, "files", "read_bytes");
    match asked {
        Compiler::InC | Compiler::Peer => {
            assert_eq!(read, size as u64);
            // And the executable.
            assert_eq!(number(&told, "files", "opened"), files.len() as u64 + 1);
        }
        // It reads itself too.
        Compiler::InHype => assert!(read > size as u64, "{read} of {size}"),
    }

    fs::write(folder.join("src/main.hype"), "fn main() { 1_u8 }").unwrap();
    let (end, said, _) = run(&["build", "--metrics"], &built[..3]);
    assert_eq!(end, End::Status(1));
    assert!(said.starts_with("src/main.hype:1:13: error: "), "{said}");
}

/// A function that runs is one instance for each type that it is called with, and a package that is known to be right is told apart.
fn what_was_checked_is_counted(asked: Compiler) {
    let folder = SCRATCH.folder(
        &asked.place("checked"),
        &[
            ("lib/package.hon", b"Package(name: \"mona.lib\")"),
            ("lib/src/lib.hype", b"export fn one() -> u8 { 1 }"),
            (
                "app/package.hon",
                b"Package(name: \"mona.app\", dependencies: (lib: Path(\"../lib\")))",
            ),
            ("app/src/main.hype", b""),
        ],
    );
    let run = |cache: &str, args: &[&str]| {
        let mut command = asked.command();
        ended(
            command.args(args).env("HYPE_CACHE", folder.join(cache)),
            &folder,
        )
    };
    let checked = |cache: &str, main: &str| {
        fs::write(folder.join("app/src/main.hype"), main).unwrap();
        let run = run(cache, &["check", "app", "--metrics"]);
        assert_eq!(run.end, End::Status(0), "{run:?}");
        let told = Told::take_from(&mut run.stderr.into_bytes());
        let programs = told.iter().find(|told| told.of == "programs").unwrap();
        ["packages", "proven", "instances"].map(|name| programs.number(name).unwrap())
    };
    if asked == Compiler::InHype {
        assert_eq!(run("nothing", &["cache", "--limit", "0"]), printed(""));
    }
    let [packages, proven, alone] = checked("nothing", "fn main() { }");
    // With `core`, which is the compiler's own.
    assert_eq!((packages, proven), (3, 1));
    for (calls, count) in [
        ("", 0),
        ("let _ = same(1_u8)", 1),
        (
            "let _ = [same(1_u8), same(2_u8), u8.wrapping_from(same(3_u16))]",
            2,
        ),
    ] {
        let main = format!("fn same<T>(x: T) -> T {{ x }}\nfn main() {{ {calls} }}");
        let told = checked("nothing", &main);
        assert_eq!(told, [3, 1, alone + count], "{calls}");
    }

    // The one in Hype keeps what it found right.
    if asked == Compiler::InHype {
        assert_eq!(checked("kept", "fn main() { }")[..2], [3, 1]);
        let main = "use lib.lib.one\nfn main() { let _ = one() }";
        assert_eq!(checked("kept", main)[..2], [3, 2]);
    }
}

/// Where nothing can be written, a text that was asked for is not there, and an error is one all the same.
#[cfg(target_os = "linux")]
fn what_cannot_be_told_is_a_failure(asked: Compiler) {
    use std::fs::File;

    use crate::run::ended_into;

    let folder = SCRATCH.folder(
        &asked.place("full"),
        &[
            ("package.hon", b"Package(name: \"mona.game\")"),
            ("src/main.hype", RIGHT),
        ],
    );
    let full = || File::options().write(true).open("/dev/full").unwrap();
    for args in [&["--help"][..], &["--version"], &["check", "--dump", "mir"]] {
        assert_eq!(
            ended_into(asked.command().args(args), &folder, full().into()),
            gave(1, "", "<stdout>: error: no space left\n"),
            "{args:?}"
        );
    }
}

/// Has `link` lead to the folder `to`, both under `root`.
fn link_folder(root: &Path, to: &str, link: &str) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join(to), root.join(link)).unwrap();
    // A junction, as a link proper asks for a right that few accounts have.
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.args([
            "/c",
            "mklink",
            "/J",
            &link.replace('/', "\\"),
            &to.replace('/', "\\"),
        ]);
        assert_eq!(ended(&mut command, root).end, End::Status(0));
    }
}

/// `a/..` is not left out where `a` is a link, as what is above it lies elsewhere. Windows leaves it out of every path it
/// opens, so there what lies past one is shown by its whole path.
fn a_path_through_a_link_leads_past_what_it_leads_to(asked: Compiler) {
    let wrong: &[u8] = b"fn f() { a b }";
    let root = SCRATCH.folder(
        &asked.place("links"),
        &[
            (
                "workspace.hon",
                b"Workspace(members: (app: \"app\", link: \"link\"))",
            ),
            (
                "app/package.hon",
                b"Package(name: \"mona.app\", dependencies: (text: Path(\"../link/../text\")))",
            ),
            ("app/src/main.hype", b"fn main() { }"),
            ("text/package.hon", b"Package(name: \"mona.other\")"),
            ("text/src/words.hype", b""),
            (
                "far/workspace.hon",
                b"Workspace(members: (lib: \"lib\", 1))",
            ),
            ("far/lib/package.hon", b"Package(name: \"mona.lib\")"),
            ("far/text/package.hon", b"Package(name: \"mona.text\")"),
            ("far/text/src/words.hype", wrong),
        ],
    );
    link_folder(&root, "far/lib", "link");
    let run = asked.run(&root, &["check", "app"]);
    let stray = asked.run(&root, &["check"]);
    let far = if cfg!(windows) {
        let far = fs::canonicalize(root.join("far")).unwrap();
        far.to_str().unwrap().replace('\\', "/")
    } else {
        "app/../link/..".to_owned()
    };
    let far = far.trim_start_matches("//?/");
    let above = if cfg!(windows) { "" } else { "text/../" };
    let told = run.stderr.replace('\\', "/");
    assert!(
        told.starts_with(&format!("{far}/{above}workspace.hon:1:33: error: ")),
        "{run:?}"
    );
    assert!(
        told.contains(&format!("\n{far}/text/src/words.hype:1:12: error: ")),
        "{run:?}"
    );
    let error = "workspace.hon: error: the member `link` is behind a link, or in a workspace of \
                 its own\n";
    assert_eq!(stray, gave(1, "", error));
}

fn packages_that_depend_on_each_other_are_not_loaded(asked: Compiler) {
    let manifest = |name: &str, other: &str| {
        format!("Package(name: \"mona.{name}\", dependencies: ({other}: Path(\"../{other}\")))")
    };
    let (a, b) = (manifest("a", "b"), manifest("b", "a"));
    let packages = SCRATCH.folder(
        &asked.place("cycle"),
        &[
            ("a/package.hon", a.as_bytes()),
            ("a/src/main.hype", b"fn main() { }"),
            ("b/package.hon", b.as_bytes()),
            ("b/src/lib.hype", b""),
        ],
    );
    assert_eq!(
        asked.run(&packages.join("a"), &["check"]),
        gave(
            1,
            "",
            "package.hon: error: the package depends on itself: . -> ../b -> .\n"
        )
    );
}

/// A member is a program by its `src/main.hype`, and a package of the library has none.
fn a_library_among_the_members_is_no_program(asked: Compiler) {
    let root = std_and_a_program(&asked.place("std_and_a_program"));
    assert_eq!(asked.run(&root, &["build"]), gave(0, "", ""));
    let built = root.join("build").join(*HOST);
    fs::metadata(built.join(executable_name("game", *HOST))).unwrap();
    for entry in fs::read_dir(built).unwrap() {
        // The debug file that `hype` writes beside it has its name too.
        let name = entry.unwrap().file_name();
        assert!(name.to_str().unwrap().starts_with("game"), "{name:?}");
    }
}

fn a_command_in_a_workspace_takes_its_members(asked: Compiler) {
    let root = workspace(&asked.place("members"));
    let above = root.parent().unwrap();
    for (folder, args) in [
        (&*root, &["check"][..]),
        (&root, &["check", "."]),
        (above, &["check", "workspace"]),
        (&root, &["check", "app"]),
        (&root.join("app"), &["check"]),
        (&root.join("libs/lib/src"), &["check", "../../../app"]),
        (&root, &["check", "alone"]),
    ] {
        assert_eq!(asked.run(folder, args), gave(0, "", ""), "{args:?}");
    }

    // Each program is what it is where its package is built alone.
    let folder = root.join("build").join(*HOST);
    let program = |package: &str| {
        let program = folder.join(executable_name(package, *HOST));
        let bytes = fs::read(&program).unwrap();
        fs::remove_file(program).unwrap();
        bytes
    };
    assert_eq!(asked.run(&root, &["build"]), gave(0, "", ""));
    let together = ["app", "tool"].map(program);
    // They go to one folder, from wherever one is built.
    assert_eq!(asked.run(&root, &["build", "app"]), gave(0, "", ""));
    assert_eq!(asked.run(&root.join("tool"), &["build"]), gave(0, "", ""));
    assert_eq!(together, ["app", "tool"].map(program));
    assert!(!root.join("app/build").exists());
    // A package that is not listed keeps its own.
    assert_eq!(asked.run(&root, &["build", "alone"]), gave(0, "", ""));
    fs::metadata(root.join("alone/build").join(*HOST)).unwrap();

    // No two members write one file, whether one is built or all, unless a path is named.
    let manifest = fs::read_to_string(root.join("tool/package.hon")).unwrap();
    let executable = |name: &str| {
        let field = format!("executable: \"{name}\", name:");
        let text = manifest.replacen("name:", &field, 1);
        fs::write(root.join("tool/package.hon"), text).unwrap();
    };
    executable("app");
    let shared = |first: &str, second: &str, workspace: &str| {
        let text = format!(
            "{workspace}: error: the executables of `mona.{first}` and `mona.{second}` are both \
             `app`: an `executable` in the manifest of one names it another way\n"
        );
        gave(1, "", &text)
    };
    let file = "workspace.hon";
    assert_eq!(asked.run(&root, &["build"]), shared("app", "tool", file));
    assert_eq!(
        asked.run(&root, &["build", "tool"]),
        shared("tool", "app", file)
    );
    let above_file = "../workspace.hon";
    let from_tool = asked.run(&root.join("tool"), &["build"]);
    assert_eq!(from_tool, shared("tool", "app", above_file));
    let named = ["build", "tool", "--output", "tool.exe"];
    assert_eq!(asked.run(&root, &named), gave(0, "", ""));
    executable("lib");
    // `lib` has no program, so its name is free.
    assert_eq!(asked.run(&root, &["build"]), gave(0, "", ""));
    program("lib");
    program("app");
    fs::write(root.join("tool/package.hon"), manifest).unwrap();

    // Two programs: a command that takes one is told which.
    let several = "workspace.hon: error: several members have a program: `app`, `tool`: the \
                   command takes the folder of one\n";
    let error = gave(1, "", several);
    assert_eq!(asked.run_program(&root, &[]), error);
    assert_eq!(asked.run(&root, &["build", "--output", "program"]), error);
    assert_eq!(asked.run_program(&root, &["tool"]), gave(2, "", ""));
}

fn a_workspace_lists_what_may_have_unsafe_code_for_its_members(asked: Compiler) {
    let root = workspace(&asked.place("unsafe_packages"));
    let stated = "Workspace(members: (app: \"app\", lib: \"libs/lib\", tool: \"tool\"), \
                  dependencies: (alone: Path(\"alone\")))\n";
    fs::write(root.join("workspace.hon"), stated).unwrap();
    // A member has its own word alone.
    fs::write(
        root.join("libs/lib/package.hon"),
        "Package(name: \"mona.lib\", has_unsafe: true, dependencies: (alone: Workspace))\n",
    )
    .unwrap();
    fs::write(
        root.join("alone/package.hon"),
        "Package(name: \"mona.alone\", has_unsafe: true)\n",
    )
    .unwrap();
    for package in ["libs/lib", "alone"] {
        let code = "fn wild() { unsafe { } }\n";
        fs::write(root.join(package).join("src/wild.hype"), code).unwrap();
    }
    let refused = "workspace.hon: error: this file does not allow all that its build takes, and does \
                   with these lines, in the place of any it has of them:\n    \
                   allow_unsafe: [\"mona.alone\"],\n\
                   note: `mona.alone` may have `unsafe` code, and is taken at \
                   libs/lib/package.hon:1:60\n";
    for package in [".", "app"] {
        assert_eq!(
            asked.run(&root, &["check", package]),
            gave(1, "", refused),
            "{package}"
        );
    }
}

fn a_program_is_found_among_the_members(asked: Compiler) {
    let root = workspace(&asked.place("one_program"));
    let list = |members: &str| {
        let text = format!("Workspace(members: ({members}))\n");
        fs::write(root.join("workspace.hon"), text).unwrap();
    };
    list("lib: \"libs/lib\", tool: \"tool\"");
    assert_eq!(asked.run_program(&root, &[]), gave(2, "", ""));
    list("lib: \"libs/lib\"");
    for run in [asked.run_program(&root, &[]), asked.run(&root, &["build"])] {
        assert_eq!(
            run,
            gave(
                1,
                "",
                "workspace.hon: error: no member has a `src/main.hype`\n"
            )
        );
    }

    // A package in the workspace's own folder comes before the others.
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("package.hon"), "Package(name: \"mona.root\")\n").unwrap();
    fs::write(root.join("src/main.hype"), "fn main() -> u8 { 7 }\n").unwrap();
    list("tool: \"tool\", root: \".\", lib: \"libs/lib\"");
    assert_eq!(asked.run_program(&root, &[]), gave(7, "", ""));
    assert_eq!(asked.run_program(&root, &["tool"]), gave(2, "", ""));
    assert_eq!(asked.run(&root, &["check"]), gave(0, "", ""));
}

fn what_is_wrong_in_a_workspace_is_told_once_and_by_the_shortest_path(asked: Compiler) {
    let root = workspace(&asked.place("wrong_workspace"));
    let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    write(
        "libs/lib/src/number.hype",
        "export fn one() -> u8 { true }\n",
    );
    let wrong = |file: &str| {
        gave(
            1,
            "",
            &format!(
                "{file}:1:25: error: expected `u8`, found `bool`\n\
                 export fn one() -> u8 {{ true }}\n                        ^^^^\n"
            ),
        )
    };
    assert_eq!(
        asked.run(&root, &["check"]),
        wrong("libs/lib/src/number.hype")
    );
    assert_eq!(
        asked.run(&root, &["check", "app"]),
        wrong("libs/lib/src/number.hype")
    );
    assert_eq!(
        asked.run(&root.join("app"), &["check"]),
        wrong("../libs/lib/src/number.hype")
    );

    // A package that no workspace lists takes nothing from one, though it lies in its folder.
    write(
        "alone/package.hon",
        "Package(name: \"mona.alone\", dependencies: (lib: Workspace))\n",
    );
    assert_eq!(
        asked.run(&root, &["check", "alone"]),
        gave(
            1,
            "",
            "alone/package.hon:1:49: error: no workspace lists this package, so it has no \
             dependency to take from one\n\
             Package(name: \"mona.alone\", dependencies: (lib: Workspace))\n                                                ^^^^^^^^^\n"
        )
    );

    // The members of a workspace whose file is wrong are not known, so it alone is told of.
    write("workspace.hon", "Workspace(members: (app: 1), title: 1)\n");
    let of_the_workspace = |file: &str| {
        gave(
            1,
            "",
            &format!(
                "{file}:1:26: error: expected a string on one line, with no substitution\n\
                 Workspace(members: (app: 1), title: 1)\n                         ^\n\
                 {file}:1:30: error: there is no field of this name\n\
                 Workspace(members: (app: 1), title: 1)\n                             ^^^^^\n"
            ),
        )
    };
    for run in [
        asked.run(&root, &["check"]),
        asked.run(&root, &["build"]),
        asked.run_program(&root, &[]),
        asked.run(&root, &["check", "tool"]),
    ] {
        let Run { stderr, .. } = of_the_workspace("workspace.hon");
        assert!(run.stderr.starts_with(&stderr), "{}", run.stderr);
        assert_eq!(run.end, End::Status(1));
    }
}

/// The cases of `docs/HON.md` that are a package's: each valid one is taken, and of the others the first error is at the
/// line that its first comment names.
fn a_manifest_is_read_as_the_format_says(asked: Compiler) {
    let cases = |folder: &str| {
        let folder = repository().join("tests/hon").join(folder);
        let files = fs::read_dir(folder).unwrap().map(|it| it.unwrap().path());
        let files = files.filter(|path| path.extension().is_some_and(|it| it == "hon"));
        let files = files.map(|path| fs::read_to_string(path).unwrap());
        // The others are of a type that the package there has.
        let mut files: Vec<String> = files.filter(|text| !text.contains("Save(")).collect();
        files.sort_unstable();
        files
    };
    let place = asked.place("hon");
    let checked = |text: &String| {
        // It is an error to say that there is `unsafe` code where there is none.
        let code: &[u8] = if text.contains("has_unsafe: true") {
            b"fn a() { unsafe { } }"
        } else {
            b""
        };
        let files = [("package.hon", text.as_bytes()), ("src/a.hype", code)];
        let folder = SCRATCH.folder(&place, &files);
        asked.run(&folder, &["check"])
    };
    let [valid, invalid] = ["valid", "invalid"].map(cases);
    assert!(valid.len() > 5, "{}", valid.len());
    assert!(invalid.len() > 20, "{}", invalid.len());
    for text in &valid {
        let run = checked(text);
        assert_eq!(run.stderr, "", "{text}");
        assert_eq!(run.end, End::Status(0), "{text}");
    }
    for text in &invalid {
        let (_, line) = text.split_once("// wrong at ").unwrap();
        let (line, _) = line.split_once(':').unwrap();
        let run = checked(text);
        let expected = format!("package.hon:{line}:");
        assert!(run.stderr.starts_with(&expected), "{text}\n{}", run.stderr);
        assert_eq!(run.end, End::Status(1), "{text}");
    }
}

fn a_member_lies_in_its_workspace(asked: Compiler) {
    let root = SCRATCH.folder(
        &asked.place("stray"),
        &[
            ("workspace.hon", b"Workspace(members: (lib: \"inner/lib\"))"),
            ("inner/workspace.hon", b"Workspace(members: (lib: \"lib\"))"),
            ("inner/lib/package.hon", b"Package(name: \"mona.lib\")"),
            ("inner/lib/src/lib.hype", b""),
        ],
    );
    let stray = "workspace.hon: error: the member `inner/lib` is behind a link, or in a \
                 workspace of its own\n";
    assert_eq!(asked.run(&root, &["check"]), gave(1, "", stray));
    // The nearest workspace is the one that counts.
    assert_eq!(asked.run(&root, &["check", "inner"]), gave(0, "", ""));
    assert_eq!(asked.run(&root, &["check", "inner/lib"]), gave(0, "", ""));

    // By a link beside it a package would be two members.
    link_folder(&root, "inner/lib", "inner/again");
    fs::write(
        root.join("inner/workspace.hon"),
        "Workspace(members: (lib: \"lib\", again: \"again\"))",
    )
    .unwrap();
    let linked = "inner/workspace.hon: error: the member `again` is behind a link, or in a \
                  workspace of its own\n";
    for command in ["check", "build"] {
        assert_eq!(asked.run(&root, &[command, "inner"]), gave(1, "", linked));
    }

    fs::write(
        root.join("workspace.hon"),
        "Workspace(members: (gone: \"gone\"))",
    )
    .unwrap();
    assert_not_loaded(asked, &root, "gone: error: ");
}

const RIGHT: &[u8] = b"fn main() { }\n";

/// A program goes without what is wrong with a member that it does not take, and `check` takes them all.
fn what_no_program_needs_is_not_told_of(asked: Compiler) {
    // `core` is right alone, and takes what its workspace does not have.
    let root = SCRATCH.folder(
        &asked.place("not_needed"),
        &[
            (
                "workspace.hon",
                b"Workspace(members: (gone: \"gone\", a: \"a\", core: \"core\", b: \"b\"))",
            ),
            ("a/package.hon", b"Package(name: \"mona.a\")"),
            ("a/src/main.hype", RIGHT),
            ("b/package.hon", b"Package(name: \"mona.b\")"),
            ("b/src/main.hype", RIGHT),
            (
                "core/package.hon",
                b"Package(name: \"hype.core\", dependencies: (z: Workspace))",
            ),
            ("core/src/x.hype", b""),
        ],
    );
    let silent = gave(0, "", "");
    assert_eq!(asked.run(&root, &["build"]), silent);
    let built = root.join("build").join(*HOST);
    for package in ["a", "b"] {
        fs::remove_file(built.join(executable_name(package, *HOST))).unwrap();
    }
    assert_eq!(asked.run(&root, &["check", "a"]), silent);
    assert_not_loaded(asked, &root, "gone: error: ");

    fs::write(
        root.join("workspace.hon"),
        "Workspace(members: (a: \"a\", core: \"core\"))",
    )
    .unwrap();
    let wrong = "core/package.hon:1:43: error: ";
    let run = asked.run(&root, &["check"]);
    assert!(run.stderr.starts_with(wrong), "{run:?}");
    assert_eq!(run.end, End::Status(1));
}

/// Manifests are read along the dependencies, and the modules of a package once all of them are found.
fn what_cannot_be_read_is_told_in_one_order(asked: Compiler) {
    let package = |name: &str, rest: &str| format!("Package(name: \"mona.{name}\"{rest})");
    let root = SCRATCH.folder(
        &asked.place("unread"),
        &[
            (
                "a/package.hon",
                package(
                    "a",
                    ", dependencies: (c: Path(\"../c\"), b: Path(\"../b\"))",
                )
                .as_bytes(),
            ),
            ("a/src/a.hype", b"\xff"),
            ("a/src/in/b.hype", b"\xff"),
            ("a/src/z.hype", b"\xff"),
            ("c/package.hon", package("c", "").as_bytes()),
            ("c/src/c.hype", b"\xff"),
        ],
    );
    for (repaired, told) in [
        ("a/src/a.hype", "a/src/a.hype: error: not UTF-8\n"),
        ("a/src/z.hype", "a/src/z.hype: error: not UTF-8\n"),
        ("a/src/in/b.hype", "a/src/in/b.hype: error: not UTF-8\n"),
        ("c/src/c.hype", "c/src/c.hype: error: not UTF-8\n"),
    ] {
        assert_eq!(asked.run(&root, &["check", "a"]), gave(1, "", told));
        fs::write(root.join(repaired), "").unwrap();
    }
    assert_eq!(
        asked.run(&root, &["check", "a"]),
        gave(1, "", "a/../b: error: no such file or folder\n")
    );

    // The file of a workspace comes before the first package that it lists.
    let workspace =
        |field: &str| format!("Workspace(members: (one: \"one\"), {field}: 1)\n").into_bytes();
    let depends = package("one", ", dependencies: (two: Path(\"../../b/one\"))");
    let root = SCRATCH.folder(
        &asked.place("two_workspaces"),
        &[
            ("a/workspace.hon", &workspace("x")),
            ("a/one/package.hon", depends.as_bytes()),
            ("a/one/src/a.hype", b""),
            ("b/workspace.hon", &workspace("y")),
            ("b/one/package.hon", package("two", "").as_bytes()),
            ("b/one/src/b.hype", b""),
        ],
    );
    let field = |file: &str, name: &str| {
        format!(
            "{file}:1:34: error: there is no field of this name\n\
             Workspace(members: (one: \"one\"), {name}: 1)\n                                 ^\n"
        )
    };
    let run = asked.run(&root, &["check", "a/one"]);
    let told = field("a/workspace.hon", "x") + &field("b/workspace.hon", "y");
    assert_eq!(run, gave(1, "", &told));

    // What has no text of its own is told by the system's number.
    #[cfg(unix)]
    {
        let root = SCRATCH.folder(&asked.place("round"), &[]);
        let manifest = root.join("package.hon");
        std::os::unix::fs::symlink("package.hon", &manifest).unwrap();
        let number = fs::read(&manifest).unwrap_err().raw_os_error().unwrap();
        let told = format!("package.hon: error: system error {number}\n");
        assert_eq!(asked.run(&root, &["check", "."]), gave(1, "", &told));
    }
}

/// A program holds none of its package's tests.
fn a_program_is_the_same_with_a_test_and_without(asked: Compiler) {
    let len = |name: &str, tests: &str| {
        let main = "fn main() { assert(1_i32 == 1) }\n";
        let program = Program::new(
            &asked.place("tests-left-out"),
            name,
            &format!("{main}{tests}"),
        );
        program.build(asked);
        fs::metadata(program.executable(*HOST)).unwrap().len()
    };
    let test = "test \"a test\" fn() { assert(\"one\" == \"two\") }\n";
    assert_eq!(len("none", ""), len("some", test));
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_file_and_its_impl_for_f16_are_both_checked() {
    let root = SCRATCH.folder(
        "self/subset",
        &[
            ("package.hon", b"Package(name: \"test.subset\")\n"),
            (
                "src/main.hype",
                b"use mixed.value\nfn main() { let n = value() }\n",
            ),
            (
                "src/half.hype",
                b"fn half() {\n    let v = 1.0_f16// A half.\n}\n",
            ),
            (
                "src/mixed.hype",
                b"pub trait Run { fn fire() }\n\
                impl Run for f16 {\n    fn fire() { if true { 1.0_f16.drop() } }\n}\n\
                pub fn value() -> i64 { 0x5_f16 }\n",
            ),
        ],
    );
    for compiler in Compiler::BOTH {
        let run = ended(compiler.command().args(["check", "--dump", "mir"]), &root);
        assert_eq!(run.end, End::Status(0), "{}", run.stderr);
        let names: Vec<_> = run
            .stdout
            .lines()
            .filter(|line| !line.starts_with(' ') && !line.ends_with(':'))
            .collect();
        assert_eq!(
            names,
            [
                "half.half",
                "main.main",
                "mixed.<f16 as Run>.fire",
                "mixed.value"
            ]
        );
    }
}

/// Whoever starts a program finds a whole one, also while it is built again.
#[cfg(unix)]
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_there_while_it_is_built_again() {
    let folder = SCRATCH.folder(
        "self/built_again",
        &[
            ("package.hon", b"Package(name: \"mona.game\")\n"),
            ("src/main.hype", b"fn main() { }\n"),
        ],
    );
    let build = || {
        let mut command = Command::new(&*COMPILER);
        command.args(["build", "--output", "game", "--target", "x86_64-linux"]);
        command
    };
    assert_eq!(ended(&mut build(), &folder), printed(""));
    let whole = fs::read(folder.join("game")).unwrap();
    for _ in 0..5 {
        let again = thread::scope(|scope| {
            let again = scope.spawn(|| ended(&mut build(), &folder));
            while !again.is_finished() {
                assert_eq!(fs::read(folder.join("game")).unwrap(), whole);
            }
            again.join().unwrap()
        });
        assert_eq!(again, printed(""));
    }
    assert_eq!(scratch_left_in(&folder), [""; 0]);
}

fn a_command_line_that_runs_nothing_says_so(asked: Compiler) {
    let folder = SCRATCH.folder(&asked.place("usage"), &[]);
    let name = asked.name();
    let shared = [
        (&[][..], "no command", ""),
        (&["chek", "a"], "no command `chek`: `check` is one", ""),
        (
            &["check", "clean", "errors"],
            "one argument too many: `errors`",
            " check",
        ),
        (&["check", "--fast"], "no option `--fast`", " check"),
        // One that no help names is not offered for another.
        (&["check", "--stdim"], "no option `--stdim`", " check"),
        (
            &["check", "--stdin=a"],
            "`--stdin` takes no value",
            " check",
        ),
        (
            &["check", "--stdin", "--stdin"],
            "`--stdin` is given twice",
            " check",
        ),
        (
            &["build", "clean", "--target"],
            "`--target` takes a value, `--target <arch-os>`",
            " build",
        ),
        (
            &["build", "--target", "linux"],
            "`--target` takes a target, as `aarch64-linux`, not `linux`",
            " build",
        ),
        (
            &["build", "--output", "a", "--output", "b"],
            "`--output` is given twice",
            " build",
        ),
    ];
    let tools = match asked {
        Compiler::InC | Compiler::Peer => &[][..],
        Compiler::InHype => &[
            (
                &["run", "--output", "a"][..],
                "no option `--output`",
                " run",
            ),
            (
                &["test", "--jobs", "0"],
                "`--jobs` takes a number from 1 on, not `0`",
                " test",
            ),
            (
                &["test", "--times", "4294967296"],
                "`--times` takes a number from 1 on, not `4294967296`",
                " test",
            ),
            (
                &["test", "--seed", "18446744073709551616"],
                "`--seed` takes a whole number from 0 to 18446744073709551615, not `18446744073709551616`",
                " test",
            ),
            (
                &["fmt", "--stdin", "--check"],
                "`--stdin` goes without `--check`",
                " fmt",
            ),
            (&["add"], "`<address>` is missing", " add"),
            (
                &["add", "local"],
                "`<address>` takes the address of a repository, as `https://example.org/mona/json`, not `local`",
                " add",
            ),
            (
                &["add", "https://example.org/a", ".."],
                "`<folder>` takes a folder inside the repository, not `..`",
                " add",
            ),
            (
                &["add", "https://example.org/a", "--at", "1.2.3"],
                "`--at` takes a tag, as `v1.4.0`, or the 40 digits of a commit, not `1.2.3`",
                " add",
            ),
            (&["update", "--as", "a"], "no option `--as`", " update"),
        ][..],
    };
    for (args, error, command) in shared.into_iter().chain(tools.iter().copied()) {
        let expected = format!("error: {error}\nfor more: {name}{command} --help\n");
        assert_eq!(asked.run(&folder, args), gave(2, "", &expected), "{args:?}");
    }
    let commands: &[&str] = match asked {
        Compiler::InC | Compiler::Peer => &["check", "build"],
        Compiler::InHype => &["check", "build", "run", "test", "bench"],
    };
    for &command in commands {
        assert_eq!(
            asked.run(&folder, &[command, ""]),
            gave(1, "", ": error: no such file or folder\n")
        );
    }
    let help = asked.run(&folder, &["--help"]);
    assert_eq!(help.end, End::Status(0));
    assert_eq!(help.stderr, "");
    assert!(
        help.stdout.lines().any(
            |line| line
                .strip_prefix("  check  ")
                .is_some_and(
                    |description| description.trim_start() == "Report every error in a package"
                )
        ),
        "{}",
        help.stdout
    );
    assert_eq!(asked.run(&folder, &["-h"]), help);
    // It is what was asked for, whatever else the line has.
    assert_eq!(asked.run(&folder, &["chek", "--help"]), help);
    let of_check = asked.run(&folder, &["check", "--help"]);
    assert_eq!(asked.run(&folder, &["chek", "check", "--help"]), of_check);
    assert_ne!(of_check, help);
    if asked == Compiler::InHype {
        assert_eq!(asked.run(&folder, &["help"]), help);
    } else {
        let commands = help.stdout.split_once("Commands:\n").unwrap().1;
        let names: Vec<_> = commands
            .lines()
            .take_while(|line| !line.is_empty())
            .map(|line| line.split_whitespace().next().unwrap())
            .collect();
        assert_eq!(names, ["check", "build"]);
    }
    assert!(!help.stdout.contains("syntax"), "{}", help.stdout);
    assert!(!help.stdout.contains("interpret"), "{}", help.stdout);
    let version = asked.run(&folder, &["--version"]);
    if asked == Compiler::InHype {
        assert_eq!(
            asked.run(&folder, &["bench", "--", "one", "two", "--version"]),
            version
        );
    }
    assert_eq!(asked.run(&folder, &["build", "--version"]), version);
    let library = fs::read_to_string(repository().join("library/core/package.hon")).unwrap();
    let (_, stated) = library.split_once("\n    version: \"").unwrap();
    let (stated, _) = stated.split_once('"').unwrap();
    assert_eq!(version, gave(0, &format!("{name} {stated}\n"), ""));
}

/// What a manifest gets wrong, which no case of a suite holds.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_manifest_is_read_as_the_bootstrap_reads_it() {
    let Some(sweep) = Sweep::of(&Compiler::BOTH) else {
        return;
    };
    let manifests = [
        "",
        "// Nothing set.\n",
        "Package(has_unsafe: true, version: \"1.0.0\")\n",
        "Package(name: \"\")",
        "Package(name: \"game\")",
        "Package(name: \"mona.game\")",
        "Package(name: \"mona.game.extra\")",
        "Package(name: \"Mona.game\")",
        "Package(name: \"mona.g\\x61me\")",
        "Package(name: 1)",
        "Package(name: mona.game)",
        "Package(name: \"${a}.b\")",
        "Package(name: \"game\", name: \"mona.game\")",
        "Package(name: \"a.b\", name: \"a.b\")",
        "Package(name \"a.b\")",
        "Package(name: \"a.b\") Package",
        "Package(name: \"a.b\")\n// More.\n\n1",
        "Package(name: \"a.b\", name)",
        "Package(name: \"a.b\", \"c.d\")",
        "Package(name: \"a.b\", ..)",
        "Package(name:)",
        "Package(name: \"a.b\",)",
        "Package(name: \"\n    a.b\n\")",
        "Package{A}(name: \"a.b\")",
        "Package.New(name: \"a.b\")",
        "Package",
        "Package()",
        "Package (name: \"a.b\")",
        "package(name: \"a.b\")",
        "Workspace(members: ())",
        "(name: \"a.b\")",
        "(Package(name: \"a.b\"))",
        "[Package(name: \"a.b\")]",
        "\"a.b\"",
        "None",
        "name: \"a.b\"",
        "/// Of the package.\nPackage(name: \"a.b\")",
        "//! Of the file.\nPackage(name: \"a.b\")",
        "\u{feff}Package(name: \"a.b\")",
        "Package(name: \"a.b\u{202e}\")",
        "Package(name: \"a.b\"",
        "Package(name: \"a.b\"))",
        "Package(name: \"a.b\", has_unsafe: true, title: 1)\n",
    ];
    // Each of these is of a manifest that names its package, after them.
    let lines = [
        "title: \"game\"",
        "has_unsafe true",
        "has_unsafe: ",
        ": true",
        "has_unsafe: true false",
        "has_unsafe: None",
        "has_unsafe: false",
        "has_unsafe: true, has_unsafe: true",
        "has_unsafe: 1",
        "has_unsafe: (a: true)",
        "a: 1, has_unsafe: true, has_unsafe: false, b: 2",
        "has_unsafe: 1, has_unsafe: true",
        "windowed: false",
        "windowed: true",
        "windowed: 1",
        "macos: 12",
        "macos: 13",
        "macos: 65535",
        "macos: 65536",
        "macos: \"26\"",
        "macos: 26.1",
        "macos: 2_6",
        "macos: 0x1a",
        "macos: 0b11010",
        "macos: 26_u16",
        "macos: 26_",
        "macos: -26",
        "macos: None",
        "macos: 99999999999999999999",
        "version: 1",
        "version: None",
        "version: Some(\"1.0.0\")",
        "version: \"${a}\"",
        "version: \"1.0.0\", version: \"1.0.0\"",
        "version: \"\"",
        "version: \"1.2\"",
        "version: \"1.2.3\"",
        "version: \"1.2.3.4\"",
        "version: \"01.2.3\"",
        "version: \"0.10.0\"",
        "version: \"1.2.3-a\"",
        "version: \"1.2.3+b\"",
        "version: \"1.2.4294967295\"",
        "version: \"1.2.4294967296\"",
        "version: \"1.2.18446744073709551616\"",
        "executable: \"game\"",
        "executable: \"my-game\"",
        "executable: 1",
        "executable: \"a\", executable: \"b\"",
        "dependencies: ()",
        "dependencies: \"std\"",
        "dependencies: (1, 2)",
        "dependencies: (a: 1)",
        "dependencies: (a: (b: \"x\"))",
        "dependencies: (a: Path(\"\n    x\n\"))",
        "dependencies: (a: Path(\"x\", \"y\"))",
        "dependencies: (a: Path(path: \"x\"))",
        "dependencies: (a: Path)",
        "dependencies: (a: Path())",
        "dependencies: (a: Other(\"x\"))",
        "dependencies: (a: Workspace)",
        "dependencies: (a: Workspace())",
        "dependencies: (core: Path(\"x\"))",
        "dependencies: (Path(\"x\"), Path(\"y\"))",
        "dependencies: [Path(\"x\")]",
        "dependencies: None",
        "dependencies: (a: Path(1))",
        "dependencies: (a: Path(\"x\"), a: Path(\"y\"))",
        "dependencies: (b: Path(\"../b\"), json: Path(\"\"))",
        "allow_unsafe: true",
        "allow_unsafe: [1, \"std\", \"a.b\", \"a.b\"]",
        "allow_unsafe: [\"a.b\"]",
        "allow_effects: ()",
        "allow_effects: (Fs: [\"a.b\"], Fs: [])",
        "allow_effects: (Fs: \"a.b\", Net: [\"a.b\", \"a.b\"])",
        "allow_effects: (1, 2)",
        "allow_effects: None, allow_unsafe: None",
        "options: (a: true, b: 1, c: -1, d: 1.5, e: -0.5_f32, f: 0x1f_u8)",
        "options: (a: - 1, b: +1, c: \"x\", d: (1), e: true_, f: --1, g: None)",
        "options: (a: true, a: false, true)",
        "options: [a]",
        "options: ()",
        "options: None",
        "set_options: (a: (b: 1))",
        "set_options: (a: 1), dependencies: (a: Path(\"x\"))",
        "set_options: (a: (b: 1), a: (c: 1)), dependencies: (a: 1)",
        "set_options: (a: (b: 1)), allow_unsafe: 1",
        "set_options: 1",
        "members: ()",
    ];
    let named = lines.map(|lines| format!("Package({lines}, name: \"mona.game\")\n"));
    let manifests: Vec<&str> = manifests
        .into_iter()
        .chain(named.iter().map(String::as_str))
        .collect();
    let paths: Vec<[String; 2]> = (0..manifests.len())
        .map(|nth| ["package.hon", "src/main.hype"].map(|file| format!("{nth}/{file}")))
        .collect();
    let files: Vec<(&str, &[u8])> = paths
        .iter()
        .zip(&manifests)
        .flat_map(|([manifest, main], text)| {
            [
                (manifest.as_str(), text.as_bytes()),
                (
                    main.as_str(),
                    &b"unsafe fn risky() { }\nfn main() { }\n"[..],
                ),
            ]
        })
        .collect();
    let folder = SCRATCH.folder("self/manifests", &files);
    let checks: Vec<Check> = (0..manifests.len())
        .map(|nth| Check {
            files: Files::On(folder.clone()),
            package: nth.to_string(),
            dump: "hir",
            target: TARGETS[0].0,
            expects: Expects::Anything,
        })
        .collect();
    hold(&checks);
    sweep.keep();
}

fn a_package_or_workspace_can_list_effects(asked: Compiler) {
    let entry = "allow_effects: (Net: [\"mona.client\"])";
    let manifest = "Package(name: \"mona.app\")\n";
    let package = format!("Package(name: \"mona.app\", {entry})\n");
    let group = format!("Workspace(members: (app: \"app\"), {entry})\n");
    let main = b"fn main() { let allow_effects = 1_u8 }\n";
    let root = SCRATCH.folder(
        &asked.place("effect_lists"),
        &[
            ("alone/package.hon", package.as_bytes()),
            ("alone/src/main.hype", main),
            ("group/workspace.hon", group.as_bytes()),
            ("group/app/package.hon", manifest.as_bytes()),
            ("group/app/src/main.hype", main),
        ],
    );
    for folder in ["alone", "group"] {
        assert_eq!(
            asked.run(&root.join(folder), &["check"]),
            printed(""),
            "{folder}"
        );
    }
}

/// What a workspace's file gets wrong, and what a member of it does.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_workspace_is_read_as_the_bootstrap_reads_it() {
    const SHARED: &str = "Workspace(members: (a: \"a\"), dependencies: (b: Path(\"b\")))\n";
    let files = [
        "",
        "Workspace(members: ())",
        "Workspace(members: (a: \"a\"))",
        "Workspace(members: (a: \"a\", b: \"b\"))",
        "Workspace(members: \"a\")",
        "Workspace(members: (a: \"a\", a: \"a\"))",
        "Workspace(members: (here: \"\", _a: \"/a\", a_: \"a/\", __a: \"./a\", ___a: \"../a\", \
         ___b: \"a/../b\", _b: \"a//b\", C__a: \"C:/a\", a__b: \"a\\\\b\"))",
        "Workspace(members: (__a_: \"${a}\"))",
        "Workspace(members (a: \"a\"))",
        "Workspace(members: [\"a\"])",
        "Workspace(members: (\"a\"))",
        "Workspace(members: (a: 1, a: \"a\", b: \"a\"))",
        "Workspace(members: (a: \"a\", b: \"A\"))",
        "Workspace(members: (a: \"a\"), dependencies: (a: Path(\"b\")))",
        "Workspace(members: (a: \"a\"), dependencies: (c: Path(\"b/../a\")))",
        "Workspace(members: (a: \"a\"), dependencies: (c: Path(\"A\")))",
        "Workspace(members: (a: \"a\"), dependencies: (c: Path(\"../x\"), d: Path(\"../x\")))",
        "Workspace(members: (a: \"a\"), dependencies: (c: Path(\"\"), d: Path(\".\")))",
        "Workspace(members: (a: \"a\"), dependencies: (c: Path(\"aux\"), d: Path(\"./aux\")))",
        "Workspace(members: (a: \"a\"), dependencies: (core: Path(\"b\")))",
        "Workspace(members: (core: \"a\"))",
        "Package(name: \"a.b\")",
        "Workspace(members: (a: \"a\"), members: (a: \"a\"))",
        "Workspace(members: (a: \"a\"), name: \"mona.a\")",
        "Workspace(members: (a: \"a\"), allow_unsafe: [1, \"a\", \"a.b\", \"a.b\"])",
        "Workspace(members: (a: \"a\"), allow_effects: [\"a.b\"])",
        "Workspace(members: (a: \"a\"), dependencies: (b: Workspace))",
        "Workspace(members: (a: \"a\"), dependencies: 1)",
        "Workspace(title: 1, dependencies: (fn: Path(\"b\"), b: 1))",
        "Workspace(members: (gone: \"gone\"))",
        "Workspace(members: (file: \"file\"))",
        "Workspace(members: (a: \"file/a\"))",
        // The options of `b` are set for every member, whether or not it takes the entry.
        "Workspace(members: (a: \"a\"), dependencies: (b: Path(\"b\")), \
         set_options: (b: (loud: true, size: 9)))",
        "Workspace(members: (a: \"a\", b: \"b\"), set_options: (b: (size: 300, other: 1)))",
        "Workspace(members: (c: \"b\"), set_options: (b: (loud: true), c: (loud: false)))",
    ]
    .map(|file| (file, "Package(dependencies: ())"));
    let members = [
        "Package(dependencies: (b: Workspace))",
        "Package(dependencies: (b: Path(\"../b\")))",
        "Package(dependencies: (b: elsewhere))",
        "Package(dependencies: (c: Workspace))",
        "Package(dependencies: (c: Path(\"../b\"), b: Workspace))",
        "Package(dependencies: (c: Path(\"../b\")), set_options: (c: (loud: true)))",
        "Package(pins: (), allow_unsafe: [])",
        "Package(allow_effects: ())",
    ]
    .map(|member| (SHARED, member));
    let alone = [(
        "Workspace(members: ())",
        "Package(dependencies: (b: Workspace))",
    )];
    let wrong = [(
        "Workspace(title: 1)",
        "Package(dependencies: (b: Workspace))",
    )];
    let cases: Vec<(&str, &str)> = [&files[..], &members, &alone, &wrong].concat();
    let mut checks = Vec::new();
    for (nth, (workspace, member)) in cases.iter().enumerate() {
        let member = member.replacen("Package(", "Package(name: \"mona.a\", ", 1);
        let folder = SCRATCH.folder(
            &format!("self/workspaces/{nth}"),
            &[
                ("workspace.hon", workspace.as_bytes()),
                ("file", b""),
                ("a/package.hon", member.as_bytes()),
                ("a/src/main.hype", b"fn main() { 1 }\n"),
                (
                    "b/package.hon",
                    b"Package(name: \"mona.b\", has_unsafe: true, options: (loud: false, \
                      size: 8_u8))\n",
                ),
                (
                    "b/src/lib.hype",
                    b"use options\n\nexport fn f() { 2 }\n\
                      fn g() -> u8 { unsafe { options.size } }\n",
                ),
            ],
        );
        for package in [".", "a", "b"] {
            checks.push(Check {
                files: Files::On(folder.clone()),
                package: String::from(package),
                dump: "hir",
                target: TARGETS[0].0,
                expects: Expects::Anything,
            });
        }
    }
    hold(&checks);

    // Set though no member takes the entry, and the same of one alone as among all.
    let root = SCRATCH.folder(
        "self/workspace_options",
        &[
            (
                "workspace.hon",
                b"Workspace(members: (b: \"b\"), set_options: (b: (size: 9)))\n",
            ),
            (
                "b/package.hon",
                b"Package(name: \"mona.b\", options: (size: 8_u8))\n",
            ),
            (
                "b/src/lib.hype",
                b"use options\n\nfn g() -> u8 { options.size }\n",
            ),
        ],
    );
    for package in [".", "b"] {
        for compiler in Compiler::BOTH {
            let mut check = compiler.command();
            let dump = ended(check.args(["check", "--dump", "hir", package]), &root).stdout;
            assert!(
                dump.contains("options.size() -> u8\n  Literal 9: u8\n"),
                "{compiler:?} {dump}"
            );
        }
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_command_in_a_workspace_does_what_the_bootstrap_does() {
    let root = workspace("self/commands");
    let programs = || {
        ["app", "tool"].map(|name| {
            let folder = root.join("build").join(*HOST);
            let program = folder.join(executable_name(name, *HOST));
            fs::remove_file(program).is_ok()
        })
    };
    let same = |folder: &Path, args: &[&str]| {
        let expected = (Compiler::Peer.run(folder, args), programs());
        let given = (hype(folder, args), programs());
        assert_eq!(given, expected, "{args:?}");
        expected
            .1
            .into_iter()
            .filter(|&is_written| is_written)
            .count()
    };
    let above = root.parent().unwrap();
    assert_eq!(same(above, &["build", "./workspace"]), 2);
    // Every `/` after the dot is one with it: none leads to the root.
    assert_eq!(same(above, &["build", ".//workspace"]), 2);
    assert_eq!(same(&root, &["build", ".///.//app"]), 1);
    for args in [
        &["build", "libs/lib"][..],
        &["build", "workspace.hon"],
        &["check", "--dump", "mir", "app"],
    ] {
        assert_eq!(same(&root, args), 0, "{args:?}");
    }

    let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    // Two packages of one name are no program, in which each function has a name of its own.
    let manifest = fs::read_to_string(root.join("libs/lib/package.hon")).unwrap();
    write(
        "libs/lib/package.hon",
        &manifest.replace("mona.lib", "mona.app"),
    );
    for args in [&["check"][..], &["build", "app"]] {
        assert_eq!(same(&root, args), 0, "{args:?}");
    }
    assert_eq!(hype(&root, &["build", "app"]).end, End::Status(1));
    write("libs/lib/package.hon", &manifest);
    write("app/src/main.hype", "fn main() { 1 }\n");
    write(
        "libs/lib/src/number.hype",
        "export fn one() -> u8 { true }\n",
    );
    for args in [&["check"][..], &["build"], &["check", "app"]] {
        same(&root, args);
    }
    same(&root, &["check", ".//app"]);
    let error = hype(&root, &["check", ".//app"]).stderr;
    assert!(error.starts_with("app/src/main.hype:1:"), "{error}");
    write("app/src/main.hype", "fn main() { }\n");
    write("libs/lib/src/number.hype", "export fn one() -> u8 { 1 }\n");
    // A member with a workspace of its own: whoever takes the members is told, and who builds another is not.
    write("tool/workspace.hon", "Workspace(members: (here: \".\"))\n");
    for args in [&["check"][..], &["build"]] {
        assert_eq!(same(&root, args), 0, "{args:?}");
        let stray = "workspace.hon: error: the member `tool` is behind a link, or in a workspace of its own\n";
        assert_eq!(hype(&root, args), gave(1, "", stray), "{args:?}");
    }
    assert_eq!(same(&root, &["build", "app"]), 1);
    fs::remove_file(root.join("tool/workspace.hon")).unwrap();
    write("workspace.hon", "Workspace(members: (lib: \"libs/lib\"))\n");
    same(&root, &["build"]);
    write(
        "workspace.hon",
        "Workspace(members: (a: 1, b: 2), title: 1)\n",
    );
    for args in [&["check"][..], &["build"], &["check", "app"]] {
        same(&root, args);
    }
    write("workspace.hon", "Workspace(members: (lib: \"libs/lib\"))\n");
    write("libs/workspace.hon", "Workspace(members: (lib: \"lib\"))\n");
    same(&root, &["check"]);
    same(&root.join("libs"), &["check"]);
}

/// A name that every system holds, and no terminal shows as it is: U+202E turns the text after it around.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_name_of_a_file_is_told_by_what_it_holds() {
    let folder = SCRATCH.folder(
        "hidden_names",
        &[
            (
                "a\u{202e}b/package.hon",
                b"Package(\n    name: \"a.b\",\n)\n",
            ),
            ("a\u{202e}b/src/main.hype", b"fn main() { x }"),
        ],
    );
    let undeclared = "a\\u{202E}b/src/main.hype:1:13: error: `x` is not declared\n\
                      fn main() { x }\n            ^\n";
    let missing = "a\\u{202E}c: error: no such file or folder\n";
    for asked in Compiler::BOTH {
        assert_eq!(
            asked.run(&folder, &["check", "a\u{202e}b"]),
            gave(1, "", undeclared)
        );
        assert_eq!(
            asked.run(&folder, &["check", "a\u{202e}c"]),
            gave(1, "", missing)
        );
    }
    fs::write(folder.join("a\u{202e}b/src/main.hype"), "fn  mai() { }\n").unwrap();
    let name = "a\\u{202E}b/src/main.hype";
    assert_eq!(
        hype(&folder, &["fmt", "a\u{202e}b"]),
        gave(0, &format!("{name}\n"), "")
    );
    for asked in Compiler::BOTH {
        assert_eq!(
            asked.run(&folder, &["build", "a\u{202e}b"]),
            gave(1, "", &format!("{name}: error: no `fn main`\n"))
        );
    }
}

#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_cache_tells_what_it_holds() {
    let root = SCRATCH.folder(
        "self/cache",
        &[
            // A block of 4096 bytes each, and two for the last.
            ("cache/commits/a", b"0"),
            ("cache/repositories/b/src/c.hype", b"fn c() { }\n"),
            ("cache/repositories/b/.list", &[0; 4097]),
            ("cache/made/packages/d", b"5"),
            ("cache/made/written", b"4096\n"),
            // What a fetch that was killed left.
            ("cache/scratch/.hype-1/git/x", b"x"),
        ],
    );
    let cache = root.join("cache").canonicalize().unwrap();
    let run = |args: &[&str]| {
        let mut command = Command::new(&*COMPILER);
        ended(
            command
                .arg("cache")
                .args(args)
                .env("HYPE_CACHE", root.join("cache")),
            &root,
        )
    };
    let told = |made: &str| {
        let name = cache.to_str().unwrap();
        let name = name.strip_prefix(r"\\?\").unwrap_or(name);
        printed(&format!(
            "{name}\nmade by the compiler    {made}\nfetched                 16.4 KB, outside the limit\n"
        ))
    };
    assert_eq!(run(&[]), told("4.1 KB of 5 GB"));
    assert_eq!(run(&["--limit", "10GB"]), printed(""));
    assert_eq!(run(&[]), told("4.1 KB of 10 GB"));
    assert_eq!(run(&["--clear"]), printed(""));
    assert!(!cache.join("made").exists());
    assert_eq!(run(&[]), told("0 bytes of 10 GB"));

    // What is there leaves with a limit that it is past.
    fs::create_dir_all(cache.join("made/packages")).unwrap();
    fs::write(cache.join("made/packages/d"), "5").unwrap();
    assert_eq!(run(&["--limit=0"]), printed(""));
    assert!(!cache.join("made/packages/d").exists());
    assert_eq!(run(&[]), told("nothing, as its limit is 0"));

    let limit = cache.join("limit");
    fs::write(&limit, "5 GB\n").unwrap();
    let limit = limit.to_str().unwrap();
    let limit = limit
        .strip_prefix(r"\\?\")
        .unwrap_or(limit)
        .replace('\\', "/");
    let error = "this holds no limit: `hype cache --limit 5GB` writes it anew";
    assert_eq!(run(&[]), gave(1, "", &format!("{limit}: error: {error}\n")));
    assert_eq!(run(&["--limit", "5GB"]), printed(""));
    assert_eq!(run(&[]), told("0 bytes of 5 GB"));
}
