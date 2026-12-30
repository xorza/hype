#include "base/bytes.h"
#include "calls.h"
#include <assert.h>

static uint32_t windows_error(CallError error) {
    static const uint32_t codes[] = {
        [IO_NOT_FOUND] = 2,       [IO_NOT_FOLDER] = 3,    [IO_TOO_MANY] = 4,
        [IO_NOT_PERMITTED] = 5,   [IO_IS_FOLDER] = 5,     [IO_NO_ACCESS] = 5,
        [IO_BAD_FILE] = 6,        [IO_NO_MORE] = 18,      [IO_EXISTS] = 80,
        [IO_NO_SPACE] = 112,      [IO_INVALID] = 123,     [IO_PIPE] = 232,
        [IO_NAME_TOO_LONG] = 206, [IO_BAD_ADDRESS] = 998, [IO_FAILED] = 1117,
    };
    assert((size_t)error < sizeof(codes) / sizeof(*codes));
    assert(codes[error]);
    return codes[error];
}
static uint64_t windows_time(UnixTime time) {
    const uint64_t epoch = UINT64_C(11644473600);
    if (time.seconds < -INT64_C(11644473600)) {
        return 0;
    }
    return ((uint64_t)time.seconds + epoch) * 10000000U + time.ns / 100U;
}
static uint16_t unit_at(const unsigned char *at) {
    return (uint16_t)read_bits(at, 2);
}
static char *wide_text(System *io, Word address) {
    if (!address.address) {
        fail_call(io, IO_BAD_ADDRESS);
    }
    if (refused(io)) {
        return NULL;
    }
    const Text units = terminated_text(io->storage, address, 2);
    const unsigned char *data = (const unsigned char *)units.data;
    Buffer path = {.arena = &io->scratch};
    for (size_t offset = 0; offset < units.length; offset += 2) {
        uint32_t code = unit_at(data + offset);
        if (code >= 0xd800U && code <= 0xdfffU) {
            offset += 2;
            if (code >= 0xdc00U || offset >= units.length) {
                fail_call(io, IO_INVALID);
                return NULL;
            }
            const uint32_t second = unit_at(data + offset);
            if (second < 0xdc00U || second > 0xdfffU) {
                fail_call(io, IO_INVALID);
                return NULL;
            }
            code = 0x10000U + (code - 0xd800U) * 1024 + (second - 0xdc00U);
        }
        write_scalar(&path, code);
    }
    repeat(&path, 0, 1);
    return refused(io) ? NULL : path.data;
}
static char *wide_path(System *io, Word address) {
    char *path = wide_text(io, address);
    if (path && !*path) {
        fail_call(io, IO_NOT_FOUND);
        return NULL;
    }
    return path;
}
static const unsigned char *units_at(System *io, Word address, uint64_t count) {
    if (!address.address) {
        fail_call(io, IO_BAD_ADDRESS);
    }
    if (refused(io)) {
        return NULL;
    }
    if (count > SIZE_MAX / 2) {
        storage_error(io->storage, PAST_END);
        return NULL;
    }
    const size_t length = (size_t)count * 2;
    const Cells at = access_memory(io->storage, address, laid_out(length, 1), OBSERVE);
    return check_bytes(io->storage, at, length) ? at.bytes : NULL;
}
static uint64_t compare_units(System *io, const Word *args) {
    const uint64_t left = number(io, args[1]), right = number(io, args[3]);
    const uint64_t ignore_case = number(io, args[4]);
    const unsigned char *a = units_at(io, args[0], left), *b = units_at(io, args[2], right);
    if (refused(io)) {
        return 0;
    }
    for (size_t i = 0; i < left && i < right; i++) {
        uint16_t x = unit_at(a + i * 2), y = unit_at(b + i * 2);
        if (x == y) {
            continue;
        }
        if (ignore_case) {
            x = uppercase_unit(&io->host, x);
            y = uppercase_unit(&io->host, y);
        }
        if (x != y) {
            return x < y ? 1U : 3U;
        }
    }
    return left == right ? 2U : left < right ? 1U : 3U;
}
static bool null_device(const char *path) {
    if (!strncmp(path, "\\\\.\\", 4)) {
        path += 4;
    }
    return (path[0] == 'N' || path[0] == 'n') && (path[1] == 'U' || path[1] == 'u') &&
           (path[2] == 'L' || path[2] == 'l') && !path[3];
}
static uint64_t create_file(System *io, const Word *args) {
    const uint64_t access = number(io, args[1]), action = number(io, args[4]),
                   flags = number(io, args[5]);
    const char *path = wide_path(io, args[0]);
    if (!path) {
        return 0;
    }
    if (null_device(path)) {
        path = host_null_device();
    }
    // `FILE_FLAG_BACKUP_SEMANTICS`: what is there, a folder too, to be asked of or taken away.
    if (flags & 0x2000000U && action == 3) {
        return inspect_path(io, path);
    }
    const PathKind kind = path_kind(&io->scratch, path);
    if (kind == PATH_DIRECTORY) {
        return fail_call(io, IO_IS_FOLDER);
    }
    OpenMode mode = {0};
    if (access == 0x40000000U && action == 4) {
        mode = (OpenMode){.write = true, .create = true};
    } else if (access == 0x120114U && action == 4) {
        mode = (OpenMode){.write = true, .create = true, .append = true};
    } else if (access != 0x80000000U || action != 3) {
        return fail_call(io, IO_INVALID);
    }
    const uint64_t file = open_file(io, path, mode);
    // `ERROR_ALREADY_EXISTS`, which is no failure here.
    io->last_error = mode.create && kind != PATH_MISSING ? 183 : 0;
    return file;
}
static uint64_t attributes(HostInfo info) {
    return info.mode == MODE_DIRECTORY ? 0x10U : 0x80U;
}
static void file_information(System *io, uint64_t file, Word dest) {
    HostInfo info = {0};
    if (!path_info(io, inspected_path(io, file), &info)) {
        return;
    }
    unsigned char bytes[52] = {0};
    write_bits(bytes, 4, attributes(info));
    write_bits(bytes + 20, 8, windows_time(info.modified));
    write_bits(bytes + 32, 4, info.size >> 32U);
    write_bits(bytes + 36, 4, info.size);
    fill_bytes(io, dest, (Text){.data = (const char *)bytes, .length = sizeof(bytes)});
}
/* A `FILE_STANDARD_INFO`, of a file with one name that is not about to go, or a
 * `FILE_ATTRIBUTE_TAG_INFO`, whose tag is 0, as the interpreter sees what a link leads to. */
static void asked_information(System *io, const Word *args) {
    const uint64_t what = number(io, args[1]), length = number(io, args[3]);
    const bool standard = what == 1 && length == 24;
    HostInfo info = {0};
    if (!standard && (what != 9 || length != 8)) {
        fail_call(io, IO_UNKNOWN);
    }
    if (!file_info(io, number(io, args[0]), &info)) {
        return;
    }
    if (!standard) {
        fill_number(io, args[2], 8, attributes(info));
        return;
    }
    unsigned char bytes[24] = {0};
    write_bits(bytes, 8, info.size);
    write_bits(bytes + 8, 8, info.size);
    write_bits(bytes + 16, 4, 1);
    write_bits(bytes + 21, 1, info.mode == MODE_DIRECTORY);
    fill_bytes(io, args[2], (Text){.data = (const char *)bytes, .length = sizeof(bytes)});
}
/* What `std` changes by an open file: `FILE_END_OF_FILE_INFO`, whose end is 0, and
 * `FILE_DISPOSITION_INFO_EX`. */
static void change_information(System *io, const Word *args) {
    const uint64_t file = number(io, args[0]), what = number(io, args[1]),
                   length = number(io, args[3]);
    const unsigned char *bytes = units_at(io, args[2], length / 2);
    if (!bytes) {
        return;
    }
    if (what == 6 && length == 8 && !read_bits(bytes, 8)) {
        empty_file(io, file);
        return;
    }
    const char *path = inspected_path(io, file);
    if (path && what == 21 && length == 4 && read_bits(bytes, 4) == 0x13 &&
        path_kind(&io->scratch, path) != PATH_DIRECTORY) {
        change_path(io, path, DELETE_FILE);
    } else {
        fail_call(io, IO_UNKNOWN);
    }
}
/* `FILE_TYPE_DISK`, or `FILE_TYPE_CHAR`: a stream is a device, whose read of nothing is its end. */
static uint64_t file_type(System *io, uint64_t file) {
    HostInfo info = {0};
    if (file <= 2) {
        return 2;
    }
    return !file_info(io, file, &info) ? 0 : info.mode == MODE_OTHER ? 2 : 1;
}
static uint64_t give_path(System *io, const char *path, Word dest, Word length) {
    const uint64_t capacity = number(io, length);
    if (refused(io)) {
        return 0;
    }
    Buffer out = {.arena = &io->scratch};
    append_wide(&out, path);
    repeat(&out, 0, 2);
    if (out.length / 2 > capacity) {
        return out.length / 2;
    }
    fill_bytes(io, dest, (Text){.data = out.data, .length = out.length});
    return out.length / 2 - 1;
}
static void find_data(System *io, const char *name, Word dest) {
    if (!utf8_valid((Text){.data = name, .length = strlen(name)})) {
        fail_call(io, IO_INVALID);
        return;
    }
    Buffer out = {.arena = &io->scratch};
    repeat(&out, 0, 44);
    append_wide(&out, name);
    repeat(&out, 0, 2);
    fill_bytes(io, dest, (Text){.data = out.data, .length = out.length});
}
static uint64_t find_first(System *io, const Word *args) {
    char *pattern = wide_path(io, args[0]);
    if (!pattern) {
        return 0;
    }
    const size_t length = strlen(pattern);
    if (!length || pattern[length - 1] != '*') {
        return fail_call(io, IO_INVALID);
    }
    pattern[length - 1] = 0;
    if (length > 1 && pattern[length - 2] == '\\' && (length < 3 || pattern[length - 3] != ':')) {
        pattern[length - 2] = 0;
    }
    if (!*pattern) {
        return fail_call(io, IO_NOT_FOUND);
    }
    const uint64_t file = read_folder(io, pattern);
    if (file) {
        find_data(io, ".", args[1]);
    }
    return file;
}
static void find_next(System *io, const Word *args) {
    OpenFolder *folder = opened_folder(io, number(io, args[0]));
    if (!folder) {
        return;
    }
    if (folder->next >= folder->entries.count) {
        fail_call(io, IO_NO_MORE);
    } else {
        find_data(io, folder->entries.names[folder->next++].text, args[1]);
    }
}
static bool windows_bool(System *io, External call, Word *result) {
    const Word *a = call.args;
    result->bits = 1;
    if (named(call, "GetConsoleMode", 2)) {
        fail_call(io, IO_BAD_FILE);
    } else if (named(call, "CloseHandle", 1) || named(call, "FindClose", 1)) {
        close_file(io, number(io, a[0]));
    } else if (named(call, "CompareStringOrdinal", 5)) {
        result->bits = compare_units(io, a);
    } else if (named(call, "CreateDirectoryW", 2)) {
        change_path(io, wide_path(io, a[0]), MAKE_DIRECTORY);
    } else if (named(call, "FindNextFileW", 2)) {
        find_next(io, a);
    } else if (named(call, "GetFileInformationByHandle", 2)) {
        file_information(io, number(io, a[0]), a[1]);
    } else if (named(call, "GetFileInformationByHandleEx", 4)) {
        asked_information(io, a);
    } else if (named(call, "SetFileInformationByHandle", 4)) {
        change_information(io, a);
    } else if (named(call, "GetProcessTimes", 5)) {
        for (size_t i = 1; i < 5; ++i) {
            // All of it is told as the program's own time.
            fill_number(io, a[i], 8, i == 4 ? host_times().processor_ns / 100 : 0);
        }
    } else if (named(call, "QueryPerformanceCounter", 1)) {
        fill_number(io, a[0], 8, elapsed_ns(io));
    } else if (named(call, "QueryPerformanceFrequency", 1)) {
        fill_number(io, a[0], 8, 1000000000U);
    } else if (named(call, "ReadFile", 5)) {
        fill_number(io, a[3], 4, read_file(io, a));
    } else if (named(call, "WriteFile", 5)) {
        fill_number(io, a[3], 4, write_bytes(io, a));
    } else {
        return false;
    }
    return true;
}
bool windows_call(System *io, External call, Word *result) {
    if (variadic_function(call.function)) {
        return false;
    }
    const Word *a = call.args;
    uint64_t failure = 0;
    if (call.function->result.kind == RAW_PTR &&
        (named(call, "GetCommandLineW", 0) || named(call, "GetEnvironmentStringsW", 0))) {
        const Buffer *bytes =
            named(call, "GetCommandLineW", 0) ? &io->command_line : &io->variables;
        *result = give_bytes(io->storage, (Text){.data = bytes->data, .length = bytes->length}, 2);
    } else if (call.function->result.kind == UNIT &&
               named(call, "GetSystemTimePreciseAsFileTime", 1)) {
        fill_number(io, a[0], 8, windows_time(wall_clock()));
    } else if (returns_integer(call, "i32")) {
        if (!windows_bool(io, call, result)) {
            return false;
        }
    } else if (returns_integer(call, "isize")) {
        failure = UINT64_MAX;
        if (named(call, "GetCurrentProcess", 0)) {
            result->bits = UINT64_MAX;
        } else if (named(call, "GetStdHandle", 1)) {
            const uint64_t file = UINT64_C(0xfffffff6) - number(io, a[0]);
            result->bits = file <= 2 ? file : fail_call(io, IO_BAD_FILE);
        } else if (named(call, "CreateFileW", 7)) {
            result->bits = create_file(io, a);
        } else if (named(call, "FindFirstFileW", 2)) {
            result->bits = find_first(io, a);
        } else {
            return false;
        }
    } else if (returns_integer(call, "u32")) {
        if (named(call, "GetLastError", 0)) {
            result->bits = io->last_error;
        } else if (named(call, "GetFileType", 1)) {
            result->bits = file_type(io, number(io, a[0]));
        } else if (named(call, "GetFileAttributesW", 1)) {
            HostInfo info = {0};
            failure = UINT32_MAX;
            if (path_info(io, wide_path(io, a[0]), &info)) {
                result->bits = attributes(info);
            }
        } else if (named(call, "GetFinalPathNameByHandleW", 4)) {
            const uint64_t file = number(io, a[0]);
            const char *path = real_path(io, inspected_path(io, file));
            result->bits = give_path(io, path, a[1], a[2]);
        } else if (named(call, "GetFullPathNameW", 4)) {
            const char *path = wide_text(io, a[0]);
            if (path) {
                const char *whole =
                    null_device(path) ? "\\\\.\\NUL" : absolute_path(&io->scratch, path);
                result->bits = whole ? give_path(io, whole, a[2], a[1]) : fail_call(io, IO_INVALID);
            }
        } else {
            return false;
        }
    } else {
        return false;
    }
    if (io->error && io->error != IO_UNKNOWN) {
        io->last_error = windows_error(io->error);
        result->bits = failure;
    }
    return true;
}
