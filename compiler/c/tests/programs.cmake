cmake_minimum_required(VERSION 4.5)
set(cases "${CMAKE_CURRENT_LIST_DIR}/../../../tests")
set(work "${CMAKE_CURRENT_BINARY_DIR}/programs/${suite}.${name}")
file(MAKE_DIRECTORY "${work}/src")

function(expect result stdout stderr)
    execute_process(COMMAND ${ARGN} WORKING_DIRECTORY "${work}" TIMEOUT 30
        RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
    if(NOT status STREQUAL result OR NOT out STREQUAL stdout OR NOT err STREQUAL stderr)
        message(FATAL_ERROR
            "${ARGN} expected exit ${result}, stdout [${stdout}], stderr [${stderr}]\n"
            "received exit ${status}, stdout [${out}], stderr [${err}]")
    endif()
endfunction()

function(run_both status err)
    expect("${status}" "" "${err}" "${compiler}" interpret --target aarch64-linux)
    if(native)
        expect(0 "" "" "${compiler}" build --target "${host}")
        set(path "${work}/build/${host}/answer")
        if(host STREQUAL "x86_64-windows")
            string(APPEND path ".exe")
        endif()
        expect("${status}" "" "${err}" "${path}")
    else()
        expect(0 "" "" "${compiler}" build --target x86_64-linux)
    endif()
endfunction()

if(name STREQUAL "lowering")
    file(WRITE "${work}/package.hype" "name = \"corpus.answer\"\n")
    foreach(case IN ITEMS mir/loops mir/branches mir/defer mir/structs check/statements)
        file(COPY_FILE "${cases}/${case}.hype" "${work}/src/main.hype")
        run_both(0 "")
    endforeach()
    foreach(case IN ITEMS check/empty check/control check/operators check/tuples mir/straight)
        file(COPY_FILE "${cases}/${case}.hype" "${work}/src/main.hype")
        expect(1 "" "src/main.hype: error: no `fn main`\n" "${compiler}" build)
    endforeach()
    return()
endif()

file(WRITE "${work}/package.hype" "name = \"corpus.programs\"\nexecutable = \"answer\"\n")
if(name STREQUAL "images")
    file(COPY_FILE "${cases}/run/borrowed_slices.hype" "${work}/src/main.hype")
    function(header at expected)
        string(LENGTH "${expected}" digits)
        math(EXPR size "${digits} / 2")
        file(READ "${image}" actual OFFSET ${at} LIMIT ${size} HEX)
        if(NOT actual STREQUAL expected)
            message(FATAL_ERROR "${target} at offset ${at} expected ${expected}, found ${actual}")
        endif()
    endfunction()
    foreach(target IN ITEMS aarch64-linux aarch64-macos x86_64-linux x86_64-windows)
        set(image "${work}/bin/${target}")
        expect(0 "" "" "${compiler}" build --target "${target}" --output "${image}")
        if(target STREQUAL "x86_64-windows")
            header(0 4d5a)
            header(60 40000000504500006486)
            header(88 0b02)
        elseif(target STREQUAL "aarch64-macos")
            header(0 cffaedfe0c0000010000000002000000)
            if(APPLE)
                expect(0 "" "" codesign --verify --strict "${image}")
            endif()
        else()
            header(0 7f454c46020101)
            if(target STREQUAL "aarch64-linux")
                header(16 0200b700)
            else()
                header(16 02003e00)
            endif()
        endif()
    endforeach()
    return()
endif()

if(name STREQUAL "packages")
    expect(0 "" "" "${compiler}" check "${cases}/packages/clean")
    expect(21 "" "" "${compiler}" interpret "${cases}/packages/own_core" -- --target unused)
    if(native)
        set(binary "bin/δ path/app")
        if(host STREQUAL "x86_64-windows")
            string(APPEND binary ".exe")
        endif()
        expect(0 "" "" "${compiler}" build "${cases}/packages/own_core/app" --target "${host}" --output "${binary}")
        expect(21 "" "" "${work}/${binary}")
    else()
        expect(0 "" "" "${compiler}" build "${cases}/packages/own_core/app" --target x86_64-linux --output bin/app)
    endif()

    file(WRITE "${work}/src/main.hype" "fn f(n: i64) -> i64 { f(n + 1) }\nfn main() { f(0).drop() }\n")
    expect(1 "" "src/main.hype:1:23: error: the interpreter's stack is full: 8 MiB\n" "${compiler}" interpret)
    file(WRITE "${work}/src/main.hype" "fn main() -> u8 { 256 }\n")
    expect(1 "" "src/main.hype:1:19: error: this number does not fit `u8`\nfn main() -> u8 { 256 }\n                  ^^^\n" "${compiler}" check)
    file(WRITE "${work}/src/main.hype" "fn start() { }\n")
    expect(1 "" [=[package.hype:2:14: error: this names the executable of a program, and the package has no `fn main`
executable = "answer"
             ^^^^^^^^
]=] "${compiler}" check)
    file(WRITE "${work}/package.hype" "name = \"corpus.programs\"\nunsafe = maybe\n")
    expect(1 "" "package.hype:2:10: error: expected `true` or `false`\nunsafe = maybe\n         ^^^^^\n" "${compiler}" check)
    file(WRITE "${work}/package.hype" "name = \"corpus.programs\"\ndependencies = (again: (path: \".\"))\n")
    expect(1 "" "package.hype: error: the package depends on itself: . -> .\n" "${compiler}" check)
    file(WRITE "${work}/package.hype" "name = \"corpus.answer\"\nunsafe = true\n")
    file(WRITE "${work}/src/main.hype" "unsafe extern fn tell()\nfn unused() { unsafe { tell() } }\nfn main() { }\n")
    run_both(0 "")
    file(WRITE "${work}/src/main.hype" "unsafe extern fn tell()\nfn main() { unsafe { tell() } }\n")
    expect(1 "" "src/main.hype:1:18: error: an external function names its library on Linux, as `extern \"libc.so.6\"`, and `tell` names none\nunsafe extern fn tell()\n                 ^^^^\n" "${compiler}" build --target x86_64-linux)
    expect(1 "" "error: the interpreter has no external function `tell` of these types\n" "${compiler}" interpret)
    file(WRITE "${work}/src/main.hype" "unsafe extern fn main()\n")
    expect(1 "" "src/main.hype: error: no `fn main`\n" "${compiler}" interpret)
elseif(name STREQUAL "paths")
    file(WRITE "${work}/lib/package.hype" "name = \"corpus.lib\"\n")
    file(WRITE "${work}/lib/src/numbers.hype" "export fn one() -> i32 { 1 }\n")
    file(WRITE "${work}/package.hype" "name = \"corpus.programs\"\ndependencies = (lib: (path: \"${work}/lib\"))\n")
    file(WRITE "${work}/src/main.hype" "use lib.numbers.one\nfn main() { let _ = one() }\n")
    expect(0 "" "" "${compiler}" check --target x86_64-linux)
    # A share holds no folder above it to look for a workspace in.
    string(REGEX REPLACE "^([A-Za-z]):" "//localhost/\\1$" shared "${work}/lib")
    if(shared MATCHES "^//" AND EXISTS "${shared}/package.hype")
        expect(0 "" "" "${compiler}" check --target x86_64-linux "${shared}")
    endif()
elseif(name STREQUAL "stack_guard")
    # What lies below the page that guards a thread's stack is mapped, so a frame that steps over the
    # page writes there and nothing tells.
    if(NOT host STREQUAL "x86_64-linux")
        cmake_language(EXIT 77)
    endif()
    file(WRITE "${work}/package.hype" "name = \"corpus.programs\"\nexecutable = \"answer\"\nunsafe = true\nallow_unsafe = [\"hype.std\"]\ndependencies = (std: (path: \"${CMAKE_CURRENT_LIST_DIR}/../../../library/std\"))\n")
    foreach(words IN ITEMS 8192 12288 16384)
        string(CONFIGURE [=[
use core.cmp.{max, min}
use core.panic.assert
use std.out.Out
use std.threads.Threads

@intrinsic
unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> isize

comptime WORDS: usize = @words@
comptime PAGE: usize = 4096
// A thread of `std` has so much of a stack, and a page below it that nothing reads or writes.
comptime STACK: usize = 0x80_0000
comptime BELOW: usize = 0x40_0000

fn here() -> usize {
    mut byte = 0_u8
    let at: *mut u8 = &mut byte
    at.address()
}

fn down(guard: usize, n: u64) -> u64
        uses Out {
    if here() < guard {
        Out.print("below the guard page with no fault")
        return 0
    }
    let rest = down(guard, n + 1)
    let room: Array[u64, WORDS] = Array.filled(rest)
    room[usize.from(n % 8192)]
}

fn main() uses Out, Threads {
    let first = here()
    Threads.run(2, |_| {
        let top = (here() + PAGE - 1) / PAGE * PAGE
        // The first thread, whose stack has no such page, waits for the other to end the program.
        while max(first, top) - min(first, top) < PAGE * 2 && here() != 0 { }
        let guard = top - STACK - PAGE
        // `mmap`, to read and write, private, of no file, and nowhere that something lies.
        let placed = unsafe { syscall(9, guard - BELOW, BELOW, 3, 0x10_0022, !0_usize, 0) }
        assert(placed == isize.wrapping_from(guard - BELOW))
        down(guard, 0).drop()
        // `exit_group`.
        unsafe { syscall(231, 0, 0, 0, 0, 0, 0) }.drop()
    })
}
]=] program @ONLY)
        file(WRITE "${work}/src/main.hype" "${program}")
        expect(0 "" "" "${compiler}" build)
        expect("Segmentation fault" "" "" "${work}/build/${host}/answer")
    endforeach()
elseif(name STREQUAL "arrays")
    file(WRITE "${work}/src/main.hype" [=[
fn main() {
    mut long = [1_i64, 2, 3]
    mut short = [4_i64]
    mut xs: &mut [i64] = &mut long
    xs[2] = {
        xs = &mut short
        5
    }
}
]=])
    run_both(101 "src/main.hype:5:5: panic: index out of bounds\n")
    file(WRITE "${work}/src/main.hype" [=[
fn main() {
    let s = "aé"
    let r = &s[1..2]
}
]=])
    run_both(101 "src/main.hype:3:14: panic: not at a character's edge\n")
    file(WRITE "${work}/src/main.hype" [=[
fn main() {
    let a = [0_i8]
    let b = &a[..=0xffff_ffff_ffff_ffff]
}
]=])
    run_both(101 "src/main.hype:3:14: panic: slice bounds out of range\n")
elseif(name STREQUAL "tuples")
    file(WRITE "${work}/src/main.hype" [=[
fn main() {
    let t = (x: 1_u8, y: 2_u8)
    t.x.drop()
    let b = t
}
]=])
    expect(1 "" [=[src/main.hype:4:13: error: `t.x` was moved, and holds no value here
    let b = t
            ^
src/main.hype:3:5: note: moved here
    t.x.drop()
    ^^^
]=] "${compiler}" check)
    file(WRITE "${work}/src/main.hype" [=[
fn main() {
    let t = (x: 1_u8, y: 2_u8)
    let (x: a, y: a) = t
}
]=])
    expect(1 "" [=[src/main.hype:3:19: error: `a` is already declared
    let (x: a, y: a) = t
                  ^
src/main.hype:3:13: note: declared here
    let (x: a, y: a) = t
            ^
]=] "${compiler}" check)
    # A pair of two copies and the pair itself gives 2^(n+1) - 1 types at step n.
    # Step 16 crosses the limit. Step 17 must not repeat the error.
    string(REPEAT "    let t = (a: t, b: t)\n" 17 grow)
    file(WRITE "${work}/src/main.hype" "fn main() {\n    let t = 0_u8\n${grow}}\n")
    expect(1 "" [=[src/main.hype:18:13: error: the type of this is written with more than 65536 types or nested more than 512 deep
    let t = (a: t, b: t)
            ^^^^^^^^^^^^
]=] "${compiler}" check)
elseif(name STREQUAL "structs")
    file(WRITE "${work}/src/main.hype" [=[
struct Point { x: u8 }
fn main() {
    let a = Point(x: 1)
    let b = a
}
]=])
    expect(1 "" [=[src/main.hype:4:13: error: `Point` is not copyable: `.move()` gives it away
    let b = a
            ^
]=] "${compiler}" check)
    file(WRITE "${work}/src/main.hype" [=[
struct Point { x: u8 }
fn main() {
    mut p = Point(x: 1)
    p.drop()
    p.x = 4
}
]=])
    expect(1 "" [=[src/main.hype:5:5: error: `p` was moved, and holds no value here
    p.x = 4
    ^^^^^^^
src/main.hype:4:5: note: moved here
    p.drop()
    ^
]=] "${compiler}" check)
elseif(name STREQUAL "references")
    file(WRITE "${work}/src/main.hype" [=[
fn show(n: &i64) {}
fn bad(mut n: i64) {
    let r = &n
    n = 5
    show(r)
}
fn gone(x: i64) -> &i64 { &x }
fn main() { }
]=])
    expect(1 "" [=[src/main.hype:4:9: error: `n` is lent, and the loan is still used: this assigns to it
    n = 5
        ^
src/main.hype:3:13: note: lent here
    let r = &n
            ^^
src/main.hype:7:27: error: the result refers to `x`, which ends with the call
fn gone(x: i64) -> &i64 { &x }
                          ^^
src/main.hype:7:30: note: it ends here
fn gone(x: i64) -> &i64 { &x }
                             ^
]=] "${compiler}" check)
    file(WRITE "${work}/src/main.hype" [=[
fn pick(a: &u8, b: &u8) -> &u8 { a }
fn main() { }
]=])
    expect(1 "" [=[src/main.hype:1:28: error: the result may borrow from `a` or `b`: `from` after its type says which
fn pick(a: &u8, b: &u8) -> &u8 { a }
                           ^^^
src/main.hype:1:9: note: one that it may borrow from
fn pick(a: &u8, b: &u8) -> &u8 { a }
        ^
src/main.hype:1:17: note: one that it may borrow from
fn pick(a: &u8, b: &u8) -> &u8 { a }
                ^
]=] "${compiler}" check)
elseif(name STREQUAL "moves")
    file(WRITE "${work}/src/main.hype" [=[
fn main() {
    let n = 4_u8
    if true { n.drop() }
    n.drop()
    let a = 1_i8
    loop { a.move().drop() }
}
]=])
    expect(1 "" [=[src/main.hype:4:5: error: `n` was moved, and holds no value here
    n.drop()
    ^
src/main.hype:3:15: note: moved here
    if true { n.drop() }
              ^
src/main.hype:6:12: error: `a` was moved, and holds no value here
    loop { a.move().drop() }
           ^
src/main.hype:6:12: note: moved here, in an earlier turn of the loop
    loop { a.move().drop() }
           ^
]=] "${compiler}" check)
elseif(DEFINED expression)
    file(WRITE "${work}/src/main.hype" "fn main() {\n    (${expression}).drop()\n}\n")
    run_both(101 "src/main.hype:2:6: panic: ${reason}\n")
else()
    message(FATAL_ERROR "Unknown compiler test")
endif()
