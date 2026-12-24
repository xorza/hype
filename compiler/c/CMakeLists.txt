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
target_include_directories(frontend PUBLIC src)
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

add_library(compiler OBJECT
    core.inc
    src/codegen/image.c
    src/codegen/x86.c
    src/sema/scope.c
    src/sema/packages.c
    src/sema/check.c
    src/sema/type.c
    src/sema/hir.c
    src/sema/float.c
    src/sema/mir.c
    src/sema/moves.c
    src/sema/paths.c
    src/sema/drops.c
    src/sema/lower.c
    src/sema/interpret.c
    src/driver/command.c
    src/driver/input.c
    src/driver/prepare.c
    src/driver/program.c
    src/driver/unix.c
    src/target/host.c
    src/target/platform.c)
set_source_files_properties(src/driver/unix.c PROPERTIES COMPILE_DEFINITIONS "_XOPEN_SOURCE=700")
target_include_directories(compiler PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
target_link_libraries(compiler PRIVATE frontend checks)
add_executable(bootstrap-c src/driver/main.c)
target_link_libraries(bootstrap-c PRIVATE compiler frontend checks)
if(UNIX)
    # The host C library provides the C99 math functions in libm.
    target_link_libraries(compiler PUBLIC m)
endif()

include(CTest)
if(BUILD_TESTING)
    add_executable(fixture tests/fixture.c)
    target_link_libraries(fixture PRIVATE compiler frontend checks)
    add_executable(corpus tests/corpus.c tests/dump.c src/driver/input.c)
    target_link_libraries(corpus PRIVATE frontend checks)
    foreach(suite IN ITEMS syntax manifest)
        file(GLOB cases CONFIGURE_DEPENDS "../../tests/${suite}/*.hype")
        foreach(source IN LISTS cases)
            cmake_path(GET source STEM name)
            cmake_path(REPLACE_EXTENSION source .err OUTPUT_VARIABLE expected)
            if(NOT EXISTS "${expected}")
                cmake_path(REPLACE_EXTENSION source .ast OUTPUT_VARIABLE expected)
            endif()
            add_test(NAME "${suite}.${name}" COMMAND corpus "${suite}" "${source}" "${expected}" BUILD_DEPENDS corpus)
            set_tests_properties("${suite}.${name}" PROPERTIES TIMEOUT 5)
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
    if(host STREQUAL "x86_64-linux")
        set(native ON)
    endif()
    option(HYPE_FULL_CORPUS "Include shared cases the C compiler is still working towards" OFF)
    function(program_tests suite)
        set(names ${ARGN})
        if(suite STREQUAL "programs")
            set(script tests/programs.cmake)
        else()
            set(script tests/shared.cmake)
            if(HYPE_FULL_CORPUS)
                file(GLOB sources CONFIGURE_DEPENDS "../../tests/${suite}/*.hype")
                set(names)
                foreach(source IN LISTS sources)
                    cmake_path(GET source STEM name)
                    list(APPEND names "${name}")
                endforeach()
            endif()
        endif()
        foreach(name IN LISTS names)
            add_test(NAME "${suite}.${name}"
                COMMAND "${CMAKE_COMMAND}" "-Dcompiler=$<TARGET_FILE:bootstrap-c>" "-Dnative=${native}"
                        "-Dfixture=$<TARGET_FILE:fixture>" "-Dhost=${host}" "-Dsuite=${suite}" "-Dname=${name}"
                        -P "${CMAKE_CURRENT_SOURCE_DIR}/${script}"
                BUILD_DEPENDS bootstrap-c fixture "${script}")
            set_tests_properties("${suite}.${name}" PROPERTIES TIMEOUT 15 SKIP_RETURN_CODE 77)
        endforeach()
    endfunction()
    program_tests(check empty control statements defer operators tuples err_tuples err_loops err_defer
        err_literals err_numbers err_generic_main err_main err_unsafe_manifest err_core_dependency
        err_executable_name err_package_names err_unsafe_unlisted err_unsafe_packages err_dependencies
        err_module_names err_cycles err_names err_structs modules dependencies err_executable_of_nothing
        err_unsafe err_unsafe_calls err_types err_unused)
    program_tests(mir branches loops defer straight structs)
    program_tests(run empty)
    program_tests(build errors no_main main_is_a_struct)
    program_tests(interpret)
    program_tests(target)
    program_tests(programs packages arithmetic numbers tuples structs moves conversion_errors integer_errors lowering)

    add_test(NAME driver
        COMMAND "${CMAKE_COMMAND}" "-Dcompiler=$<TARGET_FILE:bootstrap-c>"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/driver.cmake"
        BUILD_DEPENDS bootstrap-c tests/driver.cmake)
    set_tests_properties(driver PROPERTIES TIMEOUT 10)
endif()
