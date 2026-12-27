#include "driver/calls/runtime.h"
#include <errno.h>
#include <fcntl.h>
#include <io.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>
#include <windows.h>

#include <shellapi.h>

#ifdef __TINYC__
// The import library has these API entry points, but TinyCC's headers omit them.
errno_t __cdecl strerror_s(char *buffer, size_t length, int number);
WINBASEAPI DWORD WINAPI GetFinalPathNameByHandleW(HANDLE handle, LPWSTR path, DWORD size,
                                                  DWORD flags);
#endif

#ifndef STACK_SIZE_PARAM_IS_A_RESERVATION
#define STACK_SIZE_PARAM_IS_A_RESERVATION 0x00010000
#endif

typedef struct {
    Work work;
    void *data;
} Started;
static DWORD WINAPI started(void *data) {
    const Started *const own = data;
    own->work(own->data);
    return 0;
}
void host_on_stack(size_t size, Work work, void *data) {
    Started own = {work, data};
    const HANDLE thread =
        CreateThread(NULL, size, started, &own, STACK_SIZE_PARAM_IS_A_RESERVATION, NULL);
    if (!thread) {
        work(data);
        return;
    }
    if (WaitForSingleObject(thread, INFINITE) != WAIT_OBJECT_0) {
        abort();
    }
    CloseHandle(thread);
}

static bool failed(DWORD error) {
    switch (error) {
    case ERROR_FILE_NOT_FOUND:
    case ERROR_PATH_NOT_FOUND:
    case ERROR_INVALID_DRIVE:
        errno = ENOENT;
        break;
    case ERROR_ALREADY_EXISTS:
    case ERROR_FILE_EXISTS:
        errno = EEXIST;
        break;
    case ERROR_ACCESS_DENIED:
    case ERROR_WRITE_PROTECT:
    case ERROR_SHARING_VIOLATION:
        errno = EACCES;
        break;
    case ERROR_FILENAME_EXCED_RANGE:
        errno = ENAMETOOLONG;
        break;
    case ERROR_BROKEN_PIPE:
    case ERROR_NO_DATA:
        errno = EPIPE;
        break;
    case ERROR_DIRECTORY:
        errno = ENOTDIR;
        break;
    case ERROR_DISK_FULL:
        errno = ENOSPC;
        break;
    case ERROR_INVALID_NAME:
        errno = EINVAL;
        break;
    default:
        errno = EIO;
        break;
    }
    return false;
}

static char *utf8(Arena *arena, const wchar_t *str) {
    const int length = WideCharToMultiByte(CP_UTF8, 0, str, -1, NULL, 0, NULL, NULL);
    if (!length) {
        errno = EILSEQ;
        return NULL;
    }
    char *name = NEW(arena, char, (size_t)length);
    if (!WideCharToMultiByte(CP_UTF8, 0, str, -1, name, length, NULL, NULL)) {
        errno = EILSEQ;
        return NULL;
    }
    return name;
}

HostArguments host_arguments(Arena *arena, int argc, char **argv) {
    (void)argv;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0 ||
        _setmode(_fileno(stderr), _O_BINARY) < 0) {
        return (HostArguments){0};
    }
    LPWSTR *wide = CommandLineToArgvW(GetCommandLineW(), &argc);
    if (!wide) {
        return (HostArguments){0};
    }
    char **args = (char **)NEW(arena, char *, (size_t)argc + 1);
    for (int i = 0; i < argc; i++) {
        args[i] = utf8(arena, wide[i]);
        if (!args[i]) {
            LocalFree(wide);
            return (HostArguments){0};
        }
    }
    args[argc] = NULL;
    LocalFree(wide);
    return (HostArguments){argc, args};
}

static void normalize(char *path) {
    for (char *p = path; *p; ++p) {
        if (*p == '\\') {
            *p = '/';
        }
    }
}
const char *host_path(Arena *arena, const char *path) {
    if (!strchr(path, '\\')) {
        return path;
    }
    char *name = copy_text(arena, (Text){path, strlen(path)});
    normalize(name);
    return name;
}

static bool drive(const char *path) {
    return ((path[0] >= 'A' && path[0] <= 'Z') || (path[0] >= 'a' && path[0] <= 'z')) &&
           path[1] == ':';
}
PathRoot path_root(const char *path) {
    size_t volume = 0;
    if (drive(path)) {
        volume = 2;
    } else if (path[0] == '/' && path[1] == '/') {
        const size_t server = 2 + strcspn(path + 2, "/");
        const size_t share = path[server] ? strcspn(path + server + 1, "/") : 0;
        volume = server > 2 && share ? server + 1 + share : 0;
    }
    return (PathRoot){volume, volume + (path[volume] == '/' ? 1U : 0U)};
}

// A UNC volume replaces its two leading slashes with \\?\UNC\.
enum { UNC_EXTRA = 6 };

static wchar_t *full_name(Arena *arena, const char *path) {
    if (!*path) {
        path = ".";
    }
    const int count = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, NULL, 0);
    if (!count) {
        errno = EILSEQ;
        return NULL;
    }
    wchar_t *name = NEW(arena, wchar_t, (size_t)count);
    if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, name, count)) {
        errno = EILSEQ;
        return NULL;
    }
    const DWORD size = GetFullPathNameW(name, 0, NULL, NULL);
    if (!size) {
        failed(GetLastError());
        return NULL;
    }
    wchar_t *full = NEW(arena, wchar_t, (size_t)size + UNC_EXTRA);
    wchar_t *resolved = full + UNC_EXTRA;
    const DWORD used = GetFullPathNameW(name, size, resolved, NULL);
    if (!used || used >= size) {
        failed(GetLastError());
        return NULL;
    }
    return resolved;
}

const char *absolute_path(Arena *arena, const char *path) {
    if (!*path) {
        return NULL;
    }
    if (!strncmp(path, "\\\\?\\", 4)) {
        return path;
    }
    const wchar_t *name = full_name(arena, path);
    return name ? utf8(arena, name) : NULL;
}

static wchar_t *wide_path(Arena *arena, const char *path) {
    wchar_t *resolved = full_name(arena, path);
    if (!resolved) {
        return NULL;
    }
    if (resolved[0] == L'\\' && resolved[1] == L'\\') {
        if (resolved[2] == L'?' || resolved[2] == L'.') {
            return resolved;
        }
        wchar_t *full = resolved - UNC_EXTRA;
        memcpy(full, L"\\\\?\\UNC\\", 8 * sizeof(wchar_t));
        return full;
    }
    memcpy(resolved - 4, L"\\\\?\\", 4 * sizeof(wchar_t));
    return resolved - 4;
}

static wchar_t *after_root(wchar_t *path) {
    wchar_t *p = path + 4;
    if (!wcsncmp(p, L"UNC\\", 4)) {
        p = wcschr(p + 4, L'\\');
        if (p) {
            p = wcschr(p + 1, L'\\');
        }
    } else {
        p = wcschr(p, L'\\');
    }
    return p ? p + 1 : NULL;
}

// Windows says of a file's name in the middle of a path that the path is not found, which the other
// systems tell apart.
static bool path_failed(wchar_t *path, DWORD error) {
    if (error == ERROR_PATH_NOT_FOUND) {
        for (wchar_t *p = after_root(path); p && *p; ++p) {
            if (*p != L'\\') {
                continue;
            }
            *p = 0;
            const DWORD attributes = GetFileAttributesW(path);
            *p = L'\\';
            if (attributes != INVALID_FILE_ATTRIBUTES && !(attributes & FILE_ATTRIBUTE_DIRECTORY)) {
                return failed(ERROR_DIRECTORY);
            }
        }
    }
    return failed(error);
}

FILE *open_input(Arena *arena, const char *path) {
    const ArenaMark mark = arena_mark(arena);
    wchar_t *name = wide_path(arena, path);
    FILE *file = NULL;
    if (name && _wfopen_s(&file, name, L"rb") == ENOENT) {
        path_failed(name, ERROR_PATH_NOT_FOUND);
    }
    const int saved = errno;
    arena_rewind(arena, mark);
    errno = saved;
    return file;
}

PathKind path_kind(Arena *arena, const char *path) {
    const ArenaMark mark = arena_mark(arena);
    wchar_t *name = wide_path(arena, path);
    if (!name) {
        return PATH_ERROR;
    }
    const DWORD attrs = GetFileAttributesW(name);
    if (attrs == INVALID_FILE_ATTRIBUTES) {
        path_failed(name, GetLastError());
    }
    arena_rewind(arena, mark);
    if (attrs == INVALID_FILE_ATTRIBUTES) {
        return errno == ENOENT || errno == ENOTDIR ? PATH_MISSING : PATH_ERROR;
    }
    return attrs & FILE_ATTRIBUTE_DIRECTORY ? PATH_DIRECTORY : PATH_FILE;
}

const char *canonical(Arena *arena, const char *path) {
    wchar_t *name = wide_path(arena, path);
    if (!name) {
        return NULL;
    }
    HANDLE file = CreateFileW(name, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL,
                              OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, NULL);
    if (file == INVALID_HANDLE_VALUE) {
        path_failed(name, GetLastError());
        return NULL;
    }
    const DWORD size = GetFinalPathNameByHandleW(file, NULL, 0, 0);
    wchar_t *result = NEW(arena, wchar_t, size);
    const DWORD used = size ? GetFinalPathNameByHandleW(file, result, size, 0) : 0;
    const DWORD error = GetLastError();
    CloseHandle(file);
    if (!used || used >= size) {
        failed(error);
        return NULL;
    }
    if (!wcsncmp(result, L"\\\\?\\UNC\\", 8)) {
        result += 6;
        result[0] = L'\\';
    } else if (!wcsncmp(result, L"\\\\?\\", 4)) {
        result += 4;
    }
    char *text = utf8(arena, result);
    if (text) {
        normalize(text);
    }
    return text;
}

bool directory_entries(Arena *arena, const char *path, Directory *dir) {
    wchar_t *glob = wide_path(arena, combine(arena, path, "/", "*"));
    if (!glob) {
        return false;
    }
    WIN32_FIND_DATAW data;
    HANDLE it = FindFirstFileW(glob, &data);
    if (it == INVALID_HANDLE_VALUE) {
        const DWORD error = GetLastError();
        return error == ERROR_FILE_NOT_FOUND || path_failed(glob, error);
    }
    do {
        if (wcscmp(data.cFileName, L".") && wcscmp(data.cFileName, L"..")) {
            const char *name = utf8(arena, data.cFileName);
            if (!name) {
                FindClose(it);
                return false;
            }
            directory_add(arena, dir, name);
        }
    } while (FindNextFileW(it, &data));
    const DWORD error = GetLastError();
    if (!FindClose(it)) {
        return failed(GetLastError());
    }
    return error == ERROR_NO_MORE_FILES || failed(error);
}

void system_error(Buffer *out, int number) {
    char reason[512];
    write_string(out, strerror_s(reason, sizeof reason, number) ? "unknown error" : reason);
    write_string(out, " (os error ");
    decimal(out, (size_t)number);
    repeat(out, ')', 1);
}

bool write_file(Arena *arena, const char *path, Text bytes, FileMode mode) {
    (void)mode;
    wchar_t *name = wide_path(arena, path);
    if (!name) {
        return false;
    }
    for (wchar_t *p = after_root(name); p && *p; ++p) {
        if (*p != L'\\') {
            continue;
        }
        *p = 0;
        const BOOL made = CreateDirectoryW(name, NULL);
        const DWORD error = GetLastError();
        *p = L'\\';
        if (!made && error != ERROR_ALREADY_EXISTS) {
            return path_failed(name, error);
        }
    }
    const size_t count = wcslen(name);
    wchar_t *temp = NEW(arena, wchar_t, count + 32);
    memcpy(temp, name, count * sizeof(wchar_t));
    HANDLE file = INVALID_HANDLE_VALUE;
    for (unsigned attempt = 0; attempt < 128; attempt++) {
        Buffer suffix = {.arena = arena};
        write_string(&suffix, ".tmp.");
        decimal(&suffix, GetCurrentProcessId());
        repeat(&suffix, '.', 1);
        decimal(&suffix, attempt);
        repeat(&suffix, 0, 1);
        if (!MultiByteToWideChar(CP_UTF8, 0, suffix.data, -1, temp + count, 32)) {
            return failed(GetLastError());
        }
        file = CreateFileW(temp, GENERIC_WRITE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
        if (file != INVALID_HANDLE_VALUE) {
            break;
        }
        const DWORD error = GetLastError();
        if (error != ERROR_FILE_EXISTS) {
            return failed(error);
        }
    }
    if (file == INVALID_HANDLE_VALUE) {
        return failed(ERROR_FILE_EXISTS);
    }
    bool finished = host_write((HostFile){(intptr_t)file}, bytes);
    int saved = errno;
    if (!CloseHandle(file) && finished) {
        finished = failed(GetLastError());
        saved = errno;
    }
    if (finished) {
        if (MoveFileExW(temp, name, MOVEFILE_REPLACE_EXISTING)) {
            return true;
        }
        failed(GetLastError());
        saved = errno;
    }
    DeleteFileW(temp);
    errno = saved;
    return false;
}
bool start_runtime(HostRuntime *runtime, Arena *arena) {
    runtime->started_ns = monotonic_ns();
    wchar_t *block = GetEnvironmentStringsW();
    if (!block) {
        return failed(GetLastError());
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
        environment[index] = utf8(arena, s);
        if (!environment[index++]) {
            FreeEnvironmentStringsW(block);
            return false;
        }
    }
    FreeEnvironmentStringsW(block);
    environment[index] = NULL;
    runtime->environment = environment;
    return true;
}
void end_runtime(HostRuntime *runtime) {
    (void)runtime;
}
uint16_t uppercase_unit(const HostRuntime *runtime, uint16_t unit) {
    (void)runtime;
    const wchar_t input = (wchar_t)unit;
    wchar_t output;
    return LCMapStringW(LOCALE_INVARIANT, LCMAP_UPPERCASE, &input, 1, &output, 1) == 1
               ? (uint16_t)output
               : unit;
}
static bool drive_root(const char *name) {
    return drive(name) && (name[2] == '/' || name[2] == '\\');
}
const char *from_posix(const char *path) {
    return *path == '/' && drive_root(path + 1) ? path + 1 : path;
}
const char *to_posix(Arena *arena, const char *path) {
    return drive_root(path) ? combine(arena, "/", "", host_path(arena, path)) : path;
}
HostFile host_stream(unsigned file) {
    const DWORD streams[] = {STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE};
    return (HostFile){(intptr_t)GetStdHandle(streams[file])};
}
bool host_open(Arena *arena, const char *path, OpenMode mode, HostFile *out) {
    wchar_t *name = wide_path(arena, path);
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
        return path_failed(name, GetLastError());
    }
    *out = (HostFile){(intptr_t)handle};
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
            return failed(error);
        }
        count = 0;
    }
    *read_count = count;
    return true;
}
enum { CONSOLE_BLOCK = 4096, WRITE_BLOCK = 1 << 30 };
// A console takes bytes in a code page that may lack the characters, so it is given UTF-16.
static bool print(HANDLE console, Text bytes) {
    for (size_t done = 0; done < bytes.length;) {
        const size_t left = bytes.length - done;
        size_t block = left > CONSOLE_BLOCK ? CONSOLE_BLOCK : left;
        // A character of four bytes at most is not cut.
        for (int i = 0;
             i < 3 && block < left && ((unsigned char)bytes.data[done + block] & 0xC0U) == 0x80U;
             i++) {
            block--;
        }
        wchar_t units[CONSOLE_BLOCK];
        const int length =
            MultiByteToWideChar(CP_UTF8, 0, bytes.data + done, (int)block, units, CONSOLE_BLOCK);
        if (!length) {
            return failed(GetLastError());
        }
        for (int at = 0; at < length;) {
            DWORD count = 0;
            if (!WriteConsoleW(console, units + at, (DWORD)(length - at), &count, NULL)) {
                return failed(GetLastError());
            }
            if (!count) {
                errno = EIO;
                return false;
            }
            at += (int)count;
        }
        done += block;
    }
    return true;
}
bool host_write(HostFile file, Text bytes) {
    DWORD mode = 0;
    if (GetConsoleMode((HANDLE)file.value, &mode)) {
        return print((HANDLE)file.value, bytes);
    }
    size_t done = 0;
    while (done < bytes.length) {
        const size_t left = bytes.length - done;
        const DWORD block = left > WRITE_BLOCK ? WRITE_BLOCK : (DWORD)left;
        DWORD count = 0;
        if (!WriteFile((HANDLE)file.value, bytes.data + done, block, &count, NULL)) {
            return failed(GetLastError());
        }
        if (!count) {
            errno = EIO;
            return false;
        }
        done += count;
    }
    return true;
}
bool host_empty(HostFile file) {
    const HANDLE handle = (HANDLE)file.value;
    return (SetFilePointerEx(handle, (LARGE_INTEGER){0}, NULL, FILE_BEGIN) &&
            SetEndOfFile(handle)) ||
           failed(GetLastError());
}
bool host_mkdir(Arena *arena, const char *path) {
    wchar_t *name = wide_path(arena, path);
    return name && (CreateDirectoryW(name, NULL) || path_failed(name, GetLastError()));
}
bool host_remove(Arena *arena, const char *path) {
    wchar_t *name = wide_path(arena, path);
    return name && (DeleteFileW(name) || path_failed(name, GetLastError()));
}
static UnixTime unix_time(FILETIME time) {
    const uint64_t ticks = ((uint64_t)time.dwHighDateTime << 32) | time.dwLowDateTime;
    return (UnixTime){(int64_t)(ticks / 10000000U) - INT64_C(11644473600),
                      (uint32_t)(ticks % 10000000U) * 100U};
}
bool host_file_info(HostFile file, HostInfo *info) {
    BY_HANDLE_FILE_INFORMATION data;
    if (!GetFileInformationByHandle((HANDLE)file.value, &data)) {
        return failed(GetLastError());
    }
    *info = (HostInfo){.mode = data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY ? MODE_DIRECTORY
                                                                                : MODE_REGULAR,
                       .size = ((uint64_t)data.nFileSizeHigh << 32) | data.nFileSizeLow,
                       .modified = unix_time(data.ftLastWriteTime)};
    return true;
}
bool host_info(Arena *arena, const char *path, HostInfo *info) {
    wchar_t *name = wide_path(arena, path);
    if (!name) {
        return false;
    }
    const HANDLE handle =
        CreateFileW(name, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL,
                    OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, NULL);
    if (handle == INVALID_HANDLE_VALUE) {
        return path_failed(name, GetLastError());
    }
    const HostFile file = {(intptr_t)handle};
    const bool ok = host_file_info(file, info);
    host_close(file);
    return ok;
}
uint64_t monotonic_ns(void) {
    LARGE_INTEGER ticks, frequency;
    if (!QueryPerformanceFrequency(&frequency) || !QueryPerformanceCounter(&ticks)) {
        abort();
    }
    const uint64_t count = (uint64_t)ticks.QuadPart;
    const uint64_t hz = (uint64_t)frequency.QuadPart;
    return count / hz * 1000000000U + (count % hz) * 1000000000U / hz;
}
UnixTime wall_clock(void) {
    FILETIME now;
    GetSystemTimeAsFileTime(&now);
    return unix_time(now);
}
