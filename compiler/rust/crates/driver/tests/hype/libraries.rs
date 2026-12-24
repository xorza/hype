//! Executables that load libraries on Linux: what the file says of them, and what runs with one that is
//! built here.

use std::fs;

use corpus::Dynamic;

use crate::host::HOST;
use crate::library_beside;
use crate::program::Program;
use crate::run::{ended, gave, transcript};
use crate::self_hosted::hype;

const MANIFEST: &str = "\
name = \"corpus.app\"
unsafe = true
allow_unsafe = [\"hype.std\"]
dependencies = (std: (path: \"../library/std\"))
";

/// The targets where a library is loaded by glibc, each with the path of its loader.
const LINUX: [(&str, &str); 2] = [
    ("aarch64-linux", "/lib/ld-linux-aarch64.so.1"),
    ("x86_64-linux", "/lib64/ld-linux-x86-64.so.2"),
];

/// An executable for Linux loads each library that a function it calls is declared of, C's last, and is
/// static where it calls none.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn an_executable_for_linux_loads_the_libraries_its_functions_name() {
    const CALLS: &str = "\
use std.out.Out

unsafe extern \"libc.so.6\" fn snprintf(into: *mut u8, size: usize, format: *u8, ...) -> i32
unsafe extern \"libm.so.6\" fn fmod(x: f64, y: f64) -> f64
unsafe extern \"libunused.so\" fn unused()

fn main() -> u8 uses Out {
    mut text: Array[u8, 32] = Array.filled(0)
    let at: *mut Array[u8, 32] = &mut text
    let format: *u8 = \"%.2f %ld %.1f\\0\".as_bytes().as_ptr()
    let len = unsafe { snprintf(at.cast(), 32, format, fmod(7.5, 2.0), -3_i64, 0.5_f64) }
    Out.print(Str.from_bytes(&text[..usize.from(len)]) else { \"\" })
    7
}

fn never_called() { unsafe { unused() } }
";
    const TWICE: &str = "\
use other

unsafe extern \"liba.so\" fn f()

fn main() {
    unsafe { f() }
    other.call()
}
//- other
unsafe extern \"libb.so\" fn f()

pub fn call() { unsafe { f() } }
";
    library_beside("self/libraries_of_linux");
    let program = |case: &str, code: &str| {
        let text = format!("//- package\n{MANIFEST}//- main\n{code}");
        let text = text.replace("corpus.app", &format!("corpus.{case}"));
        Program::of_case("self/libraries_of_linux", case, &text)
    };
    let built = |program: &Program, target: &str| {
        let args = ["build", "--verify", "--target", target, &program.name];
        transcript(hype(&program.above, &args))
    };
    let calls = program("calls", CALLS);
    let alone = program("alone", "fn main() { }\n");
    for (target, loader) in LINUX {
        assert_eq!(built(&calls, target), "--- status 0\n");
        let file = fs::read(calls.executable(target)).unwrap();
        let Dynamic {
            loader: found,
            libraries,
            functions,
        } = Dynamic::read(&file).unwrap();
        assert_eq!(found, loader);
        assert_eq!(libraries, ["libm.so.6", "libc.so.6"]);
        let names: Vec<_> = functions.iter().map(|(name, _)| &**name).collect();
        assert_eq!(names, ["__libc_start_main", "fmod", "snprintf"]);
        let first = functions[0].1;
        let slots: Vec<_> = functions.iter().map(|&(_, slot)| slot - first).collect();
        assert_eq!(slots, [0, 8, 16]);

        assert_eq!(built(&alone, target), "--- status 0\n");
        let file = fs::read(alone.executable(target)).unwrap();
        assert_eq!(Dynamic::read(&file), None);
    }
    // A name is looked up in every library, so one of the two would run for both.
    let twice = program("twice", TWICE);
    let refused = "--- stderr\nerror: `f` is of `libb.so` and of `liba.so`, and Linux looks a name up in \
                   every library, so one would run for both\n--- status 1\n";
    assert_eq!(built(&twice, "x86_64-linux"), refused);
    if LINUX.iter().any(|(target, _)| *target == *HOST) {
        let ran = ended(&mut calls.native(), &calls.above);
        assert_eq!(ran, gave(7, "1.50 -3 0.5\n", ""));
    }
}
