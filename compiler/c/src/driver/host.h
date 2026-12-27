#pragma once
#include "source/text.h"
#include <stdio.h>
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
typedef struct {
    const char *program;
    const char *const *args;
    size_t count;
} HostCommand;
typedef struct {
    uint32_t code;
    bool killed;
} Ended;
bool host_run(Arena *arena, HostCommand start, Ended *end);
void write_end(Buffer *out, Ended end);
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
// The path of `part` as read from the folder `base`.
const char *join(Arena *arena, const char *base, const char *part);
FILE *open_input(Arena *arena, const char *path);
PathKind path_kind(Arena *arena, const char *path);
void directory_add(Arena *arena, Directory *dir, const char *name);
bool directory_entries(Arena *arena, const char *path, Directory *dir);
const char *absolute_path(Arena *arena, const char *path);
const char *canonical(Arena *arena, const char *path);
bool directory_read(Arena *arena, const char *path, Directory *dir);
void io_reason(Buffer *out, int error);
typedef enum { GENERATED_FILE, EXECUTABLE_FILE, EDITED_FILE } FileMode;
// A name beside `path` is written and moved there, so `path` has all of it or what it had.
bool host_replace(Arena *arena, const char *path, Text bytes, FileMode mode);
bool host_mkdir(Arena *arena, const char *path);
typedef struct {
    const char *path;
    int number;
} WriteError;
bool make_folders(Arena *arena, const char *folder);
Text file_name(const char *path);
WriteError write_file(Arena *arena, const char *path, Text bytes, FileMode mode);
