# Darwin.cmake assumes the compiler forwards options to Apple's linker.
# TinyCC links its executables itself, including CMake's compiler probe.
if(APPLE AND CMAKE_C_COMPILER_ID STREQUAL "TinyCC")
    set(CMAKE_EXECUTABLE_CREATE_C_FLAGS "")
endif()
