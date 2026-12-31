#pragma once
#include "base/arena.h"
#include "source/text.h"
#include <stdio.h>

typedef struct {
    // From a start that the system chose, and of all threads in the program's code and the
    // system's.
    uint64_t elapsed_ns, processor_ns;
} HostTimes;
HostTimes host_times(void);
// The most bytes of memory that the process had at once, or 0 where the system does not tell.
size_t host_memory_max(void);
// What was asked of the files of the disk, also what failed.
typedef struct FileCounts {
    size_t opened;
    // Paths that were asked about, and folders that were listed.
    size_t looked_up;
    // Files and folders that were made or moved, but for a file that was made by opening it.
    size_t changed;
    size_t read_bytes, written_bytes;
} FileCounts;
typedef enum { PATH_MISSING, PATH_FILE, PATH_DIRECTORY, PATH_OTHER, PATH_ERROR } PathKind;
typedef struct {
    const char *text;
} FileName;
typedef struct {
    FileName *names;
    size_t count, capacity;
} Directory;
typedef struct {
    int count;
    char **values;
} HostArguments;
// Opens what is closed of the standard streams too, as the next file would have the number of one.
HostArguments host_arguments(Arena *arena, int argc, char **argv);
// A descriptor on Unix and a handle on Windows.
typedef union {
    int descriptor;
    void *handle;
} HostFile;
HostFile host_stream(unsigned file);
bool host_write(HostFile file, Text bytes);
typedef void (*Work)(void *data);
// Does `work` on a stack of `size` bytes, or on the one there is where the system has no such.
void host_on_stack(size_t size, Work work, void *data);
const char *host_path(Arena *arena, const char *path);
// What a path starts with that no `..` goes above: the bytes of its drive or its share, which
// Windows alone has, and those with the `/` after them, or the one it starts with.
typedef struct {
    size_t volume, length;
} PathRoot;
PathRoot path_root(const char *path);
// A path by its names alone, with no `.` and no `..` that a name before it undoes.
char *plain_path(Arena *arena, const char *path);
// The path of `part` as read from the folder `base`.
const char *join(Arena *arena, const char *base, const char *part);
FILE *open_input(Arena *arena, const char *path);
PathKind path_kind(Arena *arena, const char *path);
void directory_add(Arena *arena, Directory *dir, const char *name);
bool directory_entries(Arena *arena, const char *path, Directory *dir);
const char *canonical(Arena *arena, const char *path);
// Leaves out what starts with a dot, and has the rest in the order of the names.
void directory_sort(Directory *dir);
bool directory_read(Arena *arena, const char *path, Directory *dir);
void io_reason(Buffer *out, int error);
typedef enum { GENERATED_FILE, EXECUTABLE_FILE } FileMode;
// A name beside `path` is written and moved there, so `path` has all of it or what it had.
bool host_replace(Arena *arena, const char *path, Text bytes, FileMode mode);
bool host_mkdir(Arena *arena, const char *path);
typedef struct {
    const char *path;
    int number;
} WriteError;
Text file_name(const char *path);
WriteError write_file(Arena *arena, const char *path, Text bytes, FileMode mode,
                      FileCounts *counts);
