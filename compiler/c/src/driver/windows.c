#include "base/arena.h"
#include "host.h"
#include "source/text.h"
#include "windows_io.h"
#include <errno.h>
#include <fcntl.h>
#include <io.h> // NOLINT(misc-include-cleaner): what declares `_setmode` is a header it includes
#include <shellapi.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>

#ifdef __TINYC__
// TinyCC omits the declaration from its headers.
WINBASEAPI DWORD WINAPI GetFinalPathNameByHandleW(HANDLE handle, LPWSTR path, DWORD size,
                                                  DWORD flags);
#endif
// As `PROCESS_MEMORY_COUNTERS` of `psapi.h`, which TinyCC has no copy of.
typedef struct {
    DWORD size, page_faults;
    SIZE_T resident_max, others[7];
} MemoryCounters;
// NOLINTNEXTLINE(readability-identifier-naming): the system names it
WINBASEAPI BOOL WINAPI K32GetProcessMemoryInfo(HANDLE process, MemoryCounters *counters,
                                               DWORD size);

static uint64_t ticks(FILETIME time) {
    return (uint64_t)time.dwHighDateTime << 32U | time.dwLowDateTime;
}
HostTimes host_times(void) {
    LARGE_INTEGER count = {0}, per_s = {0};
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&per_s);
    const uint64_t now = (uint64_t)count.QuadPart, second = (uint64_t)per_s.QuadPart;
    FILETIME made = {0}, ended = {0}, kernel = {0}, own = {0};
    GetProcessTimes(GetCurrentProcess(), &made, &ended, &kernel, &own);
    return (HostTimes){
        .elapsed_ns = now / second * 1000000000 + now % second * 1000000000 / second,
        .processor_ns = (ticks(kernel) + ticks(own)) * 100,
    };
}
size_t host_memory_max(void) {
    MemoryCounters counters = {.size = sizeof counters};
    return K32GetProcessMemoryInfo(GetCurrentProcess(), &counters, sizeof counters)
               ? counters.resident_max
               : 0;
}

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
    Started own = {.work = work, .data = data};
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

bool win_error(DWORD error) {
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
    case ERROR_INVALID_NAME:
    case ERROR_BAD_PATHNAME:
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
    default:
        errno = EIO;
        break;
    }
    return false;
}

char *win_utf8(Arena *arena, const wchar_t *str) {
    Buffer out = {.arena = arena};
    for (size_t i = 0; str[i]; i++) {
        uint32_t code = (uint32_t)str[i];
        const uint32_t next = (uint32_t)str[i + 1];
        if ((code & 0xfc00U) == 0xd800 && (next & 0xfc00U) == 0xdc00) {
            code = 0x10000 + ((code & 0x3ffU) << 10U) + (next & 0x3ffU);
            i++;
        }
        write_scalar(&out, code);
    }
    repeat(&out, 0, 1);
    return out.data;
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
        args[i] = win_utf8(arena, wide[i]);
    }
    args[argc] = NULL;
    LocalFree((void *)wide);
    return (HostArguments){.count = argc, .values = args};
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
    char *name = copy_text(arena, (Text){.data = path, .length = strlen(path)});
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
    return (PathRoot){.volume = volume, .length = volume + (path[volume] == '/' ? 1U : 0U)};
}

// A UNC volume replaces its two leading slashes with \\?\UNC\.
enum { UNC_EXTRA = 6 };

// Of a text that is UTF-8 or of `win_utf8`.
static wchar_t *wide_text(Arena *arena, const char *path) {
    wchar_t *name = NEW(arena, wchar_t, strlen(path) + 1);
    size_t count = 0;
    for (size_t i = 0; path[i];) {
        const uint32_t code = scalar(path, &i);
        if (code < 0x10000) {
            name[count++] = (wchar_t)code;
        } else {
            name[count++] = (wchar_t)(0xd800 + ((code - 0x10000) >> 10U));
            name[count++] = (wchar_t)(0xdc00 + (code & 0x3ffU));
        }
    }
    name[count] = 0;
    return name;
}

wchar_t *win_full_name(Arena *arena, const char *path) {
    wchar_t *name = wide_text(arena, *path ? path : ".");
    const DWORD size = GetFullPathNameW(name, 0, NULL, NULL);
    if (!size) {
        win_error(GetLastError());
        return NULL;
    }
    wchar_t *full = NEW(arena, wchar_t, (size_t)size + UNC_EXTRA);
    wchar_t *resolved = full + UNC_EXTRA;
    const DWORD used = GetFullPathNameW(name, size, resolved, NULL);
    if (!used || used >= size) {
        win_error(GetLastError());
        return NULL;
    }
    return resolved;
}

wchar_t *win_path(Arena *arena, const char *path) {
    wchar_t *resolved = win_full_name(arena, path);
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
bool win_path_error(wchar_t *path, DWORD error) {
    if (error == ERROR_PATH_NOT_FOUND) {
        for (wchar_t *p = after_root(path); p && *p; ++p) {
            if (*p != L'\\') {
                continue;
            }
            *p = 0;
            const DWORD attributes = GetFileAttributesW(path);
            *p = L'\\';
            if (attributes != INVALID_FILE_ATTRIBUTES && !(attributes & FILE_ATTRIBUTE_DIRECTORY)) {
                return win_error(ERROR_DIRECTORY);
            }
        }
    }
    return win_error(error);
}

FILE *open_input(Arena *arena, const char *path) {
    Arena scratch = {.memory = arena->memory};
    wchar_t *name = win_path(&scratch, path);
    FILE *file = NULL;
    if (name && _wfopen_s(&file, name, L"rb") == ENOENT) {
        win_path_error(name, ERROR_PATH_NOT_FOUND);
    }
    const int saved = errno;
    arena_clear(&scratch);
    errno = saved;
    return file;
}

PathKind path_kind(Arena *arena, const char *path) {
    Arena scratch = {.memory = arena->memory};
    wchar_t *name = win_path(&scratch, path);
    if (!name) {
        arena_clear(&scratch);
        return PATH_ERROR;
    }
    const DWORD attrs = GetFileAttributesW(name);
    if (attrs == INVALID_FILE_ATTRIBUTES) {
        win_path_error(name, GetLastError());
    }
    arena_clear(&scratch);
    if (attrs == INVALID_FILE_ATTRIBUTES) {
        return errno == ENOENT || errno == ENOTDIR ? PATH_MISSING : PATH_ERROR;
    }
    return attrs & FILE_ATTRIBUTE_DIRECTORY ? PATH_DIRECTORY : PATH_FILE;
}

const char *canonical(Arena *arena, const char *path) {
    wchar_t *name = win_path(arena, path);
    if (!name) {
        return NULL;
    }
    HANDLE file = CreateFileW(name, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL,
                              OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, NULL);
    if (file == INVALID_HANDLE_VALUE) {
        win_path_error(name, GetLastError());
        return NULL;
    }
    const DWORD size = GetFinalPathNameByHandleW(file, NULL, 0, 0);
    wchar_t *result = NEW(arena, wchar_t, size);
    const DWORD used = size ? GetFinalPathNameByHandleW(file, result, size, 0) : 0;
    const DWORD error = GetLastError();
    CloseHandle(file);
    if (!used || used >= size) {
        win_error(error);
        return NULL;
    }
    if (!wcsncmp(result, L"\\\\?\\UNC\\", 8)) {
        result += 6;
        result[0] = L'\\';
    } else if (!wcsncmp(result, L"\\\\?\\", 4)) {
        result += 4;
    }
    char *text = win_utf8(arena, result);
    normalize(text);
    return text;
}

bool directory_entries(Arena *arena, const char *path, Directory *dir) {
    wchar_t *glob = win_path(arena, COMBINE(arena, path,
                                            "/"
                                            "*"));
    if (!glob) {
        return false;
    }
    WIN32_FIND_DATAW data = {0};
    HANDLE it = FindFirstFileW(glob, &data);
    if (it == INVALID_HANDLE_VALUE) {
        const DWORD error = GetLastError();
        return error == ERROR_FILE_NOT_FOUND || win_path_error(glob, error);
    }
    do {
        if (wcscmp(data.cFileName, L".") != 0 && wcscmp(data.cFileName, L"..") != 0) {
            directory_add(arena, dir, win_utf8(arena, data.cFileName));
        }
    } while (FindNextFileW(it, &data));
    const DWORD error = GetLastError();
    if (!FindClose(it)) {
        return win_error(GetLastError());
    }
    return error == ERROR_NO_MORE_FILES || win_error(error);
}

bool host_replace(Arena *arena, const char *path, Text bytes, FileMode mode) {
    wchar_t *name = win_path(arena, path);
    if (!name) {
        return false;
    }
    (void)mode;
    const wchar_t *slash = wcsrchr(name, L'\\');
    const size_t count = slash ? (size_t)(slash + 1 - name) : 0;
    wchar_t *temp = NEW(arena, wchar_t, count + 32);
    memcpy(temp, name, count * sizeof(wchar_t));
    HANDLE file = INVALID_HANDLE_VALUE;
    for (unsigned attempt = 0; attempt < 128; attempt++) {
        Buffer suffix = {.arena = arena};
        write_string(&suffix, ".hype-write-");
        decimal(&suffix, GetCurrentProcessId());
        repeat(&suffix, '.', 1);
        decimal(&suffix, attempt);
        repeat(&suffix, 0, 1);
        if (!MultiByteToWideChar(CP_UTF8, 0, suffix.data, -1, temp + count, 32)) {
            return win_error(GetLastError());
        }
        if (!wcscmp(temp, name)) {
            continue;
        }
        file = CreateFileW(temp, GENERIC_WRITE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
        if (file != INVALID_HANDLE_VALUE) {
            break;
        }
        const DWORD error = GetLastError();
        if (error != ERROR_FILE_EXISTS) {
            return win_error(error);
        }
    }
    if (file == INVALID_HANDLE_VALUE) {
        return win_error(ERROR_FILE_EXISTS);
    }
    bool finished = host_write((HostFile){.handle = file}, bytes);
    int saved = errno;
    if (!CloseHandle(file) && finished) {
        finished = win_error(GetLastError());
        saved = errno;
    }
    if (finished) {
        if (MoveFileExW(temp, name, MOVEFILE_REPLACE_EXISTING)) {
            return true;
        }
        win_error(GetLastError());
        saved = errno;
    }
    DeleteFileW(temp);
    errno = saved;
    return false;
}
HostFile host_stream(unsigned file) {
    const DWORD streams[] = {STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE};
    return (HostFile){.handle = GetStdHandle(streams[file])};
}
enum { CONSOLE_BLOCK = 4096, WRITE_BLOCK = 1U << 30U };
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
        wchar_t units[CONSOLE_BLOCK] = {0};
        const int length =
            MultiByteToWideChar(CP_UTF8, 0, bytes.data + done, (int)block, units, CONSOLE_BLOCK);
        if (!length) {
            return win_error(GetLastError());
        }
        for (int at = 0; at < length;) {
            DWORD count = 0;
            if (!WriteConsoleW(console, units + at, (DWORD)(length - at), &count, NULL)) {
                return win_error(GetLastError());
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
    if (GetConsoleMode(file.handle, &mode)) {
        return print(file.handle, bytes);
    }
    size_t done = 0;
    while (done < bytes.length) {
        const size_t left = bytes.length - done;
        const DWORD block = left > WRITE_BLOCK ? WRITE_BLOCK : (DWORD)left;
        DWORD count = 0;
        if (!WriteFile(file.handle, bytes.data + done, block, &count, NULL)) {
            return win_error(GetLastError());
        }
        if (!count) {
            errno = EIO;
            return false;
        }
        done += count;
    }
    return true;
}
bool host_mkdir(Arena *arena, const char *path) {
    wchar_t *name = win_path(arena, path);
    return name && (CreateDirectoryW(name, NULL) || win_path_error(name, GetLastError()));
}
