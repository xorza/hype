cmake_minimum_required(VERSION 4.5)

if(CMAKE_SOURCE_DIR STREQUAL CMAKE_BINARY_DIR)
    message(FATAL_ERROR "Use a separate build directory, e.g. cmake --preset tcc")
endif()

if(CMAKE_HOST_APPLE AND CMAKE_LINKER_TYPE STREQUAL "LLD")
    # Apple's Clang has its own LLVM, whose bitcode names a stack probe that LLD's refuses, and CMake gives every LLD the
    # options of GNU's linker.
    set(CMAKE_LINKER_TYPE SYSTEM)
endif()

project(bootstrap-c LANGUAGES C)

set(CMAKE_C_STANDARD 99)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

include(cmake/checks.cmake)

set(library "${CMAKE_CURRENT_SOURCE_DIR}/../../library")
set(library_files)
foreach(package core std)
    file(GLOB_RECURSE modules RELATIVE "${library}" CONFIGURE_DEPENDS "${library}/${package}/src/*.hype")
    list(APPEND library_files "${package}/package.hon" ${modules})
endforeach()
list(TRANSFORM library_files PREPEND "${library}/" OUTPUT_VARIABLE sources)
add_executable(embed tools/embed.c)
target_link_libraries(embed PRIVATE checks)
if(WIN32)
    # The C library of Windows marks `fopen` as deprecated for a function that no other system has.
    target_compile_definitions(embed PRIVATE _CRT_SECURE_NO_WARNINGS)
endif()
add_custom_command(OUTPUT library.inc
    COMMAND embed "${CMAKE_CURRENT_BINARY_DIR}/library.inc" ${library_files}
    WORKING_DIRECTORY "${library}"
    DEPENDS embed ${sources}
    VERBATIM)

# All but the command line, which each tool of `tests` links whole. No library stands for a folder of `src`, as a linker holds
# none to what it names: the harness does.
add_library(compiler OBJECT
    library.inc
    src/base/arena.c
    src/base/bytes.c
    src/base/intern.c
    src/base/sha256.c
    src/codegen/abi.c
    src/codegen/code.c
    src/codegen/data.c
    src/codegen/elf.c
    src/codegen/elf_dynamic.c
    src/codegen/image.c
    src/codegen/imports.c
    src/codegen/macho.c
    src/codegen/pe.c
    src/codegen/reach.c
    src/driver/directory.c
    src/driver/files.c
    src/driver/folder.c
    src/driver/given.c
    src/driver/graph.c
    src/driver/input.c
    src/driver/metrics.c
    src/driver/prepare.c
    src/driver/program.c
    src/driver/programs.c
    src/manifest/manifest.c
    src/sema/borrowck/access.c
    src/sema/borrowck/kept_pointers.c
    src/sema/borrowck/liveness.c
    src/sema/borrowck/loan_call.c
    src/sema/borrowck/loan_signature.c
    src/sema/borrowck/loan_withs.c
    src/sema/borrowck/loans.c
    src/sema/borrowck/same_regions.c
    src/sema/borrowck/search.c
    src/sema/check/array.c
    src/sema/check/before_dot.c
    src/sema/check/call.c
    src/sema/check/choose.c
    src/sema/check/closure.c
    src/sema/check/comptime.c
    src/sema/check/construct.c
    src/sema/check/coverage.c
    src/sema/check/dispatch.c
    src/sema/check/effects.c
    src/sema/check/embed.c
    src/sema/check/expr.c
    src/sema/check/fallible.c
    src/sema/check/format.c
    src/sema/check/inference.c
    src/sema/check/iteration.c
    src/sema/check/match.c
    src/sema/check/methods.c
    src/sema/check/number.c
    src/sema/check/on_gpu.c
    src/sema/check/operator.c
    src/sema/check/overload.c
    src/sema/check/pattern.c
    src/sema/check/piece_kind.c
    src/sema/check/place.c
    src/sema/check/reflection.c
    src/sema/check/shader_value.c
    src/sema/check/statement.c
    src/sema/check/test_assert.c
    src/sema/check/uniformity.c
    src/sema/check/variant.c
    src/sema/drive/check.c
    src/sema/drive/compute.c
    src/sema/drive/entry.c
    src/sema/drive/finalize.c
    src/sema/drive/frame.c
    src/sema/drive/instantiate.c
    src/sema/drive/reach.c
    src/sema/hir/hir.c
    src/sema/machine/interpret.c
    src/sema/machine/kept.c
    src/sema/machine/operands.c
    src/sema/machine/storage.c
    src/sema/mir/arms.c
    src/sema/mir/bounds.c
    src/sema/mir/builder.c
    src/sema/mir/calls.c
    src/sema/mir/conditions.c
    src/sema/mir/constants.c
    src/sema/mir/destructor.c
    src/sema/mir/drops.c
    src/sema/mir/dump.c
    src/sema/mir/frame.c
    src/sema/mir/held.c
    src/sema/mir/late_places.c
    src/sema/mir/lower.c
    src/sema/mir/lower_operator.c
    src/sema/mir/mir.c
    src/sema/mir/moves.c
    src/sema/mir/operands.c
    src/sema/mir/paths.c
    src/sema/mir/primitives.c
    src/sema/mir/run.c
    src/sema/mir/scopes.c
    src/sema/mir/table.c
    src/sema/mir/values.c
    src/sema/mir/ways_out.c
    src/sema/program/checked.c
    src/sema/program/lang.c
    src/sema/program/made_for.c
    src/sema/program/notes.c
    src/sema/program/program.c
    src/sema/program/reflected.c
    src/sema/resolve/asked_std.c
    src/sema/resolve/associated.c
    src/sema/resolve/branches.c
    src/sema/resolve/brought.c
    src/sema/resolve/checker.c
    src/sema/resolve/circle.c
    src/sema/resolve/condition.c
    src/sema/resolve/conformance.c
    src/sema/resolve/constant.c
    src/sema/resolve/context.c
    src/sema/resolve/declare.c
    src/sema/resolve/dynamic.c
    src/sema/resolve/effects.c
    src/sema/resolve/entry.c
    src/sema/resolve/generics.c
    src/sema/resolve/intrinsic.c
    src/sema/resolve/lang.c
    src/sema/resolve/lang_shape.c
    src/sema/resolve/literal.c
    src/sema/resolve/made_functions.c
    src/sema/resolve/marker.c
    src/sema/resolve/marker_kind.c
    src/sema/resolve/member_constant.c
    src/sema/resolve/named_values.c
    src/sema/resolve/names.c
    src/sema/resolve/options.c
    src/sema/resolve/packages.c
    src/sema/resolve/path.c
    src/sema/resolve/record.c
    src/sema/resolve/refusals.c
    src/sema/resolve/reflection.c
    src/sema/resolve/requirements.c
    src/sema/resolve/scope.c
    src/sema/resolve/shape.c
    src/sema/resolve/sources.c
    src/sema/resolve/started.c
    src/sema/resolve/stated_types.c
    src/sema/resolve/traits.c
    src/sema/resolve/tuple.c
    src/sema/resolve/type_name.c
    src/sema/resolve/type_read.c
    src/sema/resolve/variables.c
    src/sema/resolve/warnings.c
    src/sema/resolve/when.c
    src/sema/types/associated.c
    src/sema/types/associated_regions.c
    src/sema/types/callable.c
    src/sema/types/dynamic.c
    src/sema/types/effect_holds.c
    src/sema/types/frame.c
    src/sema/types/instance.c
    src/sema/types/layout.c
    src/sema/types/method.c
    src/sema/types/regions.c
    src/sema/types/solve.c
    src/sema/types/stated.c
    src/sema/types/type.c
    src/sema/types/type_pair.c
    src/sema/types/unify.c
    src/sema/types/never.c
    src/sema/types/variance.c
    src/sema/value/builtin.c
    src/sema/value/decimal.c
    src/sema/value/float.c
    src/sema/value/integer.c
    src/sema/value/literal.c
    src/source/diagnostic.c
    src/source/source.c
    src/source/text.c
    src/syntax/expression.c
    src/syntax/item.c
    src/syntax/lexer.c
    src/syntax/node.c
    src/syntax/number_text.c
    src/syntax/parser.c
    src/syntax/syntax_error.c
    src/syntax/token.c
    src/syntax/type_lists.c
    src/syntax/unclosed.c
    src/target/host.c
    src/target/platform.c)
target_include_directories(compiler PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
if(CMAKE_C_COMPILER_ID MATCHES "Clang$")
    # `==` of two floats is an operator of the language, and this file is what it does.
    set_source_files_properties(src/sema/value/float.c PROPERTIES COMPILE_OPTIONS -Wno-float-equal)
endif()
# Apart from the rest, as the test of what they encode is built with their files.
add_library(encoders OBJECT src/codegen/arm.c src/codegen/arm_ops.c src/codegen/x86.c
    src/codegen/x86_ops.c)
foreach(library IN ITEMS compiler encoders)
    target_link_libraries(${library} PUBLIC checks)
    if(WIN32 AND CMAKE_C_COMPILER_ID STREQUAL "TinyCC")
        # TinyCC 0.9.27 knows a file with `#pragma once` again by its path with forward slashes alone, and Ninja is given
        # backslashes for an include directory.
        target_compile_options(${library} PUBLIC "-I${CMAKE_CURRENT_SOURCE_DIR}/src")
    else()
        target_include_directories(${library} PUBLIC src)
    endif()
endforeach()

if(WIN32)
    target_sources(compiler PRIVATE src/driver/windows.c)
    if(CMAKE_C_COMPILER_ID STREQUAL "TinyCC")
        target_link_libraries(compiler PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/cmake/shell32.def"
            "${CMAKE_CURRENT_SOURCE_DIR}/cmake/kernel32.def"
            "${CMAKE_CURRENT_SOURCE_DIR}/cmake/ucrtbase.def")
    else()
        target_link_libraries(compiler PUBLIC shell32)
    endif()
else()
    find_package(Threads REQUIRED)
    target_sources(compiler PRIVATE src/driver/unix.c)
    # The system calls of `unix.c`, here and in `tests`, which C99 alone does not name.
    target_compile_definitions(compiler PUBLIC _XOPEN_SOURCE=700 $<$<PLATFORM_ID:Darwin>:_DARWIN_C_SOURCE>)
    # The host C library provides the C99 math functions in libm.
    target_link_libraries(compiler PUBLIC Threads::Threads m)
endif()

add_executable(bootstrap-c src/driver/main.c src/driver/command.c)
target_link_libraries(bootstrap-c PRIVATE compiler encoders)

add_subdirectory(tests)
