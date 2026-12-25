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
    target_sources(host_io PRIVATE src/driver/unix.c)
    target_compile_definitions(host_io PRIVATE _XOPEN_SOURCE=700)
endif()

add_library(compiler OBJECT
    core.inc
    src/base/bytes.c
    src/base/sha256.c
    src/codegen/macho.c
    src/codegen/image.c
    src/codegen/pe.c
    src/codegen/arm.c
    src/codegen/arm_ops.c
    src/codegen/x86.c
    src/sema/lang.c
    src/sema/scope.c
    src/sema/sources.c
    src/sema/packages.c
    src/sema/access.c
    src/sema/array.c
    src/sema/bounds.c
    src/sema/constants.c
    src/sema/comptime.c
    src/sema/choose.c
    src/sema/condition.c
    src/sema/when.c
    src/sema/reflection.c
    src/sema/type_name.c
    src/sema/generics.c
    src/sema/instance.c
    src/sema/inference.c
    src/sema/fallible.c
    src/sema/iteration.c
    src/sema/overload.c
    src/sema/intrinsic.c
    src/sema/primitives.c
    src/sema/record.c
    src/sema/variant.c
    src/sema/specialize.c
    src/sema/check.c
    src/sema/callable.c
    src/sema/closure.c
    src/sema/type.c
    src/sema/hir.c
    src/sema/float.c
    src/sema/format.c
    src/sema/methods.c
    src/sema/traits.c
    src/sema/effects.c
    src/sema/entry.c
    src/sema/conformance.c
    src/sema/associated.c
    src/sema/dispatch.c
    src/sema/dynamic.c
    src/sema/solve.c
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
    src/sema/regions.c
    src/sema/lower.c
    src/sema/storage.c
    src/sema/operands.c
    src/sema/interpret.c
    src/driver/system.c
    src/driver/command.c
    src/driver/prepare.c
    src/driver/program.c
    src/target/host.c
    src/target/platform.c)
target_include_directories(compiler PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
target_link_libraries(compiler PRIVATE frontend checks)
add_executable(bootstrap-c src/driver/main.c)
target_link_libraries(bootstrap-c PRIVATE compiler host_io frontend checks)
if(UNIX)
    # The host C library provides the C99 math functions in libm.
    target_link_libraries(compiler PUBLIC m)
endif()

include(CTest)
if(BUILD_TESTING)
    add_executable(fixture tests/fixture.c)
    target_link_libraries(fixture PRIVATE compiler host_io frontend checks)
    add_executable(corpus tests/corpus.c tests/dump.c)
    target_link_libraries(corpus PRIVATE host_io frontend checks)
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
    if(host MATCHES "^(x86_64-(linux|windows)|aarch64-(linux|macos))$")
        set(native ON)
    endif()
    option(HYPE_FULL_CORPUS "Include shared cases the C compiler is still working towards" OFF)
    function(program_tests suite)
        set(names ${ARGN})
        if(suite STREQUAL "programs")
            set(script tests/programs.cmake)
        else()
            set(script tests/shared.cmake)
            if(HYPE_FULL_CORPUS OR suite STREQUAL "interpret")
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
    program_tests(check empty errors err_hints err_comptime_heap err_pointers err_missing_lang structs err_field_defaults dyn closures closure_exits err_effects effect_references fmt err_fmt effect_functions err_effect_functions err_main_effects tests visibility err_moves err_when_lang when err_when reflection conditions err_comptime_branches lent_constants comptime err_comptime comptime_types err_condition_panics err_comptime_match err_lent_constants err_trait_named err_comptime_chain err_comptime_lifetimes iteration err_iteration traits err_traits err_method_names err_number_traits
        overload err_operators err_overload err_missing_assoc
        err_text_patterns err_filled err_other_languages err_threads err_threads_safe err_tests err_tests_no_library err_never err_no_library lang functions err_chars err_extern err_layout err_modules err_calls pointers numbers err_core err_builtin_blocks err_lang_package patterns err_patterns err_wrong_forms chars enums err_enums generics
        err_too_many_cases arrays literals err_arrays err_generics err_too_large control statements
        defer operators tuples err_tuples err_loops err_defer
        err_literals err_numbers err_generic_main err_main err_unsafe_manifest err_core_dependency
        err_executable_name err_package_names err_unsafe_unlisted err_unsafe_packages err_dependencies
        err_module_names err_cycles err_names err_structs modules dependencies err_executable_of_nothing
        must_close matches err_conditions err_destroy err_dyn err_errors err_impl_items err_leak err_matches err_must_close
        err_unsafe err_unsafe_calls err_types err_unused references methods moves err_methods err_references)
    program_tests(mir main_result tests destroy generics dyn closures closure_values effects conditions comptime text_patterns filled pointers branches patterns matches arrays calls loops defer straight structs moves drops)
    program_tests(run empty callbacks computed_values trait_dispatch count_bounds repeat_value fallible_paths pointer_offsets guarded_patterns integer_edges float_edges conversion_edges
        borrowed_slices field_evaluation_order reassigned_fields borrowed_fields promoted_value reassigned_local)
    program_tests(build errors frame_too_large no_main main_is_a_struct file_unclosed panic_comptime)
    program_tests(interpret)
    program_tests(target)
    program_tests(programs packages images arrays tuples structs references moves conversion_errors
        integer_errors lowering)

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
