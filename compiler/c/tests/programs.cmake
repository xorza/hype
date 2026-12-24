cmake_minimum_required(VERSION 4.5)
set(cases "${CMAKE_CURRENT_LIST_DIR}/../../../tests")
set(work "${CMAKE_CURRENT_BINARY_DIR}/programs")
file(MAKE_DIRECTORY "${work}/src")
file(WRITE "${work}/package.hype" "name = \"corpus.programs\"\nexecutable = \"answer\"\n")

function(expect result stdout stderr)
    execute_process(COMMAND ${ARGN} WORKING_DIRECTORY "${work}" TIMEOUT 3
        RESULT_VARIABLE status OUTPUT_VARIABLE out ERROR_VARIABLE err)
    if(NOT status STREQUAL result OR NOT out STREQUAL stdout OR NOT err STREQUAL stderr)
        message(FATAL_ERROR
            "${ARGN} expected exit ${result}, stdout [${stdout}], stderr [${stderr}]\n"
            "received exit ${status}, stdout [${out}], stderr [${err}]")
    endif()
endfunction()

function(run_both status err)
    expect("${status}" "" "${err}" "${compiler}" interpret --target aarch64-linux)
    expect(0 "" "" "${compiler}" build --target x86_64-linux)
    if(native)
        expect("${status}" "" "${err}" "${work}/build/x86_64-linux/answer")
    endif()
endfunction()

foreach(name IN ITEMS empty control err_loops err_defer branches loops)
    if(name STREQUAL "branches" OR name STREQUAL "loops")
        set(suite mir)
        set(dump mir)
    else()
        set(suite check)
        set(dump hir)
    endif()
    file(COPY_FILE "${cases}/${suite}/${name}.hype" "${work}/src/main.hype")
    if(name MATCHES "^err_")
        file(READ "${cases}/check/${name}.err" expected)
        expect(1 "" "${expected}" "${compiler}" check --dump hir)
    else()
        file(READ "${cases}/${suite}/${name}.${dump}" expected)
        expect(0 "${expected}" "" "${compiler}" check --dump "${dump}")
        if(suite STREQUAL "mir")
            run_both(0 "")
        else()
            expect(1 "" "src/main.hype: error: no `fn main`\n" "${compiler}" build)
        endif()
    endif()
endforeach()

expect(0 "" "" "${compiler}" check "${cases}/packages/clean")
expect(21 "" "" "${compiler}" interpret "${cases}/packages/own_core" -- --target unused)
expect(0 "" "" "${compiler}" build "${cases}/packages/own_core/app" --target x86_64-linux --output bin/app)
if(native)
    expect(21 "" "" "${work}/bin/app")
endif()

file(WRITE "${work}/src/main.hype" [=[
fn fib(n: u8) -> u8 {
    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}
fn main() -> u8 {
    if false && 1_u8 / 0 == 0 { return 1 }
    if -128_i8 % -1 != 0 { return 2 }
    if -4_i7 >> 1 != -2 { return 3 }
    if 64_u7 << 1 != 0 { return 4 }
    if 18446744073709551615_u64 < 2 { return 5 }
    if (3_u8 | 8) ^ 1 != 10 { return 6 }
    if !0_u7 != 127 { return 7 }
    fib(10)
}
]=])
run_both(55 "")

foreach(expr IN ITEMS "127_u7 + 1" "0_u64 - 1" "9223372036854775807_i64 + 1"
        "-9223372036854775808_i64 / -1" "18446744073709551615_u64 * 2"
        "2147483648_i33 * 2" "1_u8 << 8" "1_i64 >> -1" "1_i8 / 0" "1_u64 % 0")
    file(WRITE "${work}/src/main.hype" "fn main() {\n    (${expr}).drop()\n}\n")
    if(expr MATCHES "[/%] 0$")
        set(message "division by zero")
    else()
        set(message "integer overflow")
    endif()
    run_both(101 "src/main.hype:2:6: panic: ${message}\n")
endforeach()

file(WRITE "${work}/src/main.hype" "fn f(n: i64) -> i64 { f(n + 1) }\nfn main() { f(0).drop() }\n")
expect(1 "" "src/main.hype:1:23: error: the interpreter's stack is full: 8 MiB\n" "${compiler}" interpret)
file(WRITE "${work}/src/main.hype" "fn main() -> u8 { 256 }\n")
expect(1 "" "src/main.hype:1:19: error: this number does not fit `u8`\nfn main() -> u8 { 256 }\n                  ^^^\n" "${compiler}" check)
file(WRITE "${work}/package.hype" "name = \"corpus.programs\"\nunsafe = maybe\n")
expect(1 "" "package.hype:2:10: error: expected `true` or `false`\nunsafe = maybe\n         ^^^^^\n" "${compiler}" check)
file(WRITE "${work}/package.hype" "name = \"corpus.programs\"\ndependencies = (again: (path: \".\"))\n")
expect(1 "" "package.hype: error: the package depends on itself: . -> .\n" "${compiler}" check)
