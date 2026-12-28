# What the harness of `tests/harness` starts beside the compiler, and so finds in its folder.
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "${PROJECT_BINARY_DIR}")

add_executable(interpret
    interpret.c
    calls/linux_calls.c
    calls/mac_calls.c
    calls/start.c
    calls/system.c
    calls/windows_calls.c
    $<IF:$<PLATFORM_ID:Windows>,calls/windows.c,calls/unix.c>)
add_executable(texts texts.c dump.c)
add_executable(float_test float_test.c)
add_executable(intern_test intern_test.c)
add_executable(path_test path_test.c)
foreach(tool IN ITEMS interpret texts float_test intern_test path_test)
    target_link_libraries(${tool} PRIVATE compiler encoders)
endforeach()

# Without the encoders, whose files it includes.
add_executable(encoding_test encoding_test.c encoding_arm.c encoding_x86.c)
target_link_libraries(encoding_test PRIVATE compiler)

if(NOT HYPE_SANITIZER STREQUAL "none")
    add_executable(arena_test arena_test.c)
    target_link_libraries(arena_test PRIVATE compiler encoders)
endif()
