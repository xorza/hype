//! Executables that load C libraries: what a file for Linux says of them, and what runs with one that is built
//! here.

use std::fs;
use std::process::Command;

use corpus::Dynamic;

use crate::compiler::hype;
use crate::host::{HOST, LINUX_HOSTS, WINDOWS};
use crate::library_beside;
use crate::program::Program;
use crate::run::{ended, gave, transcript};

const MANIFEST: &str = "\
name = \"corpus.app\"
unsafe = true
allow_unsafe = [\"hype.std\"]
dependencies = (std: (path: \"../library/std\"))
";

/// The targets for Linux, each with the path of its C library's loader.
const LINUX: [(&str, &str); 4] = [
    ("aarch64-linux", "/lib/ld-linux-aarch64.so.1"),
    ("aarch64-linux-musl", "/lib/ld-musl-aarch64.so.1"),
    ("x86_64-linux", "/lib64/ld-linux-x86-64.so.2"),
    ("x86_64-linux-musl", "/lib/ld-musl-x86_64.so.1"),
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
    const FOLDERS: &str = "\
unsafe extern \"$ORIGIN/a/libf.so\" fn f()
unsafe extern \"$ORIGIN/b/libf.so\" fn g()

fn main() {
    unsafe {
        f()
        g()
    }
}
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
        // One that loads nothing is the same for both C libraries.
        let usual = target.strip_suffix("-musl").unwrap_or(target);
        assert!(file == fs::read(alone.executable(usual)).unwrap());
    }
    // A name is looked up in every library, so one of the two would run for both.
    let twice = program("twice", TWICE);
    let refused = "--- stderr\nerror: `f` is of `libb.so` and of `liba.so`, and Linux looks a name up in \
                   every library, so one would run for both\n--- status 1\n";
    assert_eq!(built(&twice, "x86_64-linux"), refused);
    // glibc is asked for each by its whole path, and musl by the name of the file.
    let folders = program("folders", FOLDERS);
    assert_eq!(built(&folders, "x86_64-linux"), "--- status 0\n");
    let refused = "--- stderr\nerror: `g` is of `$ORIGIN/b/libf.so` and `f` of `$ORIGIN/a/libf.so`, and musl loads \
                   one library of a file's name\n--- status 1\n";
    assert_eq!(built(&folders, "x86_64-linux-musl"), refused);
    for target in &*LINUX_HOSTS {
        let ran = ended(&mut calls.native_of(target), &calls.above);
        assert_eq!(ran, gave(7, "1.50 -3 0.5\n", ""), "{target}");
    }
}

/// A library of C beside the executable runs as in a program of C: it is set up before `main`, its arguments
/// are where it looks, each thread has an `errno` and an allocator's cache of its own, and what it printed
/// to a pipe is written at the end.
#[test]
#[ignore = "`cargo gate-self` runs it"]
fn a_library_of_c_runs_as_in_a_program_of_c() {
    const LIBRARY: &str = "\
#include <errno.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>

static int ready;
__attribute__((constructor)) static void set_up(void) { ready = 41; }
__attribute__((destructor)) static void end(void) { puts(\"ended\"); }

int foo_ready(void) { return ready + 1; }

double foo_sum(int count, ...) {
    va_list list;
    va_start(list, count);
    double sum = 0;
    for (int i = 0; i < count; i++) {
        sum += va_arg(list, double);
        sum += va_arg(list, long);
    }
    va_end(list);
    return sum;
}

long foo_mix(signed char a, float b, short c, double d, long e, long f, long g, long h, int i, signed char j, float k) {
    return a + (long)b * 10 + c * 100 + (long)d * 1000 + e + f + g + h + i * 10000L + j * 100000L + (long)k * 1000000L;
}

int foo_work(int n) {
    int bad = 0;
    for (int i = 0; i < 2000; i++) {
        errno = n;
        int *p = malloc(16 + i * n % 300);
        *p = n;
        bad += errno != n || *p != n;
        free(p);
    }
    return bad;
}

int *foo_find(int *from, int count, int wanted) {
    for (int i = 0; i < count; i++) {
        if (from[i] == wanted) return from + i;
    }
    return NULL;
}

int foo_nulls(const int *a, const int *b, int count, ...) {
    va_list list;
    va_start(list, count);
    int nulls = (a == NULL) + (b == NULL) * 10;
    for (int i = 0, unit = 100; i < count; i++, unit *= 10) {
        nulls += (va_arg(list, const int *) == NULL) * unit;
    }
    va_end(list);
    return nulls;
}

struct link { signed char value; const struct link *next; short more; };

int foo_links(const struct link *at) {
    int sum = 0;
    for (; at != NULL; at = at->next) sum = sum * 100 + at->value * 10 + at->more;
    return sum;
}

int foo_count = 7;
int *foo_at = &foo_count;
const double foo_half = 0.5;
struct link foo_first = {2, NULL, 3};
const char foo_name[4] = \"abc\";

void foo_more(void) { foo_count += 10; }

void foo_say(int n) { printf(\"said %d\\n\", n); }
";
    const OF_WINDOWS: &str = "\
use std.out.Out

unsafe extern \"msvcrt.dll\" mut _fmode: i32
unsafe extern \"msvcrt.dll\" fn _set_fmode(mode: i32) -> i32
unsafe extern \"msvcrt.dll\" fn _get_fmode(mode: *mut i32) -> i32

fn main() uses Out {
    unsafe {
        mut found = 1_i32
        _set_fmode(0x4000).drop()
        let set = _fmode
        _fmode = 0x8000
        _get_fmode(&mut found).drop()
        Out.print(\"${set} ${found}\")
    }
}
";
    const PROGRAM: &str = "\
use std.out.Out
use std.threads.Threads
use core.sync.Atomic

unsafe extern \"PATH\" fn foo_ready() -> i32
unsafe extern \"PATH\" fn foo_sum(count: i32, ...) -> f64
unsafe extern \"PATH\" fn foo_mix(a: i8, b: f32, c: i16, d: f64, e: i64, f: i64, g: i64, h: i64, i: i32, j: i8, k: f32) -> i64
unsafe extern \"PATH\" fn foo_work(n: i32) -> i32
unsafe extern \"PATH\" fn foo_say(n: i32)
unsafe extern \"PATH\" fn foo_find(from: *mut i32, count: i32, wanted: i32) -> Option[*mut i32]
unsafe extern \"PATH\" fn foo_nulls(a: Option[*i32], b: Option[*i32], count: i32, ...) -> i32
unsafe extern \"PATH\" fn foo_links(at: Option[*Link]) -> i32
unsafe extern \"PATH\" fn foo_more()
unsafe extern \"PATH\" mut foo_count: i32
unsafe extern \"PATH\" let foo_at: *mut i32
unsafe extern \"PATH\" let foo_half: f64
unsafe extern \"PATH\" let foo_first: Link
unsafe extern \"PATH\" let foo_name: Array[u8, 4]

@layout(c)
struct Link { value: i8, next: Option[*Link], more: i16 }

fn main() -> u8 uses Out, Threads {
    Out.print(unsafe { foo_ready() })
    Out.print(unsafe {
        foo_sum(5, 0.5_f64, 1_i64, 0.5_f64, 2_i64, 0.5_f64, 3_i64, 0.5_f64, 4_i64, 0.5_f64, 5_i64)
    })
    Out.print(unsafe { foo_mix(-1, 2.0, -3, 4.0, 5, 6, 7, 8, 9, -7, 3.0) })
    let bad = Atomic.new(0_u64)
    mut items = [1_i32, 2, 3, 4, 5, 6, 7, 8]
    for _ in 0..4_u32 {
        Threads.each(&mut items, |n| { bad.add(u64.from(unsafe { foo_work(*n) })).drop() })
    }
    Out.print(bad.load())
    unsafe {
        let start = items.as_mut_slice().as_mut_ptr()
        let found = foo_find(start, 8, 6) else { return 1 }
        *found = 60
        Out.print(\"${items[5]} ${foo_find(start, 8, 6) is None}\")
        let at: *i32 = start
        let (there:, none:): (there: Option[*i32], none: Option[*i32]) = (there: Some(at), none: None)
        Out.print(foo_nulls(there, None, 4, there, none, start, there))
        let last = Link(value: 3, next: None, more: 4)
        let last: *Link = &last
        let first = Link(value: 1, next: Some(last), more: 2)
        let first: *Link = &first
        Out.print(\"${foo_links(Some(first))} ${foo_links(None)}\")
    }
    unsafe {
        foo_count += 1
        let before = foo_count
        foo_more()
        Out.print(\"${before} ${foo_count}\")
        *foo_at = 40
        Out.print(\"${foo_count} ${foo_half} ${foo_first.value} ${foo_first.more} ${foo_name[2]}\")
    }
    unsafe { foo_say(5) }
    3
}
";
    // Windows' machine has no `cc`, and the functions of its libraries are called in every program there.
    if *HOST == WINDOWS {
        let program = Program::of_case(
            "self/library_of_c",
            "app",
            &format!("//- package\n{MANIFEST}//- main\n{OF_WINDOWS}"),
        );
        let ran = hype(&program.above, &["run", &program.name]);
        assert_eq!(transcript(ran), "16384 32768\n--- status 0\n");
        return;
    }
    let path = if HOST.ends_with("macos") {
        "@executable_path/libfoo.dylib"
    } else {
        "$ORIGIN/libfoo.so"
    };
    let group = "self/library_of_c";
    library_beside(group);
    let program = PROGRAM.replace("PATH", path);
    let text = format!("//- package\n{MANIFEST}//- main\n{program}");
    let program = Program::of_case(group, "app", &text);
    // Of the nulls `b` is the second and `None` the fourth: 10 and 1000. 1 and 2, then 3 and 4: 12 * 100 + 34.
    // 5 * 0.5 + (1 + 2 + 3 + 4 + 5), then -1 + 20 - 300 + 4000 + 26 + 90000 - 700000 + 3000000.
    let expected =
        "42\n17.5\n2393745\n0\n60 true\n1010\n1234 0\n8 18\n40 0.5 2 3 99\nsaid 5\nended\n";
    let hosts = if LINUX_HOSTS.is_empty() {
        &[*HOST][..]
    } else {
        &LINUX_HOSTS
    };
    for target in hosts {
        let args = ["build", "--verify", "--target", target, &program.name];
        let built = hype(&program.above, &args);
        assert_eq!(transcript(built), "--- status 0\n");

        let executable = program.executable(target);
        let folder = executable.parent().unwrap();
        fs::write(folder.join("foo.c"), LIBRARY).unwrap();
        let (_, file) = path.split_once('/').unwrap();
        let is_musl = target.ends_with("-musl");
        let mut cc = Command::new(if is_musl { "musl-gcc" } else { "cc" });
        cc.args(["-shared", "-fPIC", "-o", file, "foo.c"]);
        assert_eq!(transcript(ended(&mut cc, folder)), "--- status 0\n");

        let ran = ended(&mut program.native_of(target), &program.above);
        assert_eq!(ran, gave(3, expected, ""), "{target}");
    }
}
