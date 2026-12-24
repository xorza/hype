cmake_minimum_required(VERSION 4.5)

if(CMAKE_SOURCE_DIR STREQUAL CMAKE_BINARY_DIR)
    message(FATAL_ERROR "Use a separate build directory, e.g. cmake --preset tcc")
endif()

project(bootstrap-c LANGUAGES C)

set(CMAKE_C_STANDARD 99)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_C_EXTENSIONS OFF)

include(cmake/checks.cmake)

add_executable(bootstrap-c src/driver/main.c)
target_link_libraries(bootstrap-c PRIVATE checks)

include(CTest)
if(BUILD_TESTING)
    add_test(NAME driver
        COMMAND "${CMAKE_COMMAND}" "-Dcompiler=$<TARGET_FILE:bootstrap-c>"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/driver.cmake"
        BUILD_DEPENDS bootstrap-c tests/driver.cmake)
    set_tests_properties(driver PROPERTIES TIMEOUT 10)
endif()
