//! Executables that load C libraries: what a file for Linux says of them, and what runs with one that is built
//! here.

use std::fs;
use std::process::Command;

use harness::Dynamic;

use crate::asked::{Compiler, of_both};
use crate::host::{HOST, LINUX_HOSTS, WINDOWS};
use crate::program::Program;
use crate::random_calls::RandomCalls;
use crate::run::{ended, gave, transcript};

of_both! {
    an_executable_for_linux_loads_the_libraries_its_functions_name,
    a_library_of_c_runs_as_in_a_program_of_c,
    a_library_of_c_calls_functions_of_the_program,
    a_library_of_c_takes_structs_by_value,
}

const MANIFEST: &str = "\
Package(
    name: \"corpus.app\",
    has_unsafe: true,
    allow_unsafe: [\"hype.std\"],
    dependencies: (std: Path(\"{repo}/library/std\")),
)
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
fn an_executable_for_linux_loads_the_libraries_its_functions_name(asked: Compiler) {
    const CALLS: &str = "\
use std.out.Out

unsafe extern \"libc.so.6\" fn snprintf(into: *mut u8, size: usize, format: *u8, ...) -> i32
unsafe extern \"libm.so.6\" fn fmod(x: f64, y: f64) -> f64
unsafe extern \"libunused.so\" fn unused()

fn main{Out}() -> u8 {
    mut text: Array<u8, 32> = Array.filled(0)
    let at: *mut Array<u8, 32> = &mut text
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
//- src/other.hype
unsafe extern \"libb.so\" fn f()

pub fn call() { unsafe { f() } }
";
    const THREADS: &str = "\
use std.threads.Threads

unsafe extern \"liba.so\" fn pthread_join(thread: u64, result: usize) -> i32

fn main{Threads}() {
    Threads.join(|| 1_u8, || 2_u8).drop()
    unsafe { pthread_join(0, 0).drop() }
}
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
    let group = &asked.place("libraries_of_linux");
    let program = |case: &str, code: &str| {
        let text = format!("//- package.hon\n{MANIFEST}//- src/main.hype\n{code}");
        let text = text.replace("corpus.app", &format!("corpus.{case}"));
        Program::of_case(group, case, &text)
    };
    let built = |program: &Program, target: &str| transcript(program.build_for(asked, target));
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
    let refused = "\
--- stderr
twice/src/other.hype:1:28: error: `f` is of `libb.so` and of `liba.so`, and Linux looks a name up in every library, so one would run for both
unsafe extern \"libb.so\" fn f()
                           ^
twice/src/main.hype:3:28: note: the other is here
unsafe extern \"liba.so\" fn f()
                           ^
--- status 1
";
    assert_eq!(built(&twice, "x86_64-linux"), refused);
    // So is one that the threads of a program with a library take, which no file of the program names.
    let refused = built(&program("threads", THREADS), "x86_64-linux");
    let two = "error: `pthread_join` is of `libpthread.so.0` and of `liba.so`, and Linux looks";
    assert!(refused.contains(two), "{refused}");
    assert!(refused.ends_with("--- status 1\n"), "{refused}");
    // glibc is asked for each by its whole path, and musl by the name of the file.
    let folders = program("folders", FOLDERS);
    assert_eq!(built(&folders, "x86_64-linux"), "--- status 0\n");
    let refused = "\
--- stderr
folders/src/main.hype:2:38: error: `g` is of `$ORIGIN/b/libf.so` and `f` of `$ORIGIN/a/libf.so`, and musl loads one library of a file's name
unsafe extern \"$ORIGIN/b/libf.so\" fn g()
                                     ^
folders/src/main.hype:1:38: note: the other is here
unsafe extern \"$ORIGIN/a/libf.so\" fn f()
                                     ^
--- status 1
";
    assert_eq!(built(&folders, "x86_64-linux-musl"), refused);
    for target in &*LINUX_HOSTS {
        let ran = ended(&mut calls.native_of(target), &calls.above);
        assert_eq!(ran, gave(7, "1.50 -3 0.5\n", ""), "{target}");
    }
}

/// A library of C beside the executable runs as in a program of C: it is set up before `main`, its arguments
/// are where it looks, each thread has an `errno` and an allocator's cache of its own, and what it printed
/// to a pipe is written at the end.
fn a_library_of_c_runs_as_in_a_program_of_c(asked: Compiler) {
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

fn main{Out}() {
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
unsafe extern \"PATH\" fn foo_find(from: *mut i32, count: i32, wanted: i32) -> Option<*mut i32>
unsafe extern \"PATH\" fn foo_nulls(a: Option<*i32>, b: Option<*i32>, count: i32, ...) -> i32
unsafe extern \"PATH\" fn foo_links(at: Option<*Link>) -> i32
unsafe extern \"PATH\" fn foo_more()
unsafe extern \"PATH\" mut foo_count: i32
unsafe extern \"PATH\" let foo_at: *mut i32
unsafe extern \"PATH\" let foo_half: f64
unsafe extern \"PATH\" let foo_first: Link
unsafe extern \"PATH\" let foo_name: Array<u8, 4>

@layout(c)
struct Link { value: i8, next: Option<*Link>, more: i16 }

fn main{Out, Threads}() -> u8 {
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
        let (there:, none:): (there: Option<*i32>, none: Option<*i32>) = (there: Some(at), none: None)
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
        let group = &asked.place("library_of_c");
        let program = Program::of_case(
            group,
            "app",
            &format!("//- package.hon\n{MANIFEST}//- src/main.hype\n{OF_WINDOWS}"),
        );
        program.build(asked);
        let ran = ended(&mut program.native(), &program.above);
        assert_eq!(transcript(ran), "16384 32768\n--- status 0\n");
        return;
    }
    // Of the nulls `b` is the second and `None` the fourth: 10 and 1000. 1 and 2, then 3 and 4: 12 * 100 + 34.
    // 5 * 0.5 + (1 + 2 + 3 + 4 + 5), then -1 + 20 - 300 + 4000 + 26 + 90000 - 700000 + 3000000.
    let expected =
        "42\n17.5\n2393745\n0\n60 true\n1010\n1234 0\n8 18\n40 0.5 2 3 99\nsaid 5\nended\n";
    runs_with(asked, "library_of_c", LIBRARY, PROGRAM, 3, expected);
}

/// Functions of the program that C calls: each argument comes as C passes it, on a register or on the stack
/// and with nothing said of the bits above a narrow one, and what C keeps in registers is there after. A narrow result fills
/// its register, which [Apple's rules](https://developer.apple.com/documentation/xcode/writing-arm64-code-for-apple-platforms) have a caller count on.
fn a_library_of_c_calls_functions_of_the_program(asked: Compiler) {
    const LIBRARY: &str = "\
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

int64_t foo_wide(int64_t (*f)(int8_t, uint16_t, int32_t, bool, float, double, int64_t, uint8_t, int16_t, bool, float,
                              double, double, double, double, double, double, uint8_t, float, int32_t, double)) {
    return f(-3, 65535, -100000, true, 1.5f, 2.5, 1LL << 40, 200, -300, false, 0.25f, 1, 2, 3, 4, 5, 6, 7, 8.5f, -9, 10);
}

int foo_narrow(int8_t (*f)(int8_t), int x) { return f((int8_t)x); }

int foo_flag(bool (*f)(double), double x) { return f(x) ? 10 : 20; }

double foo_single(float (*f)(float, void *), float x, void *p) { return (double)f(x, p) * 2; }

double foo_kept(double (*f)(double, int64_t), const double *x, const int64_t *n) {
    double a = x[0], b = x[1], c = x[2], d = x[3], e = x[4], g = x[5], h = x[6], i = x[7], j = x[8], k = x[9];
    int64_t p = n[0], q = n[1], r = n[2], s = n[3], t = n[4], u = n[5], v = n[6];
    double sum = 0;
    for (int nth = 0; nth < 3; nth++) {
        sum += f(a, p);
        a += b * 2; b += c * 2; c += d * 2; d += e * 2; e += g * 2; g += h * 2; h += i * 2; i += j * 2; j += k * 2; k += a;
        p += q; q += r; r += s; s += t; t += u; u += v; v += p;
    }
    return sum + a + b + c + d + e + g + h + i + j + k + (double)(p + q * 3 + r * 5 + s * 7 + t * 11 + u * 13 + v * 17);
}

struct hooks { void (*notify)(void *, int32_t); void *data; };

void foo_fire(const struct hooks *hooks, int32_t count) {
    for (int32_t i = 0; i < count; i++) {
        if (hooks->notify != NULL) hooks->notify(hooks->data, i);
    }
}

static int32_t twice(int32_t x) { return 2 * x; }

int32_t (*foo_pick(bool some))(int32_t) { return some ? twice : NULL; }

__attribute__((noinline)) static void fill_stack(void) {
    volatile uint8_t bytes[4096];
    for (int i = 0; i < 4096; i++) bytes[i] = 0xff;
}

int foo_whole(bool (*flag)(double), int8_t (*narrow)(int8_t)) {
    fill_stack();
    uint32_t is_big = ((uint32_t (*)(double))flag)(1000);
    fill_stack();
    int32_t negated = ((int32_t (*)(int8_t))narrow)(5);
    return is_big == 1 && negated == -5;
}
";
    /// The same for Windows, whose machine has no `cc`.
    const LIBRARY_OF_WINDOWS: &str = "\
#![crate_type = \"cdylib\"]
#![allow(improper_ctypes_definitions)]
use std::ffi::c_void;

type Wide = extern \"C\" fn(
    i8, u16, i32, bool, f32, f64, i64, u8, i16, bool, f32, f64, f64, f64, f64, f64, f64, u8, f32, i32, f64,
) -> i64;

#[no_mangle]
pub extern \"C\" fn foo_wide(f: Wide) -> i64 {
    f(-3, 65535, -100000, true, 1.5, 2.5, 1 << 40, 200, -300, false, 0.25, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7, 8.5, -9, 10.0)
}

#[no_mangle]
pub extern \"C\" fn foo_narrow(f: extern \"C\" fn(i32) -> i32, x: i32) -> i32 {
    // Of a function that takes and returns an `i8`: the bits above it are left as they are.
    f(x) as i8 as i32
}

#[no_mangle]
pub extern \"C\" fn foo_flag(f: extern \"C\" fn(f64) -> bool, x: f64) -> i32 {
    if f(x) { 10 } else { 20 }
}

#[no_mangle]
pub extern \"C\" fn foo_single(f: extern \"C\" fn(f32, *mut c_void) -> f32, x: f32, p: *mut c_void) -> f64 {
    f64::from(f(x, p)) * 2.0
}

#[no_mangle]
pub unsafe extern \"C\" fn foo_kept(f: extern \"C\" fn(f64, i64) -> f64, x: *const f64, n: *const i64) -> f64 {
    let [mut a, mut b, mut c, mut d, mut e, mut g, mut h, mut i, mut j, mut k] = *x.cast::<[f64; 10]>();
    let [mut p, mut q, mut r, mut s, mut t, mut u, mut v] = *n.cast::<[i64; 7]>();
    let mut sum = 0.0;
    for _ in 0..3 {
        sum += f(a, p);
        a += b * 2.0; b += c * 2.0; c += d * 2.0; d += e * 2.0; e += g * 2.0;
        g += h * 2.0; h += i * 2.0; i += j * 2.0; j += k * 2.0; k += a;
        p += q; q += r; r += s; s += t; t += u; u += v; v += p;
    }
    sum + a + b + c + d + e + g + h + i + j + k + (p + q * 3 + r * 5 + s * 7 + t * 11 + u * 13 + v * 17) as f64
}

#[repr(C)]
pub struct Hooks { notify: Option<extern \"C\" fn(*mut c_void, i32)>, data: *mut c_void }

#[no_mangle]
pub extern \"C\" fn foo_fire(hooks: &Hooks, count: i32) {
    for i in 0..count {
        if let Some(notify) = hooks.notify { notify(hooks.data, i) }
    }
}

extern \"C\" fn twice(x: i32) -> i32 { 2 * x }

#[inline(never)]
fn fill_stack() { std::hint::black_box([0xff_u8; 4096]); }

#[no_mangle]
pub extern \"C\" fn foo_whole(flag: extern \"C\" fn(f64) -> u32, narrow: extern \"C\" fn(i8) -> i32) -> i32 {
    fill_stack();
    let is_big = flag(1000.0);
    fill_stack();
    let negated = narrow(5);
    i32::from(is_big == 1 && negated == -5)
}

#[no_mangle]
pub extern \"C\" fn foo_pick(some: bool) -> Option<extern \"C\" fn(i32) -> i32> { some.then_some(twice) }
";
    const PROGRAM: &str = "\
use core.mem.size_of
use core.panic.assert
use core.simd.Simd
use std.out.Out

comptime Wide = extern fn(i8, u16, i32, bool, f32, f64, i64, u8, i16, bool, f32, f64, f64, f64, f64, f64, f64, u8, f32, i32, f64) -> i64

unsafe extern \"LIBC\" fn qsort(base: *mut u8, count: usize, size: usize, order: extern fn(*u8, *u8) -> i32)
unsafe extern \"PATH\" fn foo_wide(f: Wide) -> i64
unsafe extern \"PATH\" fn foo_narrow(f: extern fn(i8) -> i8, x: i32) -> i32
unsafe extern \"PATH\" fn foo_flag(f: extern fn(f64) -> bool, x: f64) -> i32
unsafe extern \"PATH\" fn foo_single(f: extern fn(f32, *mut i32) -> f32, x: f32, p: *mut i32) -> f64
unsafe extern \"PATH\" fn foo_kept(f: extern fn(f64, i64) -> f64, x: *f64, n: *i64) -> f64
unsafe extern \"PATH\" fn foo_fire(hooks: *Hooks, count: i32)
unsafe extern \"PATH\" fn foo_whole(flag: extern fn(f64) -> bool, narrow: extern fn(i8) -> i8) -> i32
unsafe extern \"PATH\" fn foo_pick(some: bool) -> Option<extern fn(i32) -> i32>

@layout(c)
struct Hooks { notify: Option<extern fn(*mut i32, i32)>, data: *mut i32 }

struct Person { name: &Str, age: i32 }

unsafe extern fn by_age(a: *u8, b: *u8) -> i32 {
    let a: *Person = a.cast()
    let b: *Person = b.cast()
    unsafe { (*a).age - (*b).age }
}

extern fn wide(a: i8, b: u16, c: i32, d: bool, e: f32, f: f64, g: i64, h: u8, i: i16, j: bool, k: f32, l: f64, m: f64, n: f64, o: f64, p: f64, q: f64, r: u8, s: f32, t: i32, u: f64) -> i64 {
    assert(a == -3 && b == 65535 && c == -100_000 && d && e == 1.5 && f == 2.5)
    assert(g == 1 << 40 && h == 200 && i == -300 && !j && k == 0.25)
    assert(l == 1.0 && m == 2.0 && n == 3.0 && o == 4.0 && p == 5.0 && q == 6.0)
    assert(r == 7 && s == 8.5 && t == -9 && u == 10.0)
    i64.from(a) + i64.from(c) + i64.from(i) + i64.from(t)
}

extern fn negated(x: i8) -> i8 { 0_i8.wrapping_sub(x) }

extern fn is_big(x: f64) -> bool { x > 100.0 }

unsafe extern fn halved(x: f32, count: *mut i32) -> f32 {
    unsafe { *count += 1 }
    x / 2.0
}

unsafe extern fn noted(all: *mut i32, n: i32) {
    unsafe { *all = *all * 10 + n }
}

// `2 * x + n`, with more floats and integers live at once than any system has registers its callee keeps, and a call
// that loses them.
extern fn mixed(x: f64, n: i64) -> f64 {
    mut floats: Array<f64, 24> = Array.filled(x)
    mut ints: Array<i64, 24> = Array.filled(n)
    let (a:, b:, c:, d:, e:, f:, g:, h:) = (a: x * 1.0, b: x * 2.0, c: x * 3.0, d: x * 4.0, e: x * 5.0, f: x * 6.0, g: x * 7.0, h: x * 8.0)
    let (i:, j:, k:, l:, m:, o:, p:, q:) = (i: x + 1.0, j: x + 2.0, k: x + 3.0, l: x + 4.0, m: x + 5.0, o: x + 6.0, p: x + 7.0, q: x + 8.0)
    let (r:, s:, t:, u:, v:, w:) = (r: n + 1, s: n + 2, t: n + 3, u: n + 4, v: n + 5, w: n + 6)
    spread(&mut floats, &mut ints)
    let none = a + b + c + d + e + f + g + h - x * 36.0 + (i + j + k + l + m + o + p + q) - (x * 8.0 + 36.0)
    none + x * 2.0 + f64.from(n) + f64.from(r + s + t + u + v + w - n * 6 - 21)
}

// The same with no call at all: a comparison of `u64` parts alone writes a register that C has back on Windows.
extern fn compared(x: f64, n: i64) -> f64 {
    let n = u64.wrapping_from(n)
    let a = Simd.of([n, 5])
    let b = Simd.of([5, n])
    let is_less = a.lt_each(b)
    let least = is_less.select(a, b).to_array()
    let greatest = is_less.select(b, a).to_array()
    x * 2.0 + f64.from(least[0].wrapping_add(greatest[1]).wrapping_sub(5))
}

@cold fn spread(floats: &mut [f64], ints: &mut [i64]) {
    for x in floats { *x = *x * 2.0 + 1.0 }
    for n in ints { *n = *n * 3 + 1 }
}

fn main{Out}() -> u8 {
    mut people = [Person(name: \"c\", age: 30), Person(name: \"a\", age: 10), Person(name: \"b\", age: 20)]
    unsafe {
        qsort(people.as_mut_slice().as_mut_ptr().cast(), 3, size_of<Person>(), by_age)
        Out.print(\"${people[0].name}${people[1].name}${people[2].name}\")
        // Called by C, and by the program as C's functions are.
        Out.print(foo_wide(wide))
        Out.print(wide(-3, 65535, -100_000, true, 1.5, 2.5, 1 << 40, 200, -300, false, 0.25, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7, 8.5, -9, 10.0))
        // The low byte is 0x80, -128, whose negation is itself.
        Out.print(\"${foo_narrow(negated, 5)} ${foo_narrow(negated, 0x1234_5680)} ${negated(7)}\")
        Out.print(\"${foo_flag(is_big, 1000.0)} ${foo_flag(is_big, 1.0)} ${foo_whole(is_big, negated)}\")
        mut count = 0_i32
        Out.print(\"${foo_single(halved, 3.0, &mut count)} ${count}\")
        let floats = [1.0_f64, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]
        let ints = [1_i64, 2, 3, 4, 5, 6, 7]
        Out.print(foo_kept(mixed, floats.as_slice().as_ptr(), ints.as_slice().as_ptr()))
        Out.print(foo_kept(compared, floats.as_slice().as_ptr(), ints.as_slice().as_ptr()))
        mut all = 0_i32
        foo_fire(&Hooks(notify: Some(noted), data: &mut all), 5)
        foo_fire(&Hooks(notify: None, data: &mut all), 5)
        Out.print(\"${all} ${size_of<Option<extern fn()>>()}\")
        let twice = foo_pick(true) else { return 1 }
        Out.print(\"${twice(21)} ${foo_pick(false) is None}\")
        let own: extern fn(i8) -> i8 = negated
        Out.print(own(3))
    }
    0
}
";
    // -3 - 100000 - 300 - 9, and what the arithmetic of `foo_kept` gives with 2 * x + n for each of its functions.
    let expected =
        "abc\n-100312\n-100312\n-5 -128 -7\n10 20 1\n3.0 1\n3938.0\n3938.0\n1234 8\n42 true\n-3\n";
    let library = if *HOST == WINDOWS {
        LIBRARY_OF_WINDOWS
    } else {
        LIBRARY
    };
    runs_with(asked, "called_by_c", library, PROGRAM, 0, expected);
}

/// Structs made at random go to a library and back, and to the program from it.
fn a_library_of_c_takes_structs_by_value(asked: Compiler) {
    let calls = RandomCalls::of(1);
    let library = if *HOST == WINDOWS {
        &calls.in_rust
    } else {
        &calls.in_c
    };
    runs_with(asked, "structs_of_c", library, &calls.program, 0, "ended\n");
}

/// Runs a program with a library built beside it, on each target that runs here: `PATH` in it is where the
/// library is and `LIBC` the system's. `library` is in C, and in Rust on Windows.
fn runs_with(
    asked: Compiler,
    group: &str,
    library: &str,
    program: &str,
    status: i32,
    expected: &str,
) {
    let (path, libc) = if *HOST == WINDOWS {
        ("foo.dll", "msvcrt.dll")
    } else if HOST.ends_with("macos") {
        (
            "@executable_path/libfoo.dylib",
            "/usr/lib/libSystem.B.dylib",
        )
    } else {
        ("$ORIGIN/libfoo.so", "libc.so.6")
    };
    let group = &asked.place(group);
    let program = program.replace("PATH", path).replace("LIBC", libc);
    let text = format!("//- package.hon\n{MANIFEST}//- src/main.hype\n{program}");
    let program = Program::of_case(group, "app", &text);
    let hosts = if LINUX_HOSTS.is_empty() {
        &[*HOST][..]
    } else {
        &LINUX_HOSTS
    };
    for target in hosts {
        let built = program.build_for(asked, target);
        assert_eq!(transcript(built), "--- status 0\n");

        let executable = program.executable(target);
        let folder = executable.parent().unwrap();
        let file = path.rsplit('/').next().unwrap();
        let mut compiler = if *HOST == WINDOWS {
            fs::write(folder.join("foo.rs"), library).unwrap();
            let mut rustc = Command::new("rustc");
            rustc.args(["-O", "-o", file, "foo.rs"]);
            rustc
        } else {
            fs::write(folder.join("foo.c"), library).unwrap();
            let is_musl = target.ends_with("-musl");
            let mut cc = Command::new(if is_musl { "musl-gcc" } else { "cc" });
            cc.args(["-O2", "-shared", "-fPIC", "-o", file, "foo.c"]);
            cc
        };
        assert_eq!(transcript(ended(&mut compiler, folder)), "--- status 0\n");

        let ran = ended(&mut program.native_of(target), &program.above);
        assert_eq!(ran, gave(status, expected, ""), "{target}");
    }
}
