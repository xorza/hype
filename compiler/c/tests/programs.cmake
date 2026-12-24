cmake_minimum_required(VERSION 4.5)
set(cases "${CMAKE_CURRENT_LIST_DIR}/../../../tests")
set(work "${CMAKE_CURRENT_BINARY_DIR}/programs/${suite}.${name}")
file(MAKE_DIRECTORY "${work}/src")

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
if(name STREQUAL "packages")
    expect(0 "" "" "${compiler}" check "${cases}/packages/clean")
    expect(21 "" "" "${compiler}" interpret "${cases}/packages/own_core" -- --target unused)
    expect(0 "" "" "${compiler}" build "${cases}/packages/own_core/app" --target x86_64-linux --output bin/app)
    if(native)
        expect(21 "" "" "${work}/bin/app")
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
    expect(1 "" "error: an external function names its library on Linux, as `extern \"libc.so.6\"`, and `tell` names none\n" "${compiler}" build --target x86_64-linux)
    expect(1 "" "error: the interpreter has no external function `tell` of these types\n" "${compiler}" interpret)
    file(WRITE "${work}/src/main.hype" "unsafe extern fn main()\n")
    expect(1 "" "src/main.hype: error: no `fn main`\n" "${compiler}" interpret)
elseif(name STREQUAL "arithmetic")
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
    if (!0_u7) != 127 { return 7 }
    fib(10)
}
]=])
    run_both(55 "")
elseif(name STREQUAL "numbers")
    file(WRITE "${work}/src/main.hype" [=[
fn neg(x: f64) -> f64 { -x }
fn main() -> u8 {
    let zero = -0.0_f64
    if 1.0_f64 / zero >= 0.0 { return 1 }
    let nan = 0.0_f32 / 0.0
    if nan == nan || nan < 0.0 || nan >= 0.0 || 1.0_f32 <= nan || 1.0_f32 > nan { return 2 }
    if !(nan != nan) { return 3 }
    if 16777216_f32 + 1.0 - 16777216.0 != 0.0 { return 4 }
    if 16777216_f64 + 1.0 - 16777216.0 != 1.0 { return 5 }
    if 0.5_f32 * 4.0 != 2.0 || neg(1.25) != -1.25 { return 6 }
    if '\u{1f63a}' != '😺' || 'a' != '\x61' || '\'' >= 'a' || '\0' > '\n' { return 7 }
    let a = 3_u8
    let b = if true { (1 + 2) * a } else { a }
    let c: u8 = -0
    b + c
}
]=])
    run_both(9 "")

    file(WRITE "${work}/src/main.hype" [=[
fn main() -> u8 {
    if char.from(0x10ffff_u32) != '\u{10ffff}' { return 1 }
    if u32.from('😺') != 0x1f63a { return 2 }
    if i8.wrapping_from(255_u16) != -1 || u64.wrapping_from(-1_i7) != 18446744073709551615 { return 3 }
    if 0_u3.wrapping_sub(1).wrapping_mul(2).wrapping_add(2) != 0 { return 4 }
    if (-1_i7).count_ones() != 7 || 0_u17.trailing_zeros() != 17 || 2_u7.leading_zeros() != 5 { return 5 }
    if 1.5_f32.ceil() != 2.0 || (-1.5_f64).floor() != -2.0 || (-1.5_f32).trunc() != -1.0 { return 6 }
    if 4.0_f64.sqrt() != 2.0 || 0.5_f32.mul_add(4.0, 1.0) != 3.0 { return 7 }
    if 134217729.0_f64.mul_add(134217727.0, -18014398509481984.0) != -1.0 { return 8 }
    if u64.from(18446744073709549568.0_f64) != 18446744073709549568 { return 9 }
    if f64.from(18446744073709551615_u64) != 18446744073709551616.0 { return 10 }
    if f32.from(-3_i7) != -3.0 || i7.from(-64.75_f32) != -64 { return 11 }
    if f32.from(0.25_f64) != 0.25 || f64.from(0.75_f32) != 0.75 { return 12 }
    if u8.from(-0.99_f64) != 0 || i64.from(-9223372036854775808_f64) != -9223372036854775808 { return 13 }
    let last = 340282356779733623858607532500980858880.0_f64
    if f32.from(last) != 340282346638528859811704183484516925440.0_f32 { return 14 }
    if f32.from(-last) != -340282346638528859811704183484516925440.0_f32 { return 15 }
    if f32.from(1.0_f64 / 0.0) != 1.0_f32 / 0.0 { return 16 }
    let nan = f32.from(0.0_f64 / 0.0)
    if nan == nan { return 17 }
    u8.from(u32.from(char.from(65_i8)))
}
]=])
    run_both(65 "")
elseif(name STREQUAL "tuples")
    file(WRITE "${work}/src/main.hype" [=[
fn swap(p: (left: u8, right: u8)) -> (right: u8, left: u8) {
    (right: p.left, left: p.right)
}
fn pair(n: u8) -> (nested: (left: u8, right: u8), tag: bool) {
    (tag: true, nested: swap((left: n, right: n + 1)))
}
fn main() -> u8 {
    mut t = pair(3)
    let a = t.nested.left.move()
    t.nested.left = a + t.nested.right
    t.nested.right += 2
    let (tag:, nested: (right: y, left: x)) = t
    if !tag { return 1 }
    if pair(10).nested.left.move() != 11 { return 2 }
    let (nested: (right: _, left: z), ..) = t.move()
    if z != x { return 3 }
    mut i = 3_u8
    let p = (z: i, a: { i = 8
                        i })
    x + y + p.z + p.a
}
]=])
    run_both(23 "")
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
    let a = 1_u8
    let t = (z: a.move(), a: a)
}
]=])
    expect(1 "" [=[src/main.hype:3:30: error: `a` was moved, and holds no value here
    let t = (z: a.move(), a: a)
                             ^
src/main.hype:3:17: note: moved here
    let t = (z: a.move(), a: a)
                ^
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
    # Each step adds 10 bytes to two copies of the previous type. At step 17,
    # 12 * 2^17 - 10 bytes crosses 1 MiB for the first time.
    string(REPEAT "    let t = (a: t, b: t)\n" 17 grow)
    file(WRITE "${work}/src/main.hype" "fn main() {\n    let t = 0_u8\n${grow}}\n")
    expect(1 "" [=[src/main.hype:19:13: error: the expanded tuple type exceeds the C bootstrap's 1 MiB limit
    let t = (a: t, b: t)
            ^^^^^^^^^^^^
]=] "${compiler}" check)
elseif(name STREQUAL "structs")
    file(WRITE "${work}/src/main.hype" [=[
struct Point { x: u8, y: u8 }
struct Line { start: Point, end: Point }
fn swap(mut p: Point) -> Point {
    p = Point(x: p.y, y: p.x)
    p
}
fn score(flag: bool, mut line: Line) -> u8 {
    if flag { line.start.drop() }
    line.start = swap(line.end.move())
    line.start.x + 2 * line.start.y
}
fn main() -> u8 {
    mut p = Point(y: 5, x: 7)
    let q = p.move()
    p = Point(x: 1, y: 2)
    let a = score(true, Line(end: q.move(), start: p.move()))
    score(false, Line(start: Point(x: 0, y: 1), end: Point(x: 2, y: a)))
}
]=])
    # (5 + 2 * 7) + 2 * 2
    run_both(23 "")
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
elseif(name STREQUAL "moves")
    file(WRITE "${work}/src/main.hype" [=[
fn main() -> u8 {
    mut n = 4_u8
    let old = n.move()
    n = old + 1
    if n > 0 { n.drop()
               n = 6 }
    n
}
]=])
    run_both(6 "")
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
elseif(name STREQUAL "conversion_errors")
    foreach(n IN ITEMS -1_i8 55296_u32 57343_u32 1114112_u64)
        file(WRITE "${work}/src/main.hype" "fn main() { char.from(${n}).drop() }\n")
        run_both(101 "src/main.hype:1:13: panic: number is not a character\n")
    endforeach()

    set(operations
            "f32.from(340282356779733661637539395458142568448.0_f64)"
            "f32.from(-340282356779733661637539395458142568448.0_f64)"
            "u8.from(-1_i32)" "i64.from(18446744073709551615_u64)" "u7.from(128_u8)"
            "u64.from(18446744073709551616_f64)" "i32.from(0.0_f32 / 0.0)" "i8.from(-129.0_f32)")
elseif(name STREQUAL "integer_errors")
    set(operations
            "127_u7 + 1" "0_u64 - 1" "9223372036854775807_i64 + 1"
            "-9223372036854775808_i64 / -1" "18446744073709551615_u64 * 2"
            "2147483648_i33 * 2" "1_u8 << 8" "1_i64 >> -1" "1_i8 / 0" "1_u64 % 0")
else()
    message(FATAL_ERROR "Unknown compiler test")
endif()

foreach(expr IN LISTS operations)
    file(WRITE "${work}/src/main.hype" "fn main() {\n    (${expr}).drop()\n}\n")
    if(expr MATCHES "[/%] 0$")
        set(message "division by zero")
    else()
        set(message "integer overflow")
    endif()
    run_both(101 "src/main.hype:2:6: panic: ${message}\n")
endforeach()
