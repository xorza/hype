#include "driver/windows_io.h"
#include "runtime.h"
#include <errno.h>
#include <stdlib.h>
#include <string.h>

const char *absolute_path(Arena *arena, const char *path) {
    if (!*path) {
        return NULL;
    }
    if (!strncmp(path, "\\\\?\\", 4)) {
        return path;
    }
    const wchar_t *name = win_full_name(arena, path);
    return name ? win_utf8(arena, name) : NULL;
}

static char **host_environment(Arena *arena) {
    wchar_t *block = GetEnvironmentStringsW();
    if (!block) {
        win_error(GetLastError());
        return NULL;
    }
    size_t count = 0;
    for (const wchar_t *s = block; *s; s += wcslen(s) + 1) {
        count++;
    }
    char **environment = (char **)NEW(arena, char *, count + 1);
    size_t index = 0;
    for (const wchar_t *s = block; *s; s += wcslen(s) + 1) {
        if (*s == L'=') {
            continue;
        }
        environment[index] = win_utf8(arena, s);
        if (!environment[index++]) {
            FreeEnvironmentStringsW(block);
            return NULL;
        }
    }
    FreeEnvironmentStringsW(block);
    environment[index] = NULL;
    return environment;
}
bool start_runtime(HostRuntime *runtime, Arena *arena) {
    runtime->started_ns = monotonic_ns();
    runtime->environment = host_environment(arena);
    return runtime->environment != NULL;
}
void end_runtime(HostRuntime *runtime) {
    (void)runtime;
}
uint16_t uppercase_unit(const HostRuntime *runtime, uint16_t unit) {
    (void)runtime;
    const wchar_t input = (wchar_t)unit;
    wchar_t output = input;
    return LCMapStringW(LOCALE_INVARIANT, LCMAP_UPPERCASE, &input, 1, &output, 1) == 1
               ? (uint16_t)output
               : unit;
}
static bool drive_root(const char *name) {
    return path_root(name).volume == 2 && (name[2] == '/' || name[2] == '\\');
}
const char *from_posix(const char *path) {
    return *path == '/' && drive_root(path + 1) ? path + 1 : path;
}
const char *to_posix(Arena *arena, const char *path) {
    return drive_root(path) ? combine(arena, "/", "", host_path(arena, path)) : path;
}
const char *host_null_device(void) {
    return "\\\\.\\NUL";
}
bool host_open(Arena *arena, const char *path, OpenMode mode, HostFile *out) {
    wchar_t *name = win_path(arena, path);
    if (!name) {
        return false;
    }
    const DWORD access = mode.append ? FILE_APPEND_DATA : mode.write ? GENERIC_WRITE : GENERIC_READ;
    const DWORD disposition = mode.create ? (mode.truncate ? CREATE_ALWAYS : OPEN_ALWAYS)
                                          : (mode.truncate ? TRUNCATE_EXISTING : OPEN_EXISTING);
    const HANDLE handle =
        CreateFileW(name, access, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL,
                    disposition, FILE_ATTRIBUTE_NORMAL, NULL);
    if (handle == INVALID_HANDLE_VALUE) {
        return win_path_error(name, GetLastError());
    }
    *out = (HostFile){.value = (intptr_t)handle};
    return true;
}
void host_close(HostFile file) {
    (void)CloseHandle((HANDLE)file.value);
}
bool host_read(HostFile file, char *room, size_t capacity, size_t *read_count) {
    DWORD count = 0;
    if (!ReadFile((HANDLE)file.value, room, (DWORD)capacity, &count, NULL)) {
        const DWORD error = GetLastError();
        if (error != ERROR_BROKEN_PIPE && error != ERROR_HANDLE_EOF) {
            return win_error(error);
        }
        count = 0;
    }
    *read_count = count;
    return true;
}
bool host_empty(HostFile file) {
    const HANDLE handle = (HANDLE)file.value;
    return (SetFilePointerEx(handle, (LARGE_INTEGER){0}, NULL, FILE_BEGIN) &&
            SetEndOfFile(handle)) ||
           win_error(GetLastError());
}
bool host_remove(Arena *arena, const char *path) {
    wchar_t *name = win_path(arena, path);
    return name && (DeleteFileW(name) || win_path_error(name, GetLastError()));
}
static UnixTime unix_time(FILETIME time) {
    const uint64_t ticks = ((uint64_t)time.dwHighDateTime << 32) | time.dwLowDateTime;
    return (UnixTime){.seconds = (int64_t)(ticks / 10000000U) - INT64_C(11644473600),
                      .ns = (uint32_t)(ticks % 10000000U) * 100U};
}
bool host_file_info(HostFile file, HostInfo *info) {
    // The file system supplies no directory entry for a device or pipe.
    const DWORD kind = GetFileType((HANDLE)file.value);
    if (kind == FILE_TYPE_CHAR || kind == FILE_TYPE_PIPE) {
        *info = (HostInfo){.mode = MODE_OTHER};
        return true;
    }
    BY_HANDLE_FILE_INFORMATION data = {0};
    if (!GetFileInformationByHandle((HANDLE)file.value, &data)) {
        return win_error(GetLastError());
    }
    *info = (HostInfo){.mode = data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY ? MODE_DIRECTORY
                                                                                : MODE_REGULAR,
                       .size = ((uint64_t)data.nFileSizeHigh << 32) | data.nFileSizeLow,
                       .modified = unix_time(data.ftLastWriteTime)};
    return true;
}
bool host_info(Arena *arena, const char *path, HostInfo *info) {
    wchar_t *name = win_path(arena, path);
    if (!name) {
        return false;
    }
    const HANDLE handle =
        CreateFileW(name, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL,
                    OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, NULL);
    if (handle == INVALID_HANDLE_VALUE) {
        return win_path_error(name, GetLastError());
    }
    const HostFile file = {.value = (intptr_t)handle};
    const bool ok = host_file_info(file, info);
    host_close(file);
    return ok;
}
uint64_t monotonic_ns(void) {
    LARGE_INTEGER ticks = {0}, frequency = {0};
    if (!QueryPerformanceFrequency(&frequency) || !QueryPerformanceCounter(&ticks)) {
        abort();
    }
    const uint64_t count = (uint64_t)ticks.QuadPart;
    const uint64_t hz = (uint64_t)frequency.QuadPart;
    return count / hz * 1000000000U + (count % hz) * 1000000000U / hz;
}
UnixTime wall_clock(void) {
    FILETIME now = {0};
    GetSystemTimeAsFileTime(&now);
    return unix_time(now);
}
