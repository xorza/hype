cmake_minimum_required(VERSION 4.5)
set(cases "${CMAKE_CURRENT_LIST_DIR}/../../../tests/cases")
set(work "${CMAKE_CURRENT_BINARY_DIR}/programs/${suite}.${name}")
# What an earlier run left there is of another test.
file(REMOVE_RECURSE "${work}")
file(MAKE_DIRECTORY "${work}/src")

function(expect result stdout stderr)
    execute_process(COMMAND ${ARGN} WORKING_DIRECTORY "${work}" TIMEOUT "${limit}"
        RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
    if(NOT status STREQUAL result OR NOT out STREQUAL stdout OR NOT err STREQUAL stderr)
        message(FATAL_ERROR
            "${ARGN} expected exit ${result}, stdout [${stdout}], stderr [${stderr}]\n"
            "received exit ${status}, stdout [${out}], stderr [${err}]")
    endif()
endfunction()

function(run_both status err)
    expect("${status}" "" "${err}" "${interpreter}" --target aarch64-linux)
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

# Writes the one module of a case to the package at hand, with a manifest of its own.
function(take case manifest)
    execute_process(COMMAND "${fixture}" "${cases}/${case}.hype" "${work}" "${cases}/../.." COMMAND_ERROR_IS_FATAL ANY)
    file(WRITE "${work}/package.hon" "${manifest}")
endfunction()

if(name STREQUAL "lowering")
    set(manifest "Package(name: \"corpus.answer\")\n")
    foreach(case IN ITEMS mir/loops mir/branches mir/defer mir/structs check/statements)
        take("${case}" "${manifest}")
        run_both(0 "")
    endforeach()
    foreach(case IN ITEMS check/empty check/control check/operators check/tuples mir/straight)
        take("${case}" "${manifest}")
        expect(1 "" "src/main.hype: error: no `fn main`\n" "${compiler}" build)
    endforeach()
    return()
endif()

set(manifest "Package(name: \"corpus.programs\", executable: \"answer\")\n")
file(WRITE "${work}/package.hon" "${manifest}")
if(name STREQUAL "images")
    take(run/borrowed_slices "${manifest}")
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
                header(16 0300b700)
            else()
                header(16 03003e00)
            endif()
        endif()
    endforeach()
    return()
endif()

if(name STREQUAL "packages")
    expect(0 "" "" "${compiler}" check "${cases}/packages/clean")
    expect(21 "" "" "${interpreter}" "${cases}/packages/own_core" -- --target unused)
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
    expect(1 "" "src/main.hype:1:23: error: the interpreter's stack is full: 8 MiB\n" "${interpreter}")
    file(WRITE "${work}/src/main.hype" "fn main() -> u8 { 256 }\n")
    expect(1 "" "src/main.hype:1:19: error: this number does not fit `u8`\nfn main() -> u8 { 256 }\n                  ^^^\n" "${compiler}" check)
    file(WRITE "${work}/src/main.hype" "fn start() { }\n")
    expect(1 "" [=[package.hon:1:46: error: this names the executable of a program, and the package has no `fn main`
Package(name: "corpus.programs", executable: "answer")
                                             ^^^^^^^^
]=] "${compiler}" check)
    file(WRITE "${work}/package.hon" "Package(\n    name: \"corpus.programs\",\n    has_unsafe: maybe,\n)\n")
    expect(1 "" "package.hon:3:17: error: expected `true` or `false`\n    has_unsafe: maybe,\n                ^^^^^\n" "${compiler}" check)
    file(WRITE "${work}/package.hon" "Package(name: \"corpus.programs\", dependencies: (again: Path(\".\")))\n")
    expect(1 "" "package.hon: error: the package depends on itself: . -> .\n" "${compiler}" check)
    file(REMOVE "${work}/package.hon")
    expect(1 "" "package.hon: error: no such file or folder\n" "${compiler}" check)
    set(old "a manifest is a `package.hon` or a `workspace.hon`, as `Package(name: \"mona.game\")` or `Workspace(members: (game: \"game\"))`")
    foreach(name IN ITEMS workspace.hype package.hype)
        file(WRITE "${work}/${name}" "")
        expect(1 "" "${name}: error: ${old}\n" "${compiler}" check)
    endforeach()
    file(WRITE "${work}/package.hon" "Package(name: \"corpus.answer\", has_unsafe: true)\n")
    file(WRITE "${work}/src/main.hype" "unsafe extern fn tell()\nfn unused() { unsafe { tell() } }\nfn main() { }\n")
    run_both(0 "")
    file(WRITE "${work}/src/main.hype" "unsafe extern fn tell()\nfn main() { unsafe { tell() } }\n")
    expect(1 "" "src/main.hype:1:18: error: an external function names its library on Linux, as `extern \"libc.so.6\"`, and `tell` names none\nunsafe extern fn tell()\n                 ^^^^\n" "${compiler}" build --target x86_64-linux)
    expect(1 "" "error: the interpreter has no external function `tell` of these types\n" "${interpreter}")
    file(WRITE "${work}/src/main.hype" "unsafe extern fn main()\n")
    expect(1 "" "src/main.hype: error: no `fn main`\n" "${interpreter}")
elseif(name STREQUAL "paths")
    file(WRITE "${work}/lib/package.hon" "Package(name: \"corpus.lib\")\n")
    file(WRITE "${work}/lib/src/numbers.hype" "export fn one() -> i32 { 1 }\n")
    file(WRITE "${work}/package.hon" "Package(name: \"corpus.programs\", dependencies: (lib: Path(\"${work}/lib\")))\n")
    file(WRITE "${work}/src/main.hype" "use lib.numbers.one\nfn main() { let _ = one() }\n")
    expect(0 "" "" "${compiler}" check --target x86_64-linux)
    # A share holds no folder above it to look for a workspace in.
    string(REGEX REPLACE "^([A-Za-z]):" "//localhost/\\1$" shared "${work}/lib")
    if(shared MATCHES "^//" AND EXISTS "${shared}/package.hon")
        expect(0 "" "" "${compiler}" check --target x86_64-linux "${shared}")
    endif()
elseif(name STREQUAL "stack_guard")
    # What lies below the page that guards a thread's stack is mapped, so a frame that steps over the
    # page writes there and nothing tells.
    file(WRITE "${work}/package.hon" "Package(name: \"corpus.programs\", executable: \"answer\", has_unsafe: true, allow_unsafe: [\"hype.std\"], dependencies: (std: Path(\"${CMAKE_CURRENT_LIST_DIR}/../../../library/std\")))\n")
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

fn map_below(start: usize, end: usize) {
    if start < end {
        // MAP_FIXED_NOREPLACE keeps the test from replacing an unrelated mapping.
        let placed = unsafe { syscall(9, start, end - start, 3, 0x10_0022, !0_usize, 0) }
        assert(placed == isize.wrapping_from(start))
    }
}

fn down{Out}(guard: usize, n: u64) -> u64 {
    if here() < guard {
        Out.print("below the guard page with no fault")
        return 0
    }
    let rest = down(guard, n + 1)
    let room: Array<u64, WORDS> = Array.filled(rest)
    room[usize.from(n % 8192)]
}

fn main{Out, Threads}() {
    let first = here()
    Threads.run(2, |_| {
        let top = (here() + PAGE - 1) / PAGE * PAGE
        // The first thread, whose stack has no such page, waits for the other to end the program.
        while max(first, top) - min(first, top) < PAGE * 2 && here() != 0 { }
        let guard = top - STACK - PAGE
        // The alternate signal stack may already occupy part of this range.
        mut stack = [0_usize, 0, 0]
        let at: *mut usize = &mut stack[0]
        assert(unsafe { syscall(131, 0, at.address(), 0, 0, 0, 0) } == 0)
        map_below(guard - BELOW, min(guard, stack[0]))
        map_below(max(guard - BELOW, stack[0] + stack[2]), guard)
        down(guard, 0).drop()
        // `exit_group`.
        unsafe { syscall(231, 0, 0, 0, 0, 0, 0) }.drop()
    })
}
]=] program @ONLY)
        file(WRITE "${work}/src/main.hype" "${program}")
        expect(0 "" "" "${compiler}" build)
        expect(101 "" "panic: out of stack\n" "${work}/build/${host}/answer")
    endforeach()
else()
    message(FATAL_ERROR "Unknown compiler test")
endif()
