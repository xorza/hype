//! What is in an executable: the addresses its data holds, and the libraries it names.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::process::Command;

use harness::{Executable, Mode, Stated, repository, sha256, tell};

use crate::SCRATCH;
use crate::asked::{Compiler, of_both};
use crate::compiler::hype;
use crate::host::{HOST, LINUX_HOSTS, TARGETS, WINDOWS, executable, executable_name, mark};
use crate::program::Program;
use crate::run::{End, Run, ended, gave, printed, transcript};

of_both! {
    a_program_is_at_an_address_no_one_knows,
    an_executable_loads_the_libraries_its_functions_name,
    an_executable_lists_each_address_its_data_holds,
    an_executable_states_what_it_needs,
    a_program_without_std_holds_nothing_of_it,
}

/// The size of each is that of the start and the end of a process. A larger one holds more than the program asks for.
fn a_program_without_std_holds_nothing_of_it(asked: Compiler) {
    let group = &asked.place("sizes");
    let alone = Program::alone(group, "alone", "fn main() { }\n");
    let with_std = Program::new(group, "with_std", "fn main() { }\n");
    let built = |program: &Program| {
        assert_eq!(program.build_for(asked, "x86_64-linux"), printed(""));
        fs::read(program.executable("x86_64-linux")).unwrap()
    };
    let bytes = match asked {
        Compiler::InC | Compiler::Peer => 4_736,
        Compiler::InHype => 1_784,
    };
    assert_eq!(built(&alone).len(), bytes);
    // Its heap is in every program that has it.
    assert!(built(&with_std).len() > 10 * bytes);
}

/// The three of these a machine of the newest system does not show: that an older macOS runs it, how deep the stack of a
/// program for Windows is, and that nobody runs what is on the stack of one for Linux.
fn an_executable_states_what_it_needs(asked: Compiler) {
    let program = Program::alone(&asked.place("stated"), "stated", "fn main() { }\n");
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, &program.name];
        assert_eq!(asked.run(&program.above, &args), printed(""), "{target}");
        let file = executable(&program.executable(target), mark(target));
        let expected = match target.split_once('-').unwrap().1 {
            "linux" => Stated::Elf {
                is_stack_executable: false,
            },
            "macos" => Stated::MachO {
                system_min: 12 << 16,
            },
            _ => Stated::Pe {
                stack_reserve_bytes: 8 << 20,
            },
        };
        assert_eq!(Executable::stated(&file), expected, "{target}");
        if target == WINDOWS {
            assert!(Executable::read(&file).section("rsrc").is_none());
        }
        if cfg!(target_os = "macos") && target.ends_with("macos") {
            let mut verify = Command::new("codesign");
            let verify = verify.args(["--verify", "--strict"]);
            let run = ended(verify.arg(program.executable(target)), &program.above);
            assert_eq!(run, printed(""));
        }
        if asked == Compiler::InC {
            assert!(
                Executable::read(&file).section("symtab").is_none(),
                "{target}"
            );
            assert!(!file.windows(4).any(|s| s == b"RSDS"), "{target}");
            continue;
        }
        let id = if target == WINDOWS {
            let (id, age, pdb) = Executable::pdb_record(&file);
            assert_eq!(age, 1);
            assert_eq!(pdb, "stated.pdb");
            id
        } else {
            Executable::id(&file)
        };
        assert_eq!(id[6] >> 4, 3, "{target}");
        assert_eq!(id[8] >> 6, 2, "{target}");
    }
    let program = Program::of_case(
        &asked.place("required"),
        "required",
        "//- package.hon\nPackage(name: \"corpus.required\", macos: 13, windowed: false, \
         dependencies: (ui: Path(\"ui\")))\n\
         //- src/main.hype\nfn main() { }\n\
         //- ui/package.hon\nPackage(name: \"corpus.ui\", macos: 26, windowed: true)\n\
         //- ui/src/open.hype\n",
    );
    let build = |target| {
        let args = ["build", "--target", target, &program.name];
        assert_eq!(asked.run(&program.above, &args), printed(""), "{target}");
        executable(&program.executable(target), mark(target))
    };
    assert_eq!(
        Executable::stated(&build("aarch64-macos")),
        Stated::MachO {
            system_min: 26 << 16
        }
    );
    let image = Executable::read(&build(WINDOWS));
    let resource = &image.section("rsrc").unwrap().bytes;
    // Type, name, language. Each table has a 16-byte header and one 8-byte entry.
    for (nth, key) in [24_u32, 1, 0].into_iter().enumerate() {
        let table = &resource[nth * 24..];
        assert_eq!(table[14..16], 1_u16.to_le_bytes());
        assert_eq!(table[16..20], key.to_le_bytes());
        let next = [0x8000_0018_u32, 0x8000_0030, 72][nth];
        assert_eq!(table[20..24], next.to_le_bytes());
    }
    let xml = &resource[3 * 24 + 16..];
    assert_eq!(
        resource[76..80],
        u32::try_from(xml.len()).unwrap().to_le_bytes()
    );
    assert!(
        str::from_utf8(xml)
            .unwrap()
            .contains(">detached</consoleAllocationPolicy>")
    );
}

/// Each address the data of an executable holds is listed for the loader, and is of what the
/// program refers to: for every target, as the machine that runs this is one alone.
fn an_executable_lists_each_address_its_data_holds(asked: Compiler) {
    const PROGRAM: &str = "\
comptime LINE = [\"many\", \"last\", \"many\", \"many\"]
comptime LINES = [LINE, LINE, LINE, LINE, LINE, LINE, LINE, LINE]
comptime PAGES = [LINES, LINES, LINES, LINES, LINES, LINES, LINES, LINES, LINES]
comptime TABLE = Table(first: &PAGES, copies: [PAGES, PAGES, PAGES, PAGES])
comptime Pages = Array<Array<Array<&Str, 4>, 8>, 9>

struct Table { first: &Pages, copies: Array<Pages, 4> }

fn text(table: &Table, nth: usize) -> &Str { table.copies[nth][0][0][0] }

fn main() -> u8 { u8.wrapping_from(text(&TABLE, 1).len()) }
";
    let group = &asked.place("tables");
    let program = Program::new(group, "tables", PROGRAM);
    for (target, _) in TARGETS {
        let args = ["build", "--target", target, &program.name];
        assert_eq!(asked.run(&program.above, &args), printed(""), "{target}");
        let file = executable(&program.executable(target), mark(target));
        if target.ends_with("macos") {
            let signature = Executable::macho_signature(&file);
            assert_eq!(signature.page_len, 4096);
            let pages = file[..signature.start].chunks(signature.page_len);
            assert_eq!(
                signature.hashes,
                pages.map(sha256::digest).collect::<Vec<_>>()
            );
        }
        let read = Executable::read(&file);
        let word = |bytes: &[u8]| u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let addresses = Executable::addresses(&file);
        // `PAGES` is there five times, of 9 * 8 * 4 texts, a quarter of them the last, and one
        // more address is of the first.
        let mut texts = [0; 2];
        let mut others = Vec::new();
        for &(place, held) in &addresses {
            assert_eq!(place % 8, 0, "{target}");
            match read.at(held).get(..4) {
                Some(b"many") => texts[0] += 1,
                Some(b"last") => texts[1] += 1,
                _ => {
                    others.push(held);
                    continue;
                }
            }
            assert_eq!(word(&read.at(place)[8..]), 4, "{target}");
        }
        assert_eq!(texts, [5 * 9 * 8 * 3, 5 * 9 * 8], "{target}");
        let held: HashMap<u64, u64> = addresses.iter().copied().collect();
        assert_eq!(held.len(), addresses.len(), "{target}");
        // The library's data has some of its own, as the table of what a panic prints.
        let is_first = |at: &&u64| {
            held.get(at)
                .is_some_and(|&to| read.at(to).starts_with(b"many"))
        };
        assert_eq!(others.iter().filter(is_first).count(), 1, "{target}");
    }
}

/// The system puts a program at another address each time, whether or not it loads a library, and what it says of
/// its own addresses is right. No one writes to them once it has started.
fn a_program_is_at_an_address_no_one_knows(asked: Compiler) {
    const PROGRAM: &str = "\
use std.env.Env
use std.out.Out

EXTERN
comptime NAMES = [\"a\", \"b\"]

fn main{Env, Out}(heap: Heap) {
    CALL
    let names = &NAMES
    let at: *Array<&Str, 2> = names
    Out.print(\"${names[0]}${names[1]} ${at.address()}\")
    let args = Env.args() catch _ { return }
    if args.len() > 1 {
        let at: *mut usize = at.cast_mut().cast()
        unsafe { at.write(0) }
        Out.print(\"written\")
    }
}
";
    let group = &asked.place("moved");
    let mut programs = vec![("bare", *HOST, "", "")];
    for target in &*LINUX_HOSTS {
        let declared = "unsafe extern \"libc.so.6\" fn getpid() -> i32";
        programs.push(("linked", target, declared, "unsafe { getpid() }.drop()"));
    }
    for (name, target, declared, call) in programs {
        let text = PROGRAM.replace("EXTERN", declared).replace("CALL", call);
        let text = format!(
            "//- package.hon\nPackage(name: \"corpus.{name}\", dependencies: (std: Compiler), has_unsafe: true)\n\
             //- src/main.hype\n{text}"
        );
        let program = Program::of_case(group, name, &text);
        assert_eq!(program.build_for(asked, target), printed(""));
        let run = |args: &[&str]| ended(program.native_of(target).args(args), &program.above);
        let address = |run: &Run| {
            let line = run.stdout.lines().next().unwrap();
            line.strip_prefix("ab ").unwrap().parse::<u64>().unwrap()
        };
        let runs = [(); 8].map(|()| run(&[]));
        for one in &runs {
            assert_eq!((one.end, &*one.stderr), (End::Status(0), ""));
        }
        let addresses: HashSet<u64> = runs.iter().map(address).collect();
        // Windows chooses one for as long as the system runs.
        if *HOST != WINDOWS {
            assert!(addresses.len() > 1, "{name}: {addresses:?}");
        }
        let written = run(&["write"]);
        assert_eq!(written.end, End::FAULT, "{name}");
        assert_eq!(written.stdout.lines().count(), 1, "{name}");
    }
}

/// An executable for Windows and one for macOS load each library that a function it calls is declared of, and
/// no other. On Linux each is named.
fn an_executable_loads_the_libraries_its_functions_name(asked: Compiler) {
    const PROGRAM: &str = "\
//- package.hon
Package(
    name: \"mona.sockets\",
    dependencies: (std: Compiler),
    has_unsafe: true
)
//- src/main.hype
unsafe extern \"ws2_32.dll\" fn WSASetLastError(error: i32)
unsafe extern fn GetTickCount64() -> u64
unsafe extern \"ws2_32.dll\" fn WSAGetLastError() -> i32
unsafe extern \"bcrypt.dll\" fn BCryptCloseAlgorithmProvider(handle: usize, flags: u32) -> i32
unsafe extern \"unused.dll\" fn unused()

fn main() -> u8 {
    unsafe {
        WSASetLastError(7)
        if GetTickCount64() == 0 || BCryptCloseAlgorithmProvider(0, 0) == 0 { return 1 }
        WSASetLastError(7)
        u8.wrapping_from(WSAGetLastError())
    }
}

fn never_called() { unsafe { unused() } }
";
    let group = &asked.place("libraries");
    let program = Program::of_case(group, "sockets", PROGRAM);
    let built = |target: &str| transcript(program.build_for(asked, target));
    assert_eq!(built(WINDOWS), "--- status 0\n");
    let file = fs::read(program.executable(WINDOWS)).unwrap();
    let mut slots = Vec::new();
    let libraries: Vec<(String, Vec<String>)> = Executable::pe_imports(&file)
        .into_iter()
        .map(|(library, functions)| {
            slots.extend(functions.iter().map(|&(_, slot)| slot));
            let mut names: Vec<_> = functions.into_iter().map(|(name, _)| name).collect();
            names.sort_unstable();
            (library, names)
        })
        .collect();
    let of = |library: &str| {
        let found: Vec<_> = libraries
            .iter()
            .filter(|(name, _)| name == library)
            .collect();
        assert_eq!(found.len(), 1, "{libraries:?}");
        found[0].1.join(" ")
    };
    assert_eq!(libraries.len(), 3, "{libraries:?}");
    assert_eq!(of("ws2_32.dll"), "WSAGetLastError WSASetLastError");
    assert_eq!(of("bcrypt.dll"), "BCryptCloseAlgorithmProvider");
    assert!(of("kernel32.dll").contains("GetTickCount64"));
    slots.sort_unstable();
    let count = slots.len();
    slots.dedup();
    assert_eq!(slots.len(), count, "a slot each");
    if *HOST == WINDOWS {
        assert_eq!(
            ended(&mut program.native(), &program.above),
            gave(7, "", "")
        );
    }

    assert_eq!(built("aarch64-macos"), "--- status 0\n");
    let file = fs::read(program.executable("aarch64-macos")).unwrap();
    let libraries = Executable::macho_imports(&file);
    let paths: Vec<_> = libraries.iter().map(|(path, _)| &**path).collect();
    let system = "/usr/lib/libSystem.B.dylib";
    assert_eq!(paths, [system, "ws2_32.dll", "bcrypt.dll"]);
    // The program ends by `exit`, which writes what C holds of its files, and a panic by `_exit`.
    for function in ["_GetTickCount64", "_exit", "__exit"] {
        assert!(
            libraries[0].1.iter().any(|name| name == function),
            "{function}"
        );
    }
    assert_eq!(libraries[1].1, ["_WSASetLastError", "_WSAGetLastError"]);
    assert_eq!(libraries[2].1, ["_BCryptCloseAlgorithmProvider"]);

    let of_linux = format!(
        "\
--- stderr
{}/src/main.hype:2:18: error: an external function names its library on Linux, as `extern \"libc.so.6\"`, and `GetTickCount64` names none
unsafe extern fn GetTickCount64() -> u64
                 ^^^^^^^^^^^^^^
--- status 1
",
        program.name
    );
    assert_eq!(built("x86_64-linux"), of_linux);
}

/// `--placement` is for `tests/timing`, whose every order is to be of one program. A build without it takes none for its own.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_program_is_the_same_in_any_order_of_its_functions() {
    let built = |folder: &str, placement: &[&str]| {
        let folder = SCRATCH.folder(&format!("self/placement/{folder}"), &[]);
        let output = folder.join(executable_name("kernels", *HOST));
        let args = [
            "build",
            "tests/kernels",
            "--output",
            output.to_str().unwrap(),
        ];
        assert_eq!(
            hype(&repository(), &[&args, placement].concat()),
            printed("")
        );
        let run = ended(&mut Command::new(&output), &folder);
        (fs::read(&output).unwrap(), transcript(run))
    };
    let (named, said) = built("one", &[]);
    let (first, of_first) = built("one", &["--placement", "1"]);
    let (again, _) = built("two", &["--placement", "1"]);
    let (second, of_second) = built("two", &["--placement", "2"]);
    assert_eq!([&of_first, &of_second], [&said, &said]);
    assert!(first == again);
    assert!(first != named);
    assert!(first != second);
    assert!(built("one", &[]).0 == named);
}

/// How many bytes of instructions the ten loops of `tests/kernels` and the tour are, so a change that makes code larger is seen in
/// its diff. The compiler and what has larger libraries is measured by hand, as those change with most commits.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn the_code_is_as_large_as_it_was() {
    let folder = SCRATCH.folder("self/code_sizes", &[]);
    let mut sizes = String::new();
    for package in ["tests/kernels", "examples/tour"] {
        for target in ["x86_64-linux", "aarch64-linux"] {
            let output = folder.join("program");
            let args = ["build", "--target", target, "--output"];
            let args = [&args[..], &[output.to_str().unwrap(), package]].concat();
            assert_eq!(hype(&repository(), &args), printed(""));
            let read = Executable::read(&fs::read(&output).unwrap());
            let code = read.section("text").unwrap();
            writeln!(sizes, "{package} {target} {}", code.size).unwrap();
        }
    }
    let path = repository().join("tests/kernels/code_sizes.txt");
    let kept = fs::read_to_string(&path).unwrap();
    if Mode::from_env() == Mode::Compare {
        assert_eq!(sizes, kept, "HYPE_BLESS=1 writes them anew");
    } else if sizes != kept {
        fs::write(path, &sizes).unwrap();
        tell(&format!(
            "\nHYPE_BLESS=1 changed the sizes of code:\n{kept}now:\n{sizes}"
        ));
    }
}
