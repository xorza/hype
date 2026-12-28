add_library(checks INTERFACE)

if(CMAKE_C_COMPILER_ID STREQUAL "TinyCC")
    # CMake's TinyCC module supplies neither the C99 flag nor COMPILE_WARNING_AS_ERROR.
    set(CMAKE_C_COMPILE_OPTIONS_WARNING_AS_ERROR -Werror)
    # Without a depfile Ninja reuses objects compiled against old headers.
    if(CMAKE_GENERATOR MATCHES "^Ninja")
        set(CMAKE_DEPFILE_FLAGS_C "-MD -MF <DEP_FILE>")
    endif()
    # TinyCC 0.9.27 diagnoses glibc's format attributes in <stdio.h> with -Wunsupported.
    target_compile_options(checks INTERFACE -std=c99 -Wall -Wwrite-strings)
elseif(CMAKE_C_COMPILER_ID MATCHES "^(GNU|Clang|AppleClang)$")
    # GCC limits -Wextra-semi to C++. In C, -Wconversion includes -Wsign-conversion.
    target_compile_options(checks INTERFACE
        -Wall -Wextra -Wpedantic -Wshadow -Wundef -Wcast-qual -Wconversion
        -Wdouble-promotion -Wnull-dereference -Wimplicit-fallthrough -Wformat=2
        -Wstrict-prototypes -Wmissing-prototypes -Wwrite-strings -Wvla
        "$<$<C_COMPILER_ID:Clang,AppleClang>:-Wextra-semi;-Wconditional-uninitialized>"
        -fno-omit-frame-pointer -mno-omit-leaf-frame-pointer
        $<$<CONFIG:Debug>:-O2>
        $<$<CONFIG:Release>:-g>)
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
        target_compile_options(checks INTERFACE
            $<$<CONFIG:Release>:-fstack-protector-strong>
            $<$<CONFIG:Release>:-fstack-clash-protection>
            $<$<CONFIG:Release>:-fstrict-flex-arrays=3>
            "$<$<CONFIG:Release>:-U_FORTIFY_SOURCE;-D_FORTIFY_SOURCE=3>")
        if(CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|amd64)$")
            target_compile_options(checks INTERFACE $<$<CONFIG:Release>:-fcf-protection=full>)
        elseif(CMAKE_SYSTEM_PROCESSOR STREQUAL "aarch64")
            target_compile_options(checks INTERFACE $<$<CONFIG:Release>:-mbranch-protection=standard>)
        endif()
        target_link_options(checks INTERFACE
            $<$<CONFIG:Release>:LINKER:-z,relro,-z,now,-z,noexecstack,--as-needed>)
        # Only GNU ld needs an explicit policy for transitive shared libraries.
        if(CMAKE_C_COMPILER_LINKER_ID STREQUAL "GNU")
            target_link_options(checks INTERFACE $<$<CONFIG:Release>:LINKER:--no-copy-dt-needed-entries>)
        elseif(CMAKE_C_COMPILER_LINKER_ID STREQUAL "LLD")
            target_link_options(checks INTERFACE $<$<CONFIG:Release>:LINKER:--icf=safe>)
        endif()
    endif()
elseif(MSVC)
    target_compile_options(checks INTERFACE /W4)
endif()

set(CACHE{HYPE_SANITIZER} TYPE STRING HELP "Runtime checks for a Clang build" VALUE none)
set_property(CACHE HYPE_SANITIZER PROPERTY STRINGS none address memory)
if(NOT HYPE_SANITIZER STREQUAL "none")
    if(NOT CMAKE_C_COMPILER_ID MATCHES "^(Clang|AppleClang)$")
        message(FATAL_ERROR "Use a Clang preset for sanitizers")
    endif()
    if(HYPE_SANITIZER STREQUAL "address")
        set(sanitize -fsanitize=address,undefined)
        target_compile_options(checks INTERFACE -fno-sanitize-recover=undefined)
    elseif(HYPE_SANITIZER STREQUAL "memory")
        if(NOT CMAKE_SYSTEM_NAME STREQUAL "Linux")
            message(FATAL_ERROR "Use the msan preset on Linux")
        endif()
        set(sanitize -fsanitize=memory)
        target_compile_options(checks INTERFACE -fPIE)
        target_link_options(checks INTERFACE -pie)
    else()
        message(FATAL_ERROR "Unknown HYPE_SANITIZER '${HYPE_SANITIZER}'")
    endif()
    target_compile_options(checks INTERFACE ${sanitize} -fno-optimize-sibling-calls)
    target_link_options(checks INTERFACE ${sanitize})
endif()
target_compile_definitions(checks INTERFACE
    ARENA_ASAN=$<STREQUAL:${HYPE_SANITIZER},address>
    ARENA_MSAN=$<STREQUAL:${HYPE_SANITIZER},memory>)
