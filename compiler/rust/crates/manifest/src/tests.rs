use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use collections::StrInterner;
use source::Span;
use syntax::Ast;

use super::*;

/// What a manifest states, and what is wrong with it.
#[derive(Debug)]
struct Read<T> {
    value: Option<T>,
    errors: Vec<ManifestError>,
    symbols: StrInterner,
}

fn read_workspace(text: &str) -> Read<Workspace> {
    let mut symbols = StrInterner::default();
    let mut errors = Vec::new();
    let ast = Ast::parse_manifest(text);
    let value = Workspace::read(&ast, text, &mut symbols, &mut errors);
    Read {
        value,
        errors,
        symbols,
    }
}

fn read(text: &str) -> Read<Manifest> {
    let mut symbols = StrInterner::default();
    let mut errors = Vec::new();
    let ast = Ast::parse_manifest(text);
    let value = Manifest::read(&ast, text, Standing::Alone, &mut symbols, &mut errors);
    Read {
        value,
        errors,
        symbols,
    }
}

/// Reads the manifest of a member of a workspace whose file is `workspace`.
fn read_member(workspace: &str, text: &str) -> Read<Manifest> {
    let Read {
        value: workspace,
        mut symbols,
        ..
    } = read_workspace(workspace);
    let mut errors = Vec::new();
    let ast = Ast::parse_manifest(text);
    let standing = Standing::Member(workspace.as_ref());
    let value = Manifest::read(&ast, text, standing, &mut symbols, &mut errors);
    Read {
        value,
        errors,
        symbols,
    }
}

/// `manifest` and a line that names its package, after it: what the manifest holds stands where
/// it is written.
fn named(manifest: &str) -> String {
    format!("{manifest}\nname = \"mona.game\"\n")
}

fn unsafe_code(manifest: &str) -> UnsafeCode {
    let Read { value, errors, .. } = read(&named(manifest));
    assert_eq!(errors, []);
    value.unwrap().unsafe_code()
}

/// The errors of a manifest that is wrong.
fn manifest_errors(manifest: &str) -> Vec<ManifestError> {
    let Read { value, errors, .. } = read(manifest);
    assert_eq!(value, None);
    errors
}

/// Dependencies, each as its name, its path and the span of its name.
fn listed(dependencies: &[Dependency], symbols: &StrInterner) -> Vec<(String, String, Span)> {
    let each = |dependency: &Dependency| {
        let name = String::from(&symbols[dependency.name]);
        (name, dependency.path.clone(), dependency.at)
    };
    dependencies.iter().map(each).collect()
}

fn dependencies(manifest: &str) -> Vec<(String, String, Span)> {
    let Read {
        value,
        errors,
        symbols,
    } = read(&named(manifest));
    assert_eq!(errors, [], "{manifest}");
    listed(value.unwrap().dependencies(), &symbols)
}

#[test]
fn a_manifest_names_its_package() {
    for (manifest, expected) in [
        ("name = \"mona.game\"", "game"),
        (
            "version = \"0.3.0\"\nname = \"hype.std\"\nunsafe = true\n",
            "std",
        ),
        // A version is a string, whatever it holds.
        ("name = \"a.b\"\nversion = \"\"", "b"),
        ("name = \"a.b\"\nversion = \"one\\n\"", "b"),
    ] {
        let Read { value, errors, .. } = read(manifest);
        assert_eq!(errors, [], "{manifest}");
        assert_eq!(value.unwrap().name().package(), expected);
    }
}

#[test]
fn a_manifest_names_its_executable_or_its_package_does() {
    let longest = "a".repeat(32);
    let of = |manifest: &str| {
        let Read { value, errors, .. } = read(&named(manifest));
        assert_eq!(errors, [], "{manifest}");
        let manifest = value.unwrap();
        (
            String::from(manifest.executable_name()),
            manifest.executable_at(),
        )
    };
    assert_eq!(of(""), (String::from("game"), None));
    // The value is bytes 13..: `"pong"` 6 of them, the longest 34.
    for (name, end) in [("pong", 19), (&*longest, 47)] {
        assert_eq!(
            of(&format!("executable = \"{name}\"")),
            (String::from(name), Some(Span::new(13, end)))
        );
    }
    let at = |end| Span::new(13, end);
    for (value, end) in [
        ("\"\"", 15),
        ("\"mona.game\"", 24),
        ("\"Game\"", 19),
        ("\"bin/game\"", 23),
        (&*format!("\"{longest}a\""), 48),
    ] {
        assert_eq!(
            manifest_errors(&named(&format!("executable = {value}"))),
            [ManifestError::ExecutableForm { at: at(end) }],
            "{value}"
        );
    }
    assert_eq!(
        manifest_errors(&named("executable = true")),
        [ManifestError::Expected {
            form: Form::Str,
            at: at(17)
        }]
    );
}

#[test]
fn a_manifest_states_whether_unsafe_code_is_allowed() {
    assert_eq!(unsafe_code(""), UnsafeCode::Refused);
    assert_eq!(unsafe_code("// Nothing set.\n\n"), UnsafeCode::Refused);
    assert_eq!(unsafe_code("unsafe = true"), UnsafeCode::Allowed);
    assert_eq!(unsafe_code("unsafe = false\n"), UnsafeCode::Refused);
}

#[test]
fn each_wrong_line_of_a_manifest_is_an_error() {
    // `title` is bytes 0..5.
    assert_eq!(
        manifest_errors(&named("title = \"game\"")),
        [ManifestError::UnknownKey {
            of: ManifestFile::Package,
            at: Span::new(0, 5)
        }]
    );
    // The second `unsafe` is bytes 14..20; which value it has does not matter.
    assert_eq!(
        manifest_errors(&named("unsafe = true\nunsafe = true\n")),
        [ManifestError::DuplicateKey {
            at: Span::new(14, 20)
        }]
    );
    // `1` is byte 9, `(a: true)` bytes 9..18.
    assert_eq!(
        manifest_errors(&named("unsafe = 1")),
        [ManifestError::Expected {
            form: Form::Bool,
            at: Span::new(9, 10)
        }]
    );
    assert_eq!(
        manifest_errors(&named("unsafe = (a: true)")),
        [ManifestError::Expected {
            form: Form::Bool,
            at: Span::new(9, 18)
        }]
    );
    // Every line is read: `a` at 0..1, the second `unsafe` at 20..26, `b` at 35..36.
    assert_eq!(
        manifest_errors(&named("a = 1\nunsafe = true\nunsafe = false\nb = 2\n")),
        [
            ManifestError::UnknownKey {
                of: ManifestFile::Package,
                at: Span::new(0, 1)
            },
            ManifestError::DuplicateKey {
                at: Span::new(20, 26)
            },
            ManifestError::UnknownKey {
                of: ManifestFile::Package,
                at: Span::new(35, 36)
            },
        ]
    );
    // A key is written once, whether its first value is right or not: the second is 11..17.
    assert_eq!(
        manifest_errors(&named("unsafe = 1\nunsafe = true")),
        [
            ManifestError::DuplicateKey {
                at: Span::new(11, 17)
            },
            ManifestError::Expected {
                form: Form::Bool,
                at: Span::new(9, 10)
            },
        ]
    );
    // A version is a string of text alone: `1` is byte 10, `true` bytes 10..14, the
    // string with a substitution bytes 10..16. The second `version` is bytes 16..23.
    for (manifest, end) in [
        ("version = 1", 11),
        ("version = true", 14),
        ("version = \"${a}\"", 16),
    ] {
        assert_eq!(
            manifest_errors(&named(manifest)),
            [ManifestError::Expected {
                form: Form::Str,
                at: Span::new(10, end)
            }],
            "{manifest}"
        );
    }
    assert_eq!(
        manifest_errors(&named("version = \"1\"\nversion = \"1\"")),
        [ManifestError::DuplicateKey {
            at: Span::new(14, 21)
        }]
    );
}

#[test]
fn a_manifest_is_held_to_its_packages_name() {
    // With none, the error is about the file.
    for manifest in [
        "",
        "// Nothing set.\n",
        "unsafe = true\nversion = \"1.0.0\"\n",
    ] {
        assert_eq!(
            manifest_errors(manifest),
            [ManifestError::NoName],
            "{manifest}"
        );
    }
    // No owner and package: the value is bytes 7..end. Nothing, one part, three, a
    // capital, and an escape, which is no letter of a name.
    for (manifest, end) in [
        ("name = \"\"", 9),
        ("name = \"game\"", 13),
        ("name = \"mona.game.extra\"", 24),
        ("name = \"Mona.game\"", 18),
        ("name = \"mona.g\\x61me\"", 21),
    ] {
        assert_eq!(
            manifest_errors(manifest),
            [ManifestError::NameForm {
                at: Span::new(7, end)
            }],
            "{manifest}"
        );
    }
    // No string of text alone.
    for (manifest, end) in [
        ("name = 1", 8),
        ("name = mona.game", 16),
        ("name = \"${a}.b\"", 15),
    ] {
        assert_eq!(
            manifest_errors(manifest),
            [ManifestError::Expected {
                form: Form::Str,
                at: Span::new(7, end)
            }],
            "{manifest}"
        );
    }
    assert_eq!(
        manifest_errors("name = \"a.b\"\nname = \"a.b\""),
        [ManifestError::DuplicateKey {
            at: Span::new(13, 17)
        }]
    );
}

#[test]
fn a_manifest_names_its_dependencies_in_their_order() {
    let entry = |name: &str, path: &str, start, end| {
        (
            String::from(name),
            String::from(path),
            Span::new(start, end),
        )
    };
    assert_eq!(dependencies(""), []);
    assert_eq!(dependencies("dependencies = ()"), []);
    // `std` is bytes 16..19, after `dependencies = (`.
    assert_eq!(
        dependencies("dependencies = (std: (path: \"../std\"))"),
        [entry("std", "../std", 16, 19)]
    );
    // `json` starts at 16 + `std: (path: "/lib/std"), `, 25 bytes: 41..45.
    assert_eq!(
        dependencies("dependencies = (std: (path: \"/lib/std\"), json: (path: \"\"))"),
        [entry("std", "/lib/std", 16, 19), entry("json", "", 41, 45)]
    );
}

#[test]
fn each_wrong_dependency_is_an_error() {
    let expected = |form, start, end| ManifestError::Expected {
        form,
        at: Span::new(start, end),
    };
    // The value is bytes 15..20; each case's wrong part is reported, and the first alone.
    for (manifest, error) in [
        (
            "dependencies = \"std\"",
            expected(Form::Dependencies, 15, 20),
        ),
        (
            "dependencies = (1, 2)",
            expected(Form::Dependencies, 16, 17),
        ),
        ("dependencies = (a: 1)", expected(Form::Source, 19, 20)),
        // With a field that has no name nothing more of it is read.
        (
            "dependencies = (a: (1, options: (x: \"t\")))",
            expected(Form::Source, 19, 41),
        ),
        (
            "dependencies = (a: (b: \"x\"))",
            expected(Form::Source, 19, 27),
        ),
        (
            "dependencies = (a: (path: \"x\", path: \"y\"))",
            expected(Form::Source, 19, 41),
        ),
        ("dependencies = (a: (path: 1))", expected(Form::Str, 26, 27)),
        (
            "dependencies = (a: (path: \"x\"), a: (path: \"y\"))",
            ManifestError::DuplicateDependency {
                at: Span::new(32, 33),
            },
        ),
    ] {
        assert_eq!(manifest_errors(&named(manifest)), [error], "{manifest}");
    }
}

/// Each option's name and where it is.
fn named_options(options: &[PackageOption], symbols: &StrInterner) -> Vec<(String, Span)> {
    let named = |option: &PackageOption| (String::from(&symbols[option.name]), option.at);
    options.iter().map(named).collect()
}

#[test]
fn a_manifest_names_its_options_and_sets_those_of_others() {
    let entry = |name: &str, start, end| (String::from(name), Span::new(start, end));
    let options = |manifest: &str| {
        let read = read(&named(manifest));
        assert_eq!(read.errors, [], "{manifest}");
        let manifest = read.value.unwrap();
        let set = manifest.dependencies().iter();
        (
            named_options(manifest.options(), &read.symbols),
            set.map(|it| named_options(&it.options, &read.symbols))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(options(""), (vec![], vec![]));
    assert_eq!(options("options = ()"), (vec![], vec![]));
    // `options = (` is 11 bytes, `audio: false, ` 14 and `rows_max: 8_usize, ` 19.
    assert_eq!(
        options("options = (audio: false, rows_max: 8_usize, low: -5_i8)").0,
        [
            entry("audio", 11, 16),
            entry("rows_max", 25, 33),
            entry("low", 44, 47)
        ]
    );
    // `dependencies = (` is 16 bytes, `a: (options: (` 14, and `on: true), path: "x"), ` 23; then
    // `b: (path: "y", options: (` is 25.
    assert_eq!(
        options(
            "dependencies = (a: (options: (on: true), path: \"x\"), b: (path: \"y\", options: (n: 1)), c: (path: \"z\"))"
        )
        .1,
        [vec![entry("on", 30, 32)], vec![entry("n", 78, 79)], vec![]]
    );
}

#[test]
fn each_wrong_option_is_an_error() {
    let at = |start, end| Span::new(start, end);
    let expected = |form, start, end| ManifestError::Expected {
        form,
        at: at(start, end),
    };
    // The value is at byte 10, and each case's wrong part is reported, the first alone.
    for (manifest, error) in [
        ("options = 1", expected(Form::Options, 10, 11)),
        ("options = (1, 2)", expected(Form::Options, 11, 12)),
        (
            "options = (a: 1, a: 2)",
            ManifestError::DuplicateOption { at: at(17, 18) },
        ),
        ("options = (a: \"x\")", expected(Form::OptionValue, 14, 17)),
        ("options = (a: -true)", expected(Form::OptionValue, 14, 19)),
        ("options = (a: 1 + 1)", expected(Form::OptionValue, 14, 19)),
        // What sets them is held to the same, and is no place of a package by itself.
        (
            "dependencies = (a: (path: \"x\", options: 1))",
            expected(Form::Options, 40, 41),
        ),
        (
            "dependencies = (a: (options: (b: true)))",
            expected(Form::Source, 19, 39),
        ),
        (
            "dependencies = (a: (path: \"x\", options: (), options: ()))",
            expected(Form::Source, 19, 56),
        ),
    ] {
        assert_eq!(manifest_errors(&named(manifest)), [error], "{manifest}");
    }
}

#[test]
fn what_a_manifest_fetches_and_pins_is_not_read_yet() {
    // A git source is bytes 19..41, `pins` bytes 0..4 of the next line, 43 bytes on.
    let unsupported = |start, end| ManifestError::Unsupported {
        at: Span::new(start, end),
    };
    assert_eq!(
        manifest_errors(&named(
            "dependencies = (a: (git: \"https://x.org\"))\npins = ()"
        )),
        [unsupported(19, 41), unsupported(43, 47)]
    );
    // `members = []` is 12 bytes and a line end.
    let workspace = read_workspace("members = []\npins = ()");
    assert_eq!(workspace.errors, [unsupported(13, 17)]);
    assert_eq!(workspace.value, None);
}

#[test]
fn a_manifest_and_a_workspace_list_what_may_have_unsafe_code() {
    let std = PackageName::new("hype.std").unwrap();
    let json = PackageName::new("mona.json").unwrap();
    let text = "allow_unsafe = [\"mona.json\", \"hype.std\"]";
    // The array starts after `allow_unsafe = `, 15 bytes, and is 1 + 11 + 2 + 10 + 1 long.
    let at = Span::new(15, 40);
    let Read { value, errors, .. } = read(&named(text));
    assert_eq!(errors, []);
    let manifest = value.unwrap();
    let list = manifest.allow_unsafe().unwrap();
    assert_eq!(list.at, at);
    assert!(list.contains(&std));
    assert!(list.contains(&json));
    let Read { value, errors, .. } = read_workspace(&format!("{text}\nmembers = []"));
    assert_eq!(errors, []);
    assert_eq!(value.unwrap().allow_unsafe(), Some(list));

    let one = read(&named("allow_unsafe = [\"mona.json\"]"))
        .value
        .unwrap();
    assert!(!one.allow_unsafe().unwrap().contains(&std));
    let none = read(&named("")).value.unwrap();
    assert_eq!(none.allow_unsafe(), None);

    let at = |start, end| Span::new(start, end);
    let cases = [
        (
            "allow_unsafe = true",
            vec![ManifestError::Expected {
                form: Form::Packages,
                at: at(15, 19),
            }],
        ),
        // Every name is read: `1` is byte 16, `"std"` bytes 19..24, the second `"a.b"` 33..38.
        (
            "allow_unsafe = [1, \"std\", \"a.b\", \"a.b\"]",
            vec![
                ManifestError::Expected {
                    form: Form::Str,
                    at: at(16, 17),
                },
                ManifestError::NameForm { at: at(19, 24) },
                ManifestError::DuplicatePackage { at: at(33, 38) },
            ],
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(manifest_errors(&named(text)), expected, "{text}");
        let Read { value, errors, .. } = read_workspace(&format!("{text}\nmembers = []"));
        assert_eq!(errors, expected, "{text}");
        assert_eq!(value, None, "{text}");
    }
}

#[test]
fn a_workspace_lists_its_members_and_what_they_share() {
    let text = "dependencies = (std: (path: \"library/std\"))\nmembers = [\".\", \"library/std\"]";
    let Read {
        value,
        errors,
        symbols,
    } = read_workspace(text);
    assert_eq!(errors, []);
    let workspace = value.unwrap();
    // The first line is 43 bytes and its end, then `members = [`, 11: 55..58, and 60..73.
    let member = |path: &str, start, end| Member {
        path: String::from(path),
        at: Span::new(start, end),
    };
    assert_eq!(
        workspace.members(),
        [member(".", 55, 58), member("library/std", 60, 73)]
    );
    assert_eq!(
        listed(workspace.dependencies(), &symbols),
        [(
            String::from("std"),
            String::from("library/std"),
            Span::new(16, 19)
        )]
    );
    let empty = read_workspace("members = []").value.unwrap();
    assert_eq!(empty.members(), []);
    assert_eq!(empty.dependencies(), []);
}

#[test]
fn each_wrong_line_of_a_workspace_is_an_error() {
    let at = |start, end| Span::new(start, end);
    let member_form = |end| vec![ManifestError::MemberForm { at: at(11, end) }];
    let cases = [
        ("", vec![ManifestError::NoMembers]),
        ("dependencies = ()", vec![ManifestError::NoMembers]),
        // A key of a package's manifest is none here: `name` is bytes 13..17.
        (
            "members = []\nname = \"a.b\"",
            vec![ManifestError::UnknownKey {
                of: ManifestFile::Workspace,
                at: at(13, 17),
            }],
        ),
        (
            "members = []\nmembers = []",
            vec![ManifestError::DuplicateKey { at: at(13, 20) }],
        ),
        (
            "members = \"a\"",
            vec![ManifestError::Expected {
                form: Form::Members,
                at: at(10, 13),
            }],
        ),
        // Every member is read: `1` is byte 11, the second `"a"` bytes 19..22.
        (
            "members = [1, \"a\", \"a\"]",
            vec![
                ManifestError::Expected {
                    form: Form::Str,
                    at: at(11, 12),
                },
                ManifestError::DuplicateMember { at: at(19, 22) },
            ],
        ),
        // No folder of the workspace's, or one written another way.
        ("members = [\"\"]", member_form(13)),
        ("members = [\"/a\"]", member_form(15)),
        ("members = [\"a/\"]", member_form(15)),
        ("members = [\"./a\"]", member_form(16)),
        ("members = [\"../a\"]", member_form(17)),
        ("members = [\"a/../b\"]", member_form(19)),
        ("members = [\"a//b\"]", member_form(17)),
        ("members = [\"C:/a\"]", member_form(17)),
        ("members = [\"a\\\\b\"]", member_form(17)),
        // Nor one that some system has no file of.
        ("members = [\"aux\"]", member_form(16)),
        ("members = [\"a./b\"]", member_form(17)),
        ("members = [\"b?\"]", member_form(15)),
        // Two that some system takes for one: the second is bytes 16..21, and 18..23.
        (
            "members = [\"b\", \"B/c\"]",
            vec![ManifestError::DuplicateMember { at: at(16, 21) }],
        ),
        (
            "members = [\"b/c\", \"b/C\"]",
            vec![ManifestError::DuplicateMember { at: at(18, 23) }],
        ),
        // It has no workspace to take a dependency from: the word is bytes 33..42.
        (
            "members = []\ndependencies = (a: workspace)",
            vec![ManifestError::Expected {
                form: Form::Source,
                at: at(32, 41),
            }],
        ),
    ];
    for (text, expected) in cases {
        let Read { value, errors, .. } = read_workspace(text);
        assert_eq!(errors, expected, "{text}");
        assert_eq!(value, None, "{text}");
    }
}

#[test]
fn a_member_takes_what_its_workspace_shares() {
    const WORKSPACE: &str = "members = []\ndependencies = (std: (path: \"library/std\"))";
    let Read {
        value,
        errors,
        symbols,
    } = read_member(
        WORKSPACE,
        &named("dependencies = (std: workspace, json: (path: \"../json\"))"),
    );
    assert_eq!(errors, []);
    let manifest = value.unwrap();
    // `json` starts at 16 + `std: workspace, `, 16 bytes.
    assert_eq!(
        listed(manifest.dependencies(), &symbols),
        [
            (
                String::from("std"),
                String::from("library/std"),
                Span::new(16, 19)
            ),
            (
                String::from("json"),
                String::from("../json"),
                Span::new(32, 36)
            ),
        ]
    );
    let bases: Vec<PathBase> = manifest.dependencies().iter().map(|it| it.base).collect();
    assert_eq!(bases, [PathBase::Workspace, PathBase::Package]);

    let at = |start, end| Span::new(start, end);
    let cases = [
        (
            "dependencies = (json: workspace)",
            ManifestError::NotShared { at: at(16, 20) },
        ),
        (
            "dependencies = (std: (path: \"../std\"))",
            ManifestError::Restated { at: at(21, 37) },
        ),
        (
            "dependencies = (std: elsewhere)",
            ManifestError::Restated { at: at(21, 30) },
        ),
        ("pins = ()", ManifestError::OfWorkspace { at: at(0, 4) }),
        // `options` is after `json: (path: "../json", `, 24 bytes from 16.
        (
            "dependencies = (json: (path: \"../json\", options: (a: true)))",
            ManifestError::OfWorkspace { at: at(40, 47) },
        ),
        (
            "allow_unsafe = []",
            ManifestError::OfWorkspace { at: at(0, 12) },
        ),
    ];
    for (text, expected) in cases {
        let Read { value, errors, .. } = read_member(WORKSPACE, &named(text));
        assert_eq!(errors, [expected], "{text}");
        assert_eq!(value, None, "{text}");
    }

    // A package that no workspace lists has none to take from.
    let shared = named("dependencies = (std: workspace)");
    assert_eq!(
        manifest_errors(&shared),
        [ManifestError::NoWorkspace { at: at(21, 30) }]
    );
    // What a workspace with an error shares is not known, so the member is not told of it.
    let Read { value, errors, .. } = read_member("title = 1", &shared);
    assert_eq!(errors, []);
    assert_eq!(value.unwrap().dependencies(), []);
}

#[test]
fn a_manifest_with_a_syntax_error_is_none() {
    // The tree holds the error, so nothing is added: a line that is no entry may be the one that
    // names the package, or that lists the members.
    for text in [
        "unsafe true",
        "unsafe =",
        "= true",
        "unsafe = true false",
        "name \"a.b\"",
        "members []",
        "dependencies = (a: (path: \"b\" c))",
    ] {
        assert_eq!(Ast::parse_manifest(text).errors().len(), 1, "{text}");
        let errors = |errors: Vec<ManifestError>| {
            let mut errors = errors.into_iter();
            errors.find(|error| !matches!(error, ManifestError::UnknownKey { .. }))
        };
        let Read {
            value,
            errors: package,
            ..
        } = read(text);
        assert_eq!((value, errors(package)), (None, None), "{text}");
        let Read {
            value,
            errors: workspace,
            ..
        } = read_workspace(text);
        assert_eq!((value, errors(workspace)), (None, None), "{text}");
    }
}
