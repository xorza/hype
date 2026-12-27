cmake_minimum_required(VERSION 4.5)

if(CMAKE_SOURCE_DIR STREQUAL CMAKE_BINARY_DIR)
    message(FATAL_ERROR "Use a separate build directory, e.g. cmake --preset tcc")
endif()

project(bootstrap-c LANGUAGES C)

set(CMAKE_C_STANDARD 99)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

include(cmake/checks.cmake)

add_library(frontend OBJECT
    src/base/arena.c
    src/manifest/manifest.c
    src/source/text.c
    src/source/source.c
    src/syntax/token.c
    src/syntax/lexer.c
    src/syntax/parser.c
    src/syntax/expression.c
    src/syntax/item.c
    src/syntax/unclosed.c)
if(WIN32 AND CMAKE_C_COMPILER_ID STREQUAL "TinyCC")
    # TinyCC 0.9.27 knows a file with `#pragma once` again by its path with forward slashes alone, and Ninja is given
    # backslashes for an include directory.
    target_compile_options(frontend PUBLIC "-I${CMAKE_CURRENT_SOURCE_DIR}/src")
else()
    target_include_directories(frontend PUBLIC src)
endif()
target_link_libraries(frontend PRIVATE checks)

set(core "${CMAKE_CURRENT_SOURCE_DIR}/../../library/core")
file(GLOB_RECURSE modules RELATIVE "${core}" CONFIGURE_DEPENDS "${core}/src/*.hype")
set(sources)
foreach(module IN LISTS modules)
    list(APPEND sources "${core}/${module}")
endforeach()
add_executable(embed tools/embed.c)
target_link_libraries(embed PRIVATE checks)
add_custom_command(OUTPUT core.inc
    COMMAND embed "${CMAKE_CURRENT_BINARY_DIR}/core.inc" package.hype ${modules}
    WORKING_DIRECTORY "${core}"
    DEPENDS embed "${core}/package.hype" ${sources}
    VERBATIM)

add_library(host_io OBJECT src/driver/input.c src/driver/directory.c)
target_link_libraries(host_io PRIVATE frontend checks)
if(WIN32)
    target_sources(host_io PRIVATE src/driver/windows.c)
    if(CMAKE_C_COMPILER_ID STREQUAL "TinyCC")
        # Windows gives the main thread 1 MiB. Match the other hosts at the parser's depth limit.
        target_link_options(checks INTERFACE -Wl,-stack=8388608)
        target_link_libraries(host_io PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/cmake/shell32.def"
            "${CMAKE_CURRENT_SOURCE_DIR}/cmake/kernel32.def"
            "${CMAKE_CURRENT_SOURCE_DIR}/cmake/ucrtbase.def")
    else()
        target_link_libraries(host_io PUBLIC shell32)
    endif()
    if(MSVC)
        target_compile_options(checks INTERFACE /utf-8)
        target_link_options(checks INTERFACE /STACK:8388608)
    endif()
else()
    find_package(Threads REQUIRED)
    target_link_libraries(host_io PUBLIC Threads::Threads)
    target_sources(host_io PRIVATE src/driver/unix.c)
    target_compile_definitions(host_io PRIVATE _XOPEN_SOURCE=700)
    if(APPLE)
        target_compile_definitions(host_io PRIVATE _DARWIN_C_SOURCE)
    endif()
endif()

add_library(compiler OBJECT
    core.inc
    src/base/bytes.c
    src/base/sha256.c
    src/codegen/macho.c
    src/codegen/data.c
    src/codegen/elf.c
    src/codegen/image.c
    src/codegen/pe.c
    src/sema/kept_pointers.c
    src/sema/lang.c
    src/sema/lang_shape.c
    src/sema/warnings.c
    src/sema/scope.c
    src/sema/sources.c
    src/sema/packages.c
    src/sema/options.c
    src/sema/access.c
    src/sema/array.c
    src/sema/bounds.c
    src/sema/constants.c
    src/sema/comptime.c
    src/sema/choose.c
    src/sema/condition.c
    src/sema/when.c
    src/sema/reflection.c
    src/sema/marker.c
    src/sema/marker_kind.c
    src/sema/type_name.c
    src/sema/generics.c
    src/sema/instance.c
    src/sema/intern.c
    src/sema/inference.c
    src/sema/fallible.c
    src/sema/iteration.c
    src/sema/overload.c
    src/sema/lower_operator.c
    src/sema/intrinsic.c
    src/sema/primitives.c
    src/sema/layout_order.c
    src/sema/record.c
    src/sema/variant.c
    src/sema/specialize.c
    src/sema/check.c
    src/sema/declare.c
    src/sema/statement.c
    src/sema/expr.c
    src/sema/call.c
    src/sema/construct.c
    src/sema/number.c
    src/sema/operator.c
    src/sema/type_read.c
    src/sema/names.c
    src/sema/callable.c
    src/sema/closure.c
    src/sema/type.c
    src/sema/hir.c
    src/sema/float.c
    src/sema/decimal.c
    src/sema/format.c
    src/sema/methods.c
    src/sema/traits.c
    src/sema/effects.c
    src/sema/effect_holds.c
    src/sema/entry.c
    src/sema/conformance.c
    src/sema/associated.c
    src/sema/dispatch.c
    src/sema/dynamic.c
    src/sema/solve.c
    src/sema/stated_types.c
    src/sema/mir.c
    src/sema/moves.c
    src/sema/paths.c
    src/sema/place.c
    src/sema/pattern.c
    src/sema/match.c
    src/sema/coverage.c
    src/sema/arms.c
    src/sema/drops.c
    src/sema/destructor.c
    src/sema/layout.c
    src/sema/liveness.c
    src/sema/loans.c
    src/sema/loan_call.c
    src/sema/loan_effects.c
    src/sema/loan_withs.c
    src/sema/loan_signature.c
    src/sema/regions.c
    src/sema/associated_regions.c
    src/sema/same_regions.c
    src/sema/variance.c
    src/sema/lower.c
    src/sema/storage.c
    src/sema/operands.c
    src/sema/interpret.c
    src/driver/system.c
    src/driver/start.c
    src/driver/linux_calls.c
    src/driver/mac_calls.c
    src/driver/windows_calls.c
    src/driver/command.c
    src/driver/prepare.c
    src/driver/known.c
    src/driver/program.c
    src/target/host.c
    src/target/platform.c)
target_include_directories(compiler PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
target_link_libraries(compiler PRIVATE frontend checks)
# Apart from the rest, as the test of what they encode is built with their files.
add_library(encoders OBJECT src/codegen/arm.c src/codegen/arm_ops.c src/codegen/x86.c)
target_link_libraries(encoders PRIVATE frontend checks)
add_executable(bootstrap-c src/driver/main.c)
target_link_libraries(bootstrap-c PRIVATE compiler encoders host_io frontend checks)
if(UNIX)
    # The host C library provides the C99 math functions in libm.
    target_link_libraries(compiler PUBLIC m)
endif()

include(CTest)
if(BUILD_TESTING)
    add_executable(fixture tests/fixture.c tests/told.c)
    target_link_libraries(fixture PRIVATE compiler encoders host_io frontend checks)
    add_executable(corpus tests/corpus.c tests/dump.c tests/told.c)
    target_link_libraries(corpus PRIVATE host_io frontend checks)
    add_executable(texts tests/texts.c tests/dump.c)
    target_link_libraries(texts PRIVATE compiler encoders host_io frontend checks)
    add_executable(encoding_test tests/encoding_test.c tests/encoding_arm.c tests/encoding_x86.c)
    target_link_libraries(encoding_test PRIVATE compiler host_io frontend checks)
    add_executable(intern_test tests/intern_test.c)
    target_link_libraries(intern_test PRIVATE compiler encoders host_io frontend checks)
    add_executable(path_test tests/path_test.c)
    target_link_libraries(path_test PRIVATE host_io frontend checks)
    add_test(NAME path COMMAND path_test BUILD_DEPENDS path_test)
    set_tests_properties(path PROPERTIES TIMEOUT 5)
    # A file of `core` whose name the tool does not take.
    add_test(NAME embed COMMAND embed "${CMAKE_CURRENT_BINARY_DIR}/refused.inc" "src/No.hype")
    set_tests_properties(embed PROPERTIES TIMEOUT 5
        PASS_REGULAR_EXPRESSION "src/No.hype: a name is of small letters")
    add_test(NAME layers COMMAND "${CMAKE_COMMAND}" -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/layers.cmake")
    set_tests_properties(layers PROPERTIES TIMEOUT 5)
    add_test(NAME encoding COMMAND encoding_test BUILD_DEPENDS encoding_test)
    set_tests_properties(encoding PROPERTIES TIMEOUT 5)
    add_test(NAME intern COMMAND intern_test BUILD_DEPENDS intern_test)
    set_tests_properties(intern PROPERTIES TIMEOUT 5)
    if(HYPE_SANITIZER STREQUAL "address")
        add_executable(arena_test tests/arena_test.c)
        target_link_libraries(arena_test PRIVATE frontend checks)
        foreach(way IN ITEMS in_bounds past_end after_rewind)
            add_test(NAME "arena.${way}" COMMAND arena_test "${way}" BUILD_DEPENDS arena_test)
            set_tests_properties("arena.${way}" PROPERTIES TIMEOUT 5)
        endforeach()
        set_tests_properties(arena.past_end arena.after_rewind PROPERTIES
            PASS_REGULAR_EXPRESSION "AddressSanitizer: use-after-poison")
    endif()
    foreach(suite IN ITEMS syntax manifest)
        file(GLOB cases CONFIGURE_DEPENDS "../../tests/${suite}/*.hype")
        foreach(source IN LISTS cases)
            cmake_path(GET source STEM name)
            cmake_path(REPLACE_EXTENSION source .err OUTPUT_VARIABLE expected)
            if(NOT EXISTS "${expected}")
                cmake_path(REPLACE_EXTENSION source .ast OUTPUT_VARIABLE expected)
            endif()
            add_test(NAME "${suite}.${name}" COMMAND corpus "${suite}" "${source}" "${expected}" BUILD_DEPENDS corpus)
            set_tests_properties("${suite}.${name}" PROPERTIES TIMEOUT 20)
        endforeach()
    endforeach()

    string(TOLOWER "${CMAKE_HOST_SYSTEM_NAME}" system)
    string(TOLOWER "${CMAKE_HOST_SYSTEM_PROCESSOR}" machine)
    if(system STREQUAL "darwin")
        set(system macos)
    endif()
    if(machine STREQUAL "arm64")
        set(machine aarch64)
    elseif(machine STREQUAL "amd64")
        set(machine x86_64)
    endif()
    set(host "${machine}-${system}")
    set(native OFF)
    if(host MATCHES "^(x86_64-(linux|windows)|aarch64-(linux|macos))$")
        set(native ON)
    endif()
    function(program_test suite name script)
        add_test(NAME "${suite}.${name}"
            COMMAND "${CMAKE_COMMAND}" "-Dcompiler=$<TARGET_FILE:bootstrap-c>" "-Dnative=${native}"
                    "-Dfixture=$<TARGET_FILE:fixture>" "-Dhost=${host}" "-Dsuite=${suite}" "-Dname=${name}"
                    ${ARGN} -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/${script}.cmake"
            BUILD_DEPENDS bootstrap-c fixture "tests/${script}.cmake")
        set_tests_properties("${suite}.${name}" PROPERTIES TIMEOUT 60 SKIP_RETURN_CODE 77)
    endfunction()
    # How many cases of a suite are Hype's alone, which each run skips.
    set(skipped_check 25)
    set(skipped_mir 2)
    set(skipped_run 20)
    set(skipped_build 0)
    set(skipped_interpret 0)
    set(skipped_target 1)
    foreach(suite IN ITEMS check mir run build interpret target)
        add_test(NAME "skipped.${suite}" COMMAND fixture "${skipped_${suite}}"
                "${CMAKE_CURRENT_SOURCE_DIR}/../../tests/${suite}" BUILD_DEPENDS fixture)
        set_tests_properties("skipped.${suite}" PROPERTIES TIMEOUT 20)
        file(GLOB sources CONFIGURE_DEPENDS "../../tests/${suite}/*.hype")
        foreach(source IN LISTS sources)
            cmake_path(GET source STEM name)
            program_test("${suite}" "${name}" shared)
        endforeach()
    endforeach()
    foreach(name IN ITEMS packages images arrays tuples structs references moves lowering paths stack_guard)
        program_test(programs "${name}" programs)
    endforeach()

    function(panic_tests group reason)
        set(index 0)
        foreach(expression IN LISTS ARGN)
            math(EXPR index "${index} + 1")
            program_test(programs "${group}.${index}" programs "-Dexpression=${expression}" "-Dreason=${reason}")
        endforeach()
    endfunction()
    panic_tests(character_errors "number is not a character"
        "char.from(-1_i8)" "char.from(55296_u32)" "char.from(57343_u32)" "char.from(1114112_u64)")
    panic_tests(conversion_errors "integer overflow"
        "f32.from(340282356779733661637539395458142568448.0_f64)"
        "f32.from(-340282356779733661637539395458142568448.0_f64)"
        "u8.from(-1_i32)" "i64.from(18446744073709551615_u64)" "u7.from(128_u8)"
        "u64.from(18446744073709551616_f64)" "i32.from(0.0_f32 / 0.0)" "i8.from(-129.0_f32)")
    panic_tests(integer_errors "integer overflow"
        "127_u7 + 1" "0_u64 - 1" "9223372036854775807_i64 + 1"
        "-9223372036854775808_i64 / -1" "18446744073709551615_u64 * 2"
        "2147483648_i33 * 2" "1_u8 << 8" "1_i64 >> -1")
    panic_tests(division_errors "division by zero" "1_i8 / 0" "1_u64 % 0")

    if(CMAKE_GENERATOR MATCHES "^Ninja")
        add_test(NAME headers COMMAND "${CMAKE_MAKE_PROGRAM}" -t deps
            BUILD_DEPENDS bootstrap-c)
        set_tests_properties(headers PROPERTIES TIMEOUT 5 PASS_REGULAR_EXPRESSION [=[src[/\\]sema[/\\]hir\.h]=])
    endif()

    add_test(NAME driver
        COMMAND "${CMAKE_COMMAND}" "-Dcompiler=$<TARGET_FILE:bootstrap-c>"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/driver.cmake"
        BUILD_DEPENDS bootstrap-c tests/driver.cmake)
    set_tests_properties(driver PROPERTIES TIMEOUT 10)
endif()
