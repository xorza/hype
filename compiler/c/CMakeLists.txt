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
    src/syntax/dump.c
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

add_library(host_io OBJECT src/driver/input.c src/driver/directory.c src/driver/process.c)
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
    target_sources(host_io PRIVATE src/driver/unix.c src/driver/unix_process.c)
    # posix_spawn_file_actions_addchdir_np changes the child's folder without changing ours.
    set_source_files_properties(src/driver/unix_process.c PROPERTIES COMPILE_DEFINITIONS _GNU_SOURCE)
    target_compile_definitions(host_io PRIVATE _XOPEN_SOURCE=700)
    if(APPLE)
        target_sources(host_io PRIVATE src/driver/macos_processors.c)
        target_compile_definitions(host_io PRIVATE _DARWIN_C_SOURCE)
    else()
        target_sources(host_io PRIVATE src/driver/linux_processors.c)
        set_source_files_properties(src/driver/linux_processors.c PROPERTIES COMPILE_DEFINITIONS _GNU_SOURCE)
    endif()
endif()

add_library(compiler OBJECT
    core.inc
    src/base/bytes.c
    src/base/sha256.c
    src/codegen/abi.c
    src/codegen/macho.c
    src/codegen/data.c
    src/codegen/elf.c
    src/codegen/elf_dynamic.c
    src/codegen/image.c
    src/codegen/pe.c
    src/sema/borrowck/kept_pointers.c
    src/sema/resolve/lang.c
    src/sema/resolve/lang_shape.c
    src/sema/resolve/warnings.c
    src/sema/resolve/scope.c
    src/sema/resolve/sources.c
    src/sema/resolve/packages.c
    src/sema/resolve/options.c
    src/sema/borrowck/access.c
    src/sema/check/array.c
    src/sema/mir/bounds.c
    src/sema/mir/constants.c
    src/sema/check/circle.c
    src/sema/check/comptime.c
    src/sema/check/choose.c
    src/sema/resolve/condition.c
    src/sema/resolve/when.c
    src/sema/check/reflection.c
    src/sema/resolve/marker.c
    src/sema/resolve/marker_kind.c
    src/sema/resolve/type_name.c
    src/sema/resolve/generics.c
    src/sema/types/instance.c
    src/base/intern.c
    src/sema/check/inference.c
    src/sema/check/fallible.c
    src/sema/check/iteration.c
    src/sema/check/overload.c
    src/sema/mir/lower_operator.c
    src/sema/resolve/intrinsic.c
    src/sema/mir/primitives.c
    src/sema/types/layout_order.c
    src/sema/resolve/record.c
    src/sema/check/variant.c
    src/sema/program.c
    src/sema/drive/frame.c
    src/sema/drive/specialize.c
    src/sema/drive/check.c
    src/sema/resolve/declare.c
    src/sema/check/statement.c
    src/sema/check/expr.c
    src/sema/check/call.c
    src/sema/check/construct.c
    src/sema/check/number.c
    src/sema/check/operator.c
    src/sema/resolve/type_read.c
    src/sema/check/names.c
    src/sema/types/callable.c
    src/sema/check/closure.c
    src/sema/types/type.c
    src/sema/hir/hir.c
    src/sema/value/float.c
    src/sema/value/decimal.c
    src/sema/check/format.c
    src/sema/check/methods.c
    src/sema/resolve/traits.c
    src/sema/check/effects.c
    src/sema/types/effect_holds.c
    src/sema/drive/entry.c
    src/sema/resolve/conformance.c
    src/sema/types/associated.c
    src/sema/check/dispatch.c
    src/sema/types/dynamic.c
    src/sema/types/frame.c
    src/sema/types/solve.c
    src/sema/resolve/stated_types.c
    src/sema/mir/held.c
    src/sema/mir/run.c
    src/sema/mir/mir.c
    src/sema/mir/moves.c
    src/sema/mir/paths.c
    src/sema/check/place.c
    src/sema/check/pattern.c
    src/sema/check/match.c
    src/sema/check/coverage.c
    src/sema/mir/arms.c
    src/sema/mir/drops.c
    src/sema/mir/destructor.c
    src/sema/types/layout.c
    src/sema/borrowck/liveness.c
    src/sema/borrowck/loans.c
    src/sema/borrowck/loan_call.c
    src/sema/borrowck/loan_effects.c
    src/sema/borrowck/loan_withs.c
    src/sema/borrowck/loan_signature.c
    src/sema/types/regions.c
    src/sema/types/associated_regions.c
    src/sema/borrowck/same_regions.c
    src/sema/types/variance.c
    src/sema/mir/lower.c
    src/sema/machine/storage.c
    src/sema/machine/operands.c
    src/sema/machine/interpret.c
    src/driver/calls/system.c
    src/driver/calls/start.c
    src/driver/calls/linux_calls.c
    src/driver/calls/mac_calls.c
    src/driver/calls/windows_calls.c
    src/fmt/chain.c
    src/fmt/expression.c
    src/fmt/formatter.c
    src/fmt/item.c
    src/fmt/layout.c
    src/fmt/list.c
    src/fmt/names.c
    src/fmt/printer.c
    src/fmt/runs.c
    src/fmt/verify.c
    src/driver/command.c
    src/driver/format_run.c
    src/driver/testing.c
    src/driver/cases.c
    src/driver/benches.c
    src/driver/bench_report.c
    src/driver/prepare.c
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
    target_link_libraries(fixture PRIVATE host_io frontend checks)
    add_executable(corpus tests/corpus.c tests/told.c)
    target_link_libraries(corpus PRIVATE host_io frontend checks)
    add_executable(texts tests/texts.c)
    target_link_libraries(texts PRIVATE host_io frontend checks)
    add_executable(encoding_test tests/encoding_test.c tests/encoding_arm.c tests/encoding_x86.c)
    target_link_libraries(encoding_test PRIVATE compiler host_io frontend checks)
    add_executable(report_test tests/report_test.c)
    target_link_libraries(report_test PRIVATE compiler encoders host_io frontend checks)
    add_test(NAME report COMMAND report_test BUILD_DEPENDS report_test)
    set_tests_properties(report PROPERTIES TIMEOUT 5)
    add_executable(float_test tests/float_test.c)
    target_link_libraries(float_test PRIVATE compiler encoders host_io frontend checks)
    add_test(NAME float COMMAND float_test BUILD_DEPENDS float_test)
    set_tests_properties(float PROPERTIES TIMEOUT 5)
    add_executable(intern_test tests/intern_test.c)
    target_link_libraries(intern_test PRIVATE compiler encoders host_io frontend checks)
    add_executable(path_test tests/path_test.c)
    target_link_libraries(path_test PRIVATE host_io frontend checks)
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
        add_executable(processors_test tests/linux_processors.c)
        target_compile_definitions(processors_test PRIVATE _GNU_SOURCE)
        target_link_libraries(processors_test PRIVATE host_io frontend checks)
        add_test(NAME processors COMMAND processors_test BUILD_DEPENDS processors_test)
        set_tests_properties(processors PROPERTIES TIMEOUT 5)
    endif()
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
        file(GLOB cases CONFIGURE_DEPENDS "../../tests/cases/${suite}/*.hype")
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
        set_tests_properties("${suite}.${name}" PROPERTIES TIMEOUT 60)
    endfunction()
    foreach(suite IN ITEMS check mir run build interpret target)
        file(GLOB sources CONFIGURE_DEPENDS "../../tests/cases/${suite}/*.hype")
        foreach(source IN LISTS sources)
            cmake_path(GET source STEM name)
            program_test("${suite}" "${name}" shared)
        endforeach()
    endforeach()
    if(host STREQUAL "x86_64-linux")
        program_test(programs stack_guard programs)
    endif()
    foreach(name IN ITEMS packages images lowering paths)
        program_test(programs "${name}" programs)
    endforeach()

    if(CMAKE_GENERATOR MATCHES "^Ninja")
        add_test(NAME headers COMMAND "${CMAKE_MAKE_PROGRAM}" -t deps
            BUILD_DEPENDS bootstrap-c)
        set_tests_properties(headers PROPERTIES TIMEOUT 5 PASS_REGULAR_EXPRESSION [=[src[/\\]sema[/\\]hir[/\\]hir\.h]=])
    endif()

    add_test(NAME driver
        COMMAND "${CMAKE_COMMAND}" "-Dcompiler=$<TARGET_FILE:bootstrap-c>"
                "-Dcore=${core}" -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/driver.cmake"
        BUILD_DEPENDS bootstrap-c tests/driver.cmake)
    set_tests_properties(driver PROPERTIES TIMEOUT 10)
endif()
