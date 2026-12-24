cmake_minimum_required(VERSION 4.5)

# Keep each argument quoted at the call site. A CMake list loses empty arguments and splits on ';'.
set(capture RESULT_VARIABLE actual_status OUTPUT_VARIABLE actual_out ERROR_VARIABLE actual_err)

function(expect_result status out err)
    if(NOT actual_status STREQUAL status OR NOT actual_out STREQUAL out OR NOT actual_err STREQUAL err)
        message(FATAL_ERROR
            "expected exit ${status}, stdout [${out}], stderr [${err}]\n"
            "received exit ${actual_status}, stdout [${actual_out}], stderr [${actual_err}]")
    endif()
endfunction()

set(usage "Usage: bootstrap-c help\n\nThe C bootstrap compiler cannot build packages yet.\n")
foreach(command IN ITEMS help --help -h)
    execute_process(COMMAND "${compiler}" "${command}" ${capture})
    expect_result(0 "${usage}" "")
endforeach()

execute_process(COMMAND "${compiler}" ${capture})
expect_result(2 "" "error: no command\n\n${usage}")

foreach(command IN ITEMS build "" "help;extra")
    execute_process(COMMAND "${compiler}" "${command}" ${capture})
    expect_result(2 "" "error: no command `${command}`\n\n${usage}")
endforeach()

execute_process(COMMAND "${compiler}" help "" ${capture})
expect_result(2 "" "error: one argument too many: ``\n\n${usage}")
execute_process(COMMAND "${compiler}" --help extra more ${capture})
expect_result(2 "" "error: one argument too many: `extra`\n\n${usage}")
execute_process(COMMAND "${compiler}" -h --fast ${capture})
expect_result(2 "" "error: no option `--fast`\n\n${usage}")

if(IS_WRITABLE "/dev/full")
    execute_process(COMMAND "${compiler}" help OUTPUT_FILE /dev/full RESULT_VARIABLE status)
    if(NOT status STREQUAL "1")
        message(FATAL_ERROR "failed help write returned ${status}")
    endif()
    execute_process(COMMAND "${compiler}" ERROR_FILE /dev/full RESULT_VARIABLE status)
    if(NOT status STREQUAL "1")
        message(FATAL_ERROR "failed diagnostic write returned ${status}")
    endif()
endif()
